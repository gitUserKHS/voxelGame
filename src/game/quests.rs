//! Adventure goals: challenges (achievements), treasure chest loot, arrows and fishing.

use crate::game::items::{item, ItemStack};
use crate::world::block::block_id;
use crate::world::dimension::DimensionId;
use crate::world::terrain::hash64;
use crate::world::types::DVec3;
use serde::{Deserialize, Serialize};

/// One challenge in the journal. Discriminants are bit positions and append-only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Challenge {
    FirstLog = 0,
    Workbench = 1,
    Kiln = 2,
    IronAge = 3,
    Diamond = 4,
    WraithHunter = 5,
    CozyNight = 6,
    TreasureHunter = 7,
    FirstCatch = 8,
    Marksman = 9,
    Armored = 10,
    GoldenFeast = 11,
    EmberVisitor = 12,
    SkyVisitor = 13,
    Wanderer = 14,
    Photographer = 15,
    Builder = 16,
    Trader = 17,
    Pathfinder = 18,
    FarSight = 19,
    Guardian = 20,
    Tycoon = 21,
    Daredevil = 22,
    Demolition = 23,
    Delver = 24,
    CityLights = 25,
    Mayor = 26,
    Shareholder = 27,
    Brewer = 28,
    Engineer = 29,
    Inscriber = 30,
    BestFriend = 31,
    Courier = 32,
    Skyline = 33,
    Gardener = 34,
    Reaper = 35,
    Torchbearer = 36,
    DuskLord = 37,
    RedMoon = 38,
    DungeonBreaker = 39,
    Celebration = 40,
    Architect = 41,
    Commuter = 42,
    GreatMayor = 43,
}

impl Challenge {
    /// Suggested order of the survival adventure, shown as the next goal.
    pub const PATH: [Challenge; 22] = [
        Challenge::FirstLog, Challenge::Workbench, Challenge::Torchbearer, Challenge::Kiln, Challenge::CozyNight,
        Challenge::WraithHunter, Challenge::IronAge, Challenge::Trader, Challenge::Armored, Challenge::Pathfinder,
        Challenge::TreasureHunter, Challenge::Diamond, Challenge::Delver, Challenge::DungeonBreaker, Challenge::Brewer,
        Challenge::Inscriber, Challenge::Daredevil, Challenge::EmberVisitor, Challenge::SkyVisitor, Challenge::RedMoon,
        Challenge::DuskLord, Challenge::Celebration,
    ];

    pub const ALL: [Challenge; 44] = [
        Challenge::FirstLog,
        Challenge::Workbench,
        Challenge::Kiln,
        Challenge::IronAge,
        Challenge::Diamond,
        Challenge::WraithHunter,
        Challenge::CozyNight,
        Challenge::TreasureHunter,
        Challenge::FirstCatch,
        Challenge::Marksman,
        Challenge::Armored,
        Challenge::GoldenFeast,
        Challenge::EmberVisitor,
        Challenge::SkyVisitor,
        Challenge::Wanderer,
        Challenge::Photographer,
        Challenge::Builder,
        Challenge::Trader,
        Challenge::Pathfinder,
        Challenge::FarSight,
        Challenge::Guardian,
        Challenge::Tycoon,
        Challenge::Daredevil,
        Challenge::Demolition,
        Challenge::Delver,
        Challenge::CityLights,
        Challenge::Mayor,
        Challenge::Shareholder,
        Challenge::Brewer,
        Challenge::Engineer,
        Challenge::Inscriber,
        Challenge::BestFriend,
        Challenge::Courier,
        Challenge::Skyline,
        Challenge::Gardener,
        Challenge::Reaper,
        Challenge::Torchbearer,
        Challenge::DuskLord,
        Challenge::RedMoon,
        Challenge::DungeonBreaker,
        Challenge::Celebration,
        Challenge::Architect,
        Challenge::Commuter,
        Challenge::GreatMayor,
    ];

    pub const fn bit(self) -> u64 {
        1 << (self as u8)
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Challenge::FirstLog => "🌲",
            Challenge::Workbench => "🔨",
            Challenge::Kiln => "🔥",
            Challenge::IronAge => "⛏",
            Challenge::Diamond => "💎",
            Challenge::WraithHunter => "⚔",
            Challenge::CozyNight => "🌙",
            Challenge::TreasureHunter => "🗝",
            Challenge::FirstCatch => "🐟",
            Challenge::Marksman => "🎯",
            Challenge::Armored => "🛡",
            Challenge::GoldenFeast => "🍎",
            Challenge::EmberVisitor => "🌋",
            Challenge::SkyVisitor => "☁",
            Challenge::Wanderer => "🗺",
            Challenge::Photographer => "📷",
            Challenge::Builder => "🏠",
            Challenge::Trader => "💰",
            Challenge::Pathfinder => "📍",
            Challenge::FarSight => "🔭",
            Challenge::Guardian => "🛡",
            Challenge::Tycoon => "💰",
            Challenge::Daredevil => "🎈",
            Challenge::Demolition => "💥",
            Challenge::Delver => "🕯",
            Challenge::CityLights => "🌆",
            Challenge::Mayor => "🏤",
            Challenge::Shareholder => "📈",
            Challenge::Brewer => "🔬",
            Challenge::Engineer => "💡",
            Challenge::Inscriber => "📜",
            Challenge::BestFriend => "💛",
            Challenge::Courier => "📦",
            Challenge::Skyline => "⭐",
            Challenge::Gardener => "🌸",
            Challenge::Reaper => "🌾",
            Challenge::Torchbearer => "🕯",
            Challenge::DuskLord => "👑",
            Challenge::RedMoon => "🌕",
            Challenge::DungeonBreaker => "💜",
            Challenge::Celebration => "🎆",
            Challenge::Architect => "📐",
            Challenge::Commuter => "🚝",
            Challenge::GreatMayor => "⭐",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Challenge::FirstLog => "첫 통나무",
            Challenge::Workbench => "작업대 장인",
            Challenge::Kiln => "불의 시작",
            Challenge::IronAge => "철기 시대",
            Challenge::Diamond => "반짝이는 발견",
            Challenge::WraithHunter => "어둠 사냥꾼",
            Challenge::CozyNight => "포근한 밤",
            Challenge::TreasureHunter => "보물 사냥꾼",
            Challenge::FirstCatch => "첫 입질",
            Challenge::Marksman => "명사수",
            Challenge::Armored => "단단한 몸",
            Challenge::GoldenFeast => "황금빛 만찬",
            Challenge::EmberVisitor => "불꽃 너머",
            Challenge::SkyVisitor => "구름 위로",
            Challenge::Wanderer => "방랑자",
            Challenge::Photographer => "사진가",
            Challenge::Builder => "건축가",
            Challenge::Trader => "흥정꾼",
            Challenge::Pathfinder => "길잡이",
            Challenge::FarSight => "먼 곳을 보는 눈",
            Challenge::Guardian => "마을 수호자",
            Challenge::Tycoon => "큰손 상인",
            Challenge::Daredevil => "하늘을 나는 꿈",
            Challenge::Demolition => "쾅!",
            Challenge::Delver => "지하 탐험가",
            Challenge::CityLights => "도시의 불빛",
            Challenge::Mayor => "시장님!",
            Challenge::Shareholder => "주주총회",
            Challenge::Brewer => "약초술사",
            Challenge::Engineer => "공명 기술자",
            Challenge::Inscriber => "룬 새김꾼",
            Challenge::BestFriend => "든든한 동료",
            Challenge::Courier => "도시의 배달부",
            Challenge::Skyline => "별과 가장 가까운 곳",
            Challenge::Gardener => "나무 위의 비밀",
            Challenge::Reaper => "황금 들녘",
            Challenge::Torchbearer => "어둠을 밝히는 자",
            Challenge::DuskLord => "어스름을 걷어 낸 자",
            Challenge::RedMoon => "붉은 달의 생존자",
            Challenge::DungeonBreaker => "봉인 해제",
            Challenge::Celebration => "축제의 밤",
            Challenge::Architect => "도면대로",
            Challenge::Commuter => "출퇴근",
            Challenge::GreatMayor => "위대한 시장",
        }
    }

    pub const fn goal(self) -> &'static str {
        match self {
            Challenge::FirstLog => "통나무를 처음으로 캐기",
            Challenge::Workbench => "작업대 만들기",
            Challenge::Kiln => "화덕 만들기",
            Challenge::IronAge => "철 곡괭이 만들기",
            Challenge::Diamond => "금강석 캐기",
            Challenge::WraithHunter => "어스름 망령 물리치기",
            Challenge::CozyNight => "잠자리에서 밤 넘기기",
            Challenge::TreasureHunter => "유적의 보물 상자 열기",
            Challenge::FirstCatch => "낚싯대로 무언가 낚기",
            Challenge::Marksman => "16블록 넘게 떨어진 생물을 화살로 맞히기",
            Challenge::Armored => "갑옷 입기",
            Challenge::GoldenFeast => "황금 사과 먹기",
            Challenge::EmberVisitor => "화산 심연에 발 딛기",
            Challenge::SkyVisitor => "하늘섬에 발 딛기",
            Challenge::Wanderer => "2,000블록 넘게 여행하기",
            Challenge::Photographer => "포토 모드로 사진 찍기",
            Challenge::Builder => "블록 500개 놓기",
            Challenge::Trader => "주민과 거래하기",
            Challenge::Pathfinder => "탐험 나침반이 가리킨 유적에 닿기",
            Challenge::FarSight => "망원경으로 멀리 보기",
            Challenge::Guardian => "밤 습격에서 마을 지켜내기",
            Challenge::Tycoon => "마을 시장에서 10번 사고팔기",
            Challenge::Daredevil => "날개를 달고 30블록 넘게 활공하기",
            Challenge::Demolition => "폭약 통 터뜨리기",
            Challenge::Delver => "지하 보관소의 보물 상자 열기",
            Challenge::CityLights => "도시에 들어가 보기",
            Challenge::Mayor => "도시 선거에서 시장으로 당선되기",
            Challenge::Shareholder => "도시 기업 배당금 받기",
            Challenge::Brewer => "약초 가마솥에서 물약 달이기",
            Challenge::Engineer => "공명 회로로 램프 밝히기",
            Challenge::Inscriber => "각인대에서 도구에 룬 새기기",
            Challenge::BestFriend => "여우를 길들여 동료로 삼기",
            Challenge::Courier => "시청 물류 의뢰로 물자 납품하기",
            Challenge::Skyline => "별빛 전망대 위쪽 전망층의 보물 상자 열기",
            Challenge::Gardener => "햇살 온실의 나무 위 보물 상자 열기",
            Challenge::Reaper => "괭이로 익은 햇곡을 한 번에 6포기 이상 수확하기",
            Challenge::Torchbearer => "횃불 만들기",
            Challenge::DuskLord => "어스름 제단에서 군주를 불러내 물리치기",
            Challenge::RedMoon => "붉은 달이 뜬 밤을 살아서 넘기기",
            Challenge::DungeonBreaker => "지하 보관소의 어스름 핵 부수기",
            Challenge::Celebration => "폭죽 쏘아 올리기",
            Challenge::Architect => "설계 도구로 한 번에 200블록 넘게 짓기",
            Challenge::Commuter => "도시에서 모노레일 타기",
            Challenge::GreatMayor => "시장 업무 목표를 모두 달성하기",
        }
    }
}

/// Unlocked challenges stored as a bit set so old saves load with nothing unlocked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ChallengeBook(pub u64);

impl ChallengeBook {
    pub fn has(self, c: Challenge) -> bool {
        self.0 & c.bit() != 0
    }

    /// Marks `c` done; true only the first time.
    pub fn unlock(&mut self, c: Challenge) -> bool {
        let fresh = !self.has(c);
        self.0 |= c.bit();
        fresh
    }

    pub fn count(self) -> usize {
        Challenge::ALL.iter().filter(|c| self.has(**c)).count()
    }
}

fn roll(seed: u64, salt: u64) -> u64 {
    hash64(seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

fn pos_seed(world_seed: u64, pos: [i32; 3]) -> u64 {
    hash64(
        world_seed
            ^ (pos[0] as i64 as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
            ^ (pos[1] as i64 as u64).wrapping_mul(0xA076_1D64_78BD_642F)
            ^ (pos[2] as i64 as u64).wrapping_mul(0xE703_7ED1_A0B4_28DB),
    )
}

/// Deterministic loot for the treasure chest at `pos`: three common stacks and one rare find.
pub fn treasure_loot(world_seed: u64, pos: [i32; 3], dimension: DimensionId) -> Vec<ItemStack> {
    let seed = pos_seed(world_seed, pos);
    let common: &[(u16, u16, u16)] = match dimension {
        DimensionId::EmberDepths => &[
            (item::COAL, 4, 9), (item::GOLD_INGOT, 2, 4), (item::IRON_INGOT, 2, 4),
            (item::ARROW, 6, 12), (item::COOKED_MEAT, 2, 4), (item::TOKEN, 2, 4),
        ],
        DimensionId::AetherIsles => &[
            (item::GOLD_INGOT, 2, 3), (item::APPLE, 2, 4), (item::TOKEN, 2, 5),
            (item::ARROW, 6, 12), (block_id::GLOW_CRYSTAL, 2, 4), (item::COPPER_INGOT, 3, 5),
        ],
        DimensionId::Overworld => &[
            (item::COAL, 3, 6), (item::IRON_INGOT, 2, 4), (item::COPPER_INGOT, 2, 4),
            (item::ARROW, 4, 10), (item::APPLE, 2, 3), (item::RATION, 1, 3),
            (item::TOKEN, 1, 3), (block_id::AMBER_LANTERN, 2, 3),
        ],
    };
    let rare: &[u16] = match dimension {
        DimensionId::EmberDepths => &[
            item::DIAMOND, item::DIAMOND_SWORD, item::IRON_ARMOR, item::GOLDEN_APPLE, item::RECALL_CHARM,
        ],
        DimensionId::AetherIsles => &[
            item::DIAMOND, item::DIAMOND_ARMOR, item::GOLDEN_APPLE, item::SPYGLASS, item::BUILDER_WAND,
            item::GLIDER, item::DIAMOND_BOOTS,
        ],
        DimensionId::Overworld => &[
            item::DIAMOND, item::BOW, item::IRON_ARMOR, item::EXPLORER_COMPASS, item::SPYGLASS,
            item::BUILDER_WAND, item::GOLDEN_APPLE, item::FISHING_ROD, item::RECALL_CHARM,
            item::IRON_HELMET, item::IRON_LEGGINGS,
        ],
    };
    let mut loot: Vec<ItemStack> = Vec::with_capacity(4);
    let mut salt = 1;
    while loot.len() < 3 && salt < 32 {
        let (id, lo, hi) = common[(roll(seed, salt) % common.len() as u64) as usize];
        salt += 1;
        if loot.iter().any(|s| s.item == id) {
            continue;
        }
        let count = lo + (roll(seed, salt + 100) % u64::from(hi - lo + 1)) as u16;
        loot.push(ItemStack::new(id, count));
    }
    let rare_id = rare[(roll(seed, 777) % rare.len() as u64) as usize];
    loot.push(ItemStack::new(rare_id, if rare_id == item::DIAMOND { 2 } else { 1 }));
    loot
}

/// Bow draw strength (0..1) after holding the button for `charge` seconds.
pub fn bow_power(charge: f32) -> f32 {
    let c = (charge / 0.9).clamp(0.0, 1.0);
    ((c * c + 2.0 * c) / 3.0).clamp(0.0, 1.0)
}

pub const ARROW_GRAVITY: f64 = 20.0;
pub const ARROW_MAX_SPEED: f64 = 46.0;

#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    pub pos: DVec3,
    pub vel: DVec3,
    pub origin: DVec3,
    pub age: f32,
    pub damage: f32,
    /// Lodged in a block: no longer moves and can be picked up.
    pub stuck: bool,
    /// Loosed by a creature: hurts the player instead of creatures.
    pub hostile: bool,
    pub dimension: DimensionId,
}

impl Arrow {
    pub fn fire(eye: DVec3, dir: DVec3, power: f32, dimension: DimensionId) -> Self {
        let speed = ARROW_MAX_SPEED * f64::from(power.max(0.15));
        Self {
            pos: eye + dir * 0.4,
            vel: dir * speed,
            origin: eye,
            age: 0.0,
            damage: 2.0 + 8.0 * power,
            stuck: false,
            hostile: false,
            dimension,
        }
    }

    /// Advances a flying arrow and returns the segment it swept this step.
    pub fn integrate(&mut self, dt: f64) -> (DVec3, DVec3, f64) {
        self.age += dt as f32;
        if self.stuck {
            return (self.pos, self.vel, 0.0);
        }
        let start = self.pos;
        self.vel.y -= ARROW_GRAVITY * dt;
        self.vel = self.vel * (1.0 - 0.05 * dt);
        let len = self.vel.length() * dt;
        self.pos = self.pos + self.vel * dt;
        (start, self.vel, len)
    }
}

/// A cast fishing line: the float bobs on the water until something bites.
#[derive(Clone, Copy, Debug)]
pub struct FishingLine {
    pub bobber: DVec3,
    pub elapsed: f32,
    pub bite_at: f32,
    pub seed: u64,
}

pub const BITE_WINDOW: f32 = 1.3;

impl FishingLine {
    pub fn cast(bobber: DVec3, seed: u64) -> Self {
        let mut line = Self { bobber, elapsed: 0.0, bite_at: 0.0, seed };
        line.bite_at = line.next_wait();
        line
    }

    fn next_wait(&mut self) -> f32 {
        self.seed = hash64(self.seed.wrapping_add(0x51));
        self.elapsed + 3.0 + (self.seed % 1000) as f32 / 1000.0 * 6.0
    }

    /// Advances time; returns true on the frame a fish bites.
    pub fn update(&mut self, dt: f32) -> bool {
        let before = self.elapsed;
        self.elapsed += dt;
        if self.elapsed > self.bite_at + BITE_WINDOW {
            self.bite_at = self.next_wait();
            return false;
        }
        before < self.bite_at && self.elapsed >= self.bite_at
    }

    pub fn biting(&self) -> bool {
        self.elapsed >= self.bite_at && self.elapsed <= self.bite_at + BITE_WINDOW
    }

    /// The float's position including its bob or dip.
    pub fn float_position(&self) -> DVec3 {
        let dip = if self.biting() { -0.22 } else { (self.elapsed * 2.4).sin() as f64 * 0.035 };
        DVec3::new(self.bobber.x, self.bobber.y + dip, self.bobber.z)
    }

    /// What comes out of the water when reeled in during a bite.
    pub fn catch(&self) -> ItemStack {
        match hash64(self.seed ^ 0xF15) % 100 {
            0..=77 => ItemStack::new(item::RAW_FISH, 1),
            78..=85 => ItemStack::new(item::TOKEN, 1),
            86..=91 => ItemStack::new(item::IRON_INGOT, 1),
            92..=96 => ItemStack::new(item::GOLD_INGOT, 1),
            97..=98 => ItemStack::new(item::APPLE, 1),
            _ => ItemStack::new(item::GOLDEN_APPLE, 1),
        }
    }
}
