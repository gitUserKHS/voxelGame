use crate::game::clock::WorldClock;
use crate::game::entities::{EntityKind, EntityManager};
use crate::game::player::{HotbarState, MovementMode, PlayerMovementState};
use crate::game::weather::{WeatherController, WeatherPhase};
use crate::world::block::{block_id, is_fluid, is_placeable, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::fluids::FluidSimulator;
use crate::world::structures::locate_nearest_structure;
use crate::world::terrain::{locate_nearest_biome, Biome};
use crate::world::types::{DVec3, IVec3, SectionCoord, WORLD_MAX_Y, WORLD_MIN_Y};
use crate::world::world::World;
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

#[derive(Clone, Debug)]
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
            "/gamemode" | "/gm" if arg_idx == 1 => {
                for s in ["creative", "survival", "walking", "flying"] {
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
                }
                2 if parts.get(1).copied() == Some("structure") => {
                    for s in ["village", "keep", "pyramid", "watchtower", "ember_gate", "aether_gate", "citadel", "pavilion"] {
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
            "/dimension" | "/dim" if arg_idx == 1 => {
                for s in ["overworld", "ember", "aether"] {
                    push_if(s);
                }
            }
            "/tp" if arg_idx == 1 => {
                push_if("spawn");
                push_if("village");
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
    pub custom_spawn: &'a mut Option<DVec3>,
    pub blocks: &'a BlockRegistry,
    pub eye_height: f64,
}

#[derive(Default)]
pub struct CommandExecOutcome {
    pub touched_coords: FxHashSet<SectionCoord>,
    pub notify_positions: Vec<IVec3>,
    pub switch_dimension: Option<DimensionId>,
}

pub fn parse_coord(token: &str, base: f64) -> Result<f64, String> {
    let t = token.trim();
    if t == "~" {
        Ok(base)
    } else if let Some(rest) = t.strip_prefix('~') {
        let delta: f64 = rest
            .parse()
            .map_err(|_| format!("잘못된 상대 좌표: '{t}'"))?;
        Ok(base + delta)
    } else {
        t.parse::<f64>()
            .map_err(|_| format!("잘못된 좌표: '{t}'"))
    }
}

fn parse_block_coord(token: &str, base: i32) -> Result<i32, String> {
    parse_coord(token, base as f64).map(|v| v.floor() as i32)
}

fn push_touched_with_borders(set: &mut FxHashSet<SectionCoord>, p: IVec3, c: SectionCoord) {
    set.insert(c);
    let lx = p.x.rem_euclid(32);
    let ly = p.y.rem_euclid(32);
    let lz = p.z.rem_euclid(32);
    if lx == 0 { set.insert(SectionCoord::new(c.x - 1, c.y, c.z)); }
    if lx == 31 { set.insert(SectionCoord::new(c.x + 1, c.y, c.z)); }
    if ly == 0 { set.insert(SectionCoord::new(c.x, c.y - 1, c.z)); }
    if ly == 31 { set.insert(SectionCoord::new(c.x, c.y + 1, c.z)); }
    if lz == 0 { set.insert(SectionCoord::new(c.x, c.y, c.z - 1)); }
    if lz == 31 { set.insert(SectionCoord::new(c.x, c.y, c.z + 1)); }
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
        chat.push_msg(format!("<다윤> {trimmed}"), ChatTone::Normal);
        return outcome;
    }

    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    let cmd = parts[0].to_lowercase();
    let args = &parts[1..];

    match cmd.as_str() {
        "/help" | "/?" => {
            if let Some(topic) = args.first() {
                let msg = match topic.trim_start_matches('/').to_lowercase().as_str() {
                    "tp" => "사용법: /tp <x> <y> <z> | /tp spawn | /tp village (~ 상대좌표 지원)",
                    "time" => "사용법: /time set <day|noon|sunset|night|midnight|틱> | /time add <틱> | /time query",
                    "weather" => "사용법: /weather <clear|cloudy|rain|clearing>",
                    "gamemode" | "gm" | "fly" => "사용법: /gamemode <creative|survival|walking|flying>",
                    "give" => "사용법: /give <블록명> [슬롯 1~9]",
                    "setblock" => "사용법: /setblock <x> <y> <z> <블록> [keep|replace]",
                    "fill" => "사용법: /fill <x1> <y1> <z1> <x2> <y2> <z2> <블록> [hollow|outline|keep|replace]",
                    "summon" => "사용법: /summon <sheep|deer|fox|songbird|villager|ember_wisp|starlight_wisp> [x y z]",
                    "kill" => "사용법: /kill [엔티티종류|all]",
                    "locate" => "사용법: /locate structure <village|keep|pyramid|watchtower|...> | /locate biome <이름>",
                    "gamerule" => "사용법: /gamerule <doDaylightCycle|doWeatherCycle|doMobSpawning|doFluidFlow|randomTickSpeed> [값]",
                    "dimension" | "dim" => "사용법: /dimension <overworld|ember|aether>",
                    _ => "사용 가능: /tp /time /weather /gamemode /give /setblock /fill /summon /kill /locate /gamerule /dimension /seed /spawnpoint /pos /clear",
                };
                chat.push_msg(msg, ChatTone::System);
            } else {
                chat.push_msg(
                    "=== KoaVoxel 명령어 목록 (/help <명령어> 로 자세히) ===",
                    ChatTone::System,
                );
                chat.push_msg(
                    "이동: /tp <x y z|spawn|village> · /dimension <overworld|ember|aether> · /spawnpoint · /pos",
                    ChatTone::System,
                );
                chat.push_msg(
                    "환경: /time <set|add|query> · /weather <clear|cloudy|rain|clearing> · /gamerule <규칙> <값>",
                    ChatTone::System,
                );
                chat.push_msg(
                    "월드/엔티티: /give <블록> · /setblock · /fill · /summon · /kill · /locate <structure|biome> · /seed",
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
                    crate::world::terrain::find_dimension_spawn(
                        ctx.world.seed(),
                        ctx.world.preset(),
                        ctx.dimension,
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
            } else if args.len() == 1 && args[0].eq_ignore_ascii_case("village") {
                let cur_i = IVec3::new(
                    ctx.player_pos.x.floor() as i32,
                    ctx.player_pos.y.floor() as i32,
                    ctx.player_pos.z.floor() as i32,
                );
                if let Some((_lbl, vp)) = locate_nearest_structure(
                    ctx.world.generator(),
                    ctx.world.structures().map(|v| v.as_ref()),
                    cur_i,
                    "village",
                ) {
                    let target = DVec3::new(vp.x as f64 + 0.5, vp.y as f64 + 3.0, vp.z as f64 + 0.5);
                    *ctx.player_pos = ctx.world.ensure_safe_spawn_position(
                        ctx.blocks,
                        target,
                        ctx.eye_height,
                        false,
                    );
                    ctx.movement.vertical_velocity = 0.0;
                    chat.push_msg(
                        format!("가장 가까운 마을 ({}, {}, {})로 순간이동했습니다.", vp.x, vp.y, vp.z),
                        ChatTone::Success,
                    );
                } else {
                    chat.push_msg("현재 차원에서 마을을 찾지 못했습니다.", ChatTone::Warning);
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
                chat.push_msg("사용법: /tp <x> <y> <z> | /tp spawn | /tp village", ChatTone::Error);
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

        "/gamemode" | "/gm" | "/fly" => {
            let arg = args.first().map(|s| s.to_lowercase());
            if cmd == "/fly" && arg.is_none() {
                ctx.movement.toggle_mode();
                chat.push_msg(
                    format!("이동 모드: {}", ctx.movement.mode.label_ko()),
                    ChatTone::Success,
                );
            } else if let Some(m) = arg.as_deref() {
                match m {
                    "creative" | "c" | "1" | "flying" | "fly" => {
                        ctx.movement.mode = MovementMode::Flying;
                        ctx.movement.vertical_velocity = 0.0;
                        chat.push_msg("비행(크리에이티브) 모드로 전환했습니다.", ChatTone::Success);
                    }
                    "survival" | "s" | "0" | "walking" | "walk" => {
                        ctx.movement.mode = MovementMode::Walking;
                        ctx.movement.vertical_velocity = 0.0;
                        chat.push_msg("걷기(서바이벌) 모드로 전환했습니다.", ChatTone::Success);
                    }
                    _ => chat.push_msg("사용법: /gamemode <creative|survival|walking|flying>", ChatTone::Error),
                }
            } else {
                chat.push_msg("사용법: /gamemode <creative|survival|walking|flying>", ChatTone::Error);
            }
        }

        "/give" => {
            if args.is_empty() {
                chat.push_msg("사용법: /give <블록이름> [슬롯 1~9]", ChatTone::Error);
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
                if let Some(id) = ctx.blocks.find_fuzzy(&query) {
                    if !is_placeable(id) {
                        chat.push_msg("직접 소지할 수 없는 블록입니다 (양동이를 사용하세요!).", ChatTone::Warning);
                    } else {
                        let ok = match slot_opt {
                            Some(s) => ctx.hotbar.assign_slot(s, id),
                            None => ctx.hotbar.assign(id),
                        };
                        if ok {
                            let def = ctx.blocks.get(id);
                            chat.push_msg(
                                format!("핫바 슬롯 {}에 '{}'({})을(를) 지급했습니다.", ctx.hotbar.selected + 1, def.display_ko, def.name),
                                ChatTone::Success,
                            );
                        }
                    }
                } else {
                    chat.push_msg(format!("블록 '{query}'을(를) 찾을 수 없습니다."), ChatTone::Error);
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
                        if let Some(c) = ctx.world.set_block(x, y, z, id) {
                            push_touched_with_borders(&mut outcome.touched_coords, pos, c);
                            outcome.notify_positions.push(pos);
                            for (cp, cc) in ctx.world.cascade_unsupported_around(pos) {
                                push_touched_with_borders(&mut outcome.touched_coords, cp, cc);
                                outcome.notify_positions.push(cp);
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
                let vol = (x1 - x0 + 1) as i64 * (y1 - y0 + 1) as i64 * (z1 - z0 + 1) as i64;
                if vol > 4096 {
                    chat.push_msg(
                        format!("채우기 영역({vol} 블록)이 최대 허용치 4096 블록을 초과했습니다."),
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
                let mut count = 0_usize;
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
                                "keep" => {
                                    if ctx.world.get_block(x, y, z, true) != block_id::AIR {
                                        continue;
                                    }
                                    id
                                }
                                _ => id,
                            };
                            if let Some(c) = ctx.world.set_block(x, y, z, write_id) {
                                let p = IVec3::new(x, y, z);
                                push_touched_with_borders(&mut outcome.touched_coords, p, c);
                                if is_fluid(write_id) || write_id == block_id::AIR {
                                    outcome.notify_positions.push(p);
                                }
                                count += 1;
                            }
                        }
                    }
                }
                chat.push_msg(
                    format!("{count}개 블록을 채웠습니다."),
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
            if args.len() < 2 {
                chat.push_msg("사용법: /locate <structure|biome> <이름>", ChatTone::Error);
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
                    _ => chat.push_msg("사용법: /locate <structure|biome> <이름>", ChatTone::Error),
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

        "/dimension" | "/dim" => {
            if let Some(d) = args.first() {
                let target = match d.to_lowercase().as_str() {
                    "overworld" | "ow" | "earth" | "지상" => Some(DimensionId::Overworld),
                    "ember" | "emberdepths" | "nether" | "심연" => Some(DimensionId::EmberDepths),
                    "aether" | "aetherisles" | "sky" | "천공" => Some(DimensionId::AetherIsles),
                    _ => None,
                };
                if let Some(dim) = target {
                    outcome.switch_dimension = Some(dim);
                    chat.push_msg(format!("{} 차원으로 이동합니다...", dim.name_ko()), ChatTone::Success);
                } else {
                    chat.push_msg("사용법: /dimension <overworld|ember|aether>", ChatTone::Error);
                }
            } else {
                chat.push_msg(format!("현재 차원: {}", ctx.dimension.name_ko()), ChatTone::System);
            }
        }

        "/clear" => {
            *ctx.hotbar = HotbarState::default();
            ctx.hotbar.sanitize();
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
