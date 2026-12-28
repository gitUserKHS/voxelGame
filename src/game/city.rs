//! City simulation: industry, companies, residents, government and defense.
//!
//! The city is the 21×21 metropolis of a City world (see `world::metro`). Companies occupy factory, power,
//! lab, shop and office lots; residents live in apartments, take jobs, eat, shop, pay
//! rent and taxes, and move in or out depending on jobs, housing and mood. Prices follow
//! stock levels on the city exchange. Profitable companies expand (the building is torn
//! down and rebuilt taller), failing ones go bankrupt (their lot is cleared), and
//! developers build on empty lots whatever the city lacks most. A mayor elected every
//! week sets the tax rate and budget for defense, welfare, infrastructure and research.
//! Prosperous cities attract night raids that the garrison (and the player) must stop.
//!
//! Each resident stands for a household of several people (see `PEOPLE_PER_RESIDENT`).

use crate::game::economy::{hour_of_day, PLAYER_SELL_RATE};
use crate::game::items::{item, Inventory, ItemId, ItemStack};
use crate::world::block::block_id;
use crate::world::city::{city_name, LotKind, LotState};
use crate::world::metro::{height, initial_lots, lot_grid, CITY_HALL_LOT, LOT_COUNT, MAX_BUILDING_HEIGHT};
use crate::world::terrain::hash64;
use serde::{Deserialize, Serialize};

pub const CITY_GOODS: usize = 6;
pub const MAX_RESIDENTS: usize = 1100;
pub const PEOPLE_PER_RESIDENT: u32 = 200;
/// Households an economy of scale 1 serves; flows and budgets grow in proportion.
const BASE_HOUSEHOLDS: f32 = 130.0;
pub const PARTY_COUNT: usize = 4;
const HISTORY_DAYS: usize = 14;
/// Days between elections.
pub const TERM_DAYS: i64 = 7;
/// Hours a freshly discovered city simulates up front.
const WARM_UP_HOURS: i64 = 72;
const MAX_CATCH_UP_HOURS: i64 = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CityGood {
    Food = 0,
    Power = 1,
    Steel = 2,
    Concrete = 3,
    Chips = 4,
    Robots = 5,
}

impl CityGood {
    pub const ALL: [CityGood; CITY_GOODS] =
        [CityGood::Food, CityGood::Power, CityGood::Steel, CityGood::Concrete, CityGood::Chips, CityGood::Robots];

    pub const fn item(self) -> ItemId {
        match self {
            CityGood::Food => item::RATION,
            CityGood::Power => item::BATTERY,
            CityGood::Steel => item::STEEL_PLATE,
            CityGood::Concrete => block_id::CONCRETE,
            CityGood::Chips => item::MICROCHIP,
            CityGood::Robots => item::ROBOT_CORE,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            CityGood::Food => "식료품",
            CityGood::Power => "전력",
            CityGood::Steel => "강재",
            CityGood::Concrete => "콘크리트",
            CityGood::Chips => "반도체",
            CityGood::Robots => "로봇",
        }
    }

    pub const fn base_price(self) -> f32 {
        match self {
            CityGood::Food => 0.8,
            CityGood::Power => 0.5,
            CityGood::Steel => 1.2,
            CityGood::Concrete => 0.4,
            CityGood::Chips => 3.0,
            CityGood::Robots => 9.0,
        }
    }

    pub const fn target_stock(self) -> f32 {
        match self {
            CityGood::Food => 60.0,
            CityGood::Power => 60.0,
            CityGood::Steel => 30.0,
            CityGood::Concrete => 50.0,
            CityGood::Chips => 16.0,
            CityGood::Robots => 4.0,
        }
    }
}

/// Industry a company works in; follows from its lot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FirmKind {
    Utility,
    Steelworks,
    CementWorks,
    Electronics,
    Retail,
    Services,
}

impl FirmKind {
    pub fn for_lot(state: LotState) -> Option<FirmKind> {
        Some(match state.kind {
            LotKind::PowerPlant => FirmKind::Utility,
            LotKind::Factory => if state.style % 2 == 0 { FirmKind::Steelworks } else { FirmKind::CementWorks },
            LotKind::TechLab => FirmKind::Electronics,
            LotKind::Shop => FirmKind::Retail,
            LotKind::Office => FirmKind::Services,
            _ => return None,
        })
    }

    pub const fn label(self) -> &'static str {
        match self {
            FirmKind::Utility => "에너지",
            FirmKind::Steelworks => "제철",
            FirmKind::CementWorks => "시멘트",
            FirmKind::Electronics => "반도체·로봇",
            FirmKind::Retail => "소매·외식",
            FirmKind::Services => "금융·IT 서비스",
        }
    }

    /// Broad sector for the city overview.
    pub const fn sector(self) -> &'static str {
        match self {
            FirmKind::Utility => "에너지",
            FirmKind::Steelworks | FirmKind::CementWorks => "제조업",
            FirmKind::Electronics => "4차 산업",
            FirmKind::Retail | FirmKind::Services => "서비스업",
        }
    }

    const fn name_suffix(self) -> &'static str {
        match self {
            FirmKind::Utility => "에너지",
            FirmKind::Steelworks => "제철",
            FirmKind::CementWorks => "건자재",
            FirmKind::Electronics => "테크",
            FirmKind::Retail => "상회",
            FirmKind::Services => "파트너스",
        }
    }

    /// Jobs per building level before automation.
    const fn jobs_per_level(self) -> f32 {
        match self {
            FirmKind::Utility => 2.0,
            FirmKind::Steelworks => 3.0,
            FirmKind::CementWorks => 2.5,
            FirmKind::Electronics => 2.5,
            FirmKind::Retail => 2.5,
            FirmKind::Services => 3.0,
        }
    }

    /// Inputs and outputs per worker-hour.
    const fn recipe(self) -> (&'static [(CityGood, f32)], &'static [(CityGood, f32)]) {
        match self {
            FirmKind::Utility => (&[], &[(CityGood::Power, 2.4)]),
            FirmKind::Steelworks => (&[(CityGood::Power, 0.5)], &[(CityGood::Steel, 0.9)]),
            FirmKind::CementWorks => (&[(CityGood::Power, 0.3)], &[(CityGood::Concrete, 1.6)]),
            FirmKind::Electronics => (&[(CityGood::Power, 0.6), (CityGood::Steel, 0.15)], &[(CityGood::Chips, 0.45)]),
            FirmKind::Retail => (&[(CityGood::Power, 0.2)], &[(CityGood::Food, 1.6)]),
            FirmKind::Services => (&[(CityGood::Power, 0.25)], &[]),
        }
    }

    const fn automatable(self) -> bool {
        matches!(self, FirmKind::Steelworks | FirmKind::CementWorks | FirmKind::Electronics)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Firm {
    pub name: String,
    pub lot: u16,
    pub kind: FirmKind,
    pub capital: f32,
    pub wage: f32,
    /// Share of work done by robots (0..0.8): more output, fewer jobs.
    pub automation: f32,
    pub profit_today: f32,
    pub last_profit: f32,
    pub loss_days: u8,
    pub player_shares: u32,
    pub founded: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Resident {
    pub name: String,
    pub home: u16,
    pub employer: Option<u16>,
    pub coins: f32,
    pub satiety: f32,
    pub happiness: f32,
    /// Education and experience (0..1); raises productivity.
    pub skill: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CityActivity {
    Working,
    Shopping,
    Resting,
    Sleeping,
}

impl CityActivity {
    pub const fn label(self) -> &'static str {
        match self {
            CityActivity::Working => "출근 중",
            CityActivity::Shopping => "장보는 중",
            CityActivity::Resting => "공원 산책",
            CityActivity::Sleeping => "집에서 휴식",
        }
    }
}

pub struct Party {
    pub name: &'static str,
    pub icon: &'static str,
    pub tax: f32,
    /// Defense, welfare, infrastructure, research.
    pub budget: [f32; 4],
    pub pledge: &'static str,
}

pub const PARTIES: [Party; PARTY_COUNT] = [
    Party { name: "성장연합", icon: "📈", tax: 0.10, budget: [0.20, 0.10, 0.40, 0.30], pledge: "감세와 개발로 일자리를!" },
    Party { name: "시민복지당", icon: "💛", tax: 0.22, budget: [0.15, 0.45, 0.25, 0.15], pledge: "누구도 굶지 않는 도시" },
    Party { name: "안전수호당", icon: "🛡", tax: 0.16, budget: [0.50, 0.15, 0.20, 0.15], pledge: "강한 방위군, 안전한 밤" },
    Party { name: "미래과학당", icon: "🔬", tax: 0.18, budget: [0.15, 0.15, 0.25, 0.45], pledge: "연구와 자동화로 도약" },
];
pub const BUDGET_LABELS: [&str; 4] = ["국방", "복지", "인프라", "연구"];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Government {
    pub treasury: f32,
    pub tax_rate: f32,
    pub budget: [f32; 4],
    pub mayor: String,
    /// Ruling party index, or `PARTY_COUNT` when the player is mayor.
    pub party: u8,
    pub approval: f32,
    pub next_election: i64,
    pub player_mayor: bool,
    pub player_candidate: bool,
    /// Vote shares of the last election: four parties, then the player.
    pub last_results: Vec<f32>,
    pub party_bonus: [f32; PARTY_COUNT],
    pub research: f32,
    pub infrastructure: f32,
    pub terms: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Defense {
    /// Training and equipment of the garrison.
    pub equipment: f32,
    pub threat: f32,
    pub last_raid_day: Option<i64>,
    pub repelled: u32,
    pub lost: u32,
    /// Strength of a raid in progress.
    pub pending_raid: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Construction {
    pub target: LotState,
    pub total_hours: f32,
    pub hours_left: f32,
    /// Coins set aside for materials and labor.
    pub budget: f32,
    pub stalled: bool,
    #[serde(default)]
    pub by_player: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CityLot {
    pub state: LotState,
    pub construction: Option<Construction>,
    /// What currently stands in the world (written by the runtime builder).
    pub visual: LotState,
    /// Layers of `visual` built so far above the street.
    pub visual_height: i32,
    #[serde(default)]
    pub scaffold: i32,
    #[serde(default)]
    pub low_occupancy_days: u8,
    /// Let the mayor choose a replacement before private developers move in.
    #[serde(default)]
    pub reserved_until: i64,
}

impl CityLot {
    fn generated(s: LotState) -> Self {
        Self { state: s, construction: None, visual: s, visual_height: height(s), scaffold: 0, low_occupancy_days: 0, reserved_until: i64::MIN }
    }

    /// What the builder should show: the target under construction (partly built) or
    /// the finished state.
    pub fn desired_visual(&self) -> (LotState, i32) {
        match &self.construction {
            Some(c) => {
                let done = 1.0 - (c.hours_left / c.total_hours.max(1.0)).clamp(0.0, 1.0);
                (c.target, (done * height(c.target) as f32).floor() as i32)
            }
            None => (self.state, height(self.state)),
        }
    }

    pub fn housing_capacity(&self) -> usize {
        if self.state.kind == LotKind::Housing && self.construction.is_none() {
            [3, 5, 8, 12][usize::from(self.state.level.clamp(1, 4)) - 1]
        } else {
            0
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct DayStats {
    pub day: i64,
    pub population: u32,
    pub gdp: f32,
    pub unemployment: f32,
    pub approval: f32,
    pub treasury: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CityTone {
    Info,
    Good,
    Bad,
    Politics,
}

#[derive(Clone, Debug)]
pub struct CityEvent {
    pub text: String,
    pub tone: CityTone,
}

fn ev(tone: CityTone, text: String) -> CityEvent {
    CityEvent { text, tone }
}

/// Outside buyers fund a daily local project and up to three supply runs.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Freight {
    pub orders: Vec<Delivery>,
    pub delivered: u32,
    pub shipped: f32,
    pub income: f32,
    pub imports: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Delivery {
    pub good: CityGood,
    pub units: u16,
    pub reward: u16,
    pub complete: bool,
}

impl Delivery {
    pub fn can_fill(self, bag: &Inventory, creative: bool) -> bool {
        !self.complete && (creative || bag.can_exchange(&[(self.good.item(), self.units)], ItemStack::new(item::TOKEN, self.reward)))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CityState {
    pub center: [i32; 3],
    #[serde(with = "crate::game::serde_u64")]
    pub seed: u64,
    pub name: String,
    pub lots: Vec<CityLot>,
    pub firms: Vec<Firm>,
    pub residents: Vec<Resident>,
    pub stock: [f32; CITY_GOODS],
    pub prices: [f32; CITY_GOODS],
    pub prev_prices: [f32; CITY_GOODS],
    /// Coins of the city exchange that buys from producers and sells to consumers.
    pub exchange: f32,
    pub gov: Government,
    pub defense: Defense,
    /// Savings that developers invest in new companies and buildings.
    pub private_capital: f32,
    pub last_hour: i64,
    pub gdp_today: f32,
    pub history: Vec<DayStats>,
    pub reputation: f32,
    pub player_dividends: f32,
    #[serde(default)]
    pub founded_names: u32,
    /// Recent headlines for the city hall screen.
    #[serde(default)]
    pub news: Vec<String>,
    #[serde(default)]
    pub freight: Freight,
    /// Mayor milestones already reached.
    #[serde(default)]
    pub milestones: u8,
    /// Buildings the player ordered as mayor or patron.
    #[serde(default)]
    pub orders_placed: u32,
}

/// One step of the mayor's career: progress toward a goal and its grant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Milestone {
    pub title: &'static str,
    pub hint: &'static str,
    pub progress: f32,
    pub goal: f32,
    pub reward: f32,
}

const GIVEN_NAMES: [&str; 48] = [
    "하람", "지안", "서윤", "도현", "예준", "채원", "윤슬", "태오", "하린", "시우", "온유", "라희",
    "주원", "새봄", "이든", "가온", "다인", "로운", "보민", "세아", "은재", "나윤", "하늘", "진우",
    "소이", "건우", "다현", "유나", "준서", "한별", "수아", "이안", "아윤", "재이", "해솔", "규리",
    "여울", "단아", "찬", "슬기", "마루", "초아", "누리", "결", "담", "봄", "율", "빛나",
];
const FIRM_PREFIX: [&str; 16] = [
    "한빛", "새솔", "너울", "다온", "미르", "가람", "별빛", "온새미", "해람", "누리", "푸른숲", "은결", "바른", "늘봄",
    "청운", "든솔",
];

fn unit(seed: u64, salt: u64) -> f32 {
    (hash64(seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)) % 10_000) as f32 / 10_000.0
}

/// 07:00–17:00 work, 17:00–21:00 shops and parks, nights at home.
pub fn resident_activity(hour: i64, r: &Resident) -> CityActivity {
    match hour_of_day(hour) {
        1..=10 if r.employer.is_some() => CityActivity::Working,
        1..=10 => CityActivity::Resting,
        11..=14 => if r.satiety < 0.7 || (hour + i64::from(r.home)) % 2 == 0 { CityActivity::Shopping } else { CityActivity::Resting },
        _ => CityActivity::Sleeping,
    }
}

pub fn job_title(kind: LotKind) -> &'static str {
    match kind {
        LotKind::CityHall => "공무원",
        LotKind::Barracks => "방위군",
        LotKind::Office => "회사원",
        LotKind::Factory => "공장 기술자",
        LotKind::TechLab => "연구원",
        LotKind::Shop => "점원",
        LotKind::PowerPlant => "발전소 기사",
        _ => "구직 중",
    }
}

impl CityState {
    /// The goal the mayor is working on, or `None` once every milestone is done.
    pub fn milestone(&self) -> Option<Milestone> {
        let towers = self.lots.iter().filter(|l| l.state.kind == LotKind::Office && l.state.level >= 4).count() as f32;
        let people = self.population() as f32;
        let (title, hint, progress, goal, reward) = match self.milestones {
            0 => ("첫 삽 뜨기", "도시계획 탭에서 빈 땅에 건물을 지어 봐", self.orders_placed as f32, 1.0, 400.0),
            1 => ("살기 좋은 도시", "공원과 복지 예산으로 행복도를 올려 봐", self.mood() * 100.0, 82.0, 500.0),
            2 => ("물류의 심장", "물류 의뢰 탭에서 납품을 마쳐 봐", self.freight.delivered as f32, 3.0, 600.0),
            3 => ("건설 붐", "시 예산으로 건물을 더 지어 봐", self.orders_placed as f32, 8.0, 800.0),
            4 => ("16만 도시", "주택을 늘리고 일자리를 지켜 봐", people, 160_000.0, 1_000.0),
            5 => ("다시 한 번, 시장님", "매주 열리는 선거에서 이겨 봐", if self.gov.player_mayor { self.gov.terms as f32 } else { 0.0 }, 2.0, 1_200.0),
            6 => ("마천루 숲", "사무 지구를 4단계까지 재건축해 봐", towers, 24.0, 1_500.0),
            7 => ("20만 메트로폴리스", "모든 걸 균형 있게 키워 봐", people, 200_000.0, 3_000.0),
            _ => return None,
        };
        Some(Milestone { title, hint, progress, goal, reward })
    }

    /// Grants the current milestone if its goal is met.
    pub fn claim_milestone(&mut self) -> Option<Milestone> {
        let m = self.milestone().filter(|m| m.progress >= m.goal)?;
        self.milestones += 1;
        self.gov.treasury += m.reward;
        self.reputation = (self.reputation + 5.0).min(100.0);
        self.log_news(&[ev(CityTone::Good, format!("🏆 시장 목표 달성: {}", m.title))]);
        Some(m)
    }

    pub fn new(center: [i32; 3], seed: u64, abs_hour: i64) -> Self {
        let lots: Vec<CityLot> = initial_lots(seed).iter().copied().map(CityLot::generated).collect();
        let mut city = Self {
            center,
            seed,
            name: city_name(seed),
            lots,
            firms: Vec::new(),
            residents: Vec::new(),
            stock: CityGood::ALL.map(|g| g.target_stock() * 0.7),
            prices: CityGood::ALL.map(|g| g.base_price()),
            prev_prices: CityGood::ALL.map(|g| g.base_price()),
            exchange: 120.0,
            gov: Government {
                treasury: 60.0,
                tax_rate: PARTIES[0].tax,
                budget: PARTIES[0].budget,
                mayor: String::new(),
                party: (seed % PARTY_COUNT as u64) as u8,
                approval: 0.6,
                next_election: (abs_hour.div_euclid(24) + TERM_DAYS) * 24,
                player_mayor: false,
                player_candidate: false,
                last_results: Vec::new(),
                party_bonus: [0.0; PARTY_COUNT],
                research: 0.0,
                infrastructure: 0.0,
                terms: 0,
            },
            defense: Defense { equipment: 0.5, threat: 2.0, ..Default::default() },
            private_capital: 30.0,
            last_hour: abs_hour,
            gdp_today: 0.0,
            history: Vec::new(),
            reputation: 0.0,
            player_dividends: 0.0,
            founded_names: 0,
            news: Vec::new(),
            freight: Freight::default(),
            milestones: 0,
            orders_placed: 0,
        };
        let p = &PARTIES[usize::from(city.gov.party)];
        city.gov.tax_rate = p.tax;
        city.gov.budget = p.budget;
        city.gov.mayor = "플레이어".into();
        city.gov.player_mayor = true;
        city.gov.player_candidate = true;
        city.gov.party = PARTY_COUNT as u8;
        city.reputation = 40.0;
        for i in 0..LOT_COUNT {
            if let Some(kind) = FirmKind::for_lot(city.lots[i].state) {
                city.found_firm(i, kind, 18.0 + 6.0 * f32::from(city.lots[i].state.level), abs_hour);
            }
        }
        let capacity: usize = city.lots.iter().map(CityLot::housing_capacity).sum();
        let start = (capacity * 4 / 5).clamp(10, MAX_RESIDENTS);
        let mut room: Vec<usize> = city.lots.iter().map(CityLot::housing_capacity).collect();
        let homes: Vec<usize> = (0..LOT_COUNT).filter(|&i| room[i] > 0).collect();
        for i in 0..start {
            // Deal households out evenly, filling one flat per building and round.
            let Some(&home) = homes.iter().cycle().skip(i % homes.len()).take(homes.len()).find(|&&h| room[h] > 0) else { break };
            room[home] -= 1;
            city.settle(home, i as u64, 10.0);
        }
        let scale = city.scale();
        city.exchange *= scale;
        city.gov.treasury *= scale;
        city.private_capital *= scale;
        for g in CityGood::ALL {
            city.stock[g as usize] = city.reserve(g) * 0.8;
        }
        city.match_jobs();
        city.update_prices(1.0);
        // The city already existed before the player arrived: give it a few days of history.
        city.last_hour = abs_hour - WARM_UP_HOURS;
        let _ = city.advance_to(abs_hour - WARM_UP_HOURS / 2);
        let _ = city.advance_to(abs_hour);
        city
    }

    fn fresh_name(&self, salt: u64) -> String {
        let pick = |s: u64| GIVEN_NAMES[(hash64(self.seed ^ s) % GIVEN_NAMES.len() as u64) as usize];
        // Family syllable + given name keeps residents distinguishable.
        const FAMILY: [&str; 12] = ["김", "이", "박", "최", "정", "강", "윤", "한", "서", "임", "오", "류"];
        let family = FAMILY[(hash64(self.seed ^ salt ^ 0xFA) % FAMILY.len() as u64) as usize];
        format!("{family}{}", pick(salt))
    }

    fn found_firm(&mut self, lot: usize, kind: FirmKind, capital: f32, hour: i64) {
        self.founded_names += 1;
        let prefix = FIRM_PREFIX[(hash64(self.seed ^ u64::from(self.founded_names) * 31 ^ lot as u64) % FIRM_PREFIX.len() as u64) as usize];
        self.firms.push(Firm {
            name: format!("{prefix} {}", kind.name_suffix()),
            lot: lot as u16,
            kind,
            capital,
            wage: 0.42 + 0.05 * f32::from(self.lots[lot].state.level),
            automation: 0.0,
            profit_today: 0.0,
            last_profit: 0.0,
            loss_days: 0,
            player_shares: 0,
            founded: hour,
        });
    }

    fn add_resident(&mut self, salt: u64, coins: f32) -> bool {
        if self.residents.len() >= MAX_RESIDENTS {
            return false;
        }
        let Some(home) = self.home_with_room() else { return false };
        self.settle(home, salt, coins);
        true
    }

    /// Daily cost of running public services.
    pub fn upkeep(&self) -> f32 {
        let built = self.lots.iter().filter(|l| matches!(l.state.kind, LotKind::Park | LotKind::Barracks | LotKind::Housing)).map(|l| f32::from(l.state.level)).sum::<f32>();
        self.residents.len() as f32 * 1.15 + built * 1.2
    }

    /// Size of the economy relative to a small town.
    pub fn scale(&self) -> f32 {
        (self.residents.len() as f32 / BASE_HOUSEHOLDS).max(1.0)
    }

    fn settle(&mut self, home: usize, salt: u64, coins: f32) {
        let n = (self.residents.len() as u64 + salt * 7).wrapping_add(self.last_hour as u64);
        let mut name = self.fresh_name(n);
        let mut bump = 0;
        while bump < 6 && self.residents.iter().any(|r| r.name == name) {
            bump += 1;
            name = self.fresh_name(n.wrapping_add(bump * 131));
        }
        self.residents.push(Resident {
            name,
            home: home as u16,
            employer: None,
            coins,
            satiety: 0.8,
            happiness: 0.6,
            skill: 0.25 + 0.4 * unit(self.seed, n),
        });
    }

    fn home_with_room(&self) -> Option<usize> {
        let taken = self.tenants();
        (0..LOT_COUNT)
            .map(|i| (i, self.lots[i].housing_capacity() as i32 - i32::from(taken[i])))
            .filter(|&(_, free)| free > 0)
            .max_by_key(|&(i, free)| (free, i))
            .map(|(i, _)| i)
    }

    /// Households living on each lot.
    fn tenants(&self) -> Vec<u16> {
        let mut out = vec![0; LOT_COUNT];
        for r in &self.residents { out[usize::from(r.home)] += 1; }
        out
    }

    /// Workers employed on each lot.
    fn staff(&self) -> Vec<u16> {
        let mut out = vec![0; LOT_COUNT];
        for r in &self.residents {
            if let Some(e) = r.employer { out[usize::from(e)] += 1; }
        }
        out
    }

    pub fn population(&self) -> u32 {
        self.residents.len() as u32 * PEOPLE_PER_RESIDENT
    }

    pub fn housing_capacity(&self) -> usize {
        self.lots.iter().map(CityLot::housing_capacity).sum()
    }

    pub fn unemployment(&self) -> f32 {
        if self.residents.is_empty() {
            return 0.0;
        }
        self.residents.iter().filter(|r| r.employer.is_none()).count() as f32 / self.residents.len() as f32
    }

    pub fn mood(&self) -> f32 {
        if self.residents.is_empty() {
            return 0.0;
        }
        self.residents.iter().map(|r| r.happiness).sum::<f32>() / self.residents.len() as f32
    }

    pub fn gdp(&self) -> f32 {
        self.history.last().map_or(self.gdp_today, |d| d.gdp)
    }

    pub fn prosperity(&self) -> f32 {
        self.gov.treasury.max(0.0) + self.exchange.max(0.0) * 0.3 + self.firms.iter().map(|f| f.capital.max(0.0)).sum::<f32>() * 0.3
    }

    pub fn soldiers(&self) -> usize {
        self.residents.iter().filter(|r| r.employer.is_some_and(|e| self.lots[usize::from(e)].state.kind == LotKind::Barracks)).count()
    }

    pub fn defense_power(&self) -> f32 {
        let barracks_levels: f32 = self.lots.iter().filter(|l| l.state.kind == LotKind::Barracks && l.construction.is_none())
            .map(|l| f32::from(l.state.level)).sum();
        (self.soldiers() as f32 * 1.6 + barracks_levels * 1.5) * (1.0 + self.defense.equipment)
    }

    pub fn firm_at(&self, lot: usize) -> Option<usize> {
        self.firms.iter().position(|f| usize::from(f.lot) == lot)
    }

    /// Jobs a lot offers right now.
    pub fn jobs_at(&self, lot: usize) -> usize {
        let l = &self.lots[lot];
        if l.construction.is_some() {
            return 0;
        }
        let level = f32::from(l.state.level);
        match l.state.kind {
            LotKind::CityHall => 3,
            LotKind::Barracks => (2.0 * level) as usize,
            _ => self.firm_at(lot).map_or(0, |f| {
                let firm = &self.firms[f];
                ((firm.kind.jobs_per_level() * level * (1.0 - 0.45 * firm.automation)).round() as usize).max(1)
            }),
        }
    }

    pub fn employees(&self, lot: usize) -> usize {
        self.residents.iter().filter(|r| r.employer == Some(lot as u16)).count()
    }

    pub fn price(&self, g: CityGood) -> f32 {
        self.prices[g as usize]
    }

    /// Larger cities need a larger buffer between the work and night shifts.
    pub fn reserve(&self, g: CityGood) -> f32 {
        let homes = self.residents.len() as f32;
        let scale = match g {
            CityGood::Food => homes / 34.0,
            CityGood::Power => homes / 32.0,
            _ => homes / 64.0,
        };
        g.target_stock() * scale.max(1.0)
    }

    pub fn project(&self) -> (&'static str, CityGood) {
        let day = self.last_hour.div_euclid(24);
        let projects = [
            ("골목 음식 축제", CityGood::Food), ("야간 조명전", CityGood::Power),
            ("철도 교량 보수", CityGood::Steel), ("강변 산책로 포장", CityGood::Concrete),
            ("연구단지 서버 증설", CityGood::Chips), ("물류 창고 자동화", CityGood::Robots),
        ];
        projects[(self.seed.wrapping_add(day as u64) % projects.len() as u64) as usize]
    }

    pub fn project_goal(&self) -> f32 {
        ([36., 48., 15., 28., 8., 3.][self.project().1 as usize] * self.scale()).round()
    }

    fn open_orders(&mut self) {
        let featured = self.project().1;
        let mut needs = CityGood::ALL;
        let shortage = |g: &CityGood| self.stock[*g as usize] / self.reserve(*g);
        needs.sort_by(|a,b| shortage(a).total_cmp(&shortage(b)));
        let mut orders = Vec::with_capacity(3);
        for good in [featured, CityGood::Food].into_iter().chain(needs) {
            if orders.iter().any(|o: &Delivery| o.good == good) { continue; }
            let units = [5, 3, 6, 12, 3, 1][good as usize];
            let premium = if good == featured { 1.6 } else { 1.25 };
            let reward = (premium * f32::from(units) * self.price(good).clamp(good.base_price(), 2.0 * good.base_price())).ceil() as u16;
            orders.push(Delivery { good, units, reward, complete: false });
            if orders.len() == 3 { break; }
        }
        self.freight = Freight { orders, delivered: self.freight.delivered, ..Default::default() };
    }

    pub fn deliver(&mut self, i: usize, bag: &mut Inventory, creative: bool) -> bool {
        let Some(order) = self.freight.orders.get_mut(i) else { return false };
        if !order.can_fill(bag, creative) { return false; }
        if !creative && !bag.exchange(&[(order.good.item(), order.units)], ItemStack::new(item::TOKEN, order.reward)) {
            return false;
        }
        order.complete = true;
        self.stock[order.good as usize] += f32::from(order.units);
        self.freight.delivered = self.freight.delivered.saturating_add(1);
        self.reputation = (self.reputation + 3.0).min(100.0);
        self.update_prices(0.5);
        true
    }

    // Ship in small batches, leaving an emergency reserve. Payment enters
    // the exchange and the city collects a port fee on each shipment.
    fn ship_project(&mut self, events: &mut Vec<CityEvent>) {
        let (name, g) = self.project();
        let goal = self.project_goal();
        let available = self.stock[g as usize] - self.reserve(g) * 0.2;
        let qty = available.min(goal * 0.125).min(goal - self.freight.shipped);
        if qty <= 0.0 { return; }
        let sale = qty * g.base_price() * 1.65;
        self.stock[g as usize] -= qty;
        self.freight.shipped += qty;
        self.freight.income += sale;
        self.exchange += sale * 0.8;
        self.gov.treasury += sale * 0.2;
        self.gdp_today += sale;
        if self.freight.shipped >= goal {
            self.gov.infrastructure += 2.0;
            events.push(ev(CityTone::Good, format!("{} 물자 출하 완료! 인프라 +2", name)));
        }
    }

    pub fn target_price(&self, g: CityGood) -> f32 {
        let target = self.reserve(g);
        let ratio = target / (self.stock[g as usize].max(0.0) + 0.15 * target);
        g.base_price() * ratio.powf(0.8).clamp(0.35, 4.0)
    }

    fn update_prices(&mut self, blend: f32) {
        for g in CityGood::ALL {
            let i = g as usize;
            self.prices[i] += (self.target_price(g) - self.prices[i]) * blend;
        }
    }

    /// Productivity multiplier shared by all firms.
    fn city_productivity(&self) -> f32 {
        let power_ok = if self.stock[CityGood::Power as usize] < 2.0 { 0.55 } else { 1.0 };
        (1.0 + self.gov.research * 0.04 / self.scale()).min(1.6) * power_ok
    }

    /// Advances the simulation to `abs_hour` (catching up at most two days).
    pub fn advance_to(&mut self, abs_hour: i64) -> Vec<CityEvent> {
        let mut events = Vec::new();
        if abs_hour <= self.last_hour {
            return events;
        }
        let start = (self.last_hour + 1).max(abs_hour - MAX_CATCH_UP_HOURS + 1);
        for h in start..=abs_hour {
            self.last_hour = h;
            self.step_hour(h, &mut events);
        }
        self.log_news(&events);
        events
    }

    pub fn log_news(&mut self, events: &[CityEvent]) {
        for e in events {
            self.news.push(e.text.clone());
        }
        let excess = self.news.len().saturating_sub(12);
        self.news.drain(..excess);
    }

    fn step_hour(&mut self, hour: i64, events: &mut Vec<CityEvent>) {
        let hod = hour_of_day(hour);
        if hod == 0 {
            self.prev_prices = self.prices;
            self.daily(hour, events);
            self.open_orders();
            events.push(ev(CityTone::Info, format!("오늘의 사업 · {} / {} 출하", self.project().0, self.project().1.label())));
        }
        let productivity = self.city_productivity();
        // Residents.
        for i in 0..self.residents.len() {
            let activity = resident_activity(hour, &self.residents[i]);
            self.residents[i].satiety = (self.residents[i].satiety - 1.0 / 26.0).max(0.0);
            match activity {
                CityActivity::Working => self.work_hour(i, productivity),
                CityActivity::Shopping => self.shop_hour(i),
                CityActivity::Resting => {
                    if self.residents[i].satiety < 0.45 {
                        self.shop_hour(i);
                    }
                }
                CityActivity::Sleeping => {
                    let power = CityGood::Power as usize;
                    let cost = self.prices[power] * 0.12;
                    if self.stock[power] >= 0.12 && self.residents[i].coins >= cost {
                        self.stock[power] -= 0.12;
                        self.residents[i].coins -= cost;
                        self.exchange += cost;
                    } else {
                        self.residents[i].happiness = (self.residents[i].happiness - 0.01).max(0.0);
                    }
                }
            }
        }
        self.construction_hour(hour, events);
        if (1..=14).contains(&hod) { self.ship_project(events); }
        self.trade_with_outside();
        self.update_happiness();
        self.update_prices(0.3);
        if hod == 15 {
            self.maybe_raid(hour, events);
        }
        if hod == 21 {
            if let Some(strength) = self.defense.pending_raid {
                // Dawn approaches: the garrison settles the fight alone.
                let won = self.defense_power() >= strength;
                events.push(self.resolve_raid(won, hour));
            }
        }
        self.sanitize();
    }

    fn work_hour(&mut self, i: usize, productivity: f32) {
        let Some(lot) = self.residents[i].employer.map(usize::from) else { return };
        let credit = self.scale();
        let kind = self.lots[lot].state.kind;
        let skill = self.residents[i].skill;
        let effort = (0.6 + 0.4 * self.residents[i].happiness) * (0.7 + 0.6 * skill) * productivity;
        self.residents[i].skill = (self.residents[i].skill + 0.002).min(1.0);
        let pay = |city: &mut Self, wage: f32, from_treasury: bool, firm: Option<usize>| {
            let tax = wage * city.gov.tax_rate;
            if from_treasury {
                city.gov.treasury -= wage;
            } else if let Some(f) = firm {
                city.firms[f].capital -= wage;
                city.firms[f].profit_today -= wage;
            }
            city.gov.treasury += tax;
            city.residents[i].coins += wage - tax;
            city.gdp_today += wage;
        };
        match kind {
            LotKind::CityHall | LotKind::Barracks => {
                if self.gov.treasury > 0.0 {
                    pay(self, 0.55, true, None);
                } else {
                    self.residents[i].happiness = (self.residents[i].happiness - 0.02).max(0.0);
                }
            }
            _ => {
                let Some(f) = self.firm_at(lot) else {
                    self.residents[i].employer = None;
                    return;
                };
                let firm_kind = self.firms[f].kind;
                let (inputs, outputs) = firm_kind.recipe();
                let scale = effort * (1.0 + self.firms[f].automation * 1.2);
                let affordable = inputs.iter().all(|&(g, q)| self.stock[g as usize] >= q * scale);
                if affordable {
                    for &(g, q) in inputs {
                        let cost = q * scale * self.prices[g as usize];
                        self.stock[g as usize] -= q * scale;
                        self.firms[f].capital -= cost;
                        self.firms[f].profit_today -= cost;
                        self.exchange += cost;
                    }
                    let mut revenue = 0.0;
                    for &(g, q) in outputs {
                        let amount = q * scale;
                        revenue += amount * self.prices[g as usize];
                        self.stock[g as usize] += amount;
                    }
                    if firm_kind == FirmKind::Retail {
                        // Food is bought from farms outside the city at a wholesale price.
                        let wholesale = 1.6 * scale * 0.3;
                        self.firms[f].capital -= wholesale;
                        self.firms[f].profit_today -= wholesale;
                    }
                    // The exchange runs on credit; deep in debt it pays producers less.
                    let paid = revenue * (1.0 + self.exchange / (400.0 * credit)).clamp(0.5, 1.0);
                    self.exchange -= paid;
                    // Services sell consulting and software to clients outside the city.
                    // Taller headquarters win bigger contracts.
                    let level = f32::from(self.lots[lot].state.level);
                    let exports = if firm_kind == FirmKind::Services { (0.68 + 0.07 * level) * scale } else { 0.0 };
                    self.firms[f].capital += paid + exports;
                    self.firms[f].profit_today += paid + exports;
                    self.gdp_today += paid + exports;
                }
                let wage = self.firms[f].wage;
                pay(self, wage, false, Some(f));
            }
        }
    }

    fn shop_hour(&mut self, i: usize) {
        let food = CityGood::Food as usize;
        if self.residents[i].satiety < 0.75 {
            let cost = self.prices[food];
            if self.stock[food] >= 1.0 && self.residents[i].coins >= cost {
                self.stock[food] -= 1.0;
                self.residents[i].coins -= cost;
                self.exchange += cost;
                self.residents[i].satiety = (self.residents[i].satiety + 0.55).min(1.0);
            } else if self.gov.treasury > 1.0 && self.residents[i].satiety < 0.2 {
                // Food bank run by the welfare budget.
                self.gov.treasury -= 0.6;
                self.residents[i].satiety += 0.35;
            }
        }
        // Spending at shops and cafés keeps the service sector going.
        let spend = (self.residents[i].coins * 0.05).min(0.6);
        if spend > 0.05 {
            let shops: Vec<usize> = self.firms.iter().enumerate()
                .filter(|(_, f)| f.kind == FirmKind::Retail && self.lots[usize::from(f.lot)].construction.is_none())
                .map(|(k, _)| k).collect();
            if !shops.is_empty() {
                let k = shops[(i + self.last_hour.rem_euclid(shops.len() as i64) as usize) % shops.len()];
                self.residents[i].coins -= spend;
                self.residents[i].happiness = (self.residents[i].happiness + 0.01).min(1.0);
                self.firms[k].capital += spend;
                self.firms[k].profit_today += spend;
                self.gdp_today += spend;
            }
        }
    }

    fn trade_with_outside(&mut self) {
        for g in CityGood::ALL {
            let i = g as usize;
            let target = self.reserve(g);
            if self.stock[i] > target * 1.1 {
                // Surplus is exported to the countryside at a small discount.
                let sold = (self.stock[i] - target * 1.1) * 0.15;
                self.stock[i] -= sold;
                self.exchange += sold * self.prices[i] * 0.9;
            } else if self.stock[i] < target * 0.12 && !matches!(g, CityGood::Chips | CityGood::Robots) {
                // Essentials are imported at a premium; the city pays when traders cannot.
                let amount = (target * 0.04).max(1.0);
                let cost = 1.6 * g.base_price() * amount;
                if self.exchange > cost {
                    self.exchange -= cost;
                    self.stock[i] += amount;
                    self.freight.imports += cost;
                } else if self.gov.treasury > cost {
                    self.gov.treasury -= cost;
                    self.stock[i] += amount;
                    self.freight.imports += cost;
                }
            }
        }
    }

    fn update_happiness(&mut self) {
        let parks = self.lots.iter().filter(|l| l.state.kind == LotKind::Park && l.construction.is_none()).count() as f32;
        let park_bonus = (parks * 0.04 / self.scale() + 0.03).min(0.12);
        let safety = if self.defense.lost > 0 && self.defense.last_raid_day.is_some_and(|d| self.last_hour.div_euclid(24) - d < 3) { -0.1 } else { 0.05 };
        let tax_pain = self.gov.tax_rate * 0.4;
        for r in &mut self.residents {
            let fed = if r.satiety > 0.35 { 0.3 } else { 0.0 };
            let job = if r.employer.is_some() { 0.18 } else { 0.0 };
            let wealth = (r.coins / 40.0).min(0.15);
            let target = (0.22 + fed + job + wealth + park_bonus + safety - tax_pain).clamp(0.0, 1.0);
            r.happiness += (target - r.happiness) * 0.05;
        }
    }

    fn daily(&mut self, hour: i64, events: &mut Vec<CityEvent>) {
        let day = hour.div_euclid(24);
        // Close the books.
        let mut household_dividends = 0.0;
        for f in &mut self.firms {
            f.last_profit = f.profit_today;
            f.profit_today = 0.0;
            if f.last_profit > 0.0 {
                let tax = f.last_profit * self.gov.tax_rate;
                f.capital -= tax;
                self.gov.treasury += tax;
                let dividend = f.last_profit * 0.3;
                f.capital -= dividend;
                let player_part = dividend * f.player_shares as f32 / (f.player_shares as f32 + 100.0);
                self.player_dividends += player_part;
                household_dividends += dividend - player_part;
                f.loss_days = 0;
            } else if f.last_profit < -0.5 {
                f.loss_days = f.loss_days.saturating_add(1);
            }
            // Wages follow profits.
            f.wage = if f.last_profit > 6.0 { (f.wage + 0.02).min(1.2) } else if f.last_profit < 0.0 { (f.wage - 0.02).max(0.3) } else { f.wage };
        }
        self.private_capital += household_dividends * 0.4;
        if !self.residents.is_empty() {
            let share = household_dividends * 0.6 / self.residents.len() as f32;
            for r in &mut self.residents {
                r.coins += share;
            }
        }
        // Rent for public housing; savers invest part of their wealth.
        for r in &mut self.residents {
            let rent = 0.6_f32.min(r.coins.max(0.0));
            r.coins -= rent;
            self.gov.treasury += rent;
            if r.coins > 30.0 {
                let invest = (r.coins - 30.0) * 0.2;
                r.coins -= invest;
                self.private_capital += invest;
            }
        }
        // Transit, schools and street cleaning cost money every day.
        let upkeep = self.upkeep().min(self.gov.treasury.max(0.0) * 0.6);
        self.gov.treasury -= upkeep;
        // Idle fortunes drift abroad instead of piling up.
        let idle = 40.0 * BASE_HOUSEHOLDS;
        if self.private_capital > idle { self.private_capital -= (self.private_capital - idle) * 0.25; }
        self.government_spending(events);
        self.bankruptcies(hour, events);
        self.automation(events);
        self.development(hour, events);
        self.migration(events);
        self.match_jobs();
        // Threat grows with wealth and time; equipment wears out.
        self.defense.equipment *= 0.97;
        let age = (hour - self.history.first().map_or(hour, |d| d.day * 24)) as f32 / 24.0;
        self.defense.threat = 1.5 + self.prosperity() / (120.0 * self.scale()) + (age * 0.15).min(6.0);
        // Approval follows how people feel.
        let target = 0.25 + self.mood() * 0.6 - self.unemployment() * 0.3 + if self.defense.lost > 0 { -0.05 } else { 0.05 };
        self.gov.approval += (target.clamp(0.0, 1.0) - self.gov.approval) * 0.4;
        if hour >= self.gov.next_election {
            self.election(hour, events);
        }
        self.history.push(DayStats {
            day,
            population: self.population(),
            gdp: self.gdp_today,
            unemployment: self.unemployment(),
            approval: self.gov.approval,
            treasury: self.gov.treasury,
        });
        if self.history.len() > HISTORY_DAYS {
            self.history.remove(0);
        }
        self.gdp_today = 0.0;
    }

    fn government_spending(&mut self, _events: &mut Vec<CityEvent>) {
        let spend = (self.gov.treasury * 0.35).clamp(0.0, 220.0 * self.scale());
        if spend <= 0.0 {
            return;
        }
        self.gov.treasury -= spend;
        let b = self.gov.budget;
        self.defense.equipment = (self.defense.equipment + spend * b[0] / (12.0 * self.scale())).min(4.0);
        // Welfare: unemployment benefits first, then the poorest households.
        let mut welfare = spend * b[1];
        let needy: Vec<usize> = (0..self.residents.len())
            .filter(|&i| self.residents[i].employer.is_none() || self.residents[i].coins < 3.0)
            .collect();
        if !needy.is_empty() {
            let each = welfare / needy.len() as f32;
            for i in needy {
                self.residents[i].coins += each;
            }
            welfare = 0.0;
        }
        self.gov.treasury += welfare;
        self.gov.infrastructure += spend * b[2];
        let research = spend * b[3];
        self.gov.research += research / 20.0;
        let skill_gain = research / (600.0 * self.scale());
        for r in &mut self.residents {
            r.skill = (r.skill + skill_gain).min(1.0);
        }
        // Infrastructure money pays contractors (circulates back to households).
        self.private_capital += spend * b[2] * 0.3;
    }

    fn bankruptcies(&mut self, hour: i64, events: &mut Vec<CityEvent>) {
        let mut k = 0;
        while k < self.firms.len() {
            let f = &self.firms[k];
            let young = hour - f.founded < 72;
            if !young && (f.capital < -10.0 || f.loss_days >= 4) {
                let firm = self.firms.remove(k);
                let lot = usize::from(firm.lot);
                for r in &mut self.residents {
                    if r.employer == Some(firm.lot) {
                        r.employer = None;
                        r.happiness = (r.happiness - 0.15).max(0.0);
                    }
                }
                if firm.player_shares > 0 {
                    events.push(ev(CityTone::Bad, format!("📉 투자한 {}이(가) 파산해서 주식이 휴지가 됐어", firm.name)));
                }
                events.push(ev(CityTone::Bad, format!("💸 {}이(가) 파산했어. {} 건물이 철거될 거야", firm.name, self.lots[lot].state.kind.label())));
                self.start_construction(lot, LotState::VACANT, 4.0, 0.0, false);
                continue;
            }
            k += 1;
        }
    }

    fn automation(&mut self, events: &mut Vec<CityEvent>) {
        let robots = CityGood::Robots as usize;
        for f in 0..self.firms.len() {
            let firm = &self.firms[f];
            let level = self.lots[usize::from(firm.lot)].state.level;
            if !firm.kind.automatable() || level < 3 || firm.automation >= 0.8 || self.stock[robots] < 1.0 {
                continue;
            }
            let cost = self.prices[robots] * 1.2;
            if firm.capital > cost * 2.5 && firm.last_profit > 0.0 {
                self.stock[robots] -= 1.0;
                self.exchange += cost;
                let firm = &mut self.firms[f];
                firm.capital -= cost;
                firm.automation = (firm.automation + 0.15).min(0.8);
                events.push(ev(CityTone::Info, format!("🔧 {}이(가) 로봇을 들여 공정을 자동화했어 (자동화 {:.0}%)", firm.name, firm.automation * 100.0)));
            }
        }
    }

    /// Labs at level 3+ assemble robots from chips each morning.
    fn assemble_robots(&mut self) {
        let chips = CityGood::Chips as usize;
        let robots = CityGood::Robots as usize;
        for f in 0..self.firms.len() {
            let lot = usize::from(self.firms[f].lot);
            if self.firms[f].kind == FirmKind::Electronics && self.lots[lot].construction.is_none() && self.lots[lot].state.level >= 3 && self.stock[chips] >= 3.0 {
                self.stock[chips] -= 3.0;
                self.stock[robots] += 1.0;
                let value = self.prices[robots] - 3.0 * self.prices[chips];
                if value > 0.0 && self.exchange > value {
                    self.exchange -= value;
                    self.firms[f].capital += value;
                    self.firms[f].profit_today += value;
                }
            }
        }
    }

    /// Developers and companies decide what to build, expand or tear down.
    fn development(&mut self, hour: i64, events: &mut Vec<CityEvent>) {
        self.assemble_robots();
        let building_now = self.lots.iter().filter(|l| l.construction.as_ref().is_some_and(|c| !c.stalled)).count();
        let mut started = 0;
        let crews = 6 + (self.gov.infrastructure / (60.0 * self.scale())).min(8.0) as usize;
        // Expansion of profitable companies (the old building is replaced by a taller one),
        // at most two per day so the city is never mostly scaffolding.
        let mut order: Vec<usize> = (0..self.firms.len()).collect();
        order.sort_by(|&a, &b| self.firms[b].capital.total_cmp(&self.firms[a].capital));
        for f in order {
            if building_now + started >= crews || started >= 2 {
                break;
            }
            let lot = usize::from(self.firms[f].lot);
            let state = self.lots[lot].state;
            let need = 40.0 * f32::from(state.level + 1);
            let firm = &self.firms[f];
            if state.level < state.kind.max_level() && self.lots[lot].construction.is_none()
                && firm.capital > need && firm.last_profit > 3.0
            {
                let budget = need * 0.55;
                self.firms[f].capital -= budget;
                let target = LotState::new(state.kind, state.level + 1, hash64(self.seed ^ hour as u64 ^ lot as u64) as u32);
                events.push(ev(CityTone::Good, format!("🔨 {}이(가) 사옥을 {}단계로 재건축하기 시작했어", self.firms[f].name, target.level)));
                self.start_construction(lot, target, 10.0 + 6.0 * f32::from(target.level), budget, false);
                // Keep the company's kind across a rebuild (style may flip factory type).
                if let (Some(old), Some(new)) = (FirmKind::for_lot(state), FirmKind::for_lot(target)) {
                    if old != new {
                        let t = &mut self.lots[lot].construction.as_mut().unwrap().target;
                        t.style ^= 1;
                    }
                }
                started += 1;
            }
        }
        // Housing pressure: grow apartments or shrink empty ones.
        let capacity = self.housing_capacity();
        let occupancy = if capacity == 0 { 1.0 } else { self.residents.len() as f32 / capacity as f32 };
        if occupancy > 0.85 && building_now + started < crews && capacity < MAX_RESIDENTS {
            let candidate = (0..LOT_COUNT)
                .filter(|&i| self.lots[i].state.kind == LotKind::Housing && self.lots[i].state.level < 4 && self.lots[i].construction.is_none())
                .min_by_key(|&i| self.lots[i].state.level)
                .or_else(|| (0..LOT_COUNT).find(|&i| self.lots[i].state.kind == LotKind::Vacant && self.lots[i].construction.is_none() && self.lots[i].reserved_until <= hour));
            if let Some(i) = candidate {
                let funds = if self.gov.treasury > 25.0 { &mut self.gov.treasury } else { &mut self.private_capital };
                if *funds > 15.0 {
                    *funds -= 15.0;
                    let level = if self.lots[i].state.kind == LotKind::Housing { self.lots[i].state.level + 1 } else { 1 };
                    let target = LotState::new(LotKind::Housing, level, hash64(self.seed ^ hour as u64 ^ 77) as u32);
                    events.push(ev(CityTone::Good, format!("🏠 집이 모자라 {}단계 아파트 공사를 시작했어", level)));
                    self.start_construction(i, target, 8.0 + 6.0 * f32::from(level), 15.0, false);
                    started += 1;
                }
            }
        }
        let tenants = self.tenants();
        for i in 0..LOT_COUNT {
            let here = usize::from(tenants[i]);
            let lot = &mut self.lots[i];
            if lot.state.kind != LotKind::Housing || lot.construction.is_some() {
                lot.low_occupancy_days = 0;
                continue;
            }
            if here * 3 < lot.housing_capacity() && lot.state.level > 1 && occupancy < 0.6 {
                lot.low_occupancy_days = lot.low_occupancy_days.saturating_add(1);
            } else {
                lot.low_occupancy_days = 0;
            }
            if lot.low_occupancy_days >= 4 && building_now + started < crews {
                let target = LotState::new(LotKind::Housing, lot.state.level - 1, lot.state.style.wrapping_add(1));
                events.push(ev(CityTone::Info, format!("🔨 빈집이 많은 아파트를 {}단계로 낮춰 재건축해", target.level)));
                // Move the few tenants elsewhere first.
                for r in &mut self.residents {
                    if usize::from(r.home) == i {
                        r.home = CITY_HALL_LOT as u16;
                    }
                }
                self.start_construction(i, target, 10.0, 6.0, false);
                self.rehome();
                started += 1;
            }
        }
        // A rich city hall builds parks and public housing on its own.
        if self.gov.treasury > 180.0 * self.scale() && building_now + started < crews {
            if let Some(i) = (0..LOT_COUNT).find(|&i| self.lots[i].state.kind == LotKind::Vacant && self.lots[i].construction.is_none() && self.lots[i].reserved_until <= hour) {
                let kind = if self.mood() < 0.6 { LotKind::Park } else { LotKind::Housing };
                self.gov.treasury -= 30.0;
                let target = LotState::new(kind, 1, hash64(self.seed ^ hour as u64 ^ 0xC0) as u32);
                events.push(ev(CityTone::Good, format!("🏤 시청 예산으로 {}{} 공사를 시작했어", kind.icon(), kind.label())));
                self.start_construction(i, target, 12.0, 30.0, false);
                started += 1;
            }
        }
        // Investors top up companies that are short of cash but not losing money badly.
        for f in 0..self.firms.len() {
            if self.private_capital > 15.0 && self.firms[f].capital < 6.0 && self.firms[f].last_profit > -3.0 {
                self.private_capital -= 10.0;
                self.firms[f].capital += 10.0;
            }
        }
        // Developers fill empty lots with what the city needs most.
        let vacant: Vec<usize> = (0..LOT_COUNT).filter(|&i| self.lots[i].state.kind == LotKind::Vacant && self.lots[i].construction.is_none() && self.lots[i].reserved_until <= hour).collect();
        for i in vacant {
            if building_now + started >= crews || self.private_capital <= 20.0 {
                break;
            }
            {
                let kind = self.most_needed();
                let budget = 20.0;
                self.private_capital -= budget;
                let target = LotState::new(kind, 1, hash64(self.seed ^ hour as u64 ^ i as u64) as u32);
                events.push(ev(CityTone::Good, format!("🔨 빈 땅에 {}{} 건설이 시작됐어", kind.icon(), kind.label())));
                self.start_construction(i, target, 14.0, budget, false);
                started += 1;
            }
        }
    }

    /// The lot kind the city lacks most right now.
    pub fn most_needed(&self) -> LotKind {
        // Counts are per small-town share so the balance holds at any size.
        let share = self.scale();
        let count = |k: LotKind| self.lots.iter().filter(|l| l.state.kind == k || l.construction.as_ref().is_some_and(|c| c.target.kind == k)).count() as f32 / share;
        let price_ratio = |g: CityGood| (self.prices[g as usize] / g.base_price()).min(4.0);
        let mut scores = [
            (LotKind::PowerPlant, price_ratio(CityGood::Power).min(2.5) * 1.2 - count(LotKind::PowerPlant) * 0.9),
            (LotKind::Factory, (price_ratio(CityGood::Steel) + price_ratio(CityGood::Concrete)) * 0.6 - count(LotKind::Factory) * 0.15),
            (LotKind::TechLab, price_ratio(CityGood::Chips) * 0.9 - count(LotKind::TechLab) * 0.2),
            (LotKind::Shop, price_ratio(CityGood::Food) * 1.1 - count(LotKind::Shop) * 0.2),
            (LotKind::Office, 0.6 + self.unemployment() * 4.0 - count(LotKind::Office) * 0.15),
            (LotKind::Park, 0.9 - self.mood() - count(LotKind::Park) * 0.3),
            (LotKind::Housing, (self.residents.len() as f32 / self.housing_capacity().max(1) as f32) * 1.2 - 0.1),
        ];
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        scores[0].0
    }

    fn start_construction(&mut self, lot: usize, target: LotState, hours: f32, budget: f32, by_player: bool) {
        // Stop business while the site is rebuilt; workers look for other jobs.
        for r in &mut self.residents {
            if r.employer == Some(lot as u16) {
                r.employer = None;
            }
        }
        self.lots[lot].construction = Some(Construction {
            target,
            total_hours: hours,
            hours_left: hours,
            budget,
            stalled: false,
            by_player,
        });
    }

    fn construction_hour(&mut self, hour: i64, events: &mut Vec<CityEvent>) {
        let speed = 1.0 + (self.gov.infrastructure / 200.0).min(1.0);
        for i in 0..LOT_COUNT {
            let Some(c) = self.lots[i].construction.as_ref() else { continue };
            let demolition = c.target.kind == LotKind::Vacant;
            let per_hour = height(c.target) as f32 * speed.min(c.hours_left) / c.total_hours.max(1.0);
            let steel_need = if demolition { 0.0 } else { 0.12 * per_hour };
            let concrete_need = if demolition { 0.0 } else { 0.3 * per_hour };
            let (steel, concrete) = (CityGood::Steel as usize, CityGood::Concrete as usize);
            let have = self.stock[steel] >= steel_need && self.stock[concrete] >= concrete_need;
            let c = self.lots[i].construction.as_mut().unwrap();
            if !have {
                if !c.stalled {
                    c.stalled = true;
                    events.push(ev(CityTone::Bad, "🚧 자재(강재·콘크리트)가 모자라 공사가 멈췄어".into()));
                }
                continue;
            }
            c.stalled = false;
            let cost = steel_need * self.prices[steel] + concrete_need * self.prices[concrete];
            self.stock[steel] -= steel_need;
            self.stock[concrete] -= concrete_need;
            let paid = cost.min(c.budget.max(0.0));
            c.budget -= paid;
            self.exchange += paid;
            // Builders' wages go to the unemployed.
            let labor = (c.budget * 0.08).min(3.0);
            c.budget -= labor;
            c.hours_left -= speed;
            let done = c.hours_left <= 0.0;
            let leftover = c.budget.max(0.0);
            let by_player = c.by_player;
            if let Some(r) = self.residents.iter_mut().find(|r| r.employer.is_none()) {
                r.coins += labor;
            }
            if done {
                let target = c.target;
                self.lots[i].construction = None;
                self.lots[i].state = target;
                self.lots[i].reserved_until = if by_player && target.kind == LotKind::Vacant { hour + 48 } else { i64::MIN };
                self.gdp_today += 4.0;
                if let Some(kind) = FirmKind::for_lot(target) {
                    if let Some(f) = self.firm_at(i) {
                        self.firms[f].capital += leftover;
                        self.firms[f].kind = kind;
                    } else {
                        self.found_firm(i, kind, 12.0 + leftover, hour);
                        let name = self.firms.last().unwrap().name.clone();
                        events.push(ev(CityTone::Good, format!("🎉 {}이(가) {}에서 문을 열었어", name, target.kind.label())));
                    }
                } else {
                    // Lots without companies drop any firm that stood there.
                    self.firms.retain(|f| usize::from(f.lot) != i);
                    self.private_capital += leftover;
                    if target.kind != LotKind::Vacant {
                        events.push(ev(CityTone::Good, format!("✅ {}{} 공사가 끝났어", target.kind.icon(), target.kind.label())));
                    }
                }
                if by_player {
                    self.reputation = (self.reputation + 5.0).min(100.0);
                }
            }
        }
    }

    fn migration(&mut self, events: &mut Vec<CityEvent>) {
        let unemployment = self.unemployment();
        let mood = self.mood();
        let room = self.housing_capacity() > self.residents.len();
        let staff = self.staff();
        let open_jobs: usize = (0..LOT_COUNT).map(|l| self.jobs_at(l).saturating_sub(usize::from(staff[l]))).sum();
        if room && mood > 0.42 && (unemployment < 0.12 || open_jobs > 0 && unemployment < 0.25) {
            let arrivals = (1.0 + self.scale() * if open_jobs > 3 && mood > 0.6 { 2.0 } else { 0.8 }) as usize;
            let mut n = 0;
            for k in 0..arrivals {
                if self.add_resident(k as u64 + 17, 6.0) {
                    n += 1;
                }
            }
            if n > 0 {
                events.push(ev(CityTone::Info, format!("🏠 새 가구 {n}곳이 이사 왔어 (인구 {}명)", self.population())));
            }
        } else if (mood < 0.3 || unemployment > 0.35) && self.residents.len() > 6 {
            let leaver = (0..self.residents.len()).min_by(|&a, &b| self.residents[a].happiness.total_cmp(&self.residents[b].happiness)).unwrap();
            let r = self.residents.remove(leaver);
            events.push(ev(CityTone::Bad, format!("🚚 {} 님 가족이 살기 힘들다며 도시를 떠났어", r.name)));
        }
    }

    fn rehome(&mut self) {
        let mut taken = self.tenants();
        for i in 0..self.residents.len() {
            let home = usize::from(self.residents[i].home);
            if usize::from(taken[home]) > self.lots[home].housing_capacity() {
                if let Some(h) = self.home_with_room() {
                    taken[home] -= 1;
                    taken[h] += 1;
                    self.residents[i].home = h as u16;
                }
            }
        }
    }

    /// Unemployed residents fill open jobs; overstaffed employers let people go.
    pub fn match_jobs(&mut self) {
        self.rehome();
        let jobs: Vec<usize> = (0..LOT_COUNT).map(|l| self.jobs_at(l)).collect();
        let mut staff = vec![0; LOT_COUNT];
        for r in &mut self.residents {
            let Some(e) = r.employer.map(usize::from) else { continue };
            if staff[e] < jobs[e] { staff[e] += 1; } else { r.employer = None; }
        }
        // Prioritize essential utilities, then fill the best-paying openings.
        let mut openings: Vec<(usize, f32)> = (0..LOT_COUNT)
            .filter(|&l| jobs[l] > staff[l])
            .map(|l| (l, self.firm_at(l).map_or(1.0, |f| self.firms[f].wage)))
            .collect();
        openings.sort_by(|a, b| b.1.total_cmp(&a.1));
        // Reserve a small shift per essential industry before specialized
        // employers can hire the entire population away from food and power.
        for kind in [FirmKind::Utility, FirmKind::Retail, FirmKind::Steelworks, FirmKind::CementWorks] {
            let mut need = if matches!(kind, FirmKind::Utility | FirmKind::Retail) { self.residents.len().div_ceil(12) } else { 2 * self.scale() as usize };
            for f in self.firms.iter().filter(|f| f.kind == kind) {
                need = need.saturating_sub(self.employees(usize::from(f.lot)));
            }
            for &(lot, _) in &openings {
                if need == 0 { break; }
                if self.firm_at(lot).is_none_or(|i| self.firms[i].kind != kind) { continue; }
                let free = self.jobs_at(lot).saturating_sub(self.employees(lot));
                for r in self.residents.iter_mut().filter(|r| r.employer.is_none()).take(free.min(need)) {
                    r.employer = Some(lot as u16);
                    need -= 1;
                }
            }
        }
        for (lot, _) in openings {
            let mut free = self.jobs_at(lot) - self.employees(lot);
            let kind = self.lots[lot].state.kind;
            let mut seekers: Vec<usize> = (0..self.residents.len()).filter(|&i| self.residents[i].employer.is_none()).collect();
            // Labs and offices hire the most skilled first.
            if matches!(kind, LotKind::TechLab | LotKind::Office) {
                seekers.sort_by(|&a, &b| self.residents[b].skill.total_cmp(&self.residents[a].skill));
            }
            for i in seekers {
                if free == 0 {
                    break;
                }
                self.residents[i].employer = Some(lot as u16);
                free -= 1;
            }
        }
    }

    fn election(&mut self, hour: i64, events: &mut Vec<CityEvent>) {
        let mut votes = [0.0_f32; PARTY_COUNT + 1];
        let recent_loss = self.defense.lost > 0 && self.defense.last_raid_day.is_some_and(|d| hour / 24 - d < 4);
        for (i, r) in self.residents.iter().enumerate() {
            let employed_in = r.employer.map(|e| self.lots[usize::from(e)].state.kind);
            let mut u = [0.0_f32; PARTY_COUNT + 1];
            u[0] = 0.3 + if r.coins > 20.0 { 0.5 } else { 0.0 } + if employed_in == Some(LotKind::Factory) { 0.2 } else { 0.0 };
            u[1] = 0.3 + if r.employer.is_none() { 0.8 } else { 0.0 } + if r.coins < 5.0 { 0.4 } else { 0.0 };
            u[2] = 0.25 + if recent_loss { 0.9 } else { 0.0 } + (self.defense.threat / 25.0).min(0.4) + if employed_in == Some(LotKind::Barracks) { 0.4 } else { 0.0 };
            u[3] = 0.3 + if matches!(employed_in, Some(LotKind::TechLab | LotKind::Office)) { 0.6 } else { 0.0 } + r.skill * 0.3;
            for p in 0..PARTY_COUNT {
                u[p] += self.gov.party_bonus[p] + unit(self.seed ^ hour as u64, (i * 5 + p) as u64) * 0.5;
            }
            if usize::from(self.gov.party) < PARTY_COUNT {
                u[usize::from(self.gov.party)] += (self.gov.approval - 0.5) * 0.8;
            }
            if self.gov.player_candidate {
                u[PARTY_COUNT] = 0.38 + self.reputation / 70.0 + unit(self.seed ^ hour as u64, (i * 5 + 4) as u64) * 0.5
                    + if self.gov.player_mayor { (self.gov.approval - 0.5) * 0.8 } else { 0.0 };
            } else {
                u[PARTY_COUNT] = f32::MIN;
            }
            let best = (0..=PARTY_COUNT).max_by(|&a, &b| u[a].total_cmp(&u[b])).unwrap();
            votes[best] += 1.0;
        }
        let total: f32 = votes.iter().sum::<f32>().max(1.0);
        self.gov.last_results = votes.iter().map(|v| v / total).collect();
        let winner = (0..=PARTY_COUNT).max_by(|&a, &b| votes[a].total_cmp(&votes[b])).unwrap();
        self.gov.next_election = (hour.div_euclid(24) + TERM_DAYS) * 24;
        self.gov.party_bonus = [0.0; PARTY_COUNT];
        self.gov.terms += 1;
        let was_player = self.gov.player_mayor;
        if winner == PARTY_COUNT {
            self.gov.player_mayor = true;
            self.gov.party = PARTY_COUNT as u8;
            self.gov.mayor = "플레이어".into();
            self.gov.approval = 0.6;
            self.reputation = (self.reputation + 10.0).min(100.0);
            events.push(ev(CityTone::Politics, format!("📮 {} 시장 선거에서 당선됐어! 득표율 {:.0}% — 이제 세금과 예산을 정할 수 있어", self.name, self.gov.last_results[PARTY_COUNT] * 100.0)));
        } else {
            let p = &PARTIES[winner];
            self.gov.player_mayor = false;
            self.gov.player_candidate = false;
            self.gov.party = winner as u8;
            self.gov.tax_rate = p.tax;
            self.gov.budget = p.budget;
            self.gov.mayor = self.fresh_name(hour as u64 ^ 0x5E1);
            self.gov.approval = 0.55;
            let note = if was_player { " (시장직을 내려놓게 됐어)" } else { "" };
            events.push(ev(CityTone::Politics, format!("📮 {} 선거 결과: {}{} {} 후보 당선 ({:.0}%) — \"{}\"{note}",
                self.name, p.icon, p.name, self.gov.mayor, self.gov.last_results[winner] * 100.0, p.pledge)));
        }
    }

    fn maybe_raid(&mut self, hour: i64, events: &mut Vec<CityEvent>) {
        let day = hour.div_euclid(24);
        if self.defense.pending_raid.is_some() || self.defense.last_raid_day.is_some_and(|d| day - d < 2) {
            return;
        }
        let chance = (self.defense.threat / (self.defense.threat + 12.0)).clamp(0.05, 0.6);
        if unit(self.seed, day as u64 ^ 0x2A1D) < chance {
            let strength = self.defense.threat * (0.8 + unit(self.seed, day as u64 ^ 0x51) * 1.2);
            self.defense.pending_raid = Some(strength);
            self.defense.last_raid_day = Some(day);
            events.push(ev(CityTone::Bad, format!("🚨 {}에 어스름 망령 무리가 접근 중! (위협 {:.0} / 방어력 {:.0})", self.name, strength, self.defense_power())));
        }
    }

    /// Ends a raid. `won` is true when the garrison (or the player) stopped it.
    pub fn resolve_raid(&mut self, won: bool, hour: i64) -> CityEvent {
        self.defense.pending_raid = None;
        if won {
            self.defense.repelled += 1;
            self.gov.approval = (self.gov.approval + 0.05).min(1.0);
            self.defense.equipment += 0.1;
            return ev(CityTone::Good, format!("🛡 {} 방위군이 습격을 막아냈어!", self.name));
        }
        self.defense.lost += 1;
        // A random company or apartment is wrecked and must be rebuilt.
        let victims: Vec<usize> = (0..LOT_COUNT)
            .filter(|&i| i != CITY_HALL_LOT && self.lots[i].construction.is_none()
                && self.lots[i].state.kind.buildable() && !matches!(self.lots[i].state.kind, LotKind::Park | LotKind::Barracks))
            .collect();
        for r in &mut self.residents {
            r.happiness = (r.happiness - 0.15).max(0.0);
        }
        self.gov.approval = (self.gov.approval - 0.12).max(0.0);
        if victims.is_empty() {
            return ev(CityTone::Bad, format!("🔥 {}이(가) 습격당해 시민들이 불안해해", self.name));
        }
        let i = victims[(hash64(self.seed ^ hour as u64) % victims.len() as u64) as usize];
        let kind = self.lots[i].state.kind;
        if let Some(f) = self.firm_at(i) {
            self.firms[f].capital *= 0.5;
        }
        let state = self.lots[i].state;
        let rebuild = if state.level > 1 { LotState::new(state.kind, state.level - 1, state.style) } else { state };
        // Ruins are cleared and rebuilt one level lower.
        self.start_construction(i, rebuild, 8.0 + 4.0 * f32::from(rebuild.level), 10.0, false);
        ev(CityTone::Bad, format!("🔥 습격으로 {}{}이(가) 무너졌어. 다시 짓는 중이야", kind.icon(), kind.label()))
    }

    /// Hour-of-day-aware destination lot for a resident (home, workplace, or a park/shop).
    pub fn resident_destination(&self, hour: i64, idx: usize) -> (CityActivity, usize) {
        let r = &self.residents[idx];
        let activity = resident_activity(hour, r);
        let lot = match activity {
            CityActivity::Working => r.employer.map_or(usize::from(r.home), usize::from),
            CityActivity::Sleeping => usize::from(r.home),
            CityActivity::Shopping => {
                let (x,z) = lot_grid(usize::from(r.home));
                (0..LOT_COUNT).filter(|&i| self.lots[i].state.kind == LotKind::Shop && self.lots[i].construction.is_none())
                    .min_by_key(|&i| {
                        let (sx,sz) = lot_grid(i);
                        (sx-x).abs() + (sz-z).abs()
                    }).unwrap_or(CITY_HALL_LOT)
            }
            CityActivity::Resting => {
                let parks: Vec<usize> = (0..LOT_COUNT).filter(|&i| self.lots[i].state.kind == LotKind::Park).collect();
                if parks.is_empty() { CITY_HALL_LOT } else { parks[idx % parks.len()] }
            }
        };
        (activity, lot)
    }

    // ---- Player interaction -------------------------------------------------------

    pub fn buy_quote(&self, g: CityGood) -> (u16, u16) {
        let p = self.price(g) * (1.0 - self.discount());
        if p < 1.0 { ((1.0 / p).floor().max(1.0) as u16, 1) } else { (1, p.ceil() as u16) }
    }

    pub fn sell_quote(&self, g: CityGood) -> (u16, u16) {
        let p = self.price(g) * (PLAYER_SELL_RATE + self.discount()).min(1.0 - self.discount());
        if p < 1.0 { ((1.0 / p).ceil().max(1.0) as u16, 1) } else { (1, p.floor().max(1.0) as u16) }
    }

    pub fn discount(&self) -> f32 {
        (self.reputation / 100.0).clamp(0.0, 0.10)
    }

    pub fn can_sell_to_player(&self, g: CityGood) -> bool {
        self.stock[g as usize] >= f32::from(self.buy_quote(g).0)
    }

    pub fn can_buy_from_player(&self, g: CityGood) -> bool {
        self.exchange >= f32::from(self.sell_quote(g).1)
    }

    pub fn player_bought(&mut self, g: CityGood) {
        let (units, tokens) = self.buy_quote(g);
        self.stock[g as usize] -= f32::from(units);
        self.exchange += f32::from(tokens);
        self.reputation = (self.reputation + 0.4).min(100.0);
        self.update_prices(0.5);
    }

    pub fn player_sold(&mut self, g: CityGood) {
        let (units, tokens) = self.sell_quote(g);
        self.stock[g as usize] += f32::from(units);
        self.exchange -= f32::from(tokens);
        let need = if self.stock[g as usize] < g.target_stock() { 1.0 } else { 0.3 };
        self.reputation = (self.reputation + need).min(100.0);
        self.update_prices(0.5);
    }

    /// Buys shares in a company: the tokens become company capital.
    pub fn invest(&mut self, firm: usize, tokens: u16) -> bool {
        let Some(f) = self.firms.get_mut(firm) else { return false };
        f.capital += f32::from(tokens);
        f.player_shares += u32::from(tokens) * 4;
        self.reputation = (self.reputation + 0.6 * f32::from(tokens)).min(100.0);
        true
    }

    /// Whole tokens of dividends ready to collect (the fraction stays for later).
    pub fn claim_dividends(&mut self) -> u16 {
        let whole = self.player_dividends.floor().clamp(0.0, 999.0);
        self.player_dividends -= whole;
        whole as u16
    }

    /// Cost in tokens for the player to commission a building on an empty lot.
    pub fn commission_cost(kind: LotKind) -> u16 {
        match kind {
            LotKind::Park => 8,
            LotKind::Housing | LotKind::Shop => 12,
            LotKind::Barracks => 16,
            LotKind::Office | LotKind::Factory | LotKind::PowerPlant => 18,
            LotKind::TechLab => 24,
            _ => 0,
        }
    }

    /// The player pays for a new building on an empty lot. Returns false if not allowed.
    pub fn commission(&mut self, lot: usize, kind: LotKind, tokens: u16, hour: i64) -> bool {
        if lot >= LOT_COUNT || tokens != Self::commission_cost(kind) || !kind.buildable() || self.lots[lot].state.kind != LotKind::Vacant || self.lots[lot].construction.is_some() {
            return false;
        }
        let target = LotState::new(kind, 1, hash64(self.seed ^ hour as u64 ^ lot as u64 ^ 0xB0) as u32);
        self.start_construction(lot, target, 12.0, f32::from(tokens) * 1.5, true);
        self.orders_placed += 1;
        self.reputation = (self.reputation + f32::from(tokens) * 0.4).min(100.0);
        true
    }

    /// Mayor orders: tear a building down to an empty lot.
    pub fn order_demolition(&mut self, lot: usize) -> bool {
        if !self.gov.player_mayor || lot >= self.lots.len() || !self.lots[lot].state.kind.buildable() || self.lots[lot].construction.is_some() {
            return false;
        }
        if let Some(f) = self.firm_at(lot) {
            // Compensation for the expropriated company.
            let comp = (self.firms[f].capital.max(0.0) * 0.5).min(self.gov.treasury.max(0.0));
            self.gov.treasury -= comp;
            self.private_capital += comp + self.firms[f].capital.max(0.0);
            self.firms.remove(f);
        }
        self.start_construction(lot, LotState::VACANT, 4.0, 0.0, true);
        true
    }

    /// What the city pays to put up or enlarge a building.
    pub fn public_cost(target: LotState) -> f32 {
        let level = f32::from(target.level);
        let rate = match target.kind { LotKind::Park => 60.0, LotKind::Housing | LotKind::Shop => 90.0, LotKind::Office | LotKind::TechLab => 130.0, _ => 110.0 };
        rate * level * (0.6 + 0.4 * level)
    }

    /// Mayor orders: publicly funded upgrade or new building.
    pub fn order_build(&mut self, lot: usize, kind: LotKind, hour: i64) -> bool {
        if !self.gov.player_mayor || lot >= LOT_COUNT || self.lots[lot].construction.is_some() {
            return false;
        }
        let cur = self.lots[lot].state;
        let target = if cur.kind == kind && cur.level < kind.max_level() {
            LotState::new(kind, cur.level + 1, cur.style.wrapping_add(7))
        } else if cur.kind == LotKind::Vacant && kind.buildable() {
            LotState::new(kind, 1, hash64(self.seed ^ hour as u64 ^ lot as u64) as u32)
        } else {
            return false;
        };
        let cost = Self::public_cost(target);
        if self.gov.treasury < cost {
            return false;
        }
        self.orders_placed += 1;
        self.gov.treasury -= cost;
        self.start_construction(lot, target, 10.0 + 5.0 * f32::from(target.level), cost, true);
        true
    }

    pub fn set_policy(&mut self, tax: f32, budget: [f32; 4]) {
        if !self.gov.player_mayor {
            return;
        }
        self.gov.tax_rate = tax.clamp(0.0, 0.4);
        let sum: f32 = budget.iter().map(|b| b.max(0.0)).sum::<f32>().max(0.01);
        self.gov.budget = budget.map(|b| b.max(0.0) / sum);
    }

    pub fn donate_to_party(&mut self, party: usize, tokens: u16) {
        if party < PARTY_COUNT {
            self.gov.party_bonus[party] += 0.04 * f32::from(tokens);
            self.reputation = (self.reputation + 0.3 * f32::from(tokens)).min(100.0);
        }
    }

    /// Registers the player for the next election (needs some standing in the city).
    pub fn run_for_mayor(&mut self) -> bool {
        if self.reputation >= 30.0 && !self.gov.player_mayor {
            self.gov.player_candidate = true;
            true
        } else {
            false
        }
    }

    pub fn sanitize(&mut self) {
        let fix = |v: &mut f32, lo: f32, hi: f32, default: f32| {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { default };
        };
        self.lots.resize(LOT_COUNT, CityLot {
            state: LotState::VACANT,
            construction: None,
            visual: LotState::VACANT,
            visual_height: height(LotState::VACANT),
            scaffold: 0,
            low_occupancy_days: 0,
            reserved_until: i64::MIN,
        });
        self.lots.truncate(LOT_COUNT);
        for g in CityGood::ALL {
            let i = g as usize;
            fix(&mut self.stock[i], 0.0, 50_000.0, g.target_stock());
            fix(&mut self.prices[i], 0.01, 100.0, g.base_price());
            fix(&mut self.prev_prices[i], 0.01, 100.0, g.base_price());
        }
        if self.freight.orders.len() != 3 {
            self.open_orders();
        }
        fix(&mut self.exchange, -1e5, 1e6, 0.0);
        fix(&mut self.private_capital, -1e5, 1e6, 0.0);
        fix(&mut self.gov.treasury, -1e5, 1e6, 0.0);
        fix(&mut self.gov.tax_rate, 0.0, 0.4, 0.15);
        fix(&mut self.gov.approval, 0.0, 1.0, 0.5);
        fix(&mut self.reputation, 0.0, 100.0, 0.0);
        fix(&mut self.player_dividends, 0.0, 1e5, 0.0);
        fix(&mut self.defense.equipment, 0.0, 4.0, 0.5);
        self.residents.truncate(MAX_RESIDENTS);
        self.firms.truncate(LOT_COUNT);
        self.firms.retain(|f| usize::from(f.lot) < LOT_COUNT);
        for r in &mut self.residents {
            fix(&mut r.coins, -100.0, 1e5, 0.0);
            fix(&mut r.satiety, 0.0, 1.0, 0.5);
            fix(&mut r.happiness, 0.0, 1.0, 0.5);
            fix(&mut r.skill, 0.0, 1.0, 0.3);
            if usize::from(r.home) >= LOT_COUNT {
                r.home = CITY_HALL_LOT as u16;
            }
            if r.employer.is_some_and(|e| usize::from(e) >= LOT_COUNT) {
                r.employer = None;
            }
        }
        for f in &mut self.firms {
            fix(&mut f.capital, -1e5, 1e6, 0.0);
            fix(&mut f.wage, 0.1, 5.0, 1.0);
            fix(&mut f.automation, 0.0, 0.8, 0.0);
        }
        for l in &mut self.lots {
            l.state.level = l.state.level.clamp(1, l.state.kind.max_level());
            l.visual.level = l.visual.level.clamp(1, l.visual.kind.max_level());
            l.visual_height = l.visual_height.clamp(0, MAX_BUILDING_HEIGHT);
            l.scaffold = l.scaffold.clamp(0, MAX_BUILDING_HEIGHT + 3);
            if let Some(c) = &mut l.construction {
                fix(&mut c.hours_left, 0.0, 500.0, 1.0);
                fix(&mut c.total_hours, 1.0, 500.0, 10.0);
                fix(&mut c.budget, -1e5, 1e6, 0.0);
                c.target.level = c.target.level.clamp(1, c.target.kind.max_level());
            }
        }
    }
}
