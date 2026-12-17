//! Agent-based village economy.
//!
//! Every village keeps a small population of citizens (agents). Each one has a job,
//! coins, satiety, fatigue and happiness, and follows a daily routine: work during the
//! day, shop when hungry, sleep at night. Producers sell their output into the village
//! market and consumers buy from it, so the market treasury moves coins between agents.
//! Prices follow stock levels (scarce goods get expensive), and idle or struggling
//! citizens switch to whichever job currently pays best, so a bread shortage pulls a
//! new baker into the trade a day or two later.

use crate::game::items::{item, ItemId};
use crate::world::terrain::hash64;
use serde::{Deserialize, Serialize};

pub const GOODS: usize = 6;
/// Ticks per in-game hour (a day is 24,000 ticks starting at 06:00).
pub const TICKS_PER_HOUR: f64 = 1000.0;
/// Coins are kept as fractions inside the simulation; trades with the player use whole tokens.
pub const PLAYER_SELL_RATE: f32 = 0.85;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Good {
    Grain = 0,
    Bread = 1,
    Wool = 2,
    Coal = 3,
    Iron = 4,
    Meat = 5,
}

impl Good {
    pub const ALL: [Good; GOODS] = [Good::Grain, Good::Bread, Good::Wool, Good::Coal, Good::Iron, Good::Meat];

    pub const fn item(self) -> ItemId {
        match self {
            Good::Grain => item::GRAIN,
            Good::Bread => item::RATION,
            Good::Wool => item::FLEECE,
            Good::Coal => item::COAL,
            Good::Iron => item::IRON_INGOT,
            Good::Meat => item::COOKED_MEAT,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Good::Grain => "햇곡",
            Good::Bread => "곡물빵",
            Good::Wool => "양털",
            Good::Coal => "석탄",
            Good::Iron => "철 주괴",
            Good::Meat => "구운 고기",
        }
    }

    /// Reference price in coins when stock sits at its target.
    pub const fn base_price(self) -> f32 {
        match self {
            Good::Grain => 0.25,
            Good::Bread => 0.80,
            Good::Wool => 0.50,
            Good::Coal => 0.40,
            Good::Iron => 1.60,
            Good::Meat => 1.00,
        }
    }

    pub const fn target_stock(self) -> f32 {
        match self {
            Good::Grain => 40.0,
            Good::Bread => 20.0,
            Good::Wool => 16.0,
            Good::Coal => 20.0,
            Good::Iron => 10.0,
            Good::Meat => 12.0,
        }
    }

    /// How much hunger one unit satisfies (0 = not food).
    pub const fn satiety(self) -> f32 {
        match self {
            Good::Bread => 0.55,
            Good::Meat => 0.70,
            Good::Grain => 0.18,
            _ => 0.0,
        }
    }

    pub fn from_item(id: ItemId) -> Option<Good> {
        Good::ALL.into_iter().find(|g| g.item() == id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Job {
    Farmer,
    Baker,
    Shepherd,
    Miner,
    Smith,
    Hunter,
    #[default]
    Idle,
}

impl Job {
    pub const ALL: [Job; 7] = [Job::Farmer, Job::Baker, Job::Shepherd, Job::Miner, Job::Smith, Job::Hunter, Job::Idle];

    pub const fn label(self) -> &'static str {
        match self {
            Job::Farmer => "농부",
            Job::Baker => "제빵사",
            Job::Shepherd => "목동",
            Job::Miner => "광부",
            Job::Smith => "대장장이",
            Job::Hunter => "사냥꾼",
            Job::Idle => "백수",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Job::Farmer => "🌾",
            Job::Baker => "🍞",
            Job::Shepherd => "🐑",
            Job::Miner => "⛏",
            Job::Smith => "🔨",
            Job::Hunter => "🎯",
            Job::Idle => "💤",
        }
    }

    /// Inputs consumed and outputs made in one work hour.
    pub const fn recipe(self) -> (&'static [(Good, f32)], &'static [(Good, f32)]) {
        match self {
            Job::Farmer => (&[], &[(Good::Grain, 3.0)]),
            Job::Baker => (&[(Good::Grain, 3.0)], &[(Good::Bread, 2.0)]),
            Job::Shepherd => (&[], &[(Good::Wool, 1.2)]),
            Job::Miner => (&[], &[(Good::Coal, 1.5)]),
            Job::Smith => (&[(Good::Coal, 1.0)], &[(Good::Iron, 0.6)]),
            Job::Hunter => (&[], &[(Good::Meat, 0.6)]),
            Job::Idle => (&[], &[]),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Citizen {
    pub name: String,
    pub job: Job,
    pub coins: f32,
    /// 1 = full, 0 = starving.
    pub satiety: f32,
    pub fatigue: f32,
    /// 0..1
    pub happiness: f32,
    pub home: [i32; 3],
    pub work: [i32; 3],
    /// Coins earned since the last morning (used for job decisions).
    #[serde(default)]
    pub earned_today: f32,
}

/// What a citizen is doing at a given hour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Working,
    Shopping,
    Resting,
    Sleeping,
}

impl Activity {
    pub const fn label(self) -> &'static str {
        match self {
            Activity::Working => "일하는 중",
            Activity::Shopping => "장 보는 중",
            Activity::Resting => "쉬는 중",
            Activity::Sleeping => "자는 중",
        }
    }
}

/// Notable things that happened, reported in chat.
#[derive(Clone, Debug, PartialEq)]
pub enum EconomyEvent {
    JobChange { name: String, from: Job, to: Job, reason: Good },
    Shortage(Good),
    Hungry(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VillageEconomy {
    pub center: [i32; 3],
    #[serde(with = "crate::game::serde_u64")]
    pub seed: u64,
    pub citizens: Vec<Citizen>,
    pub stock: [f32; GOODS],
    pub prices: [f32; GOODS],
    /// Price one day earlier, for trend arrows.
    pub prev_prices: [f32; GOODS],
    /// Coins held by the market itself (what it pays producers and the player).
    pub treasury: f32,
    /// Absolute in-game hour already simulated.
    pub last_hour: i64,
    /// Player standing: rises with fair trade and patronage, gives small discounts.
    #[serde(default)]
    pub reputation: f32,
    /// The day of the last night raid, so raids happen at most once per night.
    #[serde(default)]
    pub raid_day: Option<i64>,
}

const NAMES: [&str; 24] = [
    "하늘", "보람", "도윤", "서아", "지호", "하린", "윤슬", "가온", "다온", "누리", "이든", "새봄",
    "로아", "시온", "단비", "한결", "나래", "솔", "여름", "바다", "아라", "다솜", "미르", "온유",
];

fn unit(seed: u64, salt: u64) -> f32 {
    (hash64(seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)) % 10_000) as f32 / 10_000.0
}

/// Hour of the day (0..24) where 0 is 06:00.
pub fn hour_of_day(abs_hour: i64) -> i64 {
    abs_hour.rem_euclid(24)
}

pub fn absolute_hour(dawns: u64, ticks: f64) -> i64 {
    dawns as i64 * 24 + (ticks.rem_euclid(24_000.0) / TICKS_PER_HOUR).floor() as i64
}

/// 07:00–17:00 work, 17:00–21:00 leisure, 21:00–06:00 sleep.
pub fn activity_at(hour: i64, citizen: &Citizen) -> Activity {
    match hour_of_day(hour) {
        1..=10 if citizen.job != Job::Idle => Activity::Working,
        1..=10 => Activity::Resting,
        11..=14 => if citizen.satiety < 0.75 { Activity::Shopping } else { Activity::Resting },
        _ => Activity::Sleeping,
    }
}

impl VillageEconomy {
    /// A new village with eight citizens. `homes` and `workplaces` are world positions
    /// the routine walks between; workplaces are looked up per job by `workplace_for`.
    pub fn new(center: [i32; 3], seed: u64, abs_hour: i64, homes: &[[i32; 3]], workplaces: &[(Job, [i32; 3])]) -> Self {
        let starting = [Job::Farmer, Job::Farmer, Job::Baker, Job::Shepherd, Job::Miner, Job::Smith, Job::Hunter, Job::Idle];
        let mut used = Vec::new();
        let citizens = starting.iter().enumerate().map(|(i, &job)| {
            let mut pick = (hash64(seed ^ i as u64) % NAMES.len() as u64) as usize;
            while used.contains(&pick) {
                pick = (pick + 1) % NAMES.len();
            }
            used.push(pick);
            let home = homes.get(i % homes.len().max(1)).copied().unwrap_or(center);
            let mut c = Citizen {
                name: NAMES[pick].to_string(),
                job,
                coins: 3.0 + unit(seed, i as u64) * 2.0,
                satiety: 0.8,
                fatigue: 0.0,
                happiness: 0.7,
                home,
                work: center,
                earned_today: 0.0,
            };
            c.work = workplace_for(job, center, workplaces, i);
            c
        }).collect();
        let mut stock = [0.0; GOODS];
        let mut prices = [0.0; GOODS];
        for g in Good::ALL {
            stock[g as usize] = g.target_stock() * 0.6;
            prices[g as usize] = g.base_price();
        }
        let mut eco = Self {
            center,
            seed,
            citizens,
            stock,
            prices,
            prev_prices: prices,
            treasury: 24.0,
            last_hour: abs_hour,
            reputation: 0.0,
            raid_day: None,
        };
        eco.update_prices(1.0);
        eco.prev_prices = eco.prices;
        eco
    }

    pub fn price(&self, good: Good) -> f32 {
        self.prices[good as usize]
    }

    /// Equilibrium price for the current stock: scarce goods cost more, gluts less.
    pub fn target_price(&self, good: Good) -> f32 {
        let target = good.target_stock();
        let stock = self.stock[good as usize].max(0.0);
        let ratio = (target / (stock + target * 0.15)).powf(0.8);
        good.base_price() * ratio.clamp(0.3, 4.0)
    }

    fn update_prices(&mut self, blend: f32) {
        for g in Good::ALL {
            let i = g as usize;
            let t = self.target_price(g);
            self.prices[i] += (t - self.prices[i]) * blend;
        }
    }

    /// Value a job would earn in one work hour at current prices.
    pub fn job_income(&self, job: Job) -> f32 {
        let (inputs, outputs) = job.recipe();
        let gain: f32 = outputs.iter().map(|&(g, q)| self.price(g) * q).sum();
        let cost: f32 = inputs.iter().map(|&(g, q)| self.price(g) * q).sum();
        gain - cost
    }

    /// Runs the simulation up to `abs_hour`, catching up at most two days at once.
    pub fn advance_to(&mut self, abs_hour: i64) -> Vec<EconomyEvent> {
        let mut events = Vec::new();
        if abs_hour <= self.last_hour {
            self.last_hour = self.last_hour.min(abs_hour.max(self.last_hour - 48));
            return events;
        }
        let start = (self.last_hour + 1).max(abs_hour - 48);
        for h in start..=abs_hour {
            self.step_hour(h, &mut events);
        }
        self.last_hour = abs_hour;
        events
    }

    fn step_hour(&mut self, hour: i64, events: &mut Vec<EconomyEvent>) {
        let hod = hour_of_day(hour);
        if hod == 0 {
            self.prev_prices = self.prices;
            self.morning_job_review(hour, events);
        }
        let mut shortage = [false; GOODS];
        for idx in 0..self.citizens.len() {
            let activity = activity_at(hour, &self.citizens[idx]);
            let c = &mut self.citizens[idx];
            c.satiety = (c.satiety - 1.0 / 24.0).max(0.0);
            match activity {
                Activity::Working => {
                    c.fatigue = (c.fatigue + 0.08).min(1.0);
                    let job = c.job;
                    self.work_hour(idx, job, &mut shortage);
                }
                Activity::Sleeping => {
                    c.fatigue = (c.fatigue - 0.15).max(0.0);
                }
                Activity::Shopping | Activity::Resting => {
                    c.fatigue = (c.fatigue - 0.05).max(0.0);
                }
            }
            // Anyone awake and hungry buys food; skipping meals hurts happiness.
            if activity != Activity::Sleeping && self.citizens[idx].satiety < 0.55 {
                for _ in 0..2 {
                    if self.citizens[idx].satiety >= 0.6 {
                        break;
                    }
                    if !self.buy_meal(idx) {
                        shortage[Good::Bread as usize] = true;
                        break;
                    }
                }
            }
            self.household_needs(idx, activity);
            let c = &mut self.citizens[idx];
            let fed = c.satiety;
            let wealth = (c.coins / 6.0).clamp(0.0, 1.0);
            let target = 0.15 + 0.5 * fed + 0.25 * wealth + 0.1 * (1.0 - c.fatigue);
            c.happiness += (target.clamp(0.0, 1.0) - c.happiness) * 0.08;
            if c.satiety <= 0.0 && hod == 12 {
                events.push(EconomyEvent::Hungry(c.name.clone()));
            }
        }
        self.update_prices(0.35);
        if hod == 10 {
            for g in Good::ALL {
                if shortage[g as usize] || self.stock[g as usize] < g.target_stock() * 0.1 {
                    events.push(EconomyEvent::Shortage(g));
                }
            }
        }
        // Passing traders buy surplus at half price, which keeps gluts in check and
        // brings outside coins into the market.
        for g in Good::ALL {
            let i = g as usize;
            let surplus = self.stock[i] - g.target_stock() * 1.3;
            if surplus > 0.0 {
                let sold = surplus * 0.04;
                self.stock[i] -= sold;
                self.treasury += sold * self.prices[i] * 0.5;
            }
        }
        self.sanitize();
    }

    fn work_hour(&mut self, idx: usize, job: Job, shortage: &mut [bool; GOODS]) {
        let (inputs, outputs) = job.recipe();
        let efficiency = 0.6 + 0.4 * self.citizens[idx].happiness;
        // Processors buy their inputs from the market first.
        let mut scale = efficiency;
        for &(g, q) in inputs {
            let need = q * efficiency;
            let have = self.stock[g as usize];
            if have < need {
                shortage[g as usize] = true;
            }
            scale = scale.min(efficiency * (have / need).min(1.0));
        }
        if scale <= 0.01 {
            return;
        }
        let mut cost = 0.0;
        for &(g, q) in inputs {
            let used = q * scale;
            self.stock[g as usize] -= used;
            cost += used * self.price(g);
        }
        let mut revenue = 0.0;
        for &(g, q) in outputs {
            let made = q * scale;
            self.stock[g as usize] += made;
            revenue += made * self.price(g);
        }
        // Inputs are bought from the market, outputs sold back to it.
        let c = &mut self.citizens[idx];
        let paid = cost.min(c.coins);
        c.coins -= paid;
        self.treasury += paid;
        let pay = revenue.min(self.treasury.max(0.0));
        self.treasury -= pay;
        let c = &mut self.citizens[idx];
        c.coins += pay;
        c.earned_today += pay - paid;
    }

    /// Everyday goods: coal for the hearth at night, wool now and then, and tool wear (iron)
    /// while working. Bought only when affordable; going without lowers happiness a little.
    fn household_needs(&mut self, idx: usize, activity: Activity) {
        let needs: &[(Good, f32)] = match activity {
            Activity::Sleeping => &[(Good::Coal, 0.08)],
            Activity::Working => &[(Good::Iron, 0.02)],
            Activity::Resting | Activity::Shopping => &[(Good::Wool, 0.03)],
        };
        for &(g, q) in needs {
            let cost = q * self.price(g);
            let c = &mut self.citizens[idx];
            if self.stock[g as usize] >= q && c.coins >= cost {
                c.coins -= cost;
                self.stock[g as usize] -= q;
                self.treasury += cost;
            } else {
                c.happiness = (c.happiness - 0.01).max(0.0);
            }
        }
    }

    /// Buys the best affordable food. Returns false when nothing could be bought.
    fn buy_meal(&mut self, idx: usize) -> bool {
        let mut options: Vec<Good> = [Good::Bread, Good::Meat, Good::Grain]
            .into_iter()
            .filter(|g| self.stock[*g as usize] >= 1.0)
            .collect();
        options.sort_by(|a, b| {
            let va = self.price(*a) / a.satiety();
            let vb = self.price(*b) / b.satiety();
            va.total_cmp(&vb)
        });
        for g in options {
            let price = self.price(g);
            let c = &mut self.citizens[idx];
            if c.coins >= price {
                c.coins -= price;
                c.satiety = (c.satiety + g.satiety()).min(1.0);
                self.stock[g as usize] -= 1.0;
                self.treasury += price;
                return true;
            }
        }
        // Broke citizens get a small dole from the market so the town never fully stalls.
        if self.treasury > 2.0 {
            self.treasury -= 0.5;
            self.citizens[idx].coins += 0.5;
        }
        false
    }

    fn morning_job_review(&mut self, hour: i64, events: &mut Vec<EconomyEvent>) {
        let incomes: Vec<(Job, f32)> = Job::ALL.iter().filter(|j| **j != Job::Idle)
            .map(|&j| (j, self.job_income(j))).collect();
        // Fewer workers in a trade make it more attractive (expected share of the market).
        let count = |eco: &Self, j: Job| eco.citizens.iter().filter(|c| c.job == j).count() as f32;
        let mut switched = 0;
        for idx in 0..self.citizens.len() {
            if switched >= 2 {
                break;
            }
            let current = self.citizens[idx].job;
            let unhappy = self.citizens[idx].happiness < 0.45 || self.citizens[idx].coins < 1.0;
            let roll = unit(self.seed ^ hour as u64, idx as u64 + 31);
            if current != Job::Idle && !unhappy && roll > 0.15 {
                continue;
            }
            let current_value = if current == Job::Idle { 0.0 } else {
                self.job_income(current) / (count(self, current)).max(1.0).sqrt()
            };
            let best = incomes.iter()
                .map(|&(j, inc)| (j, inc / (count(self, j) + if j == current { 0.0 } else { 1.0 }).max(1.0).sqrt()))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((job, value)) = best {
                if job != current && value > current_value * 1.25 + 0.05 {
                    let reason = job.recipe().1.first().map_or(Good::Grain, |o| o.0);
                    self.citizens[idx].job = job;
                    self.citizens[idx].work = workplace_for(job, self.center, &[], idx);
                    events.push(EconomyEvent::JobChange {
                        name: self.citizens[idx].name.clone(),
                        from: current,
                        to: job,
                        reason,
                    });
                    switched += 1;
                }
            }
            self.citizens[idx].earned_today = 0.0;
        }
    }

    /// Player buys: (units, tokens) for one lot at the current price.
    pub fn buy_quote(&self, good: Good) -> (u16, u16) {
        let p = self.price(good) * (1.0 - self.discount());
        if p < 1.0 {
            ((1.0 / p).floor().max(1.0) as u16, 1)
        } else {
            (1, p.ceil() as u16)
        }
    }

    /// Player sells: (units, tokens) for one lot.
    pub fn sell_quote(&self, good: Good) -> (u16, u16) {
        let p = self.price(good) * (PLAYER_SELL_RATE + self.discount()).min(1.0 - self.discount());
        if p < 1.0 {
            ((1.0 / p).ceil().max(1.0) as u16, 1)
        } else {
            (1, p.floor().max(1.0) as u16)
        }
    }

    /// Small price advantage from reputation, up to 10%.
    pub fn discount(&self) -> f32 {
        (self.reputation / 100.0).clamp(0.0, 0.10)
    }

    pub fn can_sell_to_player(&self, good: Good) -> bool {
        self.stock[good as usize] >= f32::from(self.buy_quote(good).0)
    }

    pub fn can_buy_from_player(&self, good: Good) -> bool {
        self.treasury >= f32::from(self.sell_quote(good).1)
    }

    /// Records a player purchase (the caller moves items and tokens).
    pub fn player_bought(&mut self, good: Good) {
        let (units, tokens) = self.buy_quote(good);
        self.stock[good as usize] -= f32::from(units);
        self.treasury += f32::from(tokens);
        self.reputation = (self.reputation + 0.5).min(100.0);
        self.update_prices(0.5);
    }

    /// Records a player sale (the caller moves items and tokens).
    pub fn player_sold(&mut self, good: Good) {
        let (units, tokens) = self.sell_quote(good);
        self.stock[good as usize] += f32::from(units);
        self.treasury -= f32::from(tokens);
        let need = if self.stock[good as usize] < good.target_stock() { 1.0 } else { 0.3 };
        self.reputation = (self.reputation + need).min(100.0);
        self.update_prices(0.5);
    }

    /// The player funds the village: coins go to the treasury and lift everyone's mood.
    pub fn patronage(&mut self, tokens: u16) {
        self.treasury += f32::from(tokens);
        for c in &mut self.citizens {
            c.happiness = (c.happiness + 0.04 * f32::from(tokens)).min(1.0);
        }
        self.reputation = (self.reputation + 2.0 * f32::from(tokens)).min(100.0);
    }

    pub fn mood(&self) -> f32 {
        if self.citizens.is_empty() {
            return 0.0;
        }
        self.citizens.iter().map(|c| c.happiness).sum::<f32>() / self.citizens.len() as f32
    }

    /// Market wealth: treasury plus stock value. Rich villages attract night raids.
    pub fn prosperity(&self) -> f32 {
        self.treasury + Good::ALL.iter().map(|g| self.stock[*g as usize] * self.price(*g)).sum::<f32>()
    }

    pub fn sanitize(&mut self) {
        for v in self.stock.iter_mut() {
            if !v.is_finite() || *v < 0.0 {
                *v = 0.0;
            }
            *v = v.min(9_999.0);
        }
        for (i, g) in Good::ALL.iter().enumerate() {
            if !self.prices[i].is_finite() || self.prices[i] <= 0.0 {
                self.prices[i] = g.base_price();
            }
            if !self.prev_prices[i].is_finite() || self.prev_prices[i] <= 0.0 {
                self.prev_prices[i] = self.prices[i];
            }
        }
        if !self.treasury.is_finite() || self.treasury < 0.0 {
            self.treasury = 0.0;
        }
        if !self.reputation.is_finite() {
            self.reputation = 0.0;
        }
        for c in &mut self.citizens {
            for v in [&mut c.coins, &mut c.satiety, &mut c.fatigue, &mut c.happiness, &mut c.earned_today] {
                if !v.is_finite() {
                    *v = 0.0;
                }
            }
            c.coins = c.coins.clamp(0.0, 9_999.0);
            c.satiety = c.satiety.clamp(0.0, 1.0);
            c.fatigue = c.fatigue.clamp(0.0, 1.0);
            c.happiness = c.happiness.clamp(0.0, 1.0);
        }
    }
}

/// Picks where a job is done: a matching building if one is known, else a spot around the plaza.
pub fn workplace_for(job: Job, center: [i32; 3], workplaces: &[(Job, [i32; 3])], index: usize) -> [i32; 3] {
    if let Some(&(_, p)) = workplaces.iter().find(|(j, _)| *j == job) {
        return p;
    }
    let angle = match job {
        Job::Farmer => 0.0,
        Job::Baker => 1.0,
        Job::Shepherd => 2.0,
        Job::Miner => 3.0,
        Job::Smith => 4.0,
        Job::Hunter => 5.0,
        Job::Idle => 0.5 + index as f64,
    } * std::f64::consts::TAU / 6.0;
    let r = if job == Job::Idle { 3.0 } else { 10.0 };
    [center[0] + (angle.cos() * r) as i32, center[1], center[2] + (angle.sin() * r) as i32]
}
