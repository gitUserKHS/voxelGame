//! Runtime side of the game feel: particles, damage and death, night events, the boss,
//! the building tools and city traffic. The rules themselves live in the library.

use super::*;
use koa_voxel::game::build::{self, BuildCommand, BuildTools, Change, MAX_CELLS};
use koa_voxel::game::effects::{EffectEvent, Effects};
use koa_voxel::game::entities::{emit_segment, EntityKind, MobEvent};
use koa_voxel::game::traffic::{Ride, Traffic, TrafficEvent};
use koa_voxel::render::ui::{DeathInfo, FloatLabel};
use koa_voxel::world::block::{shape_of, Shape};
use koa_voxel::world::types::{BlockId, SEA_LEVEL, WORLD_MAX_Y, WORLD_MIN_Y};

/// Block edits of a building operation applied per frame.
const BUILD_BUDGET: usize = 5000;
/// Shards the dusk altar takes to call the boss.
const BOSS_SHARDS: u16 = 3;
const NIGHT: f32 = 0.22;

pub(super) struct Play {
    pub effects: Effects,
    pub tools: BuildTools,
    pub traffic: Traffic,
    pub ride: Option<Ride>,
    /// Red flash after losing health (1 → 0).
    pub hurt: f32,
    last_health: f32,
    /// What last hurt the player.
    pub cause: &'static str,
    pub pickups: Vec<(ItemId, u16, f32)>,
    pub death: Option<DeathInfo>,
    /// Seconds survived since the last death.
    life: f32,
    /// Remaining thrust of a firework fired while gliding.
    pub boost: f32,
    night: bool,
    red_moon_level: f32,
    boss: Option<u64>,
    core_timer: f32,
    voice_timer: f32,
    water_timer: f32,
    water_near: f32,
    pub title_yaw: f64,
    hand_edits: Vec<Change>,
    build_total: usize,
    /// Cell in front of the crosshair, where a stamp would land.
    pub aim: Option<IVec3>,
    pub last_session_save: Instant,
}

impl Default for Play {
    fn default() -> Self {
        Self {
            effects: Effects::default(),
            tools: BuildTools::default(),
            traffic: Traffic::default(),
            ride: None,
            hurt: 0.0,
            last_health: MAX_HEALTH,
            cause: "",
            pickups: Vec::new(),
            death: None,
            life: 0.0,
            boost: 0.0,
            night: false,
            red_moon_level: 0.0,
            boss: None,
            core_timer: 0.0,
            voice_timer: 5.0,
            water_timer: 0.0,
            water_near: 0.0,
            title_yaw: 0.0,
            hand_edits: Vec::new(),
            build_total: 0,
            aim: None,
            last_session_save: Instant::now(),
        }
    }
}

impl Play {
    /// Fresh state for a world whose player has `health` left.
    pub fn with_health(health: f32) -> Self {
        Self { last_health: health, ..Self::default() }
    }

    /// Forgets everything tied to coordinates of the current world and dimension.
    pub fn leave_area(&mut self) {
        self.effects.clear();
        self.tools.clear();
        self.traffic.clear();
        self.ride = None;
        self.boss = None;
        self.hand_edits.clear();
        self.aim = None;
        self.boost = 0.0;
    }
}

/// Linear particle color of a block or item swatch.
fn linear(rgb: [u8; 3]) -> [f32; 3] {
    rgb.map(|c| (f32::from(c) / 255.0).powf(2.2))
}

impl AppRuntime {
    pub(super) fn feet(&self) -> DVec3 {
        self.player_pos - DVec3::new(0.0, self.collision_cfg.eye_height, 0.0)
    }

    pub(super) fn sound_at(&self, cue: AudioCue, pos: DVec3, reach: f64) {
        self.audio.play_at(cue, pos - self.player_pos, self.yaw, reach);
    }

    fn block_color(&self, id: BlockId) -> [f32; 3] {
        linear(self.blocks.get(id).swatch_rgb)
    }

    pub(super) fn celebrate(&mut self, count: usize) {
        let feet = self.feet();
        self.play.effects.fireworks(feet, count);
    }

    // ---- Per-frame update ----------------------------------------------------------

    pub(super) fn update_play(&mut self, dt: f32) {
        let world = Arc::clone(&self.world);
        let blocks = Arc::clone(&self.blocks);
        let events = self.play.effects.update(dt, |p| {
            blocks.get(world.get_block(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32, false)).collidable
        });
        for e in events {
            match e {
                EffectEvent::Launch(p) => self.sound_at(AudioCue::Launch, p, 120.0),
                EffectEvent::Burst(p) => self.sound_at(AudioCue::Burst, p, 190.0),
            }
        }
        self.play.pickups.iter_mut().for_each(|p| p.2 -= dt);
        self.play.pickups.retain(|p| p.2 > 0.0);
        self.play.boost = (self.play.boost - dt).max(0.0);
        self.play.hurt = (self.play.hurt - dt * 1.7).max(0.0);
        let red = if self.entities.red_moon { 1.0 } else { 0.0 };
        self.play.red_moon_level += (red - self.play.red_moon_level) * (dt * 0.6).min(1.0);
        if let Some(r) = &mut self.renderer {
            r.red_moon = self.play.red_moon_level;
        }

        for event in self.entities.drain_events() {
            self.on_mob_event(event);
        }
        if self.verify.is_none() {
            self.update_night();
            self.update_dusk_cores(dt);
            self.update_boss();
            self.update_voices(dt);
        }
        self.update_traffic(dt);
        self.play.water_timer -= dt;
        if self.play.water_timer <= 0.0 {
            self.play.water_timer = 0.7;
            self.play.water_near = self.measure_water();
        }

        // Every loss of health flashes and shakes, wherever it came from.
        let health = self.homestead.health;
        if !self.active_meta.mode.creative() {
            self.play.life += dt;
            let lost = self.play.last_health - health;
            if lost > 0.05 {
                self.play.hurt = (0.35 + lost * 0.12).min(1.0).max(self.play.hurt);
                self.play.effects.shake((0.12 + lost * 0.05).min(0.6));
            }
        }
        self.play.last_health = health;
    }

    fn measure_water(&self) -> f32 {
        let p = self.player_pos;
        let mut n = 0;
        for dz in -3..=3 {
            for dx in -3..=3 {
                let (x, z) = (p.x as i32 + dx * 7, p.z as i32 + dz * 7);
                if is_water(self.world.get_block(x, SEA_LEVEL, z, false)) || is_water(self.world.get_block(x, SEA_LEVEL - 1, z, false)) {
                    n += 1;
                }
            }
        }
        let height = 1.0 - ((p.y - f64::from(SEA_LEVEL)).abs() / 40.0).clamp(0.0, 1.0) as f32;
        (n as f32 / 16.0).min(1.0) * height
    }

    /// What surrounds the listener, for ambience and music.
    pub(super) fn soundscape(&self, listener: DVec3, rain: f32, daylight: f32, submerged: bool, gate: f32) -> Soundscape {
        let overworld = self.dimension == DimensionId::Overworld;
        let depth = if overworld {
            f64::from(self.world.generator().surface_height(listener.x.floor() as i32, listener.z.floor() as i32)) - listener.y
        } else { 0.0 };
        let city = if self.active_meta.cities == CityRule::Metropolis && overworld {
            let out = (listener.x - f64::from(metro::CENTER.x)).abs().max((listener.z - f64::from(metro::CENTER.z)).abs()) - f64::from(metro::HALF);
            let above = ((listener.y - f64::from(metro::STREET_Y)) / 220.0).clamp(0.0, 0.75);
            ((1.0 - out.max(0.0) / 90.0).clamp(0.0, 1.0) * (1.0 - above)) as f32
        } else { 0.0 };
        Soundscape {
            rain, daylight, submerged,
            sheltered: depth > 6.0,
            gate, city,
            cave: ((depth - 8.0) / 18.0).clamp(0.0, 1.0) as f32,
            danger: if self.active_meta.mode.creative() { 0.0 } else { self.entities.danger(self.player_pos) },
            water: self.play.water_near,
        }
    }

    // ---- Fighting -----------------------------------------------------------------

    /// Hurts the player from `source`. Returns false while they are still protected by the
    /// previous hit. A sword held up toward the source absorbs most of it.
    pub(super) fn hurt_player(&mut self, damage: f32, source: Option<DVec3>, cause: &'static str) -> bool {
        if self.active_meta.mode.creative() || self.damage_cooldown > 0.0 || self.play.death.is_some() {
            return false;
        }
        let feet = self.feet();
        let guarding = self.input.right_held && items::is_sword(self.hotbar.selected_item()) && self.stamina >= 10.0;
        let blocked = guarding && source.is_some_and(|p| {
            let to = DVec3::new(p.x - feet.x, 0.0, p.z - feet.z);
            to.normalized().dot(camera_basis(self.yaw, 0.0).forward) > 0.12
        });
        self.homestead.health -= if blocked { 0.5 } else { damage * self.damage_scale() };
        self.play.cause = cause;
        self.damage_cooldown = 0.70;
        if let Some(p) = source {
            let away = DVec3::new(feet.x - p.x, 0.0, feet.z - p.z).normalized();
            self.stagger = away * if blocked { 1.2 } else { 6.0 };
        }
        if blocked {
            let front = self.player_pos + camera_basis(self.yaw, self.pitch).forward * 0.8;
            self.play.effects.sparks(front, [1.0, 0.86, 0.5], 14, 4.0);
        }
        self.audio.play(if blocked { AudioCue::Parry } else { AudioCue::Hurt });
        true
    }

    /// How the death screen names the creature standing at `source`.
    pub(super) fn attack_cause(&self, source: DVec3) -> &'static str {
        let kind = self.entities.entities.iter()
            .min_by(|a, b| (a.pos - source).length().total_cmp(&(b.pos - source).length()))
            .map(|e| e.kind);
        match kind {
            Some(EntityKind::DuskWraith) => "어스름 망령에게 당했어",
            Some(EntityKind::ThornArcher) => "가시 궁수에게 당했어",
            Some(EntityKind::CaveCrawler) => "동굴 기는이에게 물렸어",
            Some(EntityKind::EmberWisp) => "불꽃 위습에 데었어",
            Some(EntityKind::DuskLord) => "어스름 군주에게 당했어",
            _ => "사나운 생물에게 당했어",
        }
    }

    /// Particles, a damage number and a sound for a hit on a creature.
    pub(super) fn show_hit(&mut self, at: DVec3, damage: f32, crit: bool, killed: bool) {
        let fx = &mut self.play.effects;
        fx.sparks(at, if crit { [1.0, 0.82, 0.34] } else { [0.86, 0.20, 0.16] }, if crit { 22 } else { 9 }, if crit { 5.5 } else { 3.2 });
        fx.text(at + DVec3::new(0.0, 0.35, 0.0), format!("{:.0}{}", damage.ceil(), if crit { "!" } else { "" }),
            if crit { [255, 214, 92] } else { [255, 240, 232] }, crit);
        if killed {
            fx.puff(at, [0.62, 0.60, 0.66], 16, 0.5);
        }
        if crit {
            fx.shake(0.12);
            self.audio.play(AudioCue::Crit);
        }
    }

    /// A blast that only hurts: creatures and the player lose health with distance.
    pub(super) fn blast_damage(&mut self, c: DVec3, radius: f64, power: f32, player_power: f32, cause: &'static str) {
        let hits: Vec<(u64, f64, DVec3)> = self.entities.entities.iter()
            .filter(|e| e.hp > 0.0)
            .map(|e| (e.id, (e.pos - c).length(), e.pos))
            .filter(|(_, d, _)| *d < radius)
            .collect();
        for (id, d, pos) in hits {
            let dmg = power * (1.0 - d / radius) as f32;
            if let Some(res) = self.entities.damage_entity(id, dmg, (pos - c).normalized()) {
                if res.applied {
                    self.show_hit(pos + DVec3::new(0.0, 0.8, 0.0), dmg, false, res.killed);
                    if res.killed { self.on_creature_defeated(id, res.kind); }
                }
            }
        }
        let body = self.player_pos - DVec3::new(0.0, self.collision_cfg.eye_height * 0.5, 0.0);
        let d = (body - c).length();
        if d < radius {
            let k = 1.0 - d / radius;
            self.hurt_player(player_power * k as f32, None, cause);
            self.stagger = (body - c).normalized() * (14.0 * k);
            self.movement.vertical_velocity = self.movement.vertical_velocity.max(6.0 * k);
        }
    }

    fn on_mob_event(&mut self, event: MobEvent) {
        match event {
            MobEvent::Shoot { from, dir, damage } => {
                let mut arrow = Arrow::fire(from, dir, 0.62, self.dimension);
                arrow.damage = damage;
                arrow.hostile = true;
                self.arrows.push(arrow);
                self.sound_at(AudioCue::BowShot, from, 34.0);
            }
            MobEvent::Hiss(p) => self.sound_at(AudioCue::Hiss, p, 26.0),
            MobEvent::Leap(p) => self.sound_at(AudioCue::Screech, p, 26.0),
            MobEvent::Burst(p) => {
                self.play.effects.puff(p, [0.62, 0.22, 0.58], 60, 1.6);
                self.play.effects.sparks(p, [1.0, 0.62, 0.92], 34, 6.5);
                self.play.effects.shake(0.35);
                self.sound_at(AudioCue::Explosion, p, 48.0);
                self.blast_damage(p, 4.4, 9.0, 11.0, "부풀이가 터졌어");
                if !self.active_meta.mode.creative() {
                    self.dropped_items.spawn(self.dimension, p, ItemStack::new(item::SPORE_DUST, 1), DVec3::new(0.3, 2.4, 0.2), 0.3);
                }
            }
            MobEvent::BossRoar(p) => {
                self.play.effects.shake(0.45);
                self.play.effects.sparks(p + DVec3::new(0.0, 2.8, 0.0), [0.8, 0.3, 1.0], 40, 7.0);
                self.sound_at(AudioCue::Roar, p, 90.0);
            }
            MobEvent::BossSlam(p) => {
                self.play.effects.shake(0.7);
                for i in 0..28 {
                    let a = f64::from(i) / 28.0 * std::f64::consts::TAU;
                    let ring = DVec3::new(a.cos(), 0.0, a.sin());
                    self.play.effects.mote(p + ring * 0.8 + DVec3::new(0.0, 0.2, 0.0), ring * 8.0 + DVec3::new(0.0, 1.2, 0.0),
                        [0.80, 0.30, 1.0], 4.0, 0.16, 0.7);
                }
                self.play.effects.puff(p, [0.30, 0.24, 0.36], 40, 2.4);
                self.sound_at(AudioCue::Explosion, p, 80.0);
                let feet = self.feet();
                let flat = ((feet.x - p.x).powi(2) + (feet.z - p.z).powi(2)).sqrt();
                // Jumping over the shock wave avoids it.
                if flat < 5.5 && self.movement.grounded && (feet.y - p.y).abs() < 2.5 {
                    self.hurt_player(8.0, Some(p), "어스름 군주가 땅을 내리쳤어");
                    self.movement.vertical_velocity = 7.5;
                }
            }
            MobEvent::BossCall(p) => {
                if self.entities.hostiles_near(p, 40.0) > 7 { return; }
                for i in 0..3 {
                    let a = f64::from(i) * 2.1 + self.sky_seconds;
                    let (x, z) = (p.x + a.cos() * 5.0, p.z + a.sin() * 5.0);
                    if let Some(y) = self.floor_near(x, p.y, z) {
                        let kind = [EntityKind::DuskWraith, EntityKind::CaveCrawler, EntityKind::DuskWraith][i as usize];
                        let at = DVec3::new(x, y, z);
                        self.entities.summon(kind, at);
                        self.play.effects.puff(at + DVec3::new(0.0, 0.8, 0.0), [0.35, 0.12, 0.5], 18, 0.6);
                    }
                }
            }
        }
    }

    /// Standing height close to `y` at a column: solid ground with two free cells above.
    fn floor_near(&self, x: f64, y: f64, z: f64) -> Option<f64> {
        let (ix, iy, iz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
        let solid = |y: i32| self.blocks.get(self.world.get_block(ix, y, iz, false)).collidable;
        [0, 1, -1, 2, -2, 3, -3, -4].into_iter().map(|d| iy + d)
            .find(|&y| solid(y - 1) && !solid(y) && !solid(y + 1))
            .map(f64::from)
    }

    /// Hostile arrows against the player's body. True when the arrow is used up.
    pub(super) fn arrow_hits_player(&mut self, start: DVec3, dir: DVec3, len: f64, damage: f32) -> bool {
        let feet = self.feet();
        let steps = (len / 0.2).ceil().max(1.0) as i32;
        for i in 0..=steps {
            let p = start + dir * (len * f64::from(i) / f64::from(steps));
            if (p.x - feet.x).abs() < 0.42 && (p.z - feet.z).abs() < 0.42 && p.y > feet.y - 0.05 && p.y < feet.y + 1.9 {
                self.hurt_player(damage, Some(start), "가시에 맞았어");
                return true;
            }
        }
        false
    }

    // ---- Night, dungeon cores and the boss ----------------------------------------

    fn update_night(&mut self) {
        let survival = !self.active_meta.mode.creative();
        let night = self.entities.daylight < NIGHT && self.dimension == DimensionId::Overworld;
        if night == self.play.night { return; }
        self.play.night = night;
        if !night {
            if self.entities.red_moon && self.dimension == DimensionId::Overworld {
                self.entities.red_moon = false;
                self.unlock(Challenge::RedMoon);
                self.gain_experience(25);
                self.ui_state.show_toast("🌅 붉은 달이 졌어. 끝까지 버텨 냈구나!");
                self.audio.play(AudioCue::Victory);
            }
            self.entities.red_moon = false;
            return;
        }
        // The date decides: after sunset the clock wraps only at dawn, so `dawn` is this night's number.
        self.entities.red_moon = survival && self.dawn >= 2 && self.gamerules.do_mob_spawning
            && hash64(self.active_meta.seed ^ self.dawn.wrapping_mul(0x9E37_79B9_7F4A_7C15)) % 5 == 0;
        if self.entities.red_moon {
            self.audio.play(AudioCue::Moon);
            self.play.effects.shake(0.3);
            self.ui_state.show_toast("🔴 붉은 달이 떠올랐어! 오늘 밤은 어스름 무리가 두 배로 몰려와");
            self.ui_state.chat.push_msg("🔴 붉은 달의 밤이야. 횃불로 집 주변을 밝히고 무기를 챙겨 둬.",
                koa_voxel::game::commands::ChatTone::Warning);
        } else if survival && self.night_warned != Some(self.dawn) {
            self.ui_state.show_toast("🌙 밤이 찾아왔어. 횃불을 세우면 그 둘레에는 어스름 무리가 나타나지 못해.");
        }
        self.night_warned = Some(self.dawn);
    }

    /// Dusk cores in buried vaults keep calling creatures while the player is close.
    fn update_dusk_cores(&mut self, dt: f32) {
        self.play.core_timer -= dt;
        if self.play.core_timer > 0.0 || self.active_meta.mode.creative() || !self.gamerules.do_mob_spawning { return; }
        self.play.core_timer = 3.5;
        let p = IVec3::new(self.player_pos.x.floor() as i32, self.player_pos.y.floor() as i32, self.player_pos.z.floor() as i32);
        let mut core = None;
        'scan: for dy in -6..=6 {
            for dz in -12..=12 {
                for dx in -12..=12 {
                    if self.world.get_block(p.x + dx, p.y + dy, p.z + dz, false) == block_id::DUSK_CORE {
                        core = Some(IVec3::new(p.x + dx, p.y + dy, p.z + dz));
                        break 'scan;
                    }
                }
            }
        }
        let Some(core) = core else { return };
        let c = Self::block_center(core);
        for _ in 0..12 {
            let k = self.sky_seconds.sin();
            self.play.effects.mote(c, DVec3::new(k * 1.5, 1.6, (self.sky_seconds * 1.7).cos() * 1.5), [0.8, 0.3, 1.0], 5.0, 0.07, 1.2);
        }
        if self.entities.hostiles_near(c, 13.0) >= 4 { return; }
        let h = hash64(self.sky_seconds.to_bits());
        let a = (h % 628) as f64 * 0.01;
        let (x, z) = (c.x + a.cos() * 3.2, c.z + a.sin() * 3.2);
        let Some(y) = self.floor_near(x, c.y, z) else { return };
        let kind = [EntityKind::CaveCrawler, EntityKind::DuskWraith, EntityKind::ThornArcher][(h >> 32) as usize % 3];
        let at = DVec3::new(x, y, z);
        self.entities.summon(kind, at);
        self.play.effects.puff(at + DVec3::new(0.0, 0.8, 0.0), [0.35, 0.12, 0.5], 20, 0.6);
        self.sound_at(AudioCue::Growl, at, 30.0);
    }

    /// Right-click on a dusk altar.
    pub(super) fn use_dusk_altar(&mut self, p: IVec3) {
        if self.entities.boss().is_some() {
            self.ui_state.show_toast("군주는 이미 이곳에 와 있어!");
        } else if self.dimension != DimensionId::Overworld || self.entities.daylight >= 0.35 {
            self.ui_state.show_toast("제단은 지상의 밤에만 깨어나. 해가 진 뒤에 다시 와.");
        } else if self.active_meta.mode.creative() || self.hotbar.spend(item::DUSK_SHARD, BOSS_SHARDS) {
            let a = self.yaw;
            let c = Self::block_center(p);
            let (x, z) = (c.x + a.cos() * 7.0, c.z + a.sin() * 7.0);
            let y = self.floor_near(x, c.y, z)
                .unwrap_or_else(|| f64::from(self.world.generator().surface_height(x.floor() as i32, z.floor() as i32)) + 1.0);
            let at = DVec3::new(x, y, z);
            self.play.boss = Some(self.entities.summon(EntityKind::DuskLord, at));
            self.play.effects.explosion(at + DVec3::new(0.0, 1.5, 0.0));
            self.play.effects.shake(0.9);
            self.audio.play(AudioCue::Thunder);
            self.audio.play(AudioCue::Roar);
            self.ui_state.show_toast("👑 어스름 군주가 깨어났어! 내리칠 때는 뛰어서 피해");
        } else {
            self.ui_state.show_toast(format!("제단에 바칠 어스름 조각 {BOSS_SHARDS}개가 필요해."));
        }
    }

    fn update_boss(&mut self) {
        let Some(id) = self.play.boss else { return };
        let Some(e) = self.entities.entities.iter().find(|e| e.id == id && e.hp > 0.0) else {
            self.play.boss = None;
            return;
        };
        if (e.pos - self.player_pos).length() > 120.0 {
            self.entities.entities.retain(|e| e.id != id);
            self.play.boss = None;
            self.ui_state.show_toast("어스름 군주가 어둠 속으로 물러갔어.");
        }
    }

    pub(super) fn on_boss_defeated(&mut self, at: DVec3) {
        self.play.boss = None;
        self.play.effects.explosion(at + DVec3::new(0.0, 1.8, 0.0));
        self.play.effects.fireworks(at, 10);
        self.play.effects.shake(0.8);
        self.audio.play(AudioCue::Victory);
        self.unlock(Challenge::DuskLord);
        self.ui_state.show_toast("👑 어스름 군주를 쓰러뜨렸어! 심장으로 여명검을 벼려 봐");
    }

    /// Creatures nearby growl now and then, so danger is heard before it is seen.
    fn update_voices(&mut self, dt: f32) {
        self.play.voice_timer -= dt;
        if self.play.voice_timer > 0.0 { return; }
        let r = (hash64(self.sky_seconds.to_bits()) % 1000) as f32 / 1000.0;
        self.play.voice_timer = 3.0 + r * 5.0;
        let voice = self.entities.entities.iter()
            .filter(|e| e.hp > 0.0 && e.kind.is_night_stalker())
            .map(|e| (e.kind, e.pos, (e.pos - self.player_pos).length()))
            .filter(|v| v.2 < 26.0)
            .min_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((kind, pos, _)) = voice {
            self.sound_at(if kind == EntityKind::CaveCrawler { AudioCue::Screech } else { AudioCue::Growl }, pos, 28.0);
        }
    }

    // ---- Death --------------------------------------------------------------------

    /// The player's health ran out, or they fell out of the world.
    pub(super) fn die(&mut self, in_void: bool) {
        if self.active_meta.mode.creative() {
            self.player_pos = self.respawn_position();
            self.movement.vertical_velocity = 0.0;
            self.stagger = DVec3::default();
            self.ui_state.show_toast("세상 밖으로 떨어져서 시작 지점으로 데려왔어.");
            return;
        }
        let feet = self.feet();
        let at = feet + DVec3::new(0.0, 0.55, 0.0);
        let mut dropped = 0;
        if !in_void && self.dropped_items.room_for(self.dimension, at, self.hotbar.contents(), 1.6) {
            for (index, stack) in self.hotbar.take_contents().into_iter().enumerate() {
                let angle = index as f64 * 2.39996;
                self.dropped_items.spawn(self.dimension, at, stack,
                    DVec3::new(angle.cos() * 2.1, 2.2, angle.sin() * 2.1), 1.6);
                dropped += 1;
            }
        }
        let cause = if in_void { "세상 밖으로 떨어졌어" } else if self.play.cause.is_empty() { "기운이 다했어" } else { self.play.cause };
        self.play.death = Some(DeathInfo {
            cause,
            day: self.dawn + 1,
            minutes: self.play.life / 60.0,
            level: self.homestead.level(),
            at: [feet.x as i32, feet.y as i32, feet.z as i32],
            dropped,
        });
        self.homestead.health = 0.0;
        self.play.ride = None;
        self.mining = None;
        self.bow_charge = 0.0;
        self.fishing = None;
        self.audio.play(AudioCue::Death);
        self.screen = ScreenState::Death;
        self.sync_cursor_grab();
    }

    pub(super) fn respawn(&mut self) {
        let Some(info) = self.play.death.take() else { return };
        let at_bed = self.valid_bed().is_some();
        self.player_pos = self.respawn_position();
        self.movement.vertical_velocity = 0.0;
        self.stagger = DVec3::default();
        self.homestead.health = MAX_HEALTH;
        self.play.last_health = MAX_HEALTH;
        self.play.hurt = 0.0;
        self.play.life = 0.0;
        self.play.cause = "";
        self.homestead.effects.clear();
        self.air = MAX_AIR;
        self.homestead.hunger = self.homestead.hunger.max(MAX_HUNGER * 0.6);
        self.stamina = MAX_STAMINA;
        self.exhaustion = 0.0;
        self.sprint_exhausted = false;
        self.damage_cooldown = 3.0;
        self.arrows.retain(|a| !a.hostile);
        self.screen = ScreenState::Playing;
        self.sync_cursor_grab();
        let [x, y, z] = info.at;
        self.ui_state.show_toast(if info.dropped > 0 {
            format!("{} 떨어뜨린 물건은 5분 안에 ({x}, {y}, {z})에서 주워 와.", if at_bed { "잠자리에서 일어났어." } else { "시작 지점에서 일어났어." })
        } else if at_bed { "잠자리에서 다시 일어났어.".into() } else { "시작 지점에서 다시 일어났어.".into() });
    }

    // ---- Items ---------------------------------------------------------------------

    pub(super) fn use_firework(&mut self) {
        if !self.hotbar.consume(self.active_meta.mode, item::FIREWORK, 1) { return; }
        self.hand_swing = 0.22;
        if self.gliding {
            self.play.boost = 1.5;
            self.audio.play(AudioCue::Launch);
        } else {
            let f = camera_basis(self.yaw, 0.0).forward;
            let at = self.feet() + f * 2.0;
            self.play.effects.launch(at);
        }
        self.unlock(Challenge::Celebration);
    }

    /// Compares the bag before and after picking things up and shows what came in.
    pub(super) fn note_pickups(&mut self, before: &[ItemStack]) {
        let gains: Vec<ItemStack> = self.hotbar.contents().iter().filter_map(|s| {
            let had = before.iter().find(|b| b.item == s.item).map_or(0, |b| b.count);
            (s.count > had).then(|| ItemStack::new(s.item, s.count - had))
        }).collect();
        for gain in gains {
            match self.play.pickups.iter_mut().find(|p| p.0 == gain.item) {
                Some(p) => { p.1 += gain.count; p.2 = 3.0; }
                None => self.play.pickups.push((gain.item, gain.count, 3.0)),
            }
        }
        let n = self.play.pickups.len();
        if n > 6 { self.play.pickups.drain(..n - 6); }
        self.audio.play(AudioCue::Pickup);
    }

    /// Which state of a slab or stair to place, from where the player looks.
    pub(super) fn orient_block(&self, block: BlockId, hit: &RaycastHit) -> BlockId {
        let Some((_, shape)) = shape_of(block) else { return block };
        let f = camera_basis(self.yaw, 0.0).forward;
        match shape {
            Shape::LowSlab | Shape::HighSlab => {
                let base = block - u16::from(shape == Shape::HighSlab);
                let dir = camera_basis(self.yaw, self.pitch).forward;
                let y = self.eye_position().y + dir.y * hit.distance;
                let upper = match hit.previous_pos.y - hit.block_pos.y {
                    1 => false,
                    -1 => true,
                    _ => y - y.floor() > 0.5,
                };
                base + u16::from(upper)
            }
            Shape::Stairs(old) => {
                let dir = if f.x.abs() > f.z.abs() { u16::from(f.x < 0.0) } else { 2 + u16::from(f.z < 0.0) };
                block - u16::from(old) + dir
            }
        }
    }

    pub(super) fn break_effects(&mut self, p: IVec3, block: BlockId) {
        let color = self.block_color(block);
        self.play.effects.block_debris(Self::block_center(p), color, 26);
    }

    pub(super) fn dig_effects(&mut self, hit: &RaycastHit) {
        let dir = camera_basis(self.yaw, self.pitch).forward;
        let at = self.eye_position() + dir * (hit.distance - 0.03);
        let n = DVec3::new(
            f64::from(hit.previous_pos.x - hit.block_pos.x),
            f64::from(hit.previous_pos.y - hit.block_pos.y),
            f64::from(hit.previous_pos.z - hit.block_pos.z),
        );
        let color = self.block_color(hit.block);
        self.play.effects.dig_chips(at, n, color);
        self.audio.play(AudioCue::Dig(FootSurface::of(hit.block)));
    }

    /// The full block two matching slabs make when `block` is laid on the open half of `hit`.
    pub(super) fn completed_slab(&self, block: BlockId, hit: &RaycastHit) -> Option<BlockId> {
        let (held, form) = shape_of(block)?;
        let (there, half) = shape_of(hit.block)?;
        let up = hit.previous_pos.y - hit.block_pos.y;
        let open = (half == Shape::LowSlab && up == 1) || (half == Shape::HighSlab && up == -1);
        (open && held == there && matches!(form, Shape::LowSlab | Shape::HighSlab)).then(|| items::material_of(block))
    }

    /// Repeats a hand-made edit on the other side of the mirror planes.
    pub(super) fn mirror_edit(&mut self, p: IVec3, block: BlockId) {
        if !self.active_meta.mode.creative() { return; }
        for (q, id) in self.play.tools.mirrored(p, block) {
            let old = self.world.get_block(q.x, q.y, q.z, false);
            let keep = is_gate_block(old) || matches!(old, block_id::BEDROCK | block_id::STORAGE_BOX | block_id::TREASURE_CHEST);
            if q == p || keep || (id != block_id::AIR && self.blocks.get(old).collidable) { continue; }
            if id != block_id::AIR && player_overlaps_block(self.player_pos, q, &self.collision_cfg) { continue; }
            self.commit_player_edit(q, id);
        }
    }

    // ---- Building tools --------------------------------------------------------------

    /// Remembers a hand-made edit of this frame so it can be undone in one step.
    pub(super) fn remember_edit(&mut self, p: IVec3, old: BlockId, new: BlockId) {
        if self.active_meta.mode.creative() && self.verify.is_none() && old != new {
            self.play.hand_edits.push((p, old, new));
        }
    }

    pub(super) fn update_build_tools(&mut self) {
        let creative = self.active_meta.mode.creative();
        if creative && self.screen == ScreenState::Playing {
            let ctrl = self.input.held_keys.contains(&KeyCode::ControlLeft) || self.input.held_keys.contains(&KeyCode::ControlRight);
            if ctrl && self.input.pressed_keys.contains(&KeyCode::KeyZ) {
                self.build_command(BuildCommand::Undo);
            } else if ctrl && self.input.pressed_keys.contains(&KeyCode::KeyY) {
                self.build_command(BuildCommand::Redo);
            } else if self.play.tools.pasting && self.input.pressed_keys.contains(&KeyCode::KeyR) {
                self.build_command(BuildCommand::Rotate);
            }
        }
        if !self.play.hand_edits.is_empty() {
            let edits = std::mem::take(&mut self.play.hand_edits);
            if creative { self.play.tools.record_single(edits); }
        }
        if !self.play.tools.busy() { return; }
        let mut changed = rustc_hash::FxHashSet::default();
        let mut tops: rustc_hash::FxHashMap<(i32, i32), i32> = rustc_hash::FxHashMap::default();
        for (p, id) in self.play.tools.next_edits(BUILD_BUDGET) {
            if p.y <= WORLD_MIN_Y || p.y >= WORLD_MAX_Y { continue; }
            let old = self.world.get_block(p.x, p.y, p.z, false);
            if old == id || is_gate_block(old)
                || matches!(old, block_id::BEDROCK | block_id::STORAGE_BOX | block_id::TREASURE_CHEST)
                || self.world.set_block(p.x, p.y, p.z, id).is_none()
            {
                continue;
            }
            self.play.tools.record((p, old, id));
            self.play.build_total += 1;
            changed.extend(SectionCoord::mesh_dependents(p));
            if id == block_id::AIR || is_fluid(id) || is_fluid(old) {
                self.fluids.notify_neighbors(p, &self.world);
            }
            let top = tops.entry((p.x >> 5, p.z >> 5)).or_insert(p.y);
            *top = (*top).max(p.y);
        }
        for ((cx, cz), top) in tops {
            self.streamer.raise_columns(cx << 5, cz << 5, 1, top + 1);
        }
        for c in changed { self.streamer.request_rebuild(c); }
        if self.play.tools.busy() { return; }
        self.play.tools.finish_recording();
        let total = std::mem::take(&mut self.play.build_total);
        // Never leave the player walled in.
        let body = |s: &Self, up: f64| {
            let f = s.feet();
            s.blocks.get(s.world.get_block(f.x.floor() as i32, (f.y + up).floor() as i32, f.z.floor() as i32, false)).collidable
        };
        for _ in 0..256 {
            if !body(self, 0.2) && !body(self, 1.4) { break; }
            self.player_pos.y += 1.0;
        }
        self.audio.play(AudioCue::Build);
        self.ui_state.show_toast(format!("📐 블록 {total}개를 바꿨어"));
        if total >= 200 { self.unlock(Challenge::Architect); }
    }

    /// Clicks with the building rod. True when it used the click.
    pub(super) fn use_build_rod(&mut self, hit: Option<RaycastHit>, left: bool) -> bool {
        if !self.active_meta.mode.creative() { return false; }
        if self.play.tools.pasting {
            if left {
                self.play.tools.pasting = false;
                self.ui_state.show_toast("붙여넣기를 취소했어.");
            } else if let Some(at) = self.play.aim {
                let edits: Vec<_> = self.play.tools.ghost().into_iter()
                    .map(|(o, id)| (IVec3::new(at.x + o.x, at.y + o.y, at.z + o.z), id)).collect();
                self.play.tools.begin(edits);
                self.hand_swing = 0.24;
            }
            return true;
        }
        let Some(hit) = hit else { return true };
        let p = hit.block_pos;
        if left { self.play.tools.corner_a = Some(p); } else { self.play.tools.corner_b = Some(p); }
        self.hand_swing = 0.2;
        self.audio.play_ui_click();
        let c = Self::block_center(p);
        self.play.effects.sparks(c, if left { [0.3, 0.8, 1.0] } else { [1.0, 0.7, 0.3] }, 12, 2.4);
        let text = match self.play.tools.selection() {
            Some((lo, hi)) => format!("📐 선택 {}×{}×{}  ·  {}개  ·  [{}] 설계 도구",
                hi.x - lo.x + 1, hi.y - lo.y + 1, hi.z - lo.z + 1, build::volume(lo, hi), self.key_label(Action::OpenToolbox)),
            None => format!("📐 {} 모서리를 찍었어. 반대쪽은 {}으로", if left { "첫" } else { "둘째" }, if left { "우클릭" } else { "좌클릭" }),
        };
        self.ui_state.show_toast(text);
        true
    }

    pub(super) fn build_command(&mut self, cmd: BuildCommand) {
        let tools = &mut self.play.tools;
        let wait = matches!(cmd, BuildCommand::Fill(..) | BuildCommand::ReplaceAll(_) | BuildCommand::Erase | BuildCommand::Undo | BuildCommand::Redo);
        if wait && tools.busy() {
            self.ui_state.show_toast("앞의 작업이 끝나면 다시 해 줘.");
            return;
        }
        match cmd {
            BuildCommand::Fill(fill, block) => {
                let (Some(a), Some(b)) = (tools.corner_a, tools.corner_b) else {
                    self.ui_state.show_toast("먼저 설계 봉으로 두 모서리를 찍어.");
                    return;
                };
                match build::cells(fill, a, b) {
                    Some(cells) => tools.begin(cells.into_iter().map(|p| (p, block))),
                    None => self.ui_state.show_toast(format!("너무 커. 한 번에 {MAX_CELLS}블록까지 바꿀 수 있어.")),
                }
            }
            BuildCommand::ReplaceAll(_) | BuildCommand::Erase | BuildCommand::Copy => {
                let Some((lo, hi)) = tools.selection() else {
                    self.ui_state.show_toast("먼저 설계 봉으로 두 모서리를 찍어.");
                    return;
                };
                let Some(cells) = build::cells(build::Fill::Solid, lo, hi) else {
                    self.ui_state.show_toast(format!("너무 커. 한 번에 {MAX_CELLS}블록까지 바꿀 수 있어."));
                    return;
                };
                let filled: Vec<(IVec3, BlockId)> = cells.into_iter()
                    .map(|p| (p, self.world.get_block(p.x, p.y, p.z, false)))
                    .filter(|(_, id)| *id != block_id::AIR)
                    .collect();
                match cmd {
                    BuildCommand::Copy => {
                        let n = filled.len();
                        // Contents of boxes and chests stay where they are.
                        tools.copy(lo, filled.into_iter().filter(|(_, id)| !is_gate_block(*id)
                            && !matches!(*id, block_id::STORAGE_BOX | block_id::TREASURE_CHEST | block_id::BEDROCK)));
                        tools.stamp = None;
                        self.ui_state.show_toast(format!("📋 {n}블록을 복사했어. 붙여넣기를 누르고 자리를 우클릭해."));
                    }
                    BuildCommand::Erase => tools.begin(filled.into_iter().rev().map(|(p, _)| (p, block_id::AIR))),
                    BuildCommand::ReplaceAll(block) => tools.begin(filled.into_iter().map(|(p, _)| (p, block))),
                    _ => {}
                }
            }
            BuildCommand::Paste | BuildCommand::Stamp(_) => {
                tools.stamp = if let BuildCommand::Stamp(s) = cmd { Some(s) } else { None };
                if tools.stamp.is_none() && tools.clipboard_len() == 0 {
                    self.ui_state.show_toast("복사한 것이 없어.");
                    return;
                }
                tools.pasting = true;
                self.hotbar.collect(ItemStack::new(item::BUILD_ROD, 1));
                self.hotbar.pick(item::BUILD_ROD);
                self.screen = ScreenState::Playing;
                self.sync_cursor_grab();
                self.ui_state.show_toast("우클릭 놓기 · R 돌리기 · 좌클릭 취소");
            }
            BuildCommand::Rotate => tools.turns = (tools.turns + 1) % 4,
            BuildCommand::MirrorX => tools.mirror_x = !tools.mirror_x,
            BuildCommand::MirrorZ => tools.mirror_z = !tools.mirror_z,
            BuildCommand::MirrorHere => {
                let p = self.player_pos;
                tools.mirror_center = IVec3::new(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
                self.ui_state.show_toast("서 있는 자리를 대칭의 중심으로 정했어.");
            }
            BuildCommand::Undo | BuildCommand::Redo => {
                let back = matches!(cmd, BuildCommand::Undo);
                if !tools.step_history(back) {
                    self.ui_state.show_toast(if back { "되돌릴 작업이 없어." } else { "다시 할 작업이 없어." });
                }
            }
            BuildCommand::Deselect => {
                tools.corner_a = None;
                tools.corner_b = None;
                tools.pasting = false;
            }
            BuildCommand::GiveRod => {
                self.hotbar.collect(ItemStack::new(item::BUILD_ROD, 1));
                self.hotbar.pick(item::BUILD_ROD);
            }
        }
        if matches!(cmd, BuildCommand::MirrorX | BuildCommand::MirrorZ) && self.play.tools.mirror_center == IVec3::default() {
            self.build_command(BuildCommand::MirrorHere);
        }
    }

    // ---- City traffic -----------------------------------------------------------------

    fn in_metropolis(&self) -> bool {
        self.active_meta.cities == CityRule::Metropolis && self.dimension == DimensionId::Overworld
    }

    fn update_traffic(&mut self, dt: f32) {
        if !self.in_metropolis() { return; }
        let p = self.player_pos;
        let walkers: Vec<DVec3> = self.entities.entities.iter()
            .filter(|e| e.hp > 0.0 && (e.pos - p).length() < 60.0).map(|e| e.pos).collect();
        for e in self.play.traffic.update(f64::from(dt), p, &walkers) {
            match e {
                TrafficEvent::Horn(at) => self.sound_at(AudioCue::Horn, at, 45.0),
                TrafficEvent::TrainArrives(at) => self.sound_at(AudioCue::Train, at, 75.0),
            }
        }
    }

    /// Keeps a riding player in their seat. True while riding.
    pub(super) fn hold_seat(&mut self) -> bool {
        let Some(ride) = self.play.ride else { return false };
        let (seat, _) = self.play.traffic.seat(ride);
        self.player_pos = seat + DVec3::new(0.0, self.collision_cfg.eye_height, 0.0);
        self.movement.vertical_velocity = 0.0;
        self.movement.fly_vel = DVec3::default();
        self.stagger = DVec3::default();
        true
    }

    /// Boarding and leaving trains and gondolas. True when it used the interaction.
    pub(super) fn update_ride(&mut self, interact: bool) -> bool {
        if !self.in_metropolis() {
            self.play.ride = None;
            return false;
        }
        let key = self.interaction_key().to_string();
        if let Some(ride) = self.play.ride {
            let (_, exit) = self.play.traffic.seat(ride);
            self.interact_prompt = Some(match (ride, exit) {
                (_, Some(_)) => format!("{key} · 내리기"),
                (Ride::Train { .. }, None) => "🚝 다음 역으로 가는 중…".into(),
                (Ride::Wheel(_), None) => "🎡 아래에 닿으면 내릴 수 있어".into(),
            });
            if interact {
                if let Some(at) = exit {
                    self.play.ride = None;
                    let y = self.floor_near(at.x, at.y, at.z).unwrap_or(at.y);
                    self.player_pos = DVec3::new(at.x, y + self.collision_cfg.eye_height, at.z);
                    self.audio.play(AudioCue::Door);
                }
            }
            return true;
        }
        let Some(ride) = self.play.traffic.boardable(self.feet()) else { return false };
        self.interact_prompt = Some(format!("{key} · {}", if matches!(ride, Ride::Wheel(_)) { "🎡 관람차 타기" } else { "🚝 모노레일 타기" }));
        if interact {
            self.play.ride = Some(ride);
            self.audio.play(AudioCue::Door);
            if matches!(ride, Ride::Train { .. }) { self.unlock(Challenge::Commuter); }
        }
        interact
    }

    // ---- Drawing ----------------------------------------------------------------------

    pub(super) fn emit_play(&mut self, camera: DVec3, yaw: f64, pitch: f64, daylight: f32) {
        let b = camera_basis(yaw, pitch);
        let (verts, indices) = (&mut self.entity_verts, &mut self.entity_indices);
        self.play.effects.emit(b.right, b.up, verts, indices);
        if self.active_meta.cities == CityRule::Metropolis && self.dimension == DimensionId::Overworld {
            let night = (1.0 - (daylight - 0.14) / 0.38).clamp(0.0, 1.0);
            self.play.traffic.emit(camera, self.active_meta.seed, night, self.play.ride, verts, indices);
        }
        if !self.active_meta.mode.creative() || !matches!(self.screen, ScreenState::Playing | ScreenState::Toolbox) || self.hide_hud {
            return;
        }
        let mut frame = |lo: IVec3, hi: IVec3, color: [f32; 4]| {
            let a = [f64::from(lo.x) - 0.02, f64::from(lo.y) - 0.02, f64::from(lo.z) - 0.02];
            let c = [f64::from(hi.x) + 1.02, f64::from(hi.y) + 1.02, f64::from(hi.z) + 1.02];
            let at = |i: usize| DVec3::new(if i & 1 == 0 { a[0] } else { c[0] }, if i & 2 == 0 { a[1] } else { c[1] }, if i & 4 == 0 { a[2] } else { c[2] });
            for i in 0..8 {
                for bit in [1, 2, 4] {
                    if i & bit == 0 { emit_segment(at(i), at(i | bit), 0.05, color, verts, indices); }
                }
            }
        };
        let tools = &self.play.tools;
        let rod = self.hotbar.selected_item() == item::BUILD_ROD;
        if tools.pasting {
            if let (true, Some(at), Some((lo, hi))) = (rod, self.play.aim, tools.ghost_bounds()) {
                let shift = |p: IVec3| IVec3::new(p.x + at.x, p.y + at.y, p.z + at.z);
                frame(shift(lo), shift(hi), [0.42, 1.0, 0.56, 3.0]);
                frame(at, at, [1.0, 0.9, 0.4, 3.0]);
            }
        } else if let Some((lo, hi)) = tools.selection() {
            frame(lo, hi, [0.34, 0.82, 1.0, 2.6]);
        }
        for (corner, color) in [(tools.corner_a, [0.3, 0.8, 1.0, 4.0]), (tools.corner_b, [1.0, 0.62, 0.22, 4.0])] {
            if let Some(p) = corner.filter(|_| !tools.pasting) { frame(p, p, color); }
        }
        if tools.mirror_x || tools.mirror_z {
            let c = tools.mirror_center;
            let v = DVec3::new(f64::from(c.x) + 0.5, f64::from(c.y) - 1.0, f64::from(c.z) + 0.5);
            for i in -8..=8 {
                let o = f64::from(i) * 2.0;
                let tint = [1.0, 0.45, 0.85, 2.4];
                if tools.mirror_x { emit_segment(v + DVec3::new(0.0, 0.0, o), v + DVec3::new(0.0, 6.0, o), 0.04, tint, verts, indices); }
                if tools.mirror_z { emit_segment(v + DVec3::new(o, 0.0, 0.0), v + DVec3::new(o, 6.0, 0.0), 0.04, tint, verts, indices); }
            }
        }
    }

    /// Damage numbers projected to the screen (0..1 from the top left).
    pub(super) fn float_labels(&self, camera: DVec3, yaw: f64, pitch: f64, fov: f32) -> Vec<FloatLabel> {
        let aspect = self.window.as_ref().map_or(16.0 / 9.0, |w| {
            let s = w.inner_size();
            f64::from(s.width.max(1)) / f64::from(s.height.max(1))
        });
        let b = camera_basis(yaw, pitch);
        let half = (f64::from(fov).to_radians() * 0.5).tan();
        self.play.effects.texts.iter().filter_map(|t| {
            let d = t.pos - camera;
            let depth = d.dot(b.forward);
            if depth < 0.2 { return None; }
            let (x, y) = (d.dot(b.right) / (depth * half * aspect), d.dot(b.up) / (depth * half));
            (x.abs() < 1.1 && y.abs() < 1.1).then(|| FloatLabel {
                x: (x * 0.5 + 0.5) as f32,
                y: (0.5 - y * 0.5) as f32,
                text: t.text.clone(),
                color: t.color,
                alpha: ((t.life - t.age) / 0.35).clamp(0.0, 1.0),
                size: if t.big { 27.0 } else { 19.0 } * (1.0 + (0.14 - t.age).max(0.0) * 4.0),
            })
        }).collect()
    }

    /// Saves the session without waiting for the terrain, so a crash costs under a minute.
    pub(super) fn autosave_session(&mut self) {
        if self.play.last_session_save.elapsed() < Duration::from_secs(45) || self.play.death.is_some() { return; }
        self.play.last_session_save = Instant::now();
        let started = Instant::now();
        if let Err(err) = self.write_session() {
            log::error!("Autosave failed: {err}");
        }
        if started.elapsed() > Duration::from_millis(25) {
            log::warn!("Session autosave took {:?}", started.elapsed());
        }
    }
}
