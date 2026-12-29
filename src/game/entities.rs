use crate::world::block::{block_id, is_flora, is_fluid, is_lava, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::terrain::{hash64, Biome};
use crate::world::types::{BlockId, DVec3, SEA_LEVEL};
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
    /// Overworld night stalker that hunts players in the dark and burns away in daylight.
    DuskWraith,
    /// Keeps its distance and looses thorns.
    ThornArcher,
    /// Fast, low creature of the caves that leaps at its prey.
    CaveCrawler,
    /// A mushroom beast that swells up and bursts next to the player.
    Puffcap,
    WildBoar,
    MeadowHen,
    /// Boss called at the dusk altar.
    DuskLord,
}

/// What a creature did this frame that the frame loop has to act on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MobEvent {
    Shoot { from: DVec3, dir: DVec3, damage: f32 },
    /// A puffcap started to swell.
    Hiss(DVec3),
    Burst(DVec3),
    Leap(DVec3),
    BossRoar(DVec3),
    BossSlam(DVec3),
    /// The boss calls for help at these feet positions.
    BossCall(DVec3),
}

impl EntityKind {
    pub const ALL: [EntityKind; 14] = [
        EntityKind::MeadowSheep,
        EntityKind::WoodlandDeer,
        EntityKind::ForestFox,
        EntityKind::SkySongbird,
        EntityKind::Villager,
        EntityKind::EmberWisp,
        EntityKind::StarlightWisp,
        EntityKind::DuskWraith,
        EntityKind::ThornArcher,
        EntityKind::CaveCrawler,
        EntityKind::Puffcap,
        EntityKind::WildBoar,
        EntityKind::MeadowHen,
        EntityKind::DuskLord,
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
            EntityKind::DuskWraith => "dusk_wraith",
            EntityKind::ThornArcher => "thorn_archer",
            EntityKind::CaveCrawler => "cave_crawler",
            EntityKind::Puffcap => "puffcap",
            EntityKind::WildBoar => "boar",
            EntityKind::MeadowHen => "hen",
            EntityKind::DuskLord => "dusk_lord",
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
            EntityKind::DuskWraith => "어스름 망령",
            EntityKind::ThornArcher => "가시 궁수",
            EntityKind::CaveCrawler => "동굴 기는이",
            EntityKind::Puffcap => "부풀이",
            EntityKind::WildBoar => "멧돼지",
            EntityKind::MeadowHen => "들닭",
            EntityKind::DuskLord => "어스름 군주",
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
            "dusk_wraith" | "wraith" | "zombie" | "망령" | "어스름망령" => Some(EntityKind::DuskWraith),
            "thorn_archer" | "archer" | "가시궁수" | "궁수" => Some(EntityKind::ThornArcher),
            "cave_crawler" | "crawler" | "기는이" => Some(EntityKind::CaveCrawler),
            "puffcap" | "puff" | "부풀이" => Some(EntityKind::Puffcap),
            "boar" | "wild_boar" | "pig" | "멧돼지" => Some(EntityKind::WildBoar),
            "hen" | "meadow_hen" | "chicken" | "들닭" | "닭" => Some(EntityKind::MeadowHen),
            "dusk_lord" | "boss" | "군주" => Some(EntityKind::DuskLord),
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
            EntityKind::DuskWraith => 20.0,
            EntityKind::ThornArcher => 15.0,
            EntityKind::CaveCrawler => 13.0,
            EntityKind::Puffcap => 16.0,
            EntityKind::WildBoar => 12.0,
            EntityKind::MeadowHen => 5.0,
            EntityKind::DuskLord => 260.0,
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
            EntityKind::DuskWraith => (0.36, 1.92),
            EntityKind::ThornArcher => (0.36, 1.86),
            EntityKind::CaveCrawler => (0.55, 0.72),
            EntityKind::Puffcap => (0.44, 1.30),
            EntityKind::WildBoar => (0.46, 0.95),
            EntityKind::MeadowHen => (0.26, 0.62),
            EntityKind::DuskLord => (0.85, 3.60),
        }
    }

    #[inline]
    pub fn is_flying(self) -> bool {
        matches!(
            self,
            EntityKind::SkySongbird | EntityKind::EmberWisp | EntityKind::StarlightWisp
        )
    }

    #[inline]
    pub fn is_hostile(self) -> bool {
        matches!(self, EntityKind::EmberWisp | EntityKind::DuskLord) || self.is_night_stalker()
    }

    /// Hostile creatures of the dark: they spawn at night or in caves and hate sunlight.
    #[inline]
    pub fn is_night_stalker(self) -> bool {
        matches!(self, EntityKind::DuskWraith | EntityKind::ThornArcher | EntityKind::CaveCrawler | EntityKind::Puffcap)
    }

    /// Experience for defeating one in Survival.
    pub fn experience(self) -> u32 {
        match self {
            EntityKind::DuskLord => 160,
            EntityKind::ThornArcher | EntityKind::Puffcap => 7,
            kind if kind.is_hostile() => 5,
            _ => 1,
        }
    }

    /// Damage dealt by a hostile creature that reaches the player.
    pub fn attack_damage(self) -> f32 {
        match self {
            EntityKind::DuskWraith => 3.5,
            EntityKind::CaveCrawler => 2.5,
            EntityKind::DuskLord => 7.0,
            _ => 3.0,
        }
    }

    fn base_speed(self) -> f32 {
        match self {
            EntityKind::MeadowSheep => 1.35,
            EntityKind::WoodlandDeer => 2.15,
            EntityKind::ForestFox => 2.35,
            EntityKind::Villager => 1.55,
            EntityKind::SkySongbird => 5.2,
            EntityKind::EmberWisp | EntityKind::StarlightWisp => 2.0,
            EntityKind::DuskWraith => 2.7,
            EntityKind::ThornArcher => 2.3,
            EntityKind::CaveCrawler => 3.7,
            EntityKind::Puffcap => 2.5,
            EntityKind::WildBoar => 1.7,
            EntityKind::MeadowHen => 1.5,
            EntityKind::DuskLord => 3.1,
        }
    }
}

/// Most night stalkers that roam near the player at once (twice as many under a red moon).
const MAX_STALKERS: usize = 7;
/// Daylight level below which wraiths may appear on the surface.
const WRAITH_NIGHT: f32 = 0.22;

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
    /// Villager link into the village economy: village center and citizen index.
    pub citizen: Option<([i32; 3], u16)>,
    /// Villagers stand still near `home` (sleeping or resting).
    pub idle: bool,
    /// A fox befriended by the player: follows them and fights hostiles.
    pub tamed: bool,
    /// Seconds until a companion may bite again.
    pub attack_cd: f32,
    /// Swelling of a puffcap (seconds); it bursts at [`PUFF_FUSE`].
    pub fuse: f32,
}

/// Seconds a puffcap swells before it bursts.
pub const PUFF_FUSE: f32 = 1.25;

impl Entity {
    fn new(id: u64, kind: EntityKind, pos: DVec3, yaw: f32, variant: u8) -> Self {
        Self {
            id,
            kind,
            pos,
            yaw,
            walk_phase: (id as f32) * 1.1,
            wing_phase: (id as f32) * 2.3,
            state_timer: 2.0,
            moving: true,
            speed: kind.base_speed(),
            home: pos,
            variant,
            hp: kind.max_hp(),
            max_hp: kind.max_hp(),
            vel: DVec3::default(),
            hurt_timer: 0.0,
            panic_timer: 0.0,
            death_timer: 0.0,
            citizen: None,
            idle: false,
            tamed: false,
            attack_cd: 1.0,
            fuse: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct AnimalCare {
    feed: f32,
    wool: f32,
    young: f32,
}

#[derive(Clone, Copy)]
struct Body {
    foot: DVec3,
    half: f64,
    height: f64,
}

impl Body {
    fn penetration(self, other: Self) -> f64 {
        let width = self.half + other.half;
        let vertical = (self.foot.y + self.height).min(other.foot.y + other.height)
            - self.foot.y.max(other.foot.y);
        vertical
            .min(width - (self.foot.x - other.foot.x).abs())
            .min(width - (self.foot.z - other.foot.z).abs())
            .max(0.0)
    }
}

fn entity_body(entity: &Entity, scale: f64) -> Body {
    let (half, height) = entity.kind.hitbox_half_and_height();
    Body { foot: entity.pos, half: half * scale, height: height * scale }
}

pub struct EntityManager {
    pub entities: Vec<Entity>,
    next_id: u64,
    spawn_cooldown: f32,
    village_spawn_cooldown: f32,
    companion_recall_cooldown: f32,
    seed: u64,
    stock: rustc_hash::FxHashMap<u64, AnimalCare>,
    /// Current world daylight (0 = midnight, 1 = noon). Set by the frame loop.
    pub daylight: f32,
    /// Whether hostile creatures chase the player (off in Creative).
    pub hostile_targeting: bool,
    /// Whether night stalkers spawn at all (off in the city).
    pub hostile_spawning: bool,
    /// A red moon doubles the stalkers of the night.
    pub red_moon: bool,
    events: Vec<MobEvent>,
}

impl EntityManager {
    pub fn new(seed: u64) -> Self {
        Self {
            entities: Vec::with_capacity(48),
            next_id: 1,
            spawn_cooldown: 0.0,
            village_spawn_cooldown: 0.0,
            companion_recall_cooldown: 0.0,
            seed,
            stock: rustc_hash::FxHashMap::default(),
            daylight: 1.0,
            hostile_targeting: true,
            hostile_spawning: true,
            red_moon: false,
            events: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.entities.clear();
        self.spawn_cooldown = 0.0;
        self.village_spawn_cooldown = 0.0;
        self.companion_recall_cooldown = 0.0;
        self.stock.clear();
        self.events.clear();
    }

    /// Takes what creatures did since the last call.
    pub fn drain_events(&mut self) -> Vec<MobEvent> {
        std::mem::take(&mut self.events)
    }

    /// The living boss, if any.
    pub fn boss(&self) -> Option<&Entity> {
        self.entities.iter().find(|e| e.kind == EntityKind::DuskLord && e.death_timer <= 0.0)
    }

    /// How surrounded the player is (0..1), for the music.
    pub fn danger(&self, pos: DVec3) -> f32 {
        if self.boss().is_some_and(|b| (b.pos - pos).length() < 70.0) { return 1.0; }
        (self.hostiles_near(pos, 14.0) as f32 / 3.0).min(1.0)
    }

    pub fn count(&self) -> usize {
        self.entities.len()
    }

    pub fn feed_sheep(&mut self, id: u64) -> bool {
        if !self.entities.iter().any(|e| e.id == id && e.kind == EntityKind::MeadowSheep && e.hp > 0.0)
            || self.stock.get(&id).is_some_and(|care| care.feed > 0.0 || care.young > 0.0)
            || (!self.stock.contains_key(&id) && self.stock.len() >= 48)
        {
            return false;
        }
        let care = self.stock.entry(id).or_insert(AnimalCare { feed: 0.0, wool: 12.0, young: 0.0 });
        care.feed = 48.0;
        if let Some(e) = self.entities.iter_mut().find(|e| e.id == id) {
            e.home = e.pos;
        }
        true
    }

    pub fn collect_fleece(&mut self, id: u64) -> bool {
        let Some(care) = self.stock.get_mut(&id) else { return false };
        if care.young > 0.0 || care.wool > 0.0 { return false; }
        care.wool = 60.0;
        true
    }

    pub fn livestock(&self) -> Vec<crate::game::homestead::Livestock> {
        self.entities.iter().filter_map(|e| {
            if e.hp <= 0.0 { return None; }
            let care = self.stock.get(&e.id)?;
            Some(crate::game::homestead::Livestock {
                pos: [e.pos.x, e.pos.y, e.pos.z],
                home: [e.home.x, e.home.y, e.home.z],
                feed: care.feed, wool: care.wool, young: care.young,
            })
        }).collect()
    }

    pub fn restore_livestock(&mut self, stock: &[crate::game::homestead::Livestock]) {
        for saved in stock.iter().take(48) {
            if !saved.pos.iter().chain(&saved.home).all(|v| {
                v.is_finite() && v.abs() <= crate::world::types::WORLD_COORD_LIMIT
            }) { continue; }
            let [x, y, z] = saved.pos;
            let id = self.summon(EntityKind::MeadowSheep, DVec3::new(x, y, z));
            let [x, y, z] = saved.home;
            self.entities.last_mut().unwrap().home = DVec3::new(x, y, z);
            self.stock.insert(id, AnimalCare {
                feed: saved.feed.max(0.0), wool: saved.wool.max(0.0), young: saved.young.max(0.0),
            });
        }
    }

    /// Returns the position and damage of a hostile creature close enough to strike.
    pub fn hostile_in_reach(&self, player_feet: DVec3) -> Option<(DVec3, f32)> {
        self.entities.iter().find(|e| {
            e.hp > 0.0 && e.death_timer <= 0.0 && match e.kind {
                EntityKind::EmberWisp => (e.pos - (player_feet + DVec3::new(0.0, 0.7, 0.0))).length() < 1.45,
                EntityKind::DuskWraith => {
                    let dx = e.pos.x - player_feet.x;
                    let dz = e.pos.z - player_feet.z;
                    dx * dx + dz * dz < 1.25 * 1.25 && (e.pos.y - player_feet.y).abs() < 1.6
                }
                EntityKind::CaveCrawler | EntityKind::DuskLord => {
                    let reach = if e.kind == EntityKind::DuskLord { 2.3 } else { 1.25 };
                    let (dx, dz) = (e.pos.x - player_feet.x, e.pos.z - player_feet.z);
                    dx * dx + dz * dz < reach * reach && player_feet.y - e.pos.y > -1.6
                        && player_feet.y - e.pos.y < e.kind.hitbox_half_and_height().1
                }
                _ => false,
            }
        }).map(|e| (e.pos, e.kind.attack_damage()))
    }

    /// Counts living hostile creatures within `radius` of `pos`.
    pub fn hostiles_near(&self, pos: DVec3, radius: f64) -> usize {
        self.entities.iter().filter(|e| {
            e.hp > 0.0 && e.death_timer <= 0.0 && e.kind.is_hostile() && (e.pos - pos).length() < radius
        }).count()
    }

    pub fn constrain_player(
        &self, eye: DVec3, delta: DVec3, cfg: &crate::game::player::PlayerCollisionConfig,
    ) -> (DVec3, bool) {
        let mut body = Body {
            foot: eye - DVec3::new(0.0, cfg.eye_height, 0.0),
            half: cfg.half_width, height: cfg.height,
        };
        let steps = (delta.length() / 0.16).ceil().clamp(1.0, 16.0) as usize;
        let step = delta * (1.0 / steps as f64);
        let mut applied = DVec3::default();
        let mut hit_y = false;
        for _ in 0..steps {
            for (axis, offset) in [
                (0, DVec3::new(step.x, 0.0, 0.0)),
                (1, DVec3::new(0.0, step.y, 0.0)),
                (2, DVec3::new(0.0, 0.0, step.z)),
            ] {
                if offset == DVec3::default() { continue; }
                let candidate = Body { foot: body.foot + offset, ..body };
                let blocked = self.entities.iter().filter(|e| e.hp > 0.0).any(|e| {
                    let other = entity_body(e, self.stock_scale(e.id));
                    candidate.penetration(other) > body.penetration(other) + 1e-6
                });
                if blocked {
                    hit_y |= axis == 1;
                } else {
                    body = candidate;
                    applied = applied + offset;
                }
            }
        }
        (applied, hit_y)
    }

    fn stock_scale(&self, id: u64) -> f64 {
        if self.stock.get(&id).is_some_and(|care| care.young > 0.0) { 0.62 } else { 1.0 }
    }

    fn update_stock(&mut self, dt: f32, player_pos: DVec3, world: &World, blocks: &BlockRegistry) {
        let mut fed = Vec::new();
        for e in &self.entities {
            let Some(care) = self.stock.get_mut(&e.id) else { continue };
            if e.hp <= 0.0 || (e.pos - player_pos).length() > 108.0 { continue; }
            care.wool = (care.wool - dt).max(0.0);
            care.young = (care.young - dt).max(0.0);
            care.feed = (care.feed - dt).max(0.0);
            if care.feed > 0.0 { fed.push((e.id, e.pos)); }
        }
        if self.stock.len() >= 48 { return; }
        for (i, &(a, pos)) in fed.iter().enumerate() {
            let Some(&(b, partner)) = fed[i + 1..].iter().find(|(_, p)| (*p - pos).length() <= 4.0) else {
                continue;
            };
            let center = (pos + partner) * 0.5;
            for (dx, dz) in [(1.2, 0.0), (-1.2, 0.0), (0.0, 1.2), (0.0, -1.2)] {
                let x = center.x + dx;
                let z = center.z + dz;
                let Some(y) = find_entity_ground(world, blocks, x.floor() as i32, z.floor() as i32,
                    center.y.floor() as i32, false) else { continue };
                let spawn = DVec3::new(x, y + 1.0, z);
                if self.entities.iter().any(|e| (e.pos - spawn).length() < 0.9) { continue; }
                self.stock.get_mut(&a).unwrap().feed = 0.0;
                self.stock.get_mut(&b).unwrap().feed = 0.0;
                let id = self.summon(EntityKind::MeadowSheep, spawn);
                self.stock.insert(id, AnimalCare { feed: 0.0, wool: 48.0, young: 45.0 });
                return;
            }
        }
    }

    #[inline]
    fn rand01(&mut self, salt: u64) -> f64 {
        self.next_id = self.next_id.wrapping_add(1);
        let h = hash64(self.seed ^ self.next_id.wrapping_mul(0x9e3779b97f4a7c15) ^ salt);
        ((h >> 11) as f64) * (1.0 / 9007199254740992.0)
    }

    /// Seeds a small population before the regular streaming spawn cycle starts.
    pub fn ensure_initial_population(
        &mut self,
        player_pos: DVec3,
        world: &World,
        blocks: &BlockRegistry,
    ) {
        self.spawn_nearby_villagers(player_pos, world, blocks, true);
        for _ in 0..16 {
            if self.entities.len() >= 16 {
                break;
            }
            self.try_spawn_one(player_pos, world, blocks, (12.0, 48.0), true);
        }
    }

    fn spawn_nearby_villagers(
        &mut self,
        player_pos: DVec3,
        world: &World,
        blocks: &BlockRegistry,
        generate: bool,
    ) {
        let dim = world.dimension();
        if dim != DimensionId::Overworld {
            return;
        }
        let villages = world.nearby_village_centers(player_pos);

        // Populate villagers inside nearby village squares
        for &vc in &villages {
            let d2 = (vc.x as f64 - player_pos.x).powi(2) + (vc.z as f64 - player_pos.z).powi(2);
            if d2 < 95.0 * 95.0 {
                for idx in 0..8 {
                    let ang = (idx as f64 / 8.0) * std::f64::consts::TAU + 0.4;
                    let radius = if idx < 4 { 7.5 } else { 13.5 };
                    let sx = vc.x as f64 + ang.cos() * radius;
                    let sz = vc.z as f64 + ang.sin() * radius;
                    let tag = Some(([vc.x, vc.y, vc.z], idx as u16));
                    if self.entities.iter().any(|e| e.kind == EntityKind::Villager && e.citizen == tag) {
                        continue;
                    }
                    let sy = find_entity_ground(world, blocks, sx.floor() as i32, sz.floor() as i32, vc.y, generate);
                    if let Some(gy) = sy {
                        let yaw = (self.rand01(101) * std::f64::consts::TAU) as f32;
                        let variant = (idx % 3) as u8;
                        let mut villager = Entity::new(self.next_id, EntityKind::Villager, DVec3::new(sx, gy + 1.0, sz), yaw, variant);
                        villager.walk_phase = 0.0;
                        villager.state_timer = 1.5 + idx as f32 * 0.7;
                        villager.citizen = tag;
                        self.entities.push(villager);
                    }
                }
            }
        }
    }

    fn try_spawn_one(
        &mut self,
        player_pos: DVec3,
        world: &World,
        blocks: &BlockRegistry,
        radius: (f64, f64),
        generate: bool,
    ) -> bool {
        let dim = world.dimension();
        let (min_r, max_r) = radius;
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
        let Some(gy) = find_entity_ground(world, blocks, ix, iz, hint_y, generate) else {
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
            DimensionId::Overworld if self.daylight < WRAITH_NIGHT
                && self.hostile_spawning
                && r < if self.red_moon { 0.80 } else { 0.46 }
                && dist >= 24.0
                && self.stalkers() < MAX_STALKERS * if self.red_moon { 2 } else { 1 }
                && !lit_near(world, ix, gy as i32 + 1, iz)
                && !world.nearby_village_centers(player_pos).iter().any(|vc| {
                    (vc.x as f64 - sx).powi(2) + (vc.z as f64 - sz).powi(2) < 44.0 * 44.0
                }) =>
            {
                self.pick_stalker(false)
            }
            DimensionId::Overworld => {
                let biome = world.generator().biome_at(ix, iz);
                match biome {
                    Biome::Meadow | Biome::CherryHills => {
                        if r < 0.36 {
                            EntityKind::MeadowSheep
                        } else if r < 0.60 {
                            EntityKind::MeadowHen
                        } else if r < 0.84 {
                            EntityKind::SkySongbird
                        } else {
                            EntityKind::ForestFox
                        }
                    }
                    Biome::OakBirchForest | Biome::AutumnGrove | Biome::AlpineTaiga => {
                        if r < 0.30 {
                            EntityKind::WoodlandDeer
                        } else if r < 0.54 {
                            EntityKind::WildBoar
                        } else if r < 0.78 {
                            EntityKind::ForestFox
                        } else {
                            EntityKind::SkySongbird
                        }
                    }
                    Biome::Savanna | Biome::SnowyPeaks => {
                        if r < 0.40 {
                            EntityKind::WoodlandDeer
                        } else if r < 0.64 {
                            EntityKind::WildBoar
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
        let state_timer = 1.5 + (self.rand01(233) * 4.0) as f32;
        let mut e = Entity::new(self.next_id, kind, DVec3::new(sx, spawn_y, sz), yaw, variant);
        e.state_timer = state_timer;
        self.entities.push(e);
        true
    }

    fn stalkers(&self) -> usize {
        self.entities.iter().filter(|e| e.kind.is_night_stalker() && e.hp > 0.0).count()
    }

    fn pick_stalker(&mut self, cave: bool) -> EntityKind {
        let r = self.rand01(251);
        match r {
            r if r < if cave { 0.44 } else { 0.18 } => EntityKind::CaveCrawler,
            r if r < if cave { 0.62 } else { 0.42 } => EntityKind::ThornArcher,
            r if r < if cave { 0.76 } else { 0.60 } => EntityKind::Puffcap,
            _ => EntityKind::DuskWraith,
        }
    }

    /// Stalkers appear in unlit caves around a player who is underground, day or night.
    fn try_spawn_in_cave(&mut self, player_pos: DVec3, world: &World, blocks: &BlockRegistry) {
        let ang = self.rand01(261) * std::f64::consts::TAU;
        let dist = 13.0 + self.rand01(263) * 17.0;
        let (x, z) = (player_pos.x + ang.cos() * dist, player_pos.z + ang.sin() * dist);
        let (ix, iz) = (x.floor() as i32, z.floor() as i32);
        let hint = player_pos.y as i32 - 3 + (self.rand01(267) * 10.0) as i32 - 5;
        let roof = world.generator().surface_height(ix, iz) - 9;
        let open = |id: BlockId| id == block_id::AIR;
        for y in (hint - 5..=hint + 5).rev() {
            if y >= roof { continue; }
            let floor = world.get_block(ix, y, iz, false);
            if blocks.get(floor).collidable && floor != block_id::MAGMA
                && open(world.get_block(ix, y + 1, iz, false)) && open(world.get_block(ix, y + 2, iz, false))
            {
                if !lit_near(world, ix, y + 1, iz) {
                    let kind = self.pick_stalker(true);
                    self.summon(kind, DVec3::new(f64::from(ix) + 0.5, f64::from(y) + 1.0, f64::from(iz) + 0.5));
                }
                return;
            }
        }
    }

    /// Points a villager's routine at `target` (x/z); `idle` makes it stand still there.
    pub fn set_villager_goal(&mut self, village: [i32; 3], index: u16, target: DVec3, idle: bool) {
        if let Some(e) = self.entities.iter_mut().find(|e| e.citizen == Some((village, index)) && e.hp > 0.0) {
            e.home.x = target.x;
            e.home.z = target.z;
            e.idle = idle;
        }
    }

    /// Spawns the city resident `tag` (city center, resident index) unless one is alive.
    pub fn ensure_citizen(&mut self, tag: ([i32; 3], u16), pos: DVec3, variant: u8) {
        if self.entities.iter().any(|e| e.kind == EntityKind::Villager && e.citizen == Some(tag)) {
            return;
        }
        let id = self.summon(EntityKind::Villager, pos);
        if let Some(e) = self.entities.iter_mut().find(|e| e.id == id) {
            e.citizen = Some(tag);
            e.variant = variant;
        }
    }

    /// Befriends a fox. False if it is not a living, untamed fox or there are already eight.
    pub fn tame(&mut self, id: u64) -> bool {
        if self.entities.iter().filter(|e| e.tamed).count() >= 8 {
            return false;
        }
        let Some(e) = self.entities.iter_mut().find(|e| e.id == id && e.kind == EntityKind::ForestFox && e.hp > 0.0 && !e.tamed) else {
            return false;
        };
        e.tamed = true;
        e.hp = e.max_hp;
        e.panic_timer = 0.0;
        true
    }

    pub fn companions(&self) -> Vec<[f64; 3]> {
        self.entities.iter().filter(|e| e.tamed && e.hp > 0.0).map(|e| [e.pos.x, e.pos.y, e.pos.z]).collect()
    }

    pub fn restore_companions(&mut self, saved: &[[f64; 3]]) {
        self.entities.retain(|e| !e.tamed);
        for p in saved.iter().take(8) {
            let id = self.summon(EntityKind::ForestFox, DVec3::new(p[0], p[1], p[2]));
            if let Some(e) = self.entities.iter_mut().find(|e| e.id == id) {
                e.tamed = true;
            }
        }
    }

    /// Steers companions toward the player or the nearest hostile. Returns bites to apply:
    /// target id, direction and damage.
    pub fn update_companions(
        &mut self, player_pos: DVec3, dt: f32, world: &World, blocks: &BlockRegistry,
    ) -> Vec<(u64, DVec3, f32)> {
        let feet = player_pos - DVec3::new(0.0, 1.6, 0.0);
        self.companion_recall_cooldown -= dt;
        let mut landings = Vec::new();
        if self.companion_recall_cooldown <= 0.0
            && self.entities.iter().any(|e| e.tamed && (feet - e.pos).length() > 28.0)
        {
            self.companion_recall_cooldown = 0.5;
            // Wait out high flight and streaming gaps. Each companion gets a
            // separate, loaded landing with a safe floor and head clearance.
            for (dx,dz) in [(2,2),(-2,2),(-2,-2),(2,-2),(2,0),(-2,0),(0,-2),(0,2)] {
                let x = feet.x.floor() as i32 + dx;
                let z = feet.z.floor() as i32 + dz;
                for dy in [-1, 0, -2, -3] {
                    let y = feet.y.floor() as i32 + dy;
                    let Some(floor) = world.loaded_block(x, y, z) else { continue };
                    let def = blocks.get(floor);
                    if !def.collidable || def.is_leaf || floor == block_id::MAGMA
                        || !(1..=2).all(|h| world.loaded_block(x, y + h, z)
                            .is_some_and(|id| id == block_id::AIR || (is_flora(id) && !crate::world::block::is_waterlogged(id))))
                    {
                        continue;
                    }
                    let spot = DVec3::new(x as f64 + 0.5, (y+1) as f64, z as f64 + 0.5);
                    if self.entities.iter().all(|e| (e.pos - spot).length() > 1.2) {
                        landings.push(spot);
                    }
                    break;
                }
            }
        }
        let hostiles: Vec<(u64, DVec3)> = self.entities.iter()
            .filter(|e| e.kind.is_hostile() && e.hp > 0.0 && e.death_timer <= 0.0)
            .map(|e| (e.id, e.pos))
            .collect();
        let mut bites = Vec::new();
        for e in self.entities.iter_mut().filter(|e| e.tamed && e.hp > 0.0 && e.death_timer <= 0.0) {
            e.attack_cd = (e.attack_cd - dt).max(0.0);
            let target = hostiles.iter()
                .filter(|(_, p)| (*p - e.pos).length() < 12.0 && (*p - feet).length() < 22.0)
                .min_by(|a, b| (a.1 - e.pos).length().total_cmp(&(b.1 - e.pos).length()));
            match target {
                Some(&(id, p)) => {
                    let to = p - e.pos;
                    e.home = p;
                    e.idle = false;
                    e.moving = true;
                    e.yaw = to.z.atan2(to.x) as f32;
                    e.state_timer = e.state_timer.min(0.4);
                    if to.length() < 1.5 && e.attack_cd <= 0.0 {
                        e.attack_cd = 0.9;
                        bites.push((id, to.normalized(), 5.0));
                    }
                }
                None => {
                    let to = feet - e.pos;
                    if to.length() > 28.0 {
                        let Some(spot) = landings.pop() else { continue };
                        e.pos = spot;
                        e.vel = DVec3::default();
                    }
                    e.home = feet;
                    e.idle = (feet - e.pos).length() < 3.0;
                }
            }
        }
        bites
    }

    pub fn summon(&mut self, kind: EntityKind, pos: DVec3) -> u64 {
        let yaw = (self.rand01(307) * std::f64::consts::TAU) as f32;
        let variant = (self.rand01(311) * 4.0) as u8;
        let id = self.next_id;
        self.entities.push(Entity::new(id, kind, pos, yaw, variant));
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
            let scale = self.stock_scale(e.id);
            let body = entity_body(e, scale);
            let (hw, h) = (body.half, body.height);
            let mut bmin = [e.pos.x - hw, e.pos.y, e.pos.z - hw];
            let mut bmax = [e.pos.x + hw, e.pos.y + h, e.pos.z + hw];
            // Side-on shots at a protruding muzzle used to go straight through to
            // the ground. Extend only the facing end of the aim box, not collisions.
            let reach = match e.kind {
                EntityKind::MeadowSheep | EntityKind::WoodlandDeer => 0.86,
                EntityKind::WildBoar => 0.88,
                EntityKind::ForestFox => 0.69,
                EntityKind::MeadowHen => 0.40,
                EntityKind::CaveCrawler => 0.74,
                _ => 0.0,
            };
            if reach > 0.0 {
                let (sin, cos) = f64::from(e.yaw).sin_cos();
                for (axis, center, forward) in [(0, e.pos.x, cos), (2, e.pos.z, sin)] {
                    let tip = center + forward * reach * scale;
                    bmin[axis] = bmin[axis].min(tip);
                    bmax[axis] = bmax[axis].max(tip);
                }
            }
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
        if e.kind == EntityKind::DuskLord {
            // The boss shrugs hits off; only its armour of shadow flickers.
            e.panic_timer = 0.0;
            let killed = e.hp <= 0.0;
            if killed { e.death_timer = 0.001; }
            return Some(EntityDamageResult { applied: true, killed, kind: e.kind, remaining_hp: e.hp, max_hp: e.max_hp });
        }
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

        // Despawn distant entities past 115m or completed death animation
        let day = self.daylight > 0.40;
        self.entities.retain(|e| {
            let dx = e.pos.x - player_pos.x;
            let dz = e.pos.z - player_pos.z;
            let d2 = dx * dx + dz * dz;
            let wraith_faded = e.kind.is_night_stalker() && d2 > 40.0 * 40.0 && (day || d2 > 70.0 * 70.0);
            (e.tamed || e.kind == EntityKind::DuskLord || self.stock.contains_key(&e.id) || d2 < 115.0 * 115.0) && e.death_timer < 0.55 && !wraith_faded
        });
        self.stock.retain(|id, _| self.entities.iter().any(|e| e.id == *id && e.hp > 0.0));

        self.spawn_cooldown -= dt_f;
        self.village_spawn_cooldown -= dt_f;
        if allow_spawning && self.village_spawn_cooldown <= 0.0 {
            self.village_spawn_cooldown = 2.0;
            self.spawn_nearby_villagers(player_pos, world, blocks, false);
        }
        if allow_spawning && self.spawn_cooldown <= 0.0 {
            self.spawn_cooldown = 0.35;
            if self.entities.len() < 38 {
                let _ = self.try_spawn_one(player_pos, world, blocks, (18.0, 82.0), false);
            }
            let underground = world.dimension() == DimensionId::Overworld
                && player_pos.y + 11.0 < world.generator().surface_height(player_pos.x.floor() as i32, player_pos.z.floor() as i32) as f64;
            if underground && self.hostile_spawning && self.hostile_targeting && self.stalkers() < MAX_STALKERS && self.rand01(271) < 0.22 {
                self.try_spawn_in_cave(player_pos, world, blocks);
            }
        }

        let player_body = Body {
            foot: player_pos - DVec3::new(0.0, 1.62, 0.0), half: 0.30, height: 1.80,
        };
        let mut colliders: Vec<_> = self.entities.iter().map(|e| {
            (e.hp > 0.0).then(|| entity_body(e, self.stock_scale(e.id)))
        }).collect();
        let mut i = 0;
        while i < self.entities.len() {
            let seed_val = self.entities[i].id;
            if (self.entities[i].pos - player_pos).length() > 115.0 {
                i += 1;
                continue;
            }
            let scale = self.stock_scale(seed_val);
            let domesticated = self.stock.contains_key(&seed_val);
            let e = &mut self.entities[i];
            let previous = entity_body(e, scale);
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

            e.attack_cd = if e.tamed { e.attack_cd } else { (e.attack_cd - dt_f).max(0.0) };
            if matches!(e.kind, EntityKind::DuskWraith | EntityKind::ThornArcher) && day {
                // Sunlight burns wraiths standing under the open sky.
                let exposed = e.pos.y + 0.5 >= world.generator().surface_height(e.pos.x.floor() as i32, e.pos.z.floor() as i32) as f64;
                if exposed {
                    e.hp = (e.hp - dt_f * 3.2).max(0.0);
                    e.hurt_timer = e.hurt_timer.max(0.18);
                    if e.hp <= 0.0 {
                        e.death_timer = 0.001;
                        i += 1;
                        continue;
                    }
                }
            }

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
                        let to_home_x = e.home.x - e.pos.x;
                        let to_home_z = e.home.z - e.pos.z;
                        let home_d2 = to_home_x * to_home_x + to_home_z * to_home_z;
                        // Villagers follow their routine closely; wildlife roams widely.
                        let leash = if e.kind == EntityKind::Villager || e.tamed { 3.5 } else { 24.0 };
                        e.moving = e.panic_timer > 0.0 || roll > 0.35 || home_d2 > leash * leash;
                        if e.idle && e.panic_timer <= 0.0 && home_d2 <= leash * leash {
                            e.moving = false;
                        }
                        e.state_timer = if home_d2 > leash * leash { 0.8 } else { 1.6 + roll * 3.5 };
                        if e.moving {
                            if e.panic_timer <= 0.0 && home_d2 > leash * leash {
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

            let hunting = self.hostile_targeting && match e.kind {
                EntityKind::EmberWisp => (player_pos - e.pos).length() < 14.0,
                EntityKind::DuskWraith => (player_pos - e.pos).length() < 26.0 && e.panic_timer < 2.6,
                EntityKind::ThornArcher => (player_pos - e.pos).length() < 24.0 && e.panic_timer < 2.9,
                EntityKind::CaveCrawler => (player_pos - e.pos).length() < 20.0 && e.panic_timer < 2.9,
                EntityKind::Puffcap => (player_pos - e.pos).length() < 18.0 && e.panic_timer < 2.7,
                EntityKind::DuskLord => (player_pos - e.pos).length() < 64.0,
                _ => false,
            };
            let mut pace = 1.0_f32;
            if hunting {
                e.moving = true;
                let to_player = player_pos - e.pos;
                e.yaw = to_player.z.atan2(to_player.x) as f32;
                let flat = (to_player.x * to_player.x + to_player.z * to_player.z).sqrt();
                let level = (to_player.y - 1.62).abs();
                match e.kind {
                    EntityKind::ThornArcher => {
                        let eye = e.pos + DVec3::new(0.0, 1.5, 0.0);
                        let sees = flat < 20.0 && sees_player(world, eye, player_pos);
                        // Backs away when crowded, stands to shoot at range.
                        pace = if flat < 5.0 { -0.9 } else if sees && flat < 13.0 { 0.0 } else { 1.0 };
                        if sees && e.attack_cd <= 0.0 {
                            e.attack_cd = 2.1;
                            e.fuse = 0.35;
                            // Aim above the target to make up for the drop.
                            let aim = player_pos - DVec3::new(0.0, 0.4, 0.0) + DVec3::new(0.0, flat * flat * 0.011, 0.0) - eye;
                            self.events.push(MobEvent::Shoot { from: eye, dir: aim.normalized(), damage: 3.0 });
                        }
                        e.fuse = (e.fuse - dt_f).max(0.0);
                    }
                    EntityKind::CaveCrawler => {
                        if (2.2..5.5).contains(&flat) && level < 2.5 && e.attack_cd <= 0.0 && e.vel.y.abs() < 0.1 {
                            e.attack_cd = 2.4;
                            e.vel = DVec3::new(to_player.x / flat * 8.5, 5.4, to_player.z / flat * 8.5);
                            self.events.push(MobEvent::Leap(e.pos));
                        }
                        if flat < 0.8 { pace = 0.0; }
                    }
                    EntityKind::Puffcap => {
                        if e.fuse > 0.0 || (flat < 2.7 && level < 2.4) {
                            if e.fuse <= 0.0 { self.events.push(MobEvent::Hiss(e.pos)); }
                            pace = 0.12;
                            e.fuse += if flat < 4.6 { dt_f } else { -dt_f * 1.4 };
                            e.fuse = e.fuse.max(0.0);
                            if e.fuse >= PUFF_FUSE {
                                self.events.push(MobEvent::Burst(e.pos + DVec3::new(0.0, 0.6, 0.0)));
                                e.hp = 0.0;
                                // Gone at once: the burst replaces the death animation.
                                e.death_timer = 1.0;
                                i += 1;
                                continue;
                            }
                        }
                    }
                    EntityKind::DuskLord => {
                        if flat < 1.7 { pace = 0.0; }
                        let fury = e.hp < e.max_hp * 0.5;
                        if e.vel.y == 0.0 && e.fuse > 0.0 {
                            // Landed from the leap.
                            e.fuse = 0.0;
                            self.events.push(MobEvent::BossSlam(e.pos));
                        }
                        if e.attack_cd <= 0.0 {
                            e.attack_cd = if fury { 2.6 } else { 3.8 };
                            e.variant = e.variant.wrapping_add(1);
                            let eye = e.pos + DVec3::new(0.0, 2.7, 0.0);
                            match e.variant % 4 {
                                0 | 2 => {
                                    let aim = (player_pos + DVec3::new(0.0, flat * flat * 0.008 - 0.3, 0.0) - eye).normalized();
                                    let n = if fury { 4 } else { 2 };
                                    for k in -n..=n {
                                        let a = f64::from(k) * 0.13;
                                        let dir = DVec3::new(aim.x * a.cos() - aim.z * a.sin(), aim.y, aim.x * a.sin() + aim.z * a.cos());
                                        self.events.push(MobEvent::Shoot { from: eye + dir * 1.2, dir, damage: 4.0 });
                                    }
                                }
                                1 => {
                                    let reach = flat.min(16.0);
                                    e.vel = DVec3::new(to_player.x / flat.max(0.1) * reach * 1.35, 11.0, to_player.z / flat.max(0.1) * reach * 1.35);
                                    e.fuse = 1.0;
                                    self.events.push(MobEvent::BossRoar(e.pos));
                                }
                                _ => {
                                    self.events.push(MobEvent::BossRoar(e.pos));
                                    self.events.push(MobEvent::BossCall(e.pos));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if e.moving {
                let cur_speed = if hunting {
                    e.speed * if e.kind == EntityKind::DuskWraith { 1.15 } else { 1.0 }
                } else if e.panic_timer > 0.0 {
                    e.speed * 1.85
                } else if domesticated {
                    e.speed * 0.72
                } else {
                    e.speed
                };
                let close = hunting && e.kind == EntityKind::DuskWraith && {
                    let dx = player_pos.x - e.pos.x;
                    let dz = player_pos.z - e.pos.z;
                    dx * dx + dz * dz < 0.9 * 0.9
                };
                let cur_speed = if close { 0.0 } else { cur_speed * pace };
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
                        let hover = e.home.y + (e.wing_phase * 0.25).sin() as f64 * 0.85;
                        let height = if hunting {
                            player_pos.y - 0.65
                        } else { hover };
                        e.pos.y += (height - e.pos.y) * (dt * 3.0).min(1.0);
                    }
                    _ => {
                        let ix = nx.floor() as i32;
                        let iz = nz.floor() as i32;
                        let cur_y = e.pos.y.floor() as i32;
                        let mut found_ground = None;
                        // Villagers slip through closed doors; other creatures are kept out.
                        let villager = e.kind == EntityKind::Villager;
                        let blocks_body = |b: BlockId| blocks.get(b).collidable && !(villager && b == block_id::DOOR_CLOSED);
                        for dy in [-1_i32, 0, -2, 1] {
                            let test_y = cur_y + dy - 1;
                            let floor_b = world.get_block(ix, test_y, iz, false);
                            let body_b = world.get_block(ix, test_y + 1, iz, false);
                            let head_b = world.get_block(ix, test_y + 2, iz, false);
                            if blocks.get(floor_b).collidable
                                && floor_b != block_id::MAGMA
                                && !is_lava(floor_b)
                                && !blocks_body(body_b)
                                && !is_fluid(body_b)
                                && !blocks_body(head_b)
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
                            e.walk_phase += dt_f * cur_speed.abs() * 4.2;
                        } else {
                            e.yaw += 2.2;
                        }
                    }
                }
            } else {
                e.walk_phase *= 0.88;
            }
            let candidate = entity_body(e, scale);
            if candidate.foot != previous.foot && (
                candidate.penetration(player_body) > previous.penetration(player_body) + 1e-6
                || colliders.iter().enumerate().any(|(j, other)| {
                    i != j && other.is_some_and(|body| {
                        candidate.penetration(body) > previous.penetration(body) + 1e-6
                    })
                }) || (e.kind.is_flying()
                    && blocks.get(world.get_block(e.pos.x.floor() as i32, (e.pos.y + 0.25).floor() as i32,
                        e.pos.z.floor() as i32, false)).collidable)
            ) {
                e.pos = previous.foot;
                e.yaw += 1.3;
                e.vel.x = 0.0;
                e.vel.z = 0.0;
            }
            colliders[i] = Some(entity_body(e, scale));
            i += 1;
        }
        if world.dimension() == DimensionId::Overworld && !self.stock.is_empty() {
            self.update_stock(dt_f, player_pos, world, blocks);
        }
    }

    pub fn build_mesh(&self, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
        self.build_mesh_for_view(None, verts, indices);
    }

    pub fn build_mesh_for_view(&self, eye: Option<DVec3>, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
        verts.clear();
        indices.clear();
        for e in &self.entities {
            let first = verts.len();
            let close = eye.is_none_or(|p| (e.pos - p).length() < 36.0);
            emit_entity_model(e, verts, indices);
            if close {
                let shorn = self.stock.get(&e.id).is_some_and(|care| care.wool > 12.0);
                emit_details(e, shorn, verts, indices);
            }
            let scale = self.stock_scale(e.id) as f32;
            if scale < 1.0 {
                let origin = [e.pos.x as f32, e.pos.y as f32, e.pos.z as f32];
                for vertex in &mut verts[first..] {
                    for (coordinate, root) in vertex.pos.iter_mut().zip(origin) {
                        *coordinate = root + (*coordinate - root) * scale;
                    }
                }
            }
        }
    }
}

/// Whether a light source close by keeps stalkers from appearing at a cell.
fn lit_near(world: &World, x: i32, y: i32, z: i32) -> bool {
    const LIGHTS: [BlockId; 14] = [
        block_id::TORCH, block_id::AMBER_LANTERN, block_id::GLOW_CRYSTAL, block_id::LAMP_ON, block_id::MAGMA,
        block_id::MOONSTONE, block_id::STAR_GLASS, block_id::SUN_TILE, block_id::KILN, block_id::LIT_WINDOW,
        block_id::NEON_SIGN, block_id::NEON_CYAN, block_id::NEON_AMBER, block_id::LIFT,
    ];
    (-3..=4).any(|dy| (-7..=7).any(|dz| (-7..=7).any(|dx| {
        LIGHTS.contains(&world.get_block(x + dx, y + dy, z + dz, false))
    })))
}

fn sees_player(world: &World, eye: DVec3, player: DVec3) -> bool {
    let to = player - eye;
    let dist = to.length();
    world.raycast(eye, to, dist, crate::world::world::RaycastMode::SolidOnly)
        .is_none_or(|hit| hit.distance > dist - 0.6 || is_flora(hit.block))
}

fn find_entity_ground(
    world: &World,
    blocks: &BlockRegistry,
    bx: i32,
    bz: i32,
    hint_y: i32,
    generate: bool,
) -> Option<f64> {
    let range = match world.dimension() {
        DimensionId::EmberDepths => (hint_y - 6)..=(hint_y + 10),
        DimensionId::AetherIsles => (hint_y - 12)..=(hint_y + 12),
        DimensionId::Overworld => (hint_y - 6)..=(hint_y + 10),
    };
    for wy in range.rev() {
        let floor_b = world.get_block(bx, wy, bz, generate);
        let def = blocks.get(floor_b);
        if def.collidable && !def.is_leaf && floor_b != block_id::MAGMA {
            let above1 = world.get_block(bx, wy + 1, bz, generate);
            let above2 = world.get_block(bx, wy + 2, bz, generate);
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
pub fn emit_part_fx(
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

/// A thin box from `a` to `b` (arrows, fishing line, bobber).
pub fn emit_segment(a: DVec3, b: DVec3, thickness: f32, color: [f32; 4], verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    let d = b - a;
    let len = d.length() as f32;
    if len < 1e-4 {
        return;
    }
    let yaw = (d.z as f32).atan2(d.x as f32);
    let horiz = ((d.x * d.x + d.z * d.z).sqrt()) as f32;
    let pitch = (d.y as f32).atan2(horiz);
    emit_part_fx(
        verts, indices,
        [a.x as f32, a.y as f32, a.z as f32], yaw,
        [0.0, 0.0, 0.0], [len * 0.5, 0.0, 0.0], [len, thickness, thickness],
        pitch, 0.0, 0.0, color,
    );
}

/// Pose of the player's own voxel avatar, drawn in third-person and photo views.
#[derive(Clone, Copy, Debug)]
pub struct AvatarPose {
    pub feet: DVec3,
    pub yaw: f32,
    pub head_pitch: f32,
    pub walk_phase: f32,
    pub walk_amount: f32,
    /// `0` at rest, rising to `1` through an attack or use swing.
    pub swing: f32,
    pub sneaking: bool,
    /// Sitting in a cart: knees tucked in, hands on the front rim.
    pub seated: bool,
    /// Linear tint of the held item, if any.
    pub held: Option<[f32; 3]>,
    pub held_is_block: bool,
    /// Linear tints of worn armor: head, chest, legs and feet.
    pub armor: [Option<[f32; 3]>; 4],
    /// Worn wings: `0` folded on the back, `1` spread for gliding.
    pub wings: Option<f32>,
}

pub fn emit_player_avatar(pose: &AvatarPose, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    let o = [
        pose.feet.x as f32,
        pose.feet.y as f32 - if pose.sneaking { 0.12 } else { 0.0 },
        pose.feet.z as f32,
    ];
    let yaw = pose.yaw;
    let stride = pose.walk_phase.sin() * 0.62 * pose.walk_amount;
    let attack = (pose.swing * std::f32::consts::PI).sin();
    let right = if pose.seated { 1.25 } else { stride * 0.8 } + attack * 1.45 + if pose.held.is_some() { 0.32 } else { 0.0 };
    let tunic = [0.10, 0.32, 0.31, 0.0];
    let sleeve = [0.09, 0.27, 0.27, 0.0];
    let skin = [0.80, 0.56, 0.42, 0.0];
    let pants = [0.20, 0.18, 0.24, 0.0];
    let boots = [0.28, 0.17, 0.09, 0.0];
    let hair = [0.26, 0.15, 0.08, 0.0];
    let belt = [0.82, 0.58, 0.22, 0.0];
    let legs = [(-0.13_f32, stride), (0.13, -stride)];
    // The cart's sides hide everything below the knee.
    let legs = if pose.seated { &legs[..0] } else { &legs[..] };
    let left = if pose.seated { 1.25 } else { -stride * 0.8 };
    let mut part = |pivot: [f32; 3], offset: [f32; 3], size: [f32; 3], pitch: f32, color: [f32; 4]| {
        emit_part_fx(verts, indices, o, yaw, pivot, offset, size, pitch, 0.0, 0.0, color);
    };
    let lean = if pose.sneaking { 0.28 } else { 0.0 };
    if pose.seated {
        for side in [-0.13, 0.13] {
            part([0.0, 0.62, side], [0.0, -0.17, 0.0], [0.22, 0.34, 0.22], 1.5, pants);
        }
    }
    for &(side, leg_swing) in legs {
        part([0.0, 0.72, side], [0.0, -0.30, 0.0], [0.22, 0.60, 0.22], leg_swing - lean * 0.3, pants);
        part([0.0, 0.72, side], [0.02, -0.64, 0.0], [0.26, 0.16, 0.24], leg_swing - lean * 0.3, boots);
    }
    part([0.0, 0.72, 0.0], [0.0, 0.33, 0.0], [0.26, 0.66, 0.50], -lean, tunic);
    part([0.0, 0.72, 0.0], [0.0, 0.06, 0.0], [0.28, 0.08, 0.52], -lean, belt);
    let [helmet, chest, leggings, boot_plate] = pose.armor.map(|c| c.map(|[r, g, b]| [r, g, b, 0.0]));
    if let Some(c) = chest {
        part([0.0, 0.72, 0.0], [0.0, 0.38, 0.0], [0.31, 0.50, 0.55], -lean, c);
        for (side, swing) in [(-0.36_f32, left), (0.36, right)] {
            part([0.0, 1.34, side], [0.0, -0.06, 0.0], [0.25, 0.22, 0.25], swing, c);
        }
    }
    for &(side, leg_swing) in legs {
        if let Some(c) = leggings {
            part([0.0, 0.72, side], [0.0, -0.22, 0.0], [0.26, 0.42, 0.25], leg_swing - lean * 0.3, c);
        }
        if let Some(c) = boot_plate {
            part([0.0, 0.72, side], [0.02, -0.62, 0.0], [0.30, 0.22, 0.26], leg_swing - lean * 0.3, c);
        }
    }
    if let Some(spread) = pose.wings {
        // Four feathers a side: hanging down the back when folded, fanned out sideways when spread.
        let spread = spread.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * spread;
        let feathers = [[0.12, 0.42, 0.68], [0.20, 0.54, 0.78], [0.40, 0.68, 0.84], [0.82, 0.86, 0.90]];
        for side in [-1.0_f32, 1.0] {
            for (i, [r, g, b]) in feathers.into_iter().enumerate() {
                let i = i as f32;
                let z = side * mix(0.08 + i * 0.075, 0.24 + i * 0.40);
                let y = mix(0.30 - i * 0.05, 0.50 + 0.10 * (i * 1.1).sin());
                let size = [mix(0.05, 0.62 - i * 0.09), mix(0.86 - i * 0.12, 0.05), mix(0.09, 0.42)];
                part([0.0, 0.72, 0.0], [mix(-0.19 - i * 0.012, -0.24 - i * 0.05), y, z], size, -lean, [r, g, b, 0.0]);
            }
            part([0.0, 0.72, 0.0], [mix(-0.18, -0.02), mix(0.62, 0.55), side * mix(0.16, 0.80)],
                [0.08, 0.08, mix(0.28, 1.30)], -lean, [0.07, 0.24, 0.42, 0.0]);
        }
    }
    let shoulder = [0.0, 1.34, 0.0];
    // Left arm swings opposite the legs; the right arm also swings for attacks.
    part([shoulder[0], shoulder[1], -0.36], [0.0, -0.28, 0.0], [0.20, 0.64, 0.20], left, sleeve);
    part([shoulder[0], shoulder[1], -0.36], [0.0, -0.58, 0.0], [0.19, 0.08, 0.19], left, skin);
    part([shoulder[0], shoulder[1], 0.36], [0.0, -0.28, 0.0], [0.20, 0.64, 0.20], right, sleeve);
    part([shoulder[0], shoulder[1], 0.36], [0.0, -0.58, 0.0], [0.19, 0.08, 0.19], right, skin);
    if let Some([r, g, b]) = pose.held {
        let color = [r, g, b, 0.0];
        if pose.held_is_block {
            part([shoulder[0], shoulder[1], 0.36], [0.12, -0.70, 0.0], [0.24, 0.24, 0.24], right, color);
        } else {
            part([shoulder[0], shoulder[1], 0.36], [0.22, -0.66, 0.0], [0.46, 0.07, 0.07], right, [0.36, 0.22, 0.12, 0.0]);
            part([shoulder[0], shoulder[1], 0.36], [0.42, -0.66, 0.0], [0.16, 0.20, 0.08], right, color);
        }
    }
    let head = [0.0, 1.60, 0.0];
    let look = pose.head_pitch.clamp(-1.2, 1.2);
    part(head, [0.0, 0.0, 0.0], [0.44, 0.44, 0.44], look, skin);
    part(head, [-0.03, 0.19, 0.0], [0.48, 0.12, 0.48], look, hair);
    part(head, [-0.17, 0.02, 0.0], [0.14, 0.36, 0.48], look, hair);
    if let Some(c) = helmet {
        part(head, [-0.01, 0.17, 0.0], [0.52, 0.20, 0.52], look, c);
        part(head, [-0.12, -0.02, 0.0], [0.30, 0.30, 0.52], look, c);
        part(head, [0.24, 0.02, 0.0], [0.04, 0.24, 0.07], look, c);
    }
    for side in [-0.10_f32, 0.10] {
        part(head, [0.225, 0.03, side], [0.02, 0.07, 0.07], look, [0.08, 0.10, 0.16, 0.0]);
    }
    part(head, [0.10, -0.25, 0.0], [0.30, 0.10, 0.50], 0.0, belt);
}

fn model_pose(e: &Entity) -> ([f32; 3], f32, f32) {
    let hurt_flash = (e.hurt_timer / 0.35).clamp(0.0, 1.0);
    let death_roll = if e.death_timer > 0.0 {
        (e.death_timer / 0.42).clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2
    } else {
        0.0
    };
    let o = [e.pos.x as f32, e.pos.y as f32 + if death_roll > 0.0 { 0.25 } else { 0.0 }, e.pos.z as f32];
    (o, death_roll, hurt_flash)
}

fn emit_entity_model(e: &Entity, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    let (o, death_roll, hurt_flash) = model_pose(e);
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
            let tail = -0.32 + 0.16 * (e.wing_phase * 0.27).sin() + swing * 0.25;
            for (x, len, width, color) in [(-0.11, 0.22, 0.16, fur), (-0.30, 0.22, 0.23, fur), (-0.47, 0.14, 0.17, white)] {
                emit(verts, indices, o, yaw, [-0.28, 0.41, 0.0], [x, 0.0, 0.0], [len, width, width], tail, color);
            }
            if e.tamed {
                // A red scarf marks a companion.
                emit(verts, indices, o, yaw, [0.30, 0.46, 0.0], [0.0, 0.0, 0.0], [0.09, 0.30, 0.32], 0.0, [0.86, 0.14, 0.16, 0.0]);
            }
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
            // Turn the local pitch axis along the bird's body for a real shoulder hinge.
            for side in [-1.0, 1.0] {
                let axis = yaw + side * std::f32::consts::FRAC_PI_2;
                let shoulder = [side * 0.09, 0.20, 0.0];
                emit(verts, indices, o, axis, shoulder, [0.14, 0.0, 0.0], [0.30, 0.05, 0.24], flap, plumage);
                for (span, length, back) in [(0.32, 0.14, -0.05), (0.35, 0.20, 0.04), (0.30, 0.12, 0.13)] {
                    emit(verts, indices, o, axis, shoulder, [span, -0.01, back * side], [length, 0.035, 0.085], flap, [0.13, 0.22, 0.34, 0.0]);
                }
            }
        }
        EntityKind::Villager => {
            // Variants 3–5 dress city folk: office suit, work overalls, garrison uniform.
            let robe = match e.variant {
                0 => [0.54, 0.30, 0.20, 0.0],
                1 => [0.20, 0.48, 0.42, 0.0],
                3 => [0.12, 0.16, 0.26, 0.0],
                4 => [0.86, 0.46, 0.12, 0.0],
                5 => [0.30, 0.36, 0.20, 0.0],
                _ => [0.46, 0.34, 0.58, 0.0],
            };
            let skin = [0.84, 0.66, 0.52, 0.0];
            let hat = match e.variant {
                3 => [0.10, 0.08, 0.07, 0.0],
                4 => [0.96, 0.80, 0.16, 0.0],
                5 => [0.22, 0.27, 0.15, 0.0],
                _ => [0.76, 0.62, 0.34, 0.0],
            };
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
        EntityKind::DuskWraith => {
            // Gaunt shadow figure in a tattered cloak with ember eyes and reaching arms.
            let cloak = [0.06, 0.055, 0.09, 0.0];
            let shade = [0.11, 0.10, 0.16, 0.0];
            let tatter = [0.16, 0.13, 0.24, 0.0];
            let eyes = [1.0, 0.50, 0.92, 4.5];
            let reach = -1.25 + (e.walk_phase * 0.5).sin() * 0.12;
            emit(verts, indices, o, yaw, [0.0, 0.78, -0.12], [0.0, -0.36, 0.0], [0.18, 0.76, 0.18], swing, shade);
            emit(verts, indices, o, yaw, [0.0, 0.78, 0.12], [0.0, -0.36, 0.0], [0.18, 0.76, 0.18], -swing, shade);
            emit(verts, indices, o, yaw, [0.0, 1.16, 0.0], [0.0, 0.0, 0.0], [0.30, 0.78, 0.48], 0.0, cloak);
            emit(verts, indices, o, yaw, [-0.02, 0.70, 0.0], [0.0, 0.0, 0.0], [0.34, 0.30, 0.52], 0.0, tatter);
            emit(verts, indices, o, yaw, [0.0, 1.46, -0.31], [0.0, -0.32, 0.0], [0.14, 0.66, 0.14], reach + swing * 0.2, shade);
            emit(verts, indices, o, yaw, [0.0, 1.46, 0.31], [0.0, -0.32, 0.0], [0.14, 0.66, 0.14], reach - swing * 0.2, shade);
            emit(verts, indices, o, yaw, [0.0, 1.76, 0.0], [0.0, 0.0, 0.0], [0.40, 0.42, 0.40], 0.0, cloak);
            emit(verts, indices, o, yaw, [0.02, 1.86, 0.0], [0.0, 0.0, 0.0], [0.46, 0.16, 0.46], 0.0, tatter);
            emit(verts, indices, o, yaw, [0.205, 1.76, -0.09], [0.0, 0.0, 0.0], [0.02, 0.06, 0.08], 0.0, eyes);
            emit(verts, indices, o, yaw, [0.205, 1.76, 0.09], [0.0, 0.0, 0.0], [0.02, 0.06, 0.08], 0.0, eyes);
        }
        EntityKind::ThornArcher => {
            // A walking bramble: bark limbs, a leafy hood and a bow of bent thorn.
            let bark = [0.20, 0.13, 0.07, 0.0];
            let leaf = [0.13, 0.24, 0.08, 0.0];
            let moss = [0.22, 0.34, 0.12, 0.0];
            let eyes = [0.72, 1.0, 0.22, 5.0];
            let draw = (e.fuse / 0.35).clamp(0.0, 1.0);
            emit(verts, indices, o, yaw, [0.0, 0.74, -0.11], [0.0, -0.36, 0.0], [0.15, 0.74, 0.15], swing, bark);
            emit(verts, indices, o, yaw, [0.0, 0.74, 0.11], [0.0, -0.36, 0.0], [0.15, 0.74, 0.15], -swing, bark);
            emit(verts, indices, o, yaw, [0.0, 1.10, 0.0], [0.0, 0.0, 0.0], [0.26, 0.72, 0.38], 0.0, bark);
            emit(verts, indices, o, yaw, [0.0, 1.22, 0.0], [0.0, 0.0, 0.0], [0.34, 0.34, 0.52], 0.0, leaf);
            emit(verts, indices, o, yaw, [0.0, 1.38, -0.28], [0.0, -0.30, 0.0], [0.12, 0.60, 0.12], 1.45, bark);
            emit(verts, indices, o, yaw, [0.0, 1.38, 0.28], [0.0, -0.26, 0.0], [0.12, 0.56, 0.12], 1.25 - draw * 0.9, bark);
            emit(verts, indices, o, yaw, [0.0, 1.66, 0.0], [0.0, 0.0, 0.0], [0.36, 0.36, 0.36], 0.0, moss);
            emit(verts, indices, o, yaw, [-0.04, 1.86, 0.0], [0.0, 0.0, 0.0], [0.42, 0.12, 0.44], 0.0, leaf);
            for (y, z) in [(1.98, -0.14), (2.04, 0.02), (1.96, 0.16)] {
                emit(verts, indices, o, yaw, [-0.05, y, z], [0.0, 0.0, 0.0], [0.06, 0.18, 0.06], 0.2, moss);
            }
            for z in [-0.09, 0.09] {
                emit(verts, indices, o, yaw, [0.185, 1.67, z], [0.0, 0.0, 0.0], [0.02, 0.06, 0.07], 0.0, eyes);
            }
            for (y, x) in [(0.50, 0.44), (0.30, 0.56), (0.0, 0.62), (-0.30, 0.56), (-0.50, 0.44)] {
                emit(verts, indices, o, yaw, [x, 1.34 + y, -0.28], [0.0, 0.0, 0.0], [0.07, 0.24, 0.07], 0.0, [0.40, 0.30, 0.12, 0.0]);
            }
        }
        EntityKind::CaveCrawler => {
            // Low segmented shell on six quick legs, with glowing feelers.
            let shell = [0.10, 0.12, 0.17, 0.0];
            let plate = [0.17, 0.20, 0.28, 0.0];
            let glow = [0.20, 0.78, 1.0, 3.6];
            let step = e.walk_phase * 1.7;
            for (i, x) in [0.30_f32, 0.0, -0.30].into_iter().enumerate() {
                for side in [-1.0_f32, 1.0] {
                    let lift = (step + i as f32 * 2.1 + if side > 0.0 { std::f32::consts::PI } else { 0.0 }).sin() * 0.5;
                    emit(verts, indices, o, yaw, [x, 0.36, side * 0.34], [0.0, -0.17, side * 0.12], [0.08, 0.36, 0.08], lift, shell);
                    emit(verts, indices, o, yaw, [x, 0.38, side * 0.30], [0.0, 0.0, side * 0.06], [0.09, 0.09, 0.24], lift * 0.4, plate);
                }
            }
            emit(verts, indices, o, yaw, [0.0, 0.42, 0.0], [0.0, 0.0, 0.0], [1.00, 0.26, 0.52], 0.0, shell);
            for (x, w, y) in [(-0.40, 0.44, 0.56), (-0.10, 0.56, 0.62), (0.22, 0.50, 0.57)] {
                emit(verts, indices, o, yaw, [x, y, 0.0], [0.0, 0.0, 0.0], [0.28, 0.18, w], 0.10, plate);
                emit(verts, indices, o, yaw, [x - 0.12, y + 0.02, 0.0], [0.0, 0.0, 0.0], [0.03, 0.10, w * 0.8], 0.10, [0.12, 0.46, 0.72, 1.6]);
            }
            emit(verts, indices, o, yaw, [0.56, 0.40, 0.0], [0.0, 0.0, 0.0], [0.28, 0.24, 0.36], -0.12, plate);
            for z in [-0.11, 0.11] {
                emit(verts, indices, o, yaw, [0.70, 0.44, z], [0.0, 0.0, 0.0], [0.04, 0.07, 0.09], 0.0, glow);
                emit(verts, indices, o, yaw, [0.68, 0.52, z], [0.16, 0.10, z * 0.6], [0.34, 0.025, 0.025], 0.55 + swing * 0.2, glow);
                emit(verts, indices, o, yaw, [0.70, 0.28, z * 1.2], [0.08, 0.0, 0.0], [0.20, 0.06, 0.05], 0.0, [0.70, 0.66, 0.56, 0.0]);
            }
        }
        EntityKind::Puffcap => {
            // A plump mushroom that swells and flashes before it bursts.
            let k = (e.fuse / PUFF_FUSE).clamp(0.0, 1.0);
            let blink = if k > 0.0 && (e.fuse * 14.0) as i32 % 2 == 0 { 2.6 } else { k * 0.6 };
            let big = 1.0 + k * 0.42;
            let cap = [0.56, 0.12, 0.50, blink];
            let stem = [0.80, 0.72, 0.60, blink * 0.6];
            emit(verts, indices, o, yaw, [0.0, 0.22, -0.13], [0.0, -0.11, 0.0], [0.20, 0.22, 0.16], swing, [0.52, 0.44, 0.36, 0.0]);
            emit(verts, indices, o, yaw, [0.0, 0.22, 0.13], [0.0, -0.11, 0.0], [0.20, 0.22, 0.16], -swing, [0.52, 0.44, 0.36, 0.0]);
            emit(verts, indices, o, yaw, [0.0, 0.52, 0.0], [0.0, 0.0, 0.0], [0.50 * big, 0.62, 0.50 * big], 0.0, stem);
            emit(verts, indices, o, yaw, [0.0, 0.88, 0.0], [0.0, 0.0, 0.0], [0.96 * big, 0.24 * big, 0.96 * big], 0.0, cap);
            emit(verts, indices, o, yaw, [0.0, 1.10 + k * 0.06, 0.0], [0.0, 0.0, 0.0], [0.70 * big, 0.24 * big, 0.70 * big], 0.0, cap);
            emit(verts, indices, o, yaw, [0.0, 0.76, 0.0], [0.0, 0.0, 0.0], [0.74 * big, 0.05, 0.74 * big], 0.0, [1.0, 0.72, 0.40, 0.7 + blink]);
            for (x, z, y) in [(0.30, 0.22, 1.02), (-0.24, 0.32, 1.02), (-0.10, -0.30, 1.03), (0.12, 0.06, 1.24), (-0.18, -0.02, 1.24)] {
                emit(verts, indices, o, yaw, [x * big, y + k * 0.10, z * big], [0.0, 0.0, 0.0], [0.15, 0.05, 0.15], 0.0, [0.98, 0.86, 0.62, 0.5 + blink]);
            }
            for z in [-0.12, 0.12] {
                emit(verts, indices, o, yaw, [0.255 * big, 0.60, z], [0.0, 0.0, 0.0], [0.02, 0.11, 0.07], 0.0, [0.04, 0.02, 0.05, 0.0]);
            }
        }
        EntityKind::WildBoar => {
            let hide = if e.variant % 2 == 0 { [0.26, 0.17, 0.11, 0.0] } else { [0.34, 0.24, 0.16, 0.0] };
            let mane = [0.12, 0.08, 0.06, 0.0];
            for &(lx, lz, s) in &[(0.28, -0.16, swing), (0.28, 0.16, -swing), (-0.28, -0.16, -swing), (-0.28, 0.16, swing)] {
                emit(verts, indices, o, yaw, [lx, 0.36, lz], [0.0, -0.18, 0.0], [0.15, 0.36, 0.15], s, mane);
            }
            emit(verts, indices, o, yaw, [0.0, 0.60, 0.0], [0.0, 0.0, 0.0], [0.92, 0.50, 0.54], 0.0, hide);
            emit(verts, indices, o, yaw, [0.02, 0.88, 0.0], [0.0, 0.0, 0.0], [0.80, 0.10, 0.14], 0.0, mane);
            emit(verts, indices, o, yaw, [0.56, 0.62, 0.0], [0.0, 0.0, 0.0], [0.34, 0.38, 0.40], -0.08, hide);
            emit(verts, indices, o, yaw, [0.78, 0.54, 0.0], [0.0, 0.0, 0.0], [0.16, 0.18, 0.22], 0.0, [0.62, 0.40, 0.34, 0.0]);
            for z in [-0.15, 0.15] {
                emit(verts, indices, o, yaw, [0.76, 0.52, z], [0.04, 0.05, 0.0], [0.06, 0.16, 0.05], -0.4, [0.92, 0.88, 0.76, 0.0]);
                emit(verts, indices, o, yaw, [0.46, 0.86, z], [0.0, 0.0, 0.0], [0.10, 0.14, 0.09], 0.3, hide);
                emit(verts, indices, o, yaw, [0.735, 0.70, z * 0.9], [0.0, 0.0, 0.0], [0.02, 0.05, 0.05], 0.0, [0.02, 0.02, 0.02, 0.0]);
            }
            emit(verts, indices, o, yaw, [-0.48, 0.70, 0.0], [-0.07, -0.05, 0.0], [0.16, 0.05, 0.05], 0.7, mane);
        }
        EntityKind::MeadowHen => {
            let plume = match e.variant { 0 => [0.92, 0.89, 0.82, 0.0], 1 => [0.52, 0.27, 0.12, 0.0], 2 => [0.86, 0.66, 0.34, 0.0], _ => [0.16, 0.15, 0.17, 0.0] };
            let gold = [0.95, 0.62, 0.12, 0.0];
            let peck = if e.moving { 0.0 } else { ((e.wing_phase * 0.4).sin() * 0.5 + 0.3).max(0.0) };
            for (z, s) in [(-0.08, swing), (0.08, -swing)] {
                emit(verts, indices, o, yaw, [0.0, 0.20, z], [0.0, -0.10, 0.0], [0.05, 0.20, 0.05], s, gold);
            }
            emit(verts, indices, o, yaw, [0.0, 0.33, 0.0], [0.0, 0.0, 0.0], [0.40, 0.28, 0.30], 0.0, plume);
            emit(verts, indices, o, yaw, [-0.22, 0.46, 0.0], [0.0, 0.0, 0.0], [0.14, 0.24, 0.18], 0.4, plume);
            for z in [-0.17, 0.17] {
                emit(verts, indices, o, yaw, [0.02, 0.38, z], [-0.02, -0.06, 0.0], [0.28, 0.20, 0.05], 0.0, plume);
            }
            emit(verts, indices, o, yaw, [0.18, 0.44, 0.0], [0.04, 0.10, 0.0], [0.17, 0.26, 0.17], -peck, plume);
            emit(verts, indices, o, yaw, [0.18, 0.44, 0.0], [0.16, 0.13, 0.0], [0.09, 0.05, 0.07], -peck, gold);
            emit(verts, indices, o, yaw, [0.18, 0.44, 0.0], [0.05, 0.26, 0.0], [0.13, 0.08, 0.05], -peck, [0.84, 0.10, 0.08, 0.0]);
        }
        EntityKind::DuskLord => {
            // Towering crowned shade; cracks of light widen as it weakens.
            let rage = 1.0 - (e.hp / e.max_hp).clamp(0.0, 1.0);
            let robe = [0.035, 0.030, 0.060, 0.0];
            let plate = [0.10, 0.08, 0.16, 0.0];
            let crack = [0.86, 0.22, 1.0, 2.0 + rage * 5.0 + (e.wing_phase * 0.35).sin() * 0.8];
            let gold = [0.86, 0.60, 0.22, 0.5];
            let raise = if e.attack_cd > 2.2 { 1.6 } else { 0.0 };
            for (z, s) in [(-0.34, swing * 0.7), (0.34, -swing * 0.7)] {
                emit(verts, indices, o, yaw, [0.0, 1.35, z], [0.0, -0.66, 0.0], [0.42, 1.36, 0.42], s, robe);
                emit(verts, indices, o, yaw, [0.0, 1.35, z], [0.06, -1.10, 0.0], [0.50, 0.40, 0.50], s, plate);
            }
            emit(verts, indices, o, yaw, [0.0, 1.95, 0.0], [0.0, 0.0, 0.0], [0.76, 1.36, 1.20], 0.0, robe);
            emit(verts, indices, o, yaw, [-0.30, 1.30, 0.0], [-0.10, -0.30, 0.0], [0.16, 1.90, 1.40], -0.12 - swing * 0.1, [0.07, 0.04, 0.12, 0.0]);
            emit(verts, indices, o, yaw, [0.36, 2.10, 0.0], [0.0, 0.0, 0.0], [0.10, 0.80, 0.86], 0.0, plate);
            for (y, z, h) in [(2.10, 0.0, 0.66), (2.30, 0.20, 0.26), (1.92, -0.22, 0.30)] {
                emit(verts, indices, o, yaw, [0.415, y, z], [0.0, 0.0, 0.0], [0.03, h, 0.07], 0.0, crack);
            }
            for side in [-1.0_f32, 1.0] {
                emit(verts, indices, o, yaw, [0.0, 2.56, side * 0.82], [0.0, 0.0, 0.0], [0.62, 0.40, 0.56], 0.0, plate);
                emit(verts, indices, o, yaw, [0.0, 2.84, side * 0.86], [0.0, 0.0, 0.0], [0.12, 0.44, 0.12], -0.2, gold);
                let arm = if side > 0.0 { swing * 0.6 + raise } else { -swing * 0.6 + raise * 0.6 };
                emit(verts, indices, o, yaw, [0.0, 2.46, side * 0.86], [0.0, -0.66, 0.0], [0.34, 1.34, 0.34], arm, robe);
                emit(verts, indices, o, yaw, [0.0, 2.46, side * 0.86], [0.04, -1.40, 0.0], [0.40, 0.30, 0.40], arm, plate);
                emit(verts, indices, o, yaw, [0.0, 2.46, side * 0.86], [0.10, -1.60, 0.0], [0.30, 0.16, 0.30], arm, crack);
            }
            emit(verts, indices, o, yaw, [0.06, 3.02, 0.0], [0.0, 0.0, 0.0], [0.60, 0.62, 0.60], 0.0, robe);
            for z in [-0.15, 0.15] {
                emit(verts, indices, o, yaw, [0.375, 3.04, z], [0.0, 0.0, 0.0], [0.03, 0.08, 0.15], 0.0, [1.0, 0.32, 0.42, 7.0]);
            }
            emit(verts, indices, o, yaw, [0.06, 3.36, 0.0], [0.0, 0.0, 0.0], [0.68, 0.10, 0.68], 0.0, gold);
            for (x, z) in [(0.36, -0.28), (0.36, 0.0), (0.36, 0.28), (-0.24, -0.28), (-0.24, 0.28)] {
                emit(verts, indices, o, yaw, [x, 3.52, z], [0.0, 0.0, 0.0], [0.09, if z == 0.0 { 0.40 } else { 0.28 }, 0.09], 0.0, gold);
            }
        }
    }
}

/// Small silhouette and facial details are omitted in the distance. Every part
/// shares the main pose, damage flash, juvenile scale and shadow pass.
fn emit_details(e: &Entity, shorn: bool, verts: &mut Vec<EntityVertex>, indices: &mut Vec<u32>) {
    let (o, roll, flash) = model_pose(e);
    let mut part = |at, size, tilt, color| {
        emit_part_fx(verts, indices, o, e.yaw, at, [0.0; 3], size, tilt, roll, flash, color);
    };
    let ink = [0.035, 0.022, 0.036, 0.0];
    let cream = [0.98, 0.89, 0.73, 0.0];
    let rose = [0.84, 0.40, 0.35, 0.0];
    let leather = [0.23, 0.12, 0.07, 0.0];
    let gold = [0.92, 0.60, 0.15, 0.0];
    let twitch = (e.wing_phase * 0.32).sin().powi(9) * 0.22;
    match e.kind {
        EntityKind::MeadowSheep => {
            let fleece = match e.variant {
                0 => [0.98, 0.96, 0.91, 0.0], 1 => cream,
                2 => [0.84, 0.82, 0.79, 0.0], _ => [0.30, 0.28, 0.32, 0.0],
            };
            if !shorn {
                part([0.0, 1.06, 0.0], [0.72, 0.16, 0.50], 0.0, fleece);
                part([0.55, 1.07, 0.0], [0.39, 0.12, 0.44], -0.08, fleece);
                part([-0.50, 0.79, 0.0], [0.17, 0.21, 0.19], 0.35, fleece);
            }
            part([0.76, 0.79, 0.0], [0.13, 0.14, 0.25], 0.0, cream);
            part([0.83, 0.82, 0.0], [0.04, 0.055, 0.10], 0.0, rose);
            for s in [-1.0, 1.0] {
                part([0.74, 0.92, s*0.125], [0.045, 0.082, 0.064], 0.0, ink);
                part([0.54, 0.94, s*0.245], [0.13, 0.09, 0.18], twitch, rose);
                if !shorn {
                    for x in [-0.29, 0.0, 0.29] {
                        part([x, 0.78, s*0.32], [0.26, 0.44 + x*0.12, 0.13], 0.0, fleece);
                    }
                }
            }
        }
        EntityKind::WoodlandDeer => {
            let coat = [0.53, 0.27, 0.12, 0.0];
            part([0.0, 0.72, 0.0], [0.67, 0.14, 0.38], 0.0, cream);
            part([-0.51, 1.02, 0.0], [0.20, 0.11, 0.13], -0.55, cream);
            part([0.76, 1.45, 0.0], [0.13, 0.12, 0.16], -0.12, coat);
            part([0.83, 1.47, 0.0], [0.06, 0.07, 0.13], 0.0, ink);
            for s in [-1.0, 1.0] {
                part([0.62, 1.53, s*0.128], [0.068, 0.07, 0.03], 0.0, ink);
                part([0.41, 1.59, s*0.16], [0.20, 0.09, 0.12], -0.50 + twitch, coat);
                for (x,y) in [(-0.35, 0.96), (-0.22, 1.03), (-0.12, 0.89), (0.04, 1.01)] {
                    part([x, y, s*0.231], [0.064, 0.045, 0.012], 0.0, cream);
                }
                if e.variant % 2 == 0 {
                    part([0.42, 1.87, s*0.15], [0.29, 0.055, 0.06], -0.42, cream);
                    part([0.30, 1.99, s*0.15], [0.05, 0.16, 0.05], 0.23, cream);
                    part([0.55, 1.90, s*0.15], [0.045, 0.18, 0.045], -0.23, cream);
                }
            }
        }
        EntityKind::ForestFox => {
            part([0.05, 0.29, 0.0], [0.44, 0.11, 0.24], 0.0, cream);
            part([0.59, 0.46, 0.0], [0.13, 0.09, 0.17], 0.0, cream);
            part([0.66, 0.49, 0.0], [0.055, 0.055, 0.075], 0.0, ink);
            for s in [-1.0, 1.0] {
                part([0.41, 0.655, s*0.10], [0.105, 0.13, 0.10], 0.12+twitch, ink);
                part([0.464, 0.65, s*0.10], [0.035, 0.07, 0.055], 0.12+twitch, rose);
                part([0.49, 0.45, s*0.133], [0.185, 0.09, 0.085], 0.22, cream);
                part([0.56, 0.54, s*0.104], [0.025, 0.053, 0.049], 0.0, ink);
            }
            if e.tamed {
                part([0.295, 0.39, 0.175], [0.10, 0.10, 0.05], 0.0, gold);
                part([0.20, 0.32, 0.17], [0.22, 0.08, 0.04], 0.55, [0.70, 0.04, 0.07, 0.0]);
            }
        }
        EntityKind::SkySongbird => {
            part([0.09, 0.13, 0.0], [0.21, 0.16, 0.205], 0.0, cream);
            for s in [-1.0, 1.0] {
                part([0.261, 0.258, s*0.09], [0.043, 0.045, 0.015], 0.0, ink);
                part([-0.24, 0.18, s*0.041], [0.22, 0.04, 0.065], -0.25, [0.12, 0.21, 0.34, 0.0]);
            }
        }
        EntityKind::MeadowHen => {
            let peck = if e.moving { 0.0 } else { ((e.wing_phase * 0.4).sin() * 0.5 + 0.3).max(0.0) };
            for z in [-0.085, 0.085] {
                emit_part_fx(verts, indices, o, e.yaw, [0.18, 0.44, 0.0], [0.079, 0.15, z],
                    [0.035, 0.04, 0.016], -peck, roll, flash, ink);
            }
            emit_part_fx(verts, indices, o, e.yaw, [0.18, 0.44, 0.0], [0.135, 0.065, 0.0],
                [0.052, 0.09, 0.054], -peck, roll, flash, [0.84, 0.10, 0.08, 0.0]);
        }
        EntityKind::WildBoar => {
            for z in [-0.055, 0.055] {
                part([0.86, 0.54, z], [0.016, 0.065, 0.044], 0.0, ink);
            }
            for i in 0..5 {
                part([0.32 - i as f32*0.13, 0.93, 0.0], [0.075, 0.18 - i as f32*0.018, 0.09], 0.4, leather);
            }
        }
        EntityKind::Villager => {
            part([0.0, 1.44, 0.0], [0.23, 0.11, 0.24], 0.0, [0.79, 0.57, 0.44, 0.0]);
            let hair = if e.id % 3 == 0 { [0.43, 0.22, 0.09, 0.0] } else { leather };
            part([-0.17, 1.72, 0.0], [0.09, 0.30, 0.415], 0.0, hair);
            part([0.20, 1.64, 0.0], [0.055, 0.067, 0.064], 0.0, [0.72, 0.48, 0.34, 0.0]);
            part([0.194, 1.55, 0.0], [0.015, 0.022, 0.096], 0.0, leather);
            part([0.0, 0.90, 0.0], [0.30, 0.09, 0.465], 0.0, leather);
            part([0.16, 0.90, 0.0], [0.03, 0.068, 0.10], 0.0, gold);
            part([0.145, 1.36, 0.0], [0.04, 0.14, 0.25], 0.0, cream);
            for s in [-1.0, 1.0] {
                part([0.194, 1.696, s*0.094], [0.024, 0.070, 0.046], 0.0, ink);
                part([0.195, 1.755, s*0.094], [0.02, 0.025, 0.085], 0.0, hair);
                part([-0.04, 1.785, s*0.19], [0.30, 0.135, 0.055], 0.0, hair);
                part([0.19, 1.62, s*0.135], [0.018, 0.042, 0.065], 0.0, rose);
            }
            match e.variant {
                3 => part([0.17, 1.22, 0.0], [0.035, 0.31, 0.066], 0.0, [0.57, 0.09, 0.14, 0.0]),
                4 => {
                    part([0.0, 1.98, 0.0], [0.43, 0.13, 0.43], 0.0, gold);
                    part([0.145, 1.11, 0.0], [0.026, 0.064, 0.445], 0.0, cream);
                }
                5 => part([0.155, 1.28, -0.12], [0.035, 0.083, 0.085], 0.0, gold),
                _ => {
                    part([0.0, 1.99, 0.0], [0.40, 0.13, 0.40], 0.0, [0.81, 0.63, 0.32, 0.0]);
                    part([0.0, 1.96, 0.0], [0.42, 0.045, 0.42], 0.0, leather);
                    part([0.16, 1.11, 0.085], [0.044, 0.19, 0.17], 0.0, leather);
                }
            }
            let swing = if e.moving { e.walk_phase.sin() * 0.55 } else { 0.0 };
            for s in [-1.0, 1.0] {
                emit_part_fx(verts, indices, o, e.yaw, [0.0, 1.32, s*0.30], [0.0, -0.61, 0.0],
                    [0.15, 0.16, 0.15], s*swing*0.7, roll, flash, [0.84, 0.66, 0.52, 0.0]);
                emit_part_fx(verts, indices, o, e.yaw, [0.0, 0.68, s*0.11], [0.03, -0.61, 0.0],
                    [0.27, 0.15, 0.205], -s*swing, roll, flash, ink);
            }
        }
        EntityKind::EmberWisp | EntityKind::StarlightWisp => {
            let tint = if e.kind == EntityKind::EmberWisp { [1.0, 0.25, 0.06, 1.6] } else { [0.18, 0.56, 1.0, 1.8] };
            for i in 0..5 {
                let angle = e.wing_phase * 0.26 + i as f32 * std::f32::consts::TAU / 5.0;
                part([angle.cos()*0.27, 0.35 + (angle*2.0).sin()*0.19, angle.sin()*0.27],
                    [0.05, 0.15, 0.05], angle, tint);
            }
        }
        EntityKind::DuskWraith => {
            part([0.17, 1.38, 0.0], [0.055, 0.14, 0.105], 0.0, [0.80, 0.20, 0.74, 1.8]);
            for s in [-1.0, 1.0] {
                part([0.12, 1.70, s*0.208], [0.24, 0.38, 0.07], -0.12, [0.14, 0.09, 0.20, 0.0]);
                part([-0.16, 0.59, s*0.23], [0.11, 0.53, 0.11], -0.2+twitch, [0.12, 0.08, 0.17, 0.0]);
            }
        }
        EntityKind::ThornArcher => {
            part([-0.22, 1.22, 0.06], [0.20, 0.64, 0.21], 0.2, leather);
            for z in [0.0, 0.08, 0.15] {
                part([-0.30, 1.59, z], [0.038, 0.36, 0.038], 0.20, cream);
            }
            part([0.44, 1.34, -0.28], [0.014, 1.02, 0.014], 0.0, cream);
        }
        EntityKind::CaveCrawler => {
            for x in [-0.37_f32, -0.09, 0.20] {
                part([x, 0.69-x.abs()*0.2, 0.0], [0.11, 0.19, 0.07], 0.44, [0.23, 0.48, 0.65, 0.5]);
            }
        }
        EntityKind::Puffcap => {
            let k = (e.fuse / PUFF_FUSE).clamp(0.0, 1.0);
            for z in [-0.18, 0.18] {
                part([0.25 + k*0.105, 0.51, z], [0.03, 0.046, 0.085], 0.0, rose);
            }
        }
        EntityKind::DuskLord => {
            for s in [-1.0, 1.0] {
                part([0.315, 2.62, s*0.85], [0.07, 0.11, 0.54], 0.0, gold);
                part([0.315, 3.0, s*0.30], [0.14, 0.53, 0.08], -0.1, gold);
            }
        }
    }
}
