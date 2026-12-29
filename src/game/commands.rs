use crate::game::clock::WorldClock;
use crate::game::items::{self, WorldMode, EQUIPMENT_AND_RESOURCES};
use crate::game::entities::{EntityKind, EntityManager};
use crate::game::player::{HotbarState, PlayerMovementState};
use crate::game::weather::{WeatherController, WeatherPhase};
use crate::world::block::{block_id, is_bed, is_fluid, BedPart, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::fluids::FluidSimulator;
use crate::world::landform::{locate_landform, Landform};
use crate::world::structures::locate_nearest_structure;
use crate::world::terrain::{locate_nearest_biome, Biome};
use crate::world::types::{DVec3, IVec3, SectionCoord, WORLD_COORD_LIMIT, WORLD_MAX_Y, WORLD_MIN_Y};
use crate::world::world::{BlockBatchStatus, BlockEdit, World, MAX_BATCH_CHANGES, MAX_BATCH_SECTIONS};
use rustc_hash::FxHashSet;
use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatTone {
    Normal,
    System,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Debug)]
pub struct ChatMessage {
    pub text: String,
    pub tone: ChatTone,
    pub age: f32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GameRules {
    pub do_daylight_cycle: bool,
    pub do_weather_cycle: bool,
    pub do_mob_spawning: bool,
    pub do_fluid_flow: bool,
    pub random_tick_speed: u32,
}

impl Default for GameRules {
    fn default() -> Self {
        Self {
            do_daylight_cycle: true,
            do_weather_cycle: true,
            do_mob_spawning: true,
            do_fluid_flow: true,
            random_tick_speed: 3,
        }
    }
}

pub struct ChatState {
    pub messages: VecDeque<ChatMessage>,
    pub input: String,
    pub history: Vec<String>,
    pub history_idx: Option<usize>,
    pub request_focus: bool,
    pub move_cursor_end: bool,
    pub suggestions: Vec<String>,
}

impl Default for ChatState {
    fn default() -> Self {
        let mut s = Self {
            messages: VecDeque::with_capacity(80),
            input: String::new(),
            history: Vec::with_capacity(64),
            history_idx: None,
            request_focus: false,
            move_cursor_end: false,
            suggestions: Vec::new(),
        };
        s.push_msg(
            "채팅창이 열렸습니다. T 또는 / 키로 명령어를 입력해 보세요! (/help)",
            ChatTone::System,
        );
        s
    }
}

const COMMAND_NAMES: &[&str] = &[
    "/help",
    "/tp",
    "/time",
    "/weather",
    "/gamemode",
    "/gm",
    "/fly",
    "/give",
    "/setblock",
    "/fill",
    "/summon",
    "/kill",
    "/locate",
    "/gamerule",
    "/dimension",
    "/dim",
    "/seed",
    "/spawnpoint",
    "/clear",
    "/clearchat",
    "/pos",
];

impl ChatState {
    pub fn push_msg(&mut self, text: impl Into<String>, tone: ChatTone) {
        if self.messages.len() >= 80 {
            self.messages.pop_front();
        }
        self.messages.push_back(ChatMessage {
            text: text.into(),
            tone,
            age: 0.0,
        });
    }

    pub fn tick(&mut self, dt: f32) {
        for m in &mut self.messages {
            m.age += dt;
        }
    }

    pub fn open(&mut self, prefill: &str) {
        self.input = prefill.to_string();
        self.history_idx = None;
        self.request_focus = true;
        self.move_cursor_end = true;
    }

    pub fn history_up(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next = match self.history_idx {
            None => self.history.len().saturating_sub(1),
            Some(i) => i.saturating_sub(1),
        };
        self.history_idx = Some(next);
        self.input = self.history[next].clone();
        self.move_cursor_end = true;
    }

    pub fn history_down(&mut self) {
        let Some(cur) = self.history_idx else {
            return;
        };
        if cur + 1 < self.history.len() {
            let next = cur + 1;
            self.history_idx = Some(next);
            self.input = self.history[next].clone();
        } else {
            self.history_idx = None;
            self.input.clear();
        }
        self.move_cursor_end = true;
    }

    pub fn update_suggestions(&mut self, blocks: &BlockRegistry) {
        self.suggestions.clear();
        if !self.input.starts_with('/') {
            return;
        }
        let trailing_space = self.input.ends_with(' ');
        let parts: Vec<&str> = self.input.split_whitespace().collect();
        if parts.is_empty() {
            return;
        }
        if parts.len() == 1 && !trailing_space {
            let p = parts[0].to_lowercase();
            for &cmd in COMMAND_NAMES {
                if cmd.starts_with(&p) {
                    self.suggestions.push(cmd.to_string());
                }
            }
            return;
        }

        let cmd = parts[0].to_lowercase();
        let arg_idx = if trailing_space { parts.len() } else { parts.len() - 1 };
        let prefix = if trailing_space {
            String::new()
        } else {
            parts.last().unwrap_or(&"").to_lowercase()
        };

        let mut push_if = |s: &str| {
            if self.suggestions.len() < 8 && (prefix.is_empty() || s.to_lowercase().starts_with(&prefix)) {
                self.suggestions.push(s.to_string());
            }
        };

        match cmd.as_str() {
            "/time" => match arg_idx {
                1 => {
                    for s in ["set", "add", "query"] {
                        push_if(s);
                    }
                }
                2 if parts.get(1).copied() == Some("set") => {
                    for s in ["day", "noon", "sunset", "night", "midnight", "sunrise"] {
                        push_if(s);
                    }
                }
                _ => {}
            },
            "/weather" if arg_idx == 1 => {
                for s in ["clear", "cloudy", "rain", "clearing"] {
                    push_if(s);
                }
            }
            "/summon" if arg_idx == 1 => {
                for k in EntityKind::ALL {
                    push_if(k.id_name());
                }
            }
            "/kill" if arg_idx == 1 => {
                push_if("all");
                for k in EntityKind::ALL {
                    push_if(k.id_name());
                }
            }
            "/locate" => match arg_idx {
                1 => {
                    push_if("structure");
                    push_if("biome");
                    push_if("landform");
                    push_if("city");
                    push_if("garden");
                    push_if("cave");
                    push_if("mine");
                    push_if("village");
                }
                2 if parts.get(1).copied() == Some("structure") => {
                    for s in ["village", "city", "garden", "cave", "mine", "keep", "pyramid", "watchtower", "vault", "ember_gate", "aether_gate", "citadel", "pavilion"] {
                        push_if(s);
                    }
                }
                2 if parts.get(1).copied() == Some("landform") => {
                    for s in ["peak", "canyon", "lake", "volcano", "towers", "sea_towers", "mesa", "dunes", "icebergs"] {
                        push_if(s);
                    }
                }
                2 if parts.get(1).copied() == Some("biome") => {
                    for s in ["meadow", "forest", "cherry", "autumn", "taiga", "snowy_peaks", "desert", "badlands", "savanna", "swamp", "volcanic", "lagoon", "beach", "ocean"] {
                        push_if(s);
                    }
                }
                _ => {}
            },
            "/gamerule" if arg_idx == 1 => {
                for s in ["doDaylightCycle", "doWeatherCycle", "doMobSpawning", "doFluidFlow", "randomTickSpeed"] {
                    push_if(s);
                }
            }
            "/tp" if arg_idx == 1 => {
                push_if("spawn");
                push_if("village");
                push_if("city");
                push_if("garden");
                push_if("cave");
                push_if("mine");
                push_if("~");
            }
            "/give" if arg_idx == 1 => {
                for b in blocks.placeable_blocks() {
                    if prefix.is_empty() || b.name.contains(&prefix) {
                        self.suggestions.push(b.name.to_string());
                        if self.suggestions.len() >= 8 {
                            break;
                        }
                    }
                }
            }
            "/setblock" if arg_idx == 4 => {
                for b in blocks.placeable_blocks() {
                    if prefix.is_empty() || b.name.contains(&prefix) {
                        self.suggestions.push(b.name.to_string());
                        if self.suggestions.len() >= 8 {
                            break;
                        }
                    }
                }
            }
            "/fill" if arg_idx == 7 => {
                push_if("air");
                for b in blocks.placeable_blocks() {
                    if prefix.is_empty() || b.name.contains(&prefix) {
                        self.suggestions.push(b.name.to_string());
                        if self.suggestions.len() >= 8 {
                            break;
                        }
                    }
                }
            }
            "/help" if arg_idx == 1 => {
                for &c in COMMAND_NAMES {
                    push_if(c.trim_start_matches('/'));
                }
            }
            _ => {}
        }
    }

    pub fn apply_tab_complete(&mut self, blocks: &BlockRegistry) {
        self.update_suggestions(blocks);
        let Some(first) = self.suggestions.first().cloned() else {
            return;
        };
        if self.input.ends_with(' ') {
            self.input.push_str(&first);
        } else if let Some(last_sp) = self.input.rfind(' ') {
            self.input.truncate(last_sp + 1);
            self.input.push_str(&first);
        } else {
            self.input = first;
        }
        self.input.push(' ');
        self.move_cursor_end = true;
    }
}

pub struct CommandContext<'a> {
    pub player_pos: &'a mut DVec3,
    pub yaw: &'a mut f64,
    pub pitch: &'a mut f64,
    pub movement: &'a mut PlayerMovementState,
    pub hotbar: &'a mut HotbarState,
    pub clock: &'a mut WorldClock,
    pub weather: &'a mut WeatherController,
    pub world: &'a Arc<World>,
    pub entities: &'a mut EntityManager,
    pub fluids: &'a mut FluidSimulator,
    pub gamerules: &'a mut GameRules,
    pub dimension: DimensionId,
    pub mode: WorldMode,
    pub custom_spawn: &'a mut Option<DVec3>,
    pub blocks: &'a BlockRegistry,
    pub eye_height: f64,
}

#[derive(Default)]
pub struct CommandExecOutcome {
    pub touched_coords: FxHashSet<SectionCoord>,
    pub notify_positions: Vec<IVec3>,
}

pub fn parse_coord(token: &str, base: f64) -> Result<f64, String> {
    let t = token.trim();
    let value = if t == "~" {
        base
    } else if let Some(rest) = t.strip_prefix('~') {
        let delta: f64 = rest
            .parse()
            .map_err(|_| format!("잘못된 상대 좌표: '{t}'"))?;
        base + delta
    } else {
        t.parse::<f64>()
            .map_err(|_| format!("잘못된 좌표: '{t}'"))?
    };
    if !value.is_finite() || value.abs() > WORLD_COORD_LIMIT {
        return Err(format!("좌표 범위를 벗어났습니다: '{t}'"));
    }
    Ok(value)
}

fn parse_block_coord(token: &str, base: i32) -> Result<i32, String> {
    parse_coord(token, base as f64).map(|v| v.floor() as i32)
}

pub fn execute_chat_input(
    chat: &mut ChatState,
    raw: &str,
    ctx: &mut CommandContext<'_>,
) -> CommandExecOutcome {
    let mut outcome = CommandExecOutcome::default();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return outcome;
    }
    if chat.history.last().map(|s| s.as_str()) != Some(trimmed) {
        chat.history.push(trimmed.to_string());
        if chat.history.len() > 64 {
            chat.history.remove(0);
        }
    }
    chat.history_idx = None;

    if !trimmed.starts_with('/') {
        chat.push_msg(format!("<플레이어> {trimmed}"), ChatTone::Normal);
        return outcome;
    }

    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    let cmd = parts[0].to_lowercase();
    let args = &parts[1..];
    if !ctx.mode.creative() && matches!(cmd.as_str(),
        "/fly" | "/give" | "/setblock" | "/fill" | "/summon" | "/kill" | "/tp" | "/teleport"
            | "/weather" | "/gamerule" | "/spawnpoint" | "/clear"
    ) {
        chat.push_msg("이 명령어는 크리에이티브 월드에서 사용할 수 있습니다.", ChatTone::Warning);
        return outcome;
    }
    if !ctx.mode.creative() && cmd == "/time" && args.first().is_some_and(|s| !s.eq_ignore_ascii_case("query")) {
        chat.push_msg("서바이벌에서는 현재 시간만 확인할 수 있습니다.", ChatTone::Warning);
        return outcome;
    }

    match cmd.as_str() {
        "/help" | "/?" => {
            if let Some(topic) = args.first() {
                let msg = match topic.trim_start_matches('/').to_lowercase().as_str() {
                    "tp" => "사용법: /tp <x> <y> <z> | /tp spawn | /tp village | /tp city | /tp garden | /tp cave | /tp mine (~ 상대좌표 지원)",
                    "time" => "사용법: /time set <day|noon|sunset|night|midnight|틱> | /time add <틱> | /time query",
                    "weather" => "사용법: /weather <clear|cloudy|rain|clearing>",
                    "gamemode" | "gm" => "/gamemode로 현재 월드 모드를 확인합니다.",
                    "fly" => "/fly로 크리에이티브 월드의 비행을 전환합니다.",
                    "give" => "사용법: /give <아이템 이름> [슬롯 1~9]",
                    "setblock" => "사용법: /setblock <x> <y> <z> <블록> [keep|replace]",
                    "fill" => "사용법: /fill <x1> <y1> <z1> <x2> <y2> <z2> <블록> [hollow|outline|keep|replace]",
                    "summon" => "사용법: /summon <sheep|deer|fox|songbird|villager|ember_wisp|starlight_wisp> [x y z]",
                    "kill" => "사용법: /kill [엔티티종류|all]",
                    "locate" => "사용법: /locate structure <village|city|garden|cave|mine|keep|pyramid|watchtower|...> | /locate biome <이름> | /locate landform <peak|canyon|lake|volcano|...>",
                    "gamerule" => "사용법: /gamerule <doDaylightCycle|doWeatherCycle|doMobSpawning|doFluidFlow|randomTickSpeed> [값]",
                    "dimension" | "dim" => "/dimension으로 현재 차원을 확인하고, 차원문에서 상호작용 키를 길게 눌러 이동하세요.",
                    _ => "사용 가능: /tp /time /weather /gamemode /give /setblock /fill /summon /kill /locate /gamerule /dimension /seed /spawnpoint /pos /clear",
                };
                chat.push_msg(msg, ChatTone::System);
            } else {
                chat.push_msg(
                    "=== KoaVoxel 명령어 목록 (/help <명령어> 로 자세히) ===",
                    ChatTone::System,
                );
                chat.push_msg(
                    "이동: /tp <x y z|spawn|village|city|cave|mine> · /spawnpoint · /pos · /dimension으로 현재 차원 확인",
                    ChatTone::System,
                );
                chat.push_msg(
                    "환경: /time <set|add|query> · /weather <clear|cloudy|rain|clearing> · /gamerule <규칙> <값>",
                    ChatTone::System,
                );
                chat.push_msg(
                    "월드/엔티티: /give <블록> · /setblock · /fill · /summon · /kill · /locate <structure|biome|landform> · /seed",
                    ChatTone::System,
                );
            }
        }

        "/pos" => {
            chat.push_msg(
                format!(
                    "현재 위치: X={:.2}, Y={:.2}, Z={:.2} (차원: {})",
                    ctx.player_pos.x,
                    ctx.player_pos.y,
                    ctx.player_pos.z,
                    ctx.dimension.name_ko()
                ),
                ChatTone::System,
            );
        }

        "/seed" => {
            chat.push_msg(format!("월드 시드: {}", ctx.world.seed()), ChatTone::System);
        }

        "/spawnpoint" => {
            let p = if args.len() >= 3 {
                match (
                    parse_coord(args[0], ctx.player_pos.x),
                    parse_coord(args[1], ctx.player_pos.y),
                    parse_coord(args[2], ctx.player_pos.z),
                ) {
                    (Ok(x), Ok(y), Ok(z)) => DVec3::new(x, y, z),
                    (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                        chat.push_msg(e, ChatTone::Error);
                        return outcome;
                    }
                }
            } else {
                *ctx.player_pos
            };
            *ctx.custom_spawn = Some(p);
            chat.push_msg(
                format!("스폰 위치가 ({:.1}, {:.1}, {:.1})로 설정되었습니다.", p.x, p.y, p.z),
                ChatTone::Success,
            );
        }

        "/tp" => {
            if args.len() == 1 && args[0].eq_ignore_ascii_case("spawn") {
                let target = if let Some(sp) = *ctx.custom_spawn {
                    sp
                } else {
                    crate::world::terrain::find_world_spawn(
                        ctx.world.seed(),
                        ctx.world.preset(),
                        ctx.dimension,
                        ctx.world.generator().cities(),
                    )
                    .position
                };
                *ctx.player_pos = ctx.world.ensure_safe_spawn_position(
                    ctx.blocks,
                    target,
                    ctx.eye_height,
                    false,
                );
                ctx.movement.vertical_velocity = 0.0;
                chat.push_msg("스폰 지점으로 순간이동했습니다.", ChatTone::Success);
            } else if args.len() == 1 && (matches!(args[0].to_lowercase().as_str(),
                "village" | "마을" | "city" | "도시" | "garden" | "온실" | "정원")
                || crate::world::caves::Kind::parse(args[0]).is_some())
            {
                let city = args[0].eq_ignore_ascii_case("city") || args[0] == "도시";
                let garden = args[0].eq_ignore_ascii_case("garden") || matches!(args[0], "정원" | "온실");
                let cur_i = IVec3::new(
                    ctx.player_pos.x.floor() as i32,
                    ctx.player_pos.y.floor() as i32,
                    ctx.player_pos.z.floor() as i32,
                );
                if let Some((label, vp)) = locate_nearest_structure(
                    ctx.world.generator(),
                    ctx.world.structures().map(|v| v.as_ref()),
                    cur_i,
                    args[0],
                ) {
                    let cave = crate::world::caves::Kind::parse(args[0])
                        .and_then(|_| ctx.world.generator().cave_cell(vp.x, vp.z));
                    let target = if let Some(site) = cave {
                        *ctx.yaw = site.yaw();
                        *ctx.pitch = -0.36;
                        DVec3::new(vp.x as f64 + 0.5, vp.y as f64 + ctx.eye_height, vp.z as f64 + 0.5)
                    } else if garden {
                        let site = crate::world::structures::garden_in_cell(
                            ctx.world.generator(), ctx.world.structures().map(|m| m.as_ref()), vp,
                        );
                        let gate = site.as_ref().map_or(vp, |s| s.local_position(0, 0, 14));
                        *ctx.yaw = site.as_ref().map_or(-std::f64::consts::FRAC_PI_2, |s| s.entrance_yaw());
                        *ctx.pitch = 0.12;
                        DVec3::new(gate.x as f64 + 0.5, gate.y as f64 + 3.0, gate.z as f64 + 0.5)
                    } else if city && ctx.world.generator().cities() == crate::world::terrain::CityRule::Metropolis {
                        let ([x, y, z], yaw, pitch) = crate::world::metro::spawn();
                        *ctx.yaw = yaw;
                        *ctx.pitch = pitch;
                        DVec3::new(x, y, z)
                    } else if city {
                        *ctx.yaw = -std::f64::consts::FRAC_PI_2;
                        *ctx.pitch = 0.12;
                        DVec3::new(vp.x as f64 + 10.5, vp.y as f64 + 3.0, vp.z as f64 - 16.5)
                    } else {
                        DVec3::new(vp.x as f64 + 0.5, vp.y as f64 + 3.0, vp.z as f64 + 0.5)
                    };
                    *ctx.player_pos = ctx.world.ensure_safe_spawn_position(
                        ctx.blocks,
                        target,
                        ctx.eye_height,
                        false,
                    );
                    ctx.movement.vertical_velocity = 0.0;
                    ctx.movement.fly_vel = DVec3::default();
                    let destination = if cave.is_some() { label } else if garden { "햇살 온실 입구" } else if city { "도시 입구" } else { "마을" };
                    chat.push_msg(
                        format!("가장 가까운 {destination}로 이동했어. 좌표 ({}, {}, {})", vp.x, vp.y, vp.z),
                        ChatTone::Success,
                    );
                } else {
                    chat.push_msg(if city { "이 월드에는 도시가 없어. 월드 목록에서 '도시 시뮬' 월드를 만들어 봐." } else { "현재 위치 근처에서 목적지를 찾지 못했어." }, ChatTone::Warning);
                }
            } else if args.len() >= 3 {
                match (
                    parse_coord(args[0], ctx.player_pos.x),
                    parse_coord(args[1], ctx.player_pos.y),
                    parse_coord(args[2], ctx.player_pos.z),
                ) {
                    (Ok(x), Ok(y), Ok(z)) => {
                        let clamped_y = y.clamp((WORLD_MIN_Y + 2) as f64, (WORLD_MAX_Y + 32) as f64);
                        *ctx.player_pos = DVec3::new(x, clamped_y, z);
                        ctx.movement.vertical_velocity = 0.0;
                        ctx.movement.fly_vel = DVec3::default();
                        chat.push_msg(
                            format!("({x:.1}, {clamped_y:.1}, {z:.1})로 순간이동했습니다."),
                            ChatTone::Success,
                        );
                    }
                    (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                        chat.push_msg(e, ChatTone::Error);
                    }
                }
            } else {
                chat.push_msg("사용법: /tp <x> <y> <z> | /tp spawn | /tp village | /tp city | /tp garden | /tp cave | /tp mine", ChatTone::Error);
            }
        }

        "/time" => {
            if args.is_empty() {
                chat.push_msg("사용법: /time <set|add|query> ...", ChatTone::Error);
            } else {
                match args[0].to_lowercase().as_str() {
                    "query" => {
                        chat.push_msg(
                            format!(
                                "현재 월드 시간: {:.0} 틱 ({})",
                                ctx.clock.ticks(),
                                ctx.clock.formatted_time()
                            ),
                            ChatTone::System,
                        );
                    }
                    "set" if args.len() >= 2 => {
                        let val = match args[1].to_lowercase().as_str() {
                            "sunrise" => Some(0.0),
                            "day" | "morning" => Some(1800.0),
                            "noon" => Some(6000.0),
                            "sunset" | "dusk" => Some(11700.0),
                            "night" => Some(13500.0),
                            "midnight" => Some(18000.0),
                            other => other.parse::<f64>().ok(),
                        };
                        if let Some(t) = val {
                            ctx.clock.set_ticks(t);
                            chat.push_msg(
                                format!("시간을 {:.0} 틱 ({})으로 설정했습니다.", ctx.clock.ticks(), ctx.clock.formatted_time()),
                                ChatTone::Success,
                            );
                        } else {
                            chat.push_msg("알 수 없는 시간 값입니다.", ChatTone::Error);
                        }
                    }
                    "add" if args.len() >= 2 => {
                        if let Ok(delta) = args[1].parse::<f64>() {
                            ctx.clock.step_ticks(delta);
                            chat.push_msg(
                                format!("시간에 {delta:.0} 틱을 더했습니다 ({}).", ctx.clock.formatted_time()),
                                ChatTone::Success,
                            );
                        } else {
                            chat.push_msg("유효한 숫자를 입력하세요.", ChatTone::Error);
                        }
                    }
                    _ => chat.push_msg("사용법: /time <set|add|query> ...", ChatTone::Error),
                }
            }
        }

        "/weather" => {
            if let Some(w) = args.first() {
                let phase = match w.to_lowercase().as_str() {
                    "clear" | "sun" | "맑음" => Some(WeatherPhase::Clear),
                    "cloudy" | "clouds" | "구름" | "흐림" => Some(WeatherPhase::Cloudy),
                    "rain" | "thunder" | "비" => Some(WeatherPhase::GentleRain),
                    "clearing" | "rainbow" | "무지개" => Some(WeatherPhase::Clearing),
                    _ => None,
                };
                if let Some(p) = phase {
                    ctx.weather.set_phase(p);
                    chat.push_msg(
                        format!("날씨를 '{}' 상태로 전환했습니다.", p.label_ko()),
                        ChatTone::Success,
                    );
                } else {
                    chat.push_msg("사용법: /weather <clear|cloudy|rain|clearing>", ChatTone::Error);
                }
            } else {
                chat.push_msg(
                    format!("현재 날씨: {}", ctx.weather.sample().phase.label_ko()),
                    ChatTone::System,
                );
            }
        }

        "/gamemode" | "/gm" => {
            chat.push_msg(format!("현재 월드 모드 · {}", ctx.mode.label()), ChatTone::System);
        }
        "/fly" => {
            ctx.movement.toggle_mode();
            chat.push_msg(format!("이동 모드 · {}", ctx.movement.mode.label_ko()), ChatTone::Success);
        }

        "/give" => {
            if args.is_empty() {
                chat.push_msg("사용법: /give <아이템 이름> [슬롯 1~9]", ChatTone::Error);
            } else {
                let mut query = args[0].to_string();
                let mut slot_opt: Option<usize> = None;
                if let Some(last) = args.last() {
                    if args.len() >= 2 {
                        if let Ok(n) = last.parse::<usize>() {
                            if (1..=9).contains(&n) {
                                slot_opt = Some(n - 1);
                                query = args[..args.len() - 1].join(" ");
                            } else {
                                query = args.join(" ");
                            }
                        } else {
                            query = args.join(" ");
                        }
                    }
                }
                let item = EQUIPMENT_AND_RESOURCES.iter()
                    .find(|def| def.name.eq_ignore_ascii_case(&query) || def.label == query)
                    .map(|def| def.id).or_else(|| ctx.blocks.find_fuzzy(&query));
                if let Some(def) = item.and_then(|id| items::definition(id, ctx.blocks)) {
                    ctx.hotbar.assign_slot(slot_opt.unwrap_or(ctx.hotbar.selected), def.id);
                    chat.push_msg(format!("핫바 {}번에 {} 장착", ctx.hotbar.selected + 1, def.label), ChatTone::Success);
                } else {
                    chat.push_msg(format!("아이템 '{query}'을(를) 찾을 수 없습니다."), ChatTone::Error);
                }
            }
        }

        "/setblock" => {
            if args.len() < 4 {
                chat.push_msg("사용법: /setblock <x> <y> <z> <블록> [keep|replace]", ChatTone::Error);
            } else {
                let bx = ctx.player_pos.x.floor() as i32;
                let by = ctx.player_pos.y.floor() as i32;
                let bz = ctx.player_pos.z.floor() as i32;
                match (
                    parse_block_coord(args[0], bx),
                    parse_block_coord(args[1], by),
                    parse_block_coord(args[2], bz),
                ) {
                    (Ok(x), Ok(y), Ok(z)) => {
                        if !(WORLD_MIN_Y + 1..=WORLD_MAX_Y).contains(&y) {
                            chat.push_msg("유효한 Y 범위 밖입니다.", ChatTone::Error);
                            return outcome;
                        }
                        let blk_q = args[3];
                        let id_opt = if blk_q.eq_ignore_ascii_case("air") {
                            Some(block_id::AIR)
                        } else if blk_q.eq_ignore_ascii_case("water") {
                            Some(block_id::WATER)
                        } else if blk_q.eq_ignore_ascii_case("lava") {
                            Some(block_id::LAVA)
                        } else {
                            ctx.blocks.find_fuzzy(blk_q)
                        };
                        let Some(id) = id_opt else {
                            chat.push_msg(format!("알 수 없는 블록 '{blk_q}'입니다."), ChatTone::Error);
                            return outcome;
                        };
                        let keep = args.get(4).is_some_and(|m| m.eq_ignore_ascii_case("keep"));
                        let cur = ctx.world.get_block(x, y, z, true);
                        if keep && cur != block_id::AIR {
                            chat.push_msg("keep 모드: 대상 위치가 비어 있지 않아 건너뛰었습니다.", ChatTone::Warning);
                            return outcome;
                        }
                        let pos = IVec3::new(x, y, z);
                        let edits = if is_bed(id) {
                            let turns = BedPart::facing(*ctx.yaw).turns;
                            let Some(pair) = ctx.world.plan_bed(ctx.blocks, pos, turns) else {
                                chat.push_msg("잠자리를 놓을 평평한 두 칸이 필요해.", ChatTone::Warning);
                                return outcome;
                            };
                            if keep && pair.iter().any(|e| e.expected != block_id::AIR) {
                                chat.push_msg("keep 모드에서는 두 칸 모두 비어 있어야 해.", ChatTone::Warning);
                                return outcome;
                            }
                            pair.to_vec()
                        } else {
                            let mut edits = vec![BlockEdit { position: pos, expected: cur, replacement: id }];
                            if cur != id {
                                edits.extend(ctx.world.bed_partner_removal(pos, cur));
                            }
                            edits
                        };
                        if ctx.world.apply_block_batch(&edits).status == BlockBatchStatus::Applied {
                            for edit in edits {
                                let p = edit.position;
                                outcome.touched_coords.extend(SectionCoord::mesh_dependents(p));
                                outcome.notify_positions.push(p);
                                for (cp, _) in ctx.world.cascade_unsupported_around(p) {
                                    outcome.touched_coords.extend(SectionCoord::mesh_dependents(cp));
                                    outcome.notify_positions.push(cp);
                                }
                            }
                            chat.push_msg(
                                format!("({x}, {y}, {z})를 '{}'로 변경했습니다.", ctx.blocks.get(id).display_ko),
                                ChatTone::Success,
                            );
                        } else {
                            chat.push_msg("블록 변경 사항이 없습니다.", ChatTone::System);
                        }
                    }
                    (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                        chat.push_msg(e, ChatTone::Error);
                    }
                }
            }
        }

        "/fill" => {
            if args.len() < 7 {
                chat.push_msg(
                    "사용법: /fill <x1> <y1> <z1> <x2> <y2> <z2> <블록> [hollow|outline|keep|replace]",
                    ChatTone::Error,
                );
            } else {
                let bx = ctx.player_pos.x.floor() as i32;
                let by = ctx.player_pos.y.floor() as i32;
                let bz = ctx.player_pos.z.floor() as i32;
                let c1 = (
                    parse_block_coord(args[0], bx),
                    parse_block_coord(args[1], by),
                    parse_block_coord(args[2], bz),
                );
                let c2 = (
                    parse_block_coord(args[3], bx),
                    parse_block_coord(args[4], by),
                    parse_block_coord(args[5], bz),
                );
                let (Ok(x1), Ok(y1), Ok(z1), Ok(x2), Ok(y2), Ok(z2)) =
                    (c1.0, c1.1, c1.2, c2.0, c2.1, c2.2)
                else {
                    chat.push_msg("잘못된 좌표가 포함되어 있습니다.", ChatTone::Error);
                    return outcome;
                };
                let (x0, x1) = (x1.min(x2), x1.max(x2));
                let (y0, y1) = (
                    y1.min(y2).max(WORLD_MIN_Y + 1),
                    y1.max(y2).min(WORLD_MAX_Y),
                );
                let (z0, z1) = (z1.min(z2), z1.max(z2));
                if y0 > y1 {
                    chat.push_msg("채우기 범위가 월드 높이를 벗어났습니다.", ChatTone::Error);
                    return outcome;
                }
                let vol = i64::from(x1 - x0 + 1) * i64::from(y1 - y0 + 1) * i64::from(z1 - z0 + 1);
                if vol > MAX_BATCH_CHANGES as i64 {
                    chat.push_msg(
                        format!("채우기 영역({vol} 블록)이 최대 허용치 {MAX_BATCH_CHANGES} 블록을 초과했습니다."),
                        ChatTone::Error,
                    );
                    return outcome;
                }
                let first = SectionCoord::from_world_block(x0, y0, z0);
                let last = SectionCoord::from_world_block(x1, y1, z1);
                let sections = (last.x - first.x + 1) * (last.y - first.y + 1) * (last.z - first.z + 1);
                if sections as usize > MAX_BATCH_SECTIONS {
                    chat.push_msg(
                        format!("한 번에 최대 {MAX_BATCH_SECTIONS}개 청크에 채울 수 있습니다."),
                        ChatTone::Error,
                    );
                    return outcome;
                }
                let blk_q = args[6];
                let id_opt = if blk_q.eq_ignore_ascii_case("air") {
                    Some(block_id::AIR)
                } else if blk_q.eq_ignore_ascii_case("water") {
                    Some(block_id::WATER)
                } else if blk_q.eq_ignore_ascii_case("lava") {
                    Some(block_id::LAVA)
                } else {
                    ctx.blocks.find_fuzzy(blk_q)
                };
                let Some(id) = id_opt else {
                    chat.push_msg(format!("알 수 없는 블록 '{blk_q}'입니다."), ChatTone::Error);
                    return outcome;
                };
                let mode = args.get(7).map(|m| m.to_lowercase()).unwrap_or_else(|| "replace".into());
                let mut edits = Vec::with_capacity(vol as usize);
                for y in y0..=y1 {
                    for z in z0..=z1 {
                        for x in x0..=x1 {
                            let shell = x == x0 || x == x1 || y == y0 || y == y1 || z == z0 || z == z1;
                            let write_id = match mode.as_str() {
                                "outline" => {
                                    if !shell {
                                        continue;
                                    }
                                    id
                                }
                                "hollow" => {
                                    if shell {
                                        id
                                    } else {
                                        block_id::AIR
                                    }
                                }
                                _ => id,
                            };
                            let expected = ctx.world.get_block(x, y, z, true);
                            if expected != write_id && (mode != "keep" || expected == block_id::AIR) {
                                edits.push(BlockEdit {
                                    position: IVec3::new(x, y, z), expected, replacement: write_id,
                                });
                            }
                        }
                    }
                }
                if is_bed(id) {
                    let tiles = crate::game::build::bed_tiles(
                        edits.iter().filter(|e| e.replacement == id).map(|e| e.position), *ctx.yaw);
                    edits.retain_mut(|e| {
                        if e.replacement != id { return true; }
                        let Some(&part) = tiles.get(&e.position) else { return false };
                        e.replacement = part;
                        e.expected != part
                    });
                }
                let partners: Vec<_> = edits.iter()
                    .filter_map(|e| ctx.world.bed_partner_removal(e.position, e.expected)).collect();
                if !partners.is_empty() {
                    let included: FxHashSet<_> = edits.iter().map(|e| e.position).collect();
                    edits.extend(partners.into_iter().filter(|e| !included.contains(&e.position)));
                }
                let result = ctx.world.apply_block_batch(&edits);
                if !matches!(result.status, BlockBatchStatus::Applied | BlockBatchStatus::NoOp) {
                    chat.push_msg("영역을 채우지 못했습니다. 다시 시도해 주세요.", ChatTone::Error);
                    return outcome;
                }
                for edit in edits {
                    let p = edit.position;
                    outcome.touched_coords.extend(SectionCoord::mesh_dependents(p));
                    if is_fluid(edit.expected) || is_fluid(edit.replacement) || edit.replacement == block_id::AIR {
                        outcome.notify_positions.push(p);
                    }
                    for (removed, _) in ctx.world.cascade_unsupported_around(p) {
                        outcome.touched_coords.extend(SectionCoord::mesh_dependents(removed));
                        outcome.notify_positions.push(removed);
                    }
                }
                chat.push_msg(
                    format!("{}개 블록을 채웠습니다.", result.changed_blocks),
                    ChatTone::Success,
                );
            }
        }

        "/summon" => {
            if args.is_empty() {
                chat.push_msg(
                    "사용법: /summon <sheep|deer|fox|songbird|villager|ember_wisp|starlight_wisp> [x y z]",
                    ChatTone::Error,
                );
            } else if let Some(kind) = EntityKind::from_name(args[0]) {
                let fwd_x = ctx.yaw.cos() * 3.0;
                let fwd_z = ctx.yaw.sin() * 3.0;
                let pos = if args.len() >= 4 {
                    match (
                        parse_coord(args[1], ctx.player_pos.x),
                        parse_coord(args[2], ctx.player_pos.y - ctx.eye_height),
                        parse_coord(args[3], ctx.player_pos.z),
                    ) {
                        (Ok(x), Ok(y), Ok(z)) => DVec3::new(x, y, z),
                        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                            chat.push_msg(e, ChatTone::Error);
                            return outcome;
                        }
                    }
                } else {
                    DVec3::new(
                        ctx.player_pos.x + fwd_x,
                        (ctx.player_pos.y - ctx.eye_height + 0.3).max(WORLD_MIN_Y as f64 + 2.0),
                        ctx.player_pos.z + fwd_z,
                    )
                };
                ctx.entities.summon(kind, pos);
                chat.push_msg(
                    format!("{}을(를) ({:.1}, {:.1}, {:.1})에 소환했습니다.", kind.name_ko(), pos.x, pos.y, pos.z),
                    ChatTone::Success,
                );
            } else {
                chat.push_msg(format!("알 수 없는 엔티티 '{}'입니다.", args[0]), ChatTone::Error);
            }
        }

        "/kill" => {
            if args.is_empty() || args[0].eq_ignore_ascii_case("all") || args[0] == "@e" {
                let n = ctx.entities.kill_matching(None);
                chat.push_msg(format!("엔티티 {n}마리를 제거했습니다."), ChatTone::Success);
            } else if let Some(kind) = EntityKind::from_name(args[0]) {
                let n = ctx.entities.kill_matching(Some(kind));
                chat.push_msg(
                    format!("{} {n}마리를 제거했습니다.", kind.name_ko()),
                    ChatTone::Success,
                );
            } else {
                chat.push_msg(format!("알 수 없는 엔티티 대상 '{}'입니다.", args[0]), ChatTone::Error);
            }
        }

        "/locate" => {
            // `/locate city` and `/locate 사막` work too: a bare name is tried as a biome, a landform, then a structure.
            let explicit = args.first().is_some_and(|a| matches!(a.to_lowercase().as_str(), "structure" | "s" | "biome" | "b" | "landform" | "l"));
            let shorthand: Vec<&str>;
            let args: &[&str] = if !explicit && !args.is_empty() {
                let name = args.join(" ");
                let kind = if Biome::from_name(&name).is_some() { "biome" } else if Landform::from_name(&name).is_some() { "landform" } else { "structure" };
                shorthand = std::iter::once(kind).chain(args.iter().copied()).collect();
                &shorthand
            } else {
                &args
            };
            if args.len() < 2 {
                chat.push_msg("사용법: /locate <structure|biome|landform> <이름>  (예: /locate cave, /locate mine, /locate 화산)", ChatTone::Error);
            } else {
                let cur_i = IVec3::new(
                    ctx.player_pos.x.floor() as i32,
                    ctx.player_pos.y.floor() as i32,
                    ctx.player_pos.z.floor() as i32,
                );
                match args[0].to_lowercase().as_str() {
                    "structure" | "s" => {
                        let q = args[1..].join(" ");
                        if let Some((lbl, p)) = locate_nearest_structure(
                            ctx.world.generator(),
                            ctx.world.structures().map(|v| v.as_ref()),
                            cur_i,
                            &q,
                        ) {
                            let dist = (((p.x - cur_i.x) as f64).powi(2) + ((p.z - cur_i.z) as f64).powi(2)).sqrt();
                            chat.push_msg(
                                format!("가장 가까운 {lbl}: ({}, {}, {}) — 약 {:.0}m 거리", p.x, p.y, p.z, dist),
                                ChatTone::Success,
                            );
                        } else {
                            chat.push_msg(format!("근처에서 '{q}' 구조물을 찾지 못했습니다."), ChatTone::Warning);
                        }
                    }
                    "biome" | "b" => {
                        if ctx.dimension != DimensionId::Overworld {
                            chat.push_msg("바이옴 검색은 지상 세계에서 사용할 수 있습니다.", ChatTone::Warning);
                            return outcome;
                        }
                        let q = args[1..].join(" ");
                        if let Some(biome) = Biome::from_name(&q) {
                            if let Some(p) = locate_nearest_biome(ctx.world.generator(), cur_i, biome) {
                                let dist = (((p.x - cur_i.x) as f64).powi(2) + ((p.z - cur_i.z) as f64).powi(2)).sqrt();
                                chat.push_msg(
                                    format!("가장 가까운 {}: ({}, {}, {}) — 약 {:.0}m 거리", biome.name_ko(), p.x, p.y, p.z, dist),
                                    ChatTone::Success,
                                );
                            } else {
                                chat.push_msg("반경 2400m 내에서 해당 바이옴을 찾지 못했습니다.", ChatTone::Warning);
                            }
                        } else {
                            chat.push_msg(format!("알 수 없는 바이옴 '{q}'입니다."), ChatTone::Error);
                        }
                    }
                    "landform" | "l" => {
                        let q = args[1..].join(" ");
                        let gen = ctx.world.generator();
                        if ctx.dimension != DimensionId::Overworld || !gen.preset().grand() {
                            chat.push_msg("지형 검색은 새 지형으로 만든 월드의 지상에서 쓸 수 있습니다.", ChatTone::Warning);
                        } else if let Some(kind) = Landform::from_name(&q) {
                            if let Some(p) = locate_landform(gen, cur_i, kind) {
                                let dist = (((p.x - cur_i.x) as f64).powi(2) + ((p.z - cur_i.z) as f64).powi(2)).sqrt();
                                chat.push_msg(
                                    format!("가장 가까운 {}: ({}, {}, {}) — 약 {:.0}m 거리", kind.name_ko(), p.x, p.y, p.z, dist),
                                    ChatTone::Success,
                                );
                            } else {
                                chat.push_msg(format!("근처에서 {}을(를) 찾지 못했습니다.", kind.name_ko()), ChatTone::Warning);
                            }
                        } else {
                            chat.push_msg(format!("알 수 없는 지형 '{q}'입니다."), ChatTone::Error);
                        }
                    }
                    _ => chat.push_msg("사용법: /locate <structure|biome|landform> <이름>", ChatTone::Error),
                }
            }
        }

        "/gamerule" => {
            if args.is_empty() {
                chat.push_msg(
                    format!(
                        "doDaylightCycle={}, doWeatherCycle={}, doMobSpawning={}, doFluidFlow={}, randomTickSpeed={}",
                        ctx.gamerules.do_daylight_cycle,
                        ctx.gamerules.do_weather_cycle,
                        ctx.gamerules.do_mob_spawning,
                        ctx.gamerules.do_fluid_flow,
                        ctx.gamerules.random_tick_speed
                    ),
                    ChatTone::System,
                );
            } else {
                let rule = args[0].to_lowercase();
                let val_opt = args.get(1).map(|s| s.to_lowercase());
                match rule.as_str() {
                    "dodaylightcycle" => {
                        if let Some(v) = val_opt.and_then(|s| parse_bool(&s)) {
                            ctx.gamerules.do_daylight_cycle = v;
                            chat.push_msg(format!("doDaylightCycle = {v}"), ChatTone::Success);
                        } else {
                            chat.push_msg(format!("doDaylightCycle = {}", ctx.gamerules.do_daylight_cycle), ChatTone::System);
                        }
                    }
                    "doweathercycle" => {
                        if let Some(v) = val_opt.and_then(|s| parse_bool(&s)) {
                            ctx.gamerules.do_weather_cycle = v;
                            chat.push_msg(format!("doWeatherCycle = {v}"), ChatTone::Success);
                        } else {
                            chat.push_msg(format!("doWeatherCycle = {}", ctx.gamerules.do_weather_cycle), ChatTone::System);
                        }
                    }
                    "domobspawning" => {
                        if let Some(v) = val_opt.and_then(|s| parse_bool(&s)) {
                            ctx.gamerules.do_mob_spawning = v;
                            chat.push_msg(format!("doMobSpawning = {v}"), ChatTone::Success);
                        } else {
                            chat.push_msg(format!("doMobSpawning = {}", ctx.gamerules.do_mob_spawning), ChatTone::System);
                        }
                    }
                    "dofluidflow" => {
                        if let Some(v) = val_opt.and_then(|s| parse_bool(&s)) {
                            ctx.gamerules.do_fluid_flow = v;
                            chat.push_msg(format!("doFluidFlow = {v}"), ChatTone::Success);
                        } else {
                            chat.push_msg(format!("doFluidFlow = {}", ctx.gamerules.do_fluid_flow), ChatTone::System);
                        }
                    }
                    "randomtickspeed" => {
                        if let Some(raw_n) = args.get(1) {
                            if let Ok(n) = raw_n.parse::<u32>() {
                                let clamped = n.min(300);
                                ctx.gamerules.random_tick_speed = clamped;
                                chat.push_msg(format!("randomTickSpeed = {clamped}"), ChatTone::Success);
                            } else {
                                chat.push_msg("유효한 양의 정수를 입력하세요 (0~300).", ChatTone::Error);
                            }
                        } else {
                            chat.push_msg(format!("randomTickSpeed = {}", ctx.gamerules.random_tick_speed), ChatTone::System);
                        }
                    }
                    _ => chat.push_msg(
                        "알 수 없는 게임룰입니다 (doDaylightCycle, doWeatherCycle, doMobSpawning, doFluidFlow, randomTickSpeed).",
                        ChatTone::Error,
                    ),
                }
            }
        }

        "/dimension" | "/dim" => chat.push_msg(
            format!("현재 차원은 {}입니다. 차원문을 향해 상호작용 키를 누르고 문이 열리면 통과하세요.", ctx.dimension.name_ko()),
            ChatTone::System,
        ),

        "/clear" => {
            *ctx.hotbar = HotbarState::default();
            ctx.hotbar.sanitize(ctx.mode);
            chat.push_msg("핫바를 기본 슬롯으로 초기화했습니다.", ChatTone::Success);
        }

        "/clearchat" => {
            chat.messages.clear();
        }

        _ => {
            chat.push_msg(
                format!("알 수 없는 명령어 '{}'입니다. /help 로 목록을 확인하세요.", parts[0]),
                ChatTone::Error,
            );
        }
    }

    outcome
}

fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "true" | "1" | "on" | "yes" => Some(true),
        "false" | "0" | "off" | "no" => Some(false),
        _ => None,
    }
}
