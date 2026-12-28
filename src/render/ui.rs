use crate::app::input::{keycode_to_str, Action, ControlsConfig};
use crate::app::settings::{CloudStyle, ColorMood, GraphicsPreset, Settings};
use crate::app::state::ScreenState;
use crate::app::world_catalog::WorldMeta;
use crate::game::clock::WorldClock;
use crate::game::commands::{ChatState, ChatTone};
use crate::game::homestead::{Homestead, MAX_HEALTH, MAX_HUNGER, MAX_STAMINA, OFFERS};
use crate::game::items::{self, item, ItemCategory, ItemDefinition, NearbyStations, Station, WorldMode, EQUIPMENT_AND_RESOURCES, RECIPES};
use crate::game::photo::PhotoModeState;
use crate::game::quests::Challenge;
use crate::game::player::{HotbarState, MovementMode};
use crate::game::weather::{WeatherController, WeatherPhase, WeatherSample};
use crate::world::adventure::JournalState;
use crate::world::block::{block_id, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::terrain::{Biome, TerrainPreset};
use crate::world::types::{DVec3, IVec3};
use super::hud::{draw_death, draw_play_hud, draw_title, draw_toolbox, draw_world_select};
pub use super::hud::{DeathInfo, FloatLabel, PlayHud};
use egui::{Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, RichText, Stroke, Vec2};
use winit::keyboard::KeyCode;

pub enum UiCommand {
    None,
    Resume,
    EnterWorld,
    OpenScreen(ScreenState),
    SaveAndReturnTitle,
    SaveAndQuit,
    SwitchWorld(String),
    Craft(usize),
    Trade(usize),
    CreateWorld {
        name: String,
        seed: String,
        preset: TerrainPreset,
        mode: WorldMode,
    },
    CapturePhoto,
    ToggleFullscreen,
    ResetControls,
    SubmitChat(String),
    CloseChat,
    UnequipArmor,
    MarketBuy(usize),
    MarketSell(usize),
    Patronage,
    /// Take items (id, count) out of the open storage box.
    StorageTake(items::ItemId, u16),
    /// Put items (id, count) into the open storage box.
    StorageStore(items::ItemId, u16),
    /// Carve rune index (into `Rune::ALL`) into the held tool.
    Inscribe(usize),
    CityDelivery(usize),
    CityBuy(usize),
    CitySell(usize),
    CityInvest(usize),
    CityClaimDividends,
    /// Lot index and `LotKind::ALL` index.
    CityCommission(usize, usize),
    CityDemolish(usize),
    CityBuild(usize, usize),
    CityPolicy(f32, [f32; 4]),
    CityDonate(usize),
    CityRunForMayor,
    /// Get up again after dying.
    Respawn,
    /// A click in the creative building toolbox.
    Build(crate::game::build::BuildCommand),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    GraphicsShader,
    DisplayAudio,
    Controls,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InventoryFilter {
    All,
    Building,
    Nature,
    Decoration,
    Tools,
    Resources,
}

pub struct UiState {
    pub settings_tab: SettingsTab,
    pub inv_filter: InventoryFilter,
    pub inv_search: String,
    pub show_recipes: bool,
    pub world_mode_filter: Option<WorldMode>,
    pub new_world_mode: WorldMode,
    pub new_world_name: String,
    pub new_world_seed: String,
    pub new_world_preset: TerrainPreset,
    pub rebinding_action: Option<Action>,
    pub toast_text: Option<String>,
    pub toast_timer: f32,
    pub biome_banner: Option<(String, String)>,
    pub biome_banner_timer: f32,
    pub chat: ChatState,
    /// Latest unlocked challenge: icon, title, goal and remaining display time.
    pub achievement: Option<(&'static str, &'static str, &'static str)>,
    pub achievement_timer: f32,
    pub journal_tab: u8,
    pub trade_tab: u8,
    pub city_tab: u8,
    /// Selected lot on the city planning map.
    pub city_lot: usize,
    /// What the planning map colors show: use, occupancy or profit.
    pub city_map: u8,
    /// Mayor policy draft (tax, budget) while editing.
    pub city_policy: Option<(f32, [f32; 4])>,
    /// Material picked in the building toolbox.
    pub build_block: Option<crate::world::types::BlockId>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            settings_tab: SettingsTab::GraphicsShader,
            inv_filter: InventoryFilter::All,
            inv_search: String::new(),
            show_recipes: false,
            world_mode_filter: None,
            new_world_mode: WorldMode::Survival,
            new_world_name: "새 모험 월드".into(),
            new_world_seed: String::new(),
            new_world_preset: TerrainPreset::Grand,
            rebinding_action: None,
            toast_text: None,
            toast_timer: 0.0,
            biome_banner: None,
            biome_banner_timer: 0.0,
            chat: ChatState::default(),
            achievement: None,
            achievement_timer: 0.0,
            journal_tab: 0,
            trade_tab: 1,
            city_tab: 0,
            city_lot: crate::world::metro::CITY_HALL_LOT,
            city_map: 0,
            city_policy: None,
            build_block: None,
        }
    }
}

pub struct AdventureUi<'a> {
    pub mode: WorldMode,
    pub homestead: &'a Homestead,
    pub stamina: f32,
    pub dawn: u64,
    pub prompt: Option<&'a str>,
    pub mining: f32,
    pub stations: NearbyStations,
    pub armor: items::ItemId,
    /// Explorer compass target: Korean label, world bearing (radians, yaw convention) and distance.
    pub compass: Option<(&'static str, f64, f32)>,
    pub spyglass: bool,
    pub bow_charge: f32,
    /// `Some(biting)` while a fishing line is out.
    pub fishing: Option<bool>,
    pub camera_label: &'static str,
    /// The crosshair is hidden when the camera looks back at the player.
    pub crosshair: bool,
    pub challenges: crate::game::quests::ChallengeBook,
    /// Market of the village the player is trading with.
    pub market: Option<&'a crate::game::economy::VillageEconomy>,
    /// City whose hall screen is open.
    pub city: Option<&'a crate::game::city::CityState>,
    /// City the player runs, for the mayor HUD (City worlds only).
    pub mayor_hud: Option<&'a crate::game::city::CityState>,
    /// Absolute in-game hour (for citizen activities).
    pub hour: i64,
    /// Contents of the storage box whose screen is open.
    pub storage: Option<&'a crate::game::alchemy::StorageBox>,
    /// Bookshelves around the open inscription table.
    pub shelves: u32,
    /// Breath left underwater (seconds, 10 = full).
    pub air: f32,
    /// Fighting, rewards, death and building tools.
    pub play: PlayHud<'a>,
}

impl UiState {
    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast_text = Some(msg.into());
        self.toast_timer = 3.2;
    }

    pub fn show_biome_banner(&mut self, ko: impl Into<String>, en: impl Into<String>) {
        self.biome_banner = Some((ko.into(), en.into()));
        self.biome_banner_timer = 3.8;
    }

    pub fn show_achievement(&mut self, icon: &'static str, title: &'static str, goal: &'static str) {
        self.achievement = Some((icon, title, goal));
        self.achievement_timer = 4.5;
    }

    pub fn tick(&mut self, dt: f32) {
        self.chat.tick(dt);
        if self.achievement_timer > 0.0 {
            self.achievement_timer -= dt;
            if self.achievement_timer <= 0.0 {
                self.achievement = None;
            }
        }
        if self.toast_timer > 0.0 {
            self.toast_timer -= dt;
            if self.toast_timer <= 0.0 {
                self.toast_text = None;
            }
        }
        if self.biome_banner_timer > 0.0 {
            self.biome_banner_timer -= dt;
            if self.biome_banner_timer <= 0.0 {
                self.biome_banner = None;
            }
        }
    }
}

pub(super) fn title_family() -> FontFamily {
    FontFamily::Name("title".into())
}

pub fn configure_korean_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\malgun.ttf",
        r"C:\Windows\Fonts\malgunbd.ttf",
        r"C:\Windows\Fonts\NanumGothic.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "korean".to_owned(),
                FontData::from_owned(bytes).into(),
            );
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "korean".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "korean".to_owned());
            log::info!("Loaded Korean UI font: {path}");
            break;
        }
    }
    // Bold face for big titles; falls back to the regular one.
    let mut title = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\malgunbd.ttf") {
        fonts.font_data.insert("korean_bold".to_owned(), FontData::from_owned(bytes).into());
        title.insert(0, "korean_bold".to_owned());
    }
    fonts.families.insert(title_family(), title);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.animation_time = 0.0;
    style.visuals.window_corner_radius = CornerRadius::same(14);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(8);
    style.visuals.selection.bg_fill = Color32::from_rgb(222, 165, 74);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(255, 232, 175));
    ctx.set_style(style);
}

pub(super) fn glass_frame() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(14, 18, 26, 236))
        .stroke(Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(245, 206, 132, 130)))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::same(20))
}

pub(super) fn pill_frame() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(16, 20, 28, 185))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 42)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 7))
}

#[allow(clippy::too_many_arguments)]
pub fn build_ui(
    ctx: &egui::Context,
    screen: ScreenState,
    ui_state: &mut UiState,
    settings: &mut Settings,
    controls: &mut ControlsConfig,
    hotbar: &mut HotbarState,
    adventure: AdventureUi<'_>,
    clock: &mut WorldClock,
    weather_ctrl: &mut WeatherController,
    weather_sample: WeatherSample,
    photo: &mut PhotoModeState,
    journal: &JournalState,
    blocks: &BlockRegistry,
    block_icons: &[egui::TextureHandle],
    worlds: &[WorldMeta],
    active_world_id: &str,
    dimension: DimensionId,
    movement_mode: MovementMode,
    is_fast: bool,
    is_sneaking: bool,
    is_swimming: bool,
    hide_hud: bool,
    player_pos: DVec3,
    biome: Option<Biome>,
    yaw: f64,
    sun_azimuth: f64,
    is_day: bool,
    horizon_m: f32,
    in_flight_chunks: usize,
    entity_count: usize,
    target_entity_hud: Option<(&str, f32, f32)>,
    fps: f32,
    frame_ms: f32,
    gpu_name: &str,
    backend_name: &str,
    uploaded_chunks: usize,
    visible_chunks: usize,
    last_pressed_key: Option<KeyCode>,
) -> UiCommand {
    let mut cmd = UiCommand::None;
    let zoom = settings.ui_scale.clamp(0.75, 2.0);
    if (ctx.zoom_factor() - zoom).abs() > 0.001 {
        ctx.set_zoom_factor(zoom);
    }

    // Handle active key rebinding capture
    if let (Some(action), Some(kc)) = (ui_state.rebinding_action, last_pressed_key) {
        if kc == KeyCode::Escape {
            ui_state.rebinding_action = None;
        } else if let Some(name) = keycode_to_str(kc) {
            controls.bindings.insert(action, name.to_string());
            ui_state.rebinding_action = None;
            ui_state.show_toast(format!("{} 키가 {}로 변경되었습니다", action.label_ko(), name));
        }
    }

    match screen {
        ScreenState::Title => draw_title(ctx, worlds, active_world_id, gpu_name, &mut cmd),

        ScreenState::WorldSelect => draw_world_select(ctx, ui_state, worlds, active_world_id, &mut cmd),

        ScreenState::Death => match adventure.play.death {
            Some(info) => draw_death(ctx, info, &mut cmd),
            None => cmd = UiCommand::Resume,
        },

        ScreenState::Toolbox => {
            draw_toolbox(ctx, ui_state, adventure.play.tools, hotbar, blocks, block_icons, &mut cmd);
            draw_hotbar(ctx, hotbar, blocks, block_icons, adventure.mode);
        }

        ScreenState::Playing | ScreenState::Chat => {
            if !hide_hud {
                // Minimalist crisp crosshair & optional target entity nameplate
                if screen == ScreenState::Playing && settings.show_crosshair && adventure.crosshair {
                    let painter = ctx.layer_painter(egui::LayerId::background());
                    let center = ctx.screen_rect().center();
                    let col = Color32::from_rgba_unmultiplied(255, 255, 255, 210);
                    let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, 130);
                    painter.line_segment([center - Vec2::new(8.0, 0.0), center + Vec2::new(8.0, 0.0)], Stroke::new(3.0_f32, shadow));
                    painter.line_segment([center - Vec2::new(0.0, 8.0), center + Vec2::new(0.0, 8.0)], Stroke::new(3.0_f32, shadow));
                    painter.line_segment([center - Vec2::new(7.0, 0.0), center + Vec2::new(7.0, 0.0)], Stroke::new(1.5_f32, col));
                    painter.line_segment([center - Vec2::new(0.0, 7.0), center + Vec2::new(0.0, 7.0)], Stroke::new(1.5_f32, col));

                    if let Some((e_name, e_hp, e_max)) = target_entity_hud {
                        let frac = (e_hp / e_max.max(1.0)).clamp(0.0, 1.0);
                        let box_rect = egui::Rect::from_center_size(
                            center + Vec2::new(0.0, 28.0),
                            Vec2::new(118.0, 26.0),
                        );
                        painter.rect_filled(box_rect, CornerRadius::same(7), Color32::from_rgba_unmultiplied(14, 18, 26, 185));
                        painter.rect_stroke(
                            box_rect,
                            CornerRadius::same(7),
                            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
                            egui::StrokeKind::Inside,
                        );
                        painter.text(
                            egui::pos2(box_rect.center().x, box_rect.top() + 8.0),
                            Align2::CENTER_CENTER,
                            format!("{e_name}  {:.0}/{:.0}", e_hp.ceil(), e_max),
                            egui::FontId::proportional(11.0),
                            Color32::from_rgb(245, 240, 228),
                        );
                        let bar_bg = egui::Rect::from_min_size(
                            egui::pos2(box_rect.left() + 8.0, box_rect.bottom() - 8.0),
                            Vec2::new(box_rect.width() - 16.0, 4.0),
                        );
                        painter.rect_filled(bar_bg, CornerRadius::same(2), Color32::from_rgba_unmultiplied(40, 20, 24, 220));
                        let mut bar_fg = bar_bg;
                        bar_fg.set_width(bar_bg.width() * frac);
                        painter.rect_filled(bar_fg, CornerRadius::same(2), Color32::from_rgb(232, 74, 68));
                    }
                }

                // Top-left status pill
                egui::Area::new("hud_top".into())
                    .anchor(Align2::LEFT_TOP, Vec2::new(14.0, 14.0))
                    .show(ctx, |ui| {
                        pill_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let mode_text = if is_swimming {
                                    "수영".to_string()
                                } else if is_sneaking {
                                    "걷기 · 웅크리기".to_string()
                                } else if is_fast {
                                    format!("{} · 빠름", movement_mode.label_ko())
                                } else {
                                    movement_mode.label_ko().to_string()
                                };
                                let pause_mark = if clock.paused { " (일시정지)" } else { "" };
                                let biome_label = biome.map(|b| format!("  |  {}", b.name_ko()))
                                    .unwrap_or_default();
                                ui.label(
                                    RichText::new(format!(
                                        "🕒 {}{}  |  {}  |  {}{}  |  {}",
                                        clock.formatted_time(),
                                        pause_mark,
                                        weather_sample.phase.label_ko(),
                                        dimension.name_ko(),
                                        biome_label,
                                        mode_text
                                    ))
                                    .size(13.0)
                                    .color(Color32::from_rgb(238, 242, 248)),
                                );
                            });
                        });
                    });

                if let Some(city) = adventure.mayor_hud {
                    let key = controls.bindings.get(&Action::OpenCityHall).map_or("", |k| k.trim_start_matches("Key"));
                    draw_mayor_hud(ctx, city, key);
                }

                // Top-center minimalist frosted-glass compass strip + sun/moon marker
                draw_compass_strip(ctx, yaw, sun_azimuth, is_day, adventure.compass);

                // Optional poetic biome entry banner
                if let Some((b_ko, b_en)) = &ui_state.biome_banner {
                    let alpha = (ui_state.biome_banner_timer / 0.7).clamp(0.0, 1.0);
                    let a_u8 = (alpha * 225.0) as u8;
                    egui::Area::new("biome_banner".into())
                        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 56.0))
                        .show(ctx, |ui| {
                            Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(14, 18, 26, (alpha * 175.0) as u8))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(248, 212, 138, (alpha * 110.0) as u8)))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(egui::Margin::symmetric(18, 8))
                                .show(ui, |ui| {
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(b_ko)
                                                .size(16.0)
                                                .strong()
                                                .color(Color32::from_rgba_unmultiplied(255, 232, 178, a_u8)),
                                        );
                                        ui.label(
                                            RichText::new(b_en)
                                                .size(11.0)
                                                .color(Color32::from_rgba_unmultiplied(195, 206, 224, a_u8)),
                                        );
                                    });
                                });
                        });
                }

                // Top-right quick controls hint
                egui::Area::new("hud_hint".into())
                    .anchor(Align2::RIGHT_TOP, Vec2::new(-14.0, 14.0))
                    .show(ctx, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        pill_frame().show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{}  ·  🎥 {} (F5)", if adventure.mode.creative() {
                                    "Space×2 비행 · V 설계 도구 · E 가방"
                                } else {
                                    "Ctrl 달리기 · E 가방 · J 일지"
                                }, adventure.camera_label))
                                    .size(12.0)
                                    .color(Color32::from_rgb(205, 215, 228)),
                            );
                        });
                    });

                draw_hotbar(ctx, hotbar, blocks, block_icons, adventure.mode);

                // Passive fading chat overlay in Playing mode
                if screen == ScreenState::Playing {
                    let recent: Vec<_> = ui_state
                        .chat
                        .messages
                        .iter()
                        .rev()
                        .filter(|m| m.age < 9.5)
                        .take(7)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    if !recent.is_empty() {
                        egui::Area::new("chat_passive".into())
                            .anchor(Align2::LEFT_BOTTOM, Vec2::new(14.0, -96.0))
                            .show(ctx, |ui| {
                                ui.set_max_width(540.0);
                                Frame::new()
                                    .fill(Color32::from_rgba_unmultiplied(12, 16, 24, 150))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        for m in recent {
                                            let fade = if m.age > 8.0 {
                                                ((9.5 - m.age) / 1.5).clamp(0.0, 1.0)
                                            } else {
                                                1.0
                                            };
                                            let col = chat_tone_color(m.tone, (fade * 245.0) as u8);
                                            ui.label(RichText::new(&m.text).size(13.0).color(col));
                                        }
                                    });
                            });
                    }
                }
            }

            if screen == ScreenState::Chat {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
                    ui_state.chat.apply_tab_complete(blocks);
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
                    ui_state.chat.history_up();
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
                    ui_state.chat.history_down();
                }
                ui_state.chat.update_suggestions(blocks);

                egui::Area::new("chat_overlay".into())
                    .anchor(Align2::LEFT_BOTTOM, Vec2::new(14.0, -94.0))
                    .show(ctx, |ui| {
                        ui.set_width(560.0);
                        Frame::new()
                            .fill(Color32::from_rgba_unmultiplied(12, 16, 24, 215))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 206, 132, 100)))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(egui::Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                let hist: Vec<_> = ui_state
                                    .chat
                                    .messages
                                    .iter()
                                    .rev()
                                    .take(14)
                                    .collect::<Vec<_>>()
                                    .into_iter()
                                    .rev()
                                    .collect();
                                egui::ScrollArea::vertical()
                                    .max_height(210.0)
                                    .stick_to_bottom(true)
                                    .show(ui, |ui| {
                                        for m in hist {
                                            ui.label(
                                                RichText::new(&m.text)
                                                    .size(13.0)
                                                    .color(chat_tone_color(m.tone, 245)),
                                            );
                                        }
                                    });
                                ui.add_space(6.0);
                                if !ui_state.chat.suggestions.is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new("Tab 완성:")
                                                .size(11.0)
                                                .color(Color32::from_rgb(175, 190, 210)),
                                        );
                                        for s in &ui_state.chat.suggestions {
                                            ui.label(
                                                RichText::new(s)
                                                    .size(11.5)
                                                    .monospace()
                                                    .color(Color32::from_rgb(252, 224, 152)),
                                            );
                                        }
                                    });
                                    ui.add_space(4.0);
                                }

                                let edit = egui::TextEdit::singleline(&mut ui_state.chat.input)
                                    .id_source("chat_input_box")
                                    .desired_width(532.0)
                                    .hint_text("메시지 또는 /명령어 입력 (Enter 전송 · Tab 자동완성 · Esc 닫기)")
                                    .lock_focus(true);
                                let resp = ui.add(edit);
                                if ui_state.chat.request_focus {
                                    resp.request_focus();
                                    ui_state.chat.request_focus = false;
                                }
                                if ui_state.chat.move_cursor_end {
                                    if let Some(mut state) = egui::TextEdit::load_state(ctx, resp.id) {
                                        let ccursor = egui::text::CCursor::new(ui_state.chat.input.chars().count());
                                        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(ccursor)));
                                        state.store(ctx, resp.id);
                                    }
                                    ui_state.chat.move_cursor_end = false;
                                }
                                if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    let text = std::mem::take(&mut ui_state.chat.input);
                                    if text.trim().is_empty() {
                                        cmd = UiCommand::CloseChat;
                                    } else {
                                        cmd = UiCommand::SubmitChat(text);
                                    }
                                }
                            });
                    });
            }

            // Optional F3 telemetry
            if settings.show_debug_f3 {
                egui::Area::new("hud_f3".into())
                    .anchor(Align2::LEFT_TOP, Vec2::new(14.0, 56.0))
                    .show(ctx, |ui| {
                        pill_frame().show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "FPS: {fps:.0} ({frame_ms:.2} ms)\nGPU: {gpu_name} ({backend_name})\nChunks: {visible_chunks} visible / {uploaded_chunks} GPU  (Queue: {in_flight_chunks})\nDim: {}  |  Entities: {entity_count}  |  Horizon: {horizon_m:.0} m\nMood: {}  |  Pos: ({:.1}, {:.1}, {:.1})",
                                    dimension.name_en(),
                                    settings.color_mood.label_ko(),
                                    player_pos.x, player_pos.y, player_pos.z
                                ))
                                .size(12.0)
                                .monospace()
                                .color(Color32::from_rgb(200, 230, 210)),
                            );
                        });
                    });
            }
        }

        ScreenState::Pause => {
            egui::Area::new("pause_dim".into()).order(egui::Order::Background).show(ctx, |ui| {
                ui.painter().rect_filled(ctx.screen_rect(), 0.0, Color32::from_black_alpha(110));
            });
            egui::Window::new("pause_menu")
                .title_bar(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(glass_frame())
                .show(ctx, |ui| {
                    ui.set_width(560.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(270.0);
                            ui.label(RichText::new("일시정지").size(26.0).strong().color(Color32::from_rgb(252, 224, 152)));
                            ui.label(RichText::new(format!("{} · {}일째 · {}", adventure.mode.label(), adventure.dawn + 1, dimension.name_ko()))
                                .color(Color32::from_gray(190)));
                            ui.add_space(12.0);
                            let bs = Vec2::new(262.0, 38.0);
                            let big = |text: &str| egui::Button::new(RichText::new(text).size(15.0));
                            if ui.add_sized(bs, big("▶  계속하기 (Esc)")).clicked() {
                                cmd = UiCommand::Resume;
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let half = Vec2::new(129.0, 34.0);
                                if ui.add_sized(half, egui::Button::new("🎒 인벤토리 (E)")).clicked() {
                                    cmd = UiCommand::OpenScreen(ScreenState::Inventory);
                                }
                                if ui.add_sized(half, egui::Button::new("📖 일지 (J)")).clicked() {
                                    cmd = UiCommand::OpenScreen(ScreenState::Journal);
                                }
                            });
                            ui.horizontal(|ui| {
                                let half = Vec2::new(129.0, 34.0);
                                if ui.add_sized(half, egui::Button::new("📷 포토 모드 (F6)")).clicked() {
                                    cmd = UiCommand::OpenScreen(ScreenState::PhotoMode);
                                }
                                if ui.add_sized(half, egui::Button::new("✨ 설정 (F10)")).clicked() {
                                    cmd = UiCommand::OpenScreen(ScreenState::Settings);
                                }
                            });
                            ui.add_space(10.0);
                            if ui.add_sized(bs, egui::Button::new("💾 저장 후 타이틀로")).clicked() {
                                cmd = UiCommand::SaveAndReturnTitle;
                            }
                            if ui.add_sized(bs, egui::Button::new("저장 후 게임 종료")).clicked() {
                                cmd = UiCommand::SaveAndQuit;
                            }
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                            ui.label(RichText::new("🏆 모험 진행도").strong().color(Color32::from_rgb(252, 224, 152)));
                            let done = adventure.challenges.count();
                            ui.add(egui::ProgressBar::new(done as f32 / Challenge::ALL.len() as f32)
                                .desired_width(240.0)
                                .fill(Color32::from_rgb(222, 165, 74))
                                .text(format!("{done} / {}", Challenge::ALL.len())));
                            ui.add_space(4.0);
                            ui.label(RichText::new("다음 도전").small().color(Color32::from_gray(170)));
                            for c in Challenge::PATH.iter().chain(Challenge::ALL.iter().filter(|c| !Challenge::PATH.contains(c))).filter(|c| !adventure.challenges.has(**c)).take(4) {
                                ui.label(RichText::new(format!("{}  {} — {}", c.icon(), c.title(), c.goal())).size(12.0)
                                    .color(Color32::from_gray(215)));
                            }
                            ui.add_space(8.0);
                            ui.label(RichText::new("⌨ 단축키").strong().color(Color32::from_rgb(252, 224, 152)));
                            for line in ["F5 시점 전환 · F1 HUD 숨기기", "F2 스크린샷 · F6 포토 모드", "T 채팅 · / 명령어 · F3 디버그"] {
                                ui.label(RichText::new(line).size(12.0).color(Color32::from_gray(200)));
                            }
                        });
                    });
                });
        }

        ScreenState::Settings => {
            egui::Window::new("settings_panel")
                .title_bar(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(glass_frame())
                .show(ctx, |ui| {
                    ui.set_width(580.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("셰이더 & 환경 설정").size(22.0).strong().color(Color32::from_rgb(252, 224, 152)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("× 닫기 (Esc)").clicked() {
                                cmd = UiCommand::Resume;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ui_state.settings_tab, SettingsTab::GraphicsShader, "✨ 셰이더 & 그래픽");
                        ui.selectable_value(&mut ui_state.settings_tab, SettingsTab::DisplayAudio, "🖥 화면 & 오디오");
                        ui.selectable_value(&mut ui_state.settings_tab, SettingsTab::Controls, "🎮 조작 키");
                    });
                    ui.separator();

                    egui::ScrollArea::vertical().max_height(410.0).show(ui, |ui| {
                        match ui_state.settings_tab {
                            SettingsTab::GraphicsShader => {
                                ui.horizontal(|ui| {
                                    ui.label("품질 프리셋:");
                                    for p in [GraphicsPreset::Fast, GraphicsPreset::Balanced, GraphicsPreset::CinematicUltra] {
                                        if ui.selectable_label(settings.preset == p, p.label_ko()).clicked() {
                                            settings.apply_preset(p);
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label("색감 무드:");
                                    for m in [ColorMood::WarmCinematic, ColorMood::NaturalPhotoreal, ColorMood::DreamySolas] {
                                        ui.selectable_value(&mut settings.color_mood, m, m.label_ko());
                                    }
                                });
                                ui.add_space(6.0);
                                ui.add(egui::Slider::new(&mut settings.view_radius, 3..=16).text("시야 거리 (청크)"));

                                ui.horizontal(|ui| {
                                    ui.label("CSM 그림자:");
                                    ui.selectable_value(&mut settings.shadow_quality, 0, "끄기");
                                    ui.selectable_value(&mut settings.shadow_quality, 1, "보통 (2-Cascade)");
                                    ui.selectable_value(&mut settings.shadow_quality, 2, "고품질 (3-Cascade)");
                                });
                                ui.horizontal(|ui| {
                                    ui.label("구름 표현:");
                                    for cs in [CloudStyle::Volumetric3D, CloudStyle::VoxelWorld, CloudStyle::Off] {
                                        ui.selectable_value(&mut settings.cloud_style, cs, cs.label_ko());
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("물 셰이더:");
                                    ui.selectable_value(&mut settings.water_quality, 0, "기본");
                                    ui.selectable_value(&mut settings.water_quality, 1, "굴절+코스틱스");
                                    ui.selectable_value(&mut settings.water_quality, 2, "울트라 (SSR 반사)");
                                });
                                ui.horizontal(|ui| {
                                    ui.label("볼류메트릭 빛줄기:");
                                    ui.selectable_value(&mut settings.godrays_quality, 0, "끄기");
                                    ui.selectable_value(&mut settings.godrays_quality, 1, "보통");
                                    ui.selectable_value(&mut settings.godrays_quality, 2, "고품질");
                                });

                                ui.checkbox(&mut settings.gtao_enabled, "GTAO (화면 공간 주변광 차폐)");
                                ui.checkbox(&mut settings.reduce_glare, "눈부심 완화 (Reduce Glare)");
                                ui.add(egui::Slider::new(&mut settings.bloom_strength, 0.0..=1.8).text("블룸 강도"));
                                ui.add(egui::Slider::new(&mut settings.exposure_ev, -2.0..=2.0).text("노출 (Exposure EV)"));
                                ui.add(egui::Slider::new(&mut settings.fog_density, 0.0..=2.0).text("대기 안개 밀도"));
                            }
                            SettingsTab::DisplayAudio => {
                                ui.horizontal(|ui| {
                                    if ui.button(if settings.fullscreen { "전체화면: 켜짐 (F11 전환)" } else { "전체화면: 창모드 (F11 전환)" }).clicked() {
                                        cmd = UiCommand::ToggleFullscreen;
                                    }
                                    ui.checkbox(&mut settings.vsync, "수직 동기화 (VSync)");
                                });
                                ui.horizontal(|ui| {
                                    ui.label("화면 글자 크기:");
                                    for (scale, label) in [(0.85, "작게"), (1.0, "보통"), (1.2, "크게"), (1.45, "아주 크게")] {
                                        if ui.selectable_label((settings.ui_scale - scale).abs() < 0.01, label).clicked() {
                                            settings.ui_scale = scale;
                                        }
                                    }
                                });
                                ui.add(egui::Slider::new(&mut settings.fov_degrees, 55.0..=100.0).text("시야각 (FOV)"));
                                ui.add(egui::Slider::new(&mut settings.mouse_sensitivity, 0.0003..=0.005).text("마우스 감도"));
                                ui.checkbox(&mut settings.invert_y, "마우스 상하 반전");
                                ui.checkbox(&mut settings.show_crosshair, "조준선 표시");
                                ui.checkbox(&mut settings.show_debug_f3, "성능 오버레이 (F3)");
                                ui.separator();
                                ui.add(egui::Slider::new(&mut settings.master_volume, 0.0..=1.0).text("마스터 볼륨"));
                                ui.add(egui::Slider::new(&mut settings.music_volume, 0.0..=1.0).text("배경 음악"));
                                ui.add(egui::Slider::new(&mut settings.ambient_volume, 0.0..=1.0).text("바람 / 빗소리"));
                                ui.add(egui::Slider::new(&mut settings.sfx_volume, 0.0..=1.0).text("효과음"));
                            }
                            SettingsTab::Controls => {
                                if let Some(act) = ui_state.rebinding_action {
                                    ui.colored_label(
                                        Color32::from_rgb(255, 220, 120),
                                        format!("'{}' 에 할당할 새 키를 누르세요 (Esc 취소)...", act.label_ko()),
                                    );
                                }
                                for action in Action::ALL {
                                    ui.horizontal(|ui| {
                                        ui.label(format!("{:<18}", action.label_ko()));
                                        let cur = controls
                                            .bindings
                                            .get(&action)
                                            .map(|s| s.as_str())
                                            .unwrap_or("-");
                                        if ui.button(format!("[ {cur} ]")).clicked() {
                                            ui_state.rebinding_action = Some(action);
                                        }
                                    });
                                }
                                ui.add_space(8.0);
                                if ui.button("기본값으로 초기화").clicked() {
                                    cmd = UiCommand::ResetControls;
                                }
                            }
                        }
                    });
                });
        }

        ScreenState::Inventory => {
            egui::Window::new("inventory")
                .title_bar(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
                .show(ctx, |ui| {
                    ui.set_width(604.0_f32.min((ctx.screen_rect().width() - 35.0).max(220.0)));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("인벤토리").size(22.0).strong().color(Color32::from_rgb(252, 224, 152)));
                        ui.label(adventure.mode.label());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("닫기").clicked() { cmd = UiCommand::Resume; }
                        });
                    });
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        for (filter, label) in [(InventoryFilter::All, "전체"), (InventoryFilter::Building, "건축"),
                            (InventoryFilter::Nature, "자연"), (InventoryFilter::Decoration, "꾸미기"),
                            (InventoryFilter::Tools, "도구"), (InventoryFilter::Resources, "재료")]
                        {
                            ui.selectable_value(&mut ui_state.inv_filter, filter, label);
                        }
                        ui.add(egui::TextEdit::singleline(&mut ui_state.inv_search)
                            .desired_width(136.0).hint_text("이름으로 검색"));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("핫바");
                        for slot in 0..hotbar.slots.len() {
                            let owned = items::definition(hotbar.slots[slot], blocks).map_or("빈손", |d| d.label);
                            if ui.selectable_label(hotbar.selected == slot, (slot + 1).to_string()).on_hover_text(owned).clicked() {
                                hotbar.select(slot);
                            }
                        }
                        ui.label(format!("{}번 슬롯에 장착", hotbar.selected + 1));
                        if ui.small_button("비우기").clicked() { hotbar.assign(items::EMPTY); }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("🛡 장비");
                        match items::definition(hotbar.armor, blocks).filter(|_| hotbar.armor != items::EMPTY) {
                            Some(def) => {
                                ui.label(RichText::new(format!("{} (피해 -{:.0}%)", def.label, items::armor_protection(def.id) * 100.0))
                                    .color(Color32::from_rgb(200, 230, 236)));
                                if ui.small_button("벗기").clicked() {
                                    cmd = UiCommand::UnequipArmor;
                                }
                            }
                            None => {
                                ui.label(RichText::new("갑옷 없음 · 갑옷을 들고 우클릭하면 입어").color(Color32::from_gray(160)));
                            }
                        }
                    });
                    let query = ui_state.inv_search.trim().to_lowercase();
                    let items = if adventure.mode.creative() {
                        blocks.placeable_blocks().filter_map(|def| items::definition(def.id, blocks))
                            .chain(EQUIPMENT_AND_RESOURCES).collect::<Vec<_>>()
                    } else {
                        let mut owned: Vec<_> = hotbar.contents().iter().filter_map(|stack| items::definition(stack.item, blocks)).collect();
                        owned.sort_by_key(|def| def.id);
                        owned
                    };
                    let visible: Vec<_> = items.into_iter().filter(|def| {
                        let category = match ui_state.inv_filter {
                            InventoryFilter::All => true,
                            InventoryFilter::Building => def.category == ItemCategory::Building,
                            InventoryFilter::Nature => def.category == ItemCategory::Nature,
                            InventoryFilter::Decoration => def.category == ItemCategory::Decoration,
                            InventoryFilter::Tools => def.category == ItemCategory::Tool,
                            InventoryFilter::Resources => def.category == ItemCategory::Resource,
                        };
                        category && (query.is_empty() || def.label.contains(&query) || def.name.contains(&query))
                    }).collect();
                    ui.separator();
                    if visible.is_empty() {
                        ui.label(if hotbar.contents().is_empty() && !adventure.mode.creative() && query.is_empty() {
                            "빈 인벤토리야. 나무를 길게 눌러 부순 뒤 가까이 가서 통나무를 주워."
                        } else { "조건에 맞는 아이템이 없어." });
                    }
                    let columns = ((ui.available_width() + 6.0) / 87.0).floor().clamp(2.0, 7.0) as usize;
                    egui::ScrollArea::vertical().max_height((ctx.screen_rect().height() * 0.37).min(310.0)).show(ui, |ui| {
                        egui::Grid::new("unified_item_grid").spacing(Vec2::new(6.0, 6.0)).show(ui, |ui| {
                            for (index, def) in visible.iter().copied().enumerate() {
                                if draw_item_tile(ui, def, adventure.mode, hotbar, block_icons) {
                                    hotbar.assign(def.id);
                                }
                                if (index + 1) % columns == 0 { ui.end_row(); }
                            }
                        });
                    });
                    if !adventure.mode.creative() {
                        ui.separator();
                        ui.toggle_value(&mut ui_state.show_recipes, "제작");
                        if ui_state.show_recipes {
                            let stations = adventure.stations;
                            ui.horizontal_wrapped(|ui| {
                                for (station, near) in [(Station::Workbench, stations.workbench), (Station::Kiln, stations.kiln), (Station::Cauldron, stations.cauldron)] {
                                    let color = if near { Color32::from_rgb(140, 214, 150) } else { Color32::from_gray(150) };
                                    ui.label(RichText::new(format!("{} {}", if near { "●" } else { "○" }, station.label())).color(color));
                                }
                                ui.small("작업대·화덕·약초 가마솥은 근처 4칸 안에 있어야 써.");
                            });
                            let mut recipes: Vec<_> = RECIPES.iter().enumerate()
                                .filter(|(_, recipe)| recipe.result.item != block_id::OAK_PLANKS
                                    || recipe.inputs[0].0 == block_id::LOG
                                    || hotbar.count(recipe.inputs[0].0) > 0)
                                .map(|(index, recipe)| {
                                    let enough = hotbar.can_exchange(recipe.inputs, recipe.result);
                                    (index, recipe, enough, enough && stations.has(recipe.station))
                                })
                                .collect();
                            recipes.sort_by_key(|&(_, recipe, enough, ready)| (!ready, !enough, !stations.has(recipe.station)));
                            egui::ScrollArea::vertical().id_salt("recipes").max_height(190.0).show(ui, |ui| {
                                for (index, recipe, enough, ready) in recipes {
                                    let Some(result) = items::definition(recipe.result.item, blocks) else { continue };
                                    let cost = recipe.inputs.iter().filter_map(|&(id, count)| {
                                        items::definition(id, blocks).map(|def| format!("{} {}/{}", def.label, hotbar.count(id), count))
                                    }).collect::<Vec<_>>().join(" + ");
                                    ui.horizontal_wrapped(|ui| {
                                        let button = ui.add_enabled(ready, egui::Button::new(format!("{} ×{}", result.label, recipe.result.count)))
                                            .on_hover_text(result.hint);
                                        if button.clicked() {
                                            cmd = UiCommand::Craft(index);
                                        }
                                        if recipe.station != Station::Hand {
                                            let near = stations.has(recipe.station);
                                            let tag = RichText::new(format!("[{}]", recipe.station.label())).small()
                                                .color(if near { Color32::from_rgb(232, 196, 120) } else if enough { Color32::from_rgb(230, 120, 110) } else { Color32::from_gray(140) });
                                            ui.label(tag);
                                        }
                                        ui.small(cost);
                                    });
                                }
                            });
                        }
                    }
                });
            draw_hotbar(ctx, hotbar, blocks, block_icons, adventure.mode);
        }

        ScreenState::Trade => {
            egui::Window::new("village_trade")
                .title_bar(false).resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
                .show(ctx, |ui| {
                    ui.set_width(560.0_f32.min(ctx.screen_rect().width() - 35.0));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("🏪 마을 거래소").size(22.0).strong().color(Color32::from_rgb(252, 224, 152)));
                        ui.label(RichText::new(format!("보유 주화 {}개", hotbar.count(item::TOKEN))).color(Color32::from_rgb(255, 214, 120)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("닫기").clicked() { cmd = UiCommand::Resume; }
                        });
                    });
                    ui.horizontal(|ui| {
                        if adventure.market.is_some() {
                            ui.selectable_value(&mut ui_state.trade_tab, 1, "📈 시장");
                            ui.selectable_value(&mut ui_state.trade_tab, 2, "👥 주민");
                        }
                        ui.selectable_value(&mut ui_state.trade_tab, 0, "📜 의뢰·교환");
                    });
                    ui.separator();
                    let tab = if adventure.market.is_none() { 0 } else { ui_state.trade_tab };
                    match (tab, adventure.market) {
                        (1, Some(eco)) => {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(format!("🏦 마을 금고 {:.1}", eco.treasury)).color(Color32::from_rgb(236, 210, 150)));
                                ui.label(RichText::new(format!("😊 행복도 {:.0}%", eco.mood() * 100.0)).color(Color32::from_rgb(170, 226, 170)));
                                ui.label(RichText::new(format!("⭐ 평판 {:.0}", eco.reputation)).color(Color32::from_rgb(200, 210, 240)));
                            });
                            ui.small("값은 마을 재고에 따라 매시간 바뀌어. 모자란 물건을 팔면 평판이 더 올라.");
                            ui.add_space(4.0);
                            egui::Grid::new("market_grid").num_columns(6).spacing(Vec2::new(10.0, 6.0)).striped(true).show(ui, |ui| {
                                for h in ["물건", "재고", "시세", "", "사기", "팔기"] {
                                    ui.label(RichText::new(h).small().color(Color32::from_gray(170)));
                                }
                                ui.end_row();
                                for (index, good) in crate::game::economy::Good::ALL.into_iter().enumerate() {
                                    let gi = good as usize;
                                    if let Some(def) = items::definition(good.item(), blocks) {
                                        let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                                        let mut row_rect = r;
                                        row_rect.set_width(22.0);
                                        paint_item_icon(ui.painter(), row_rect, def, block_icons);
                                    }
                                    // Name drawn after the icon in the same cell would need a nested layout; keep it simple.
                                    let stock = eco.stock[gi];
                                    let target = good.target_stock();
                                    let fill = (stock / (target * 2.0)).clamp(0.0, 1.0);
                                    let color = if stock < target * 0.35 { Color32::from_rgb(222, 96, 80) }
                                        else if stock > target * 1.4 { Color32::from_rgb(120, 170, 220) }
                                        else { Color32::from_rgb(140, 200, 130) };
                                    ui.add(egui::ProgressBar::new(fill).desired_width(90.0).fill(color)
                                        .text(format!("{} {:.0}", good.label(), stock)));
                                    let price = eco.prices[gi];
                                    let prev = eco.prev_prices[gi];
                                    let (arrow, acol) = if price > prev * 1.05 { ("▲", Color32::from_rgb(240, 120, 100)) }
                                        else if price < prev * 0.95 { ("▼", Color32::from_rgb(120, 200, 140)) }
                                        else { ("–", Color32::from_gray(150)) };
                                    ui.label(RichText::new(format!("{price:.2}")).strong().color(Color32::from_rgb(255, 226, 160)));
                                    ui.label(RichText::new(arrow).color(acol));
                                    let (bu, bt) = eco.buy_quote(good);
                                    let can_buy = eco.can_sell_to_player(good) && (adventure.mode.creative() || hotbar.count(item::TOKEN) >= bt);
                                    if ui.add_enabled(can_buy, egui::Button::new(format!("{bu}개 ← 💰{bt}"))).clicked() {
                                        cmd = UiCommand::MarketBuy(index);
                                    }
                                    let (su, st) = eco.sell_quote(good);
                                    let can_sell = eco.can_buy_from_player(good) && (adventure.mode.creative() || hotbar.count(good.item()) >= su);
                                    if ui.add_enabled(can_sell, egui::Button::new(format!("{su}개 → 💰{st}"))).clicked() {
                                        cmd = UiCommand::MarketSell(index);
                                    }
                                    ui.end_row();
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if ui.add_enabled(adventure.mode.creative() || hotbar.count(item::TOKEN) >= 5,
                                    egui::Button::new("💛 마을 후원 (주화 5)")).on_hover_text("금고를 채우고 주민 행복도와 평판을 올려").clicked()
                                {
                                    cmd = UiCommand::Patronage;
                                }
                                ui.small("부유한 마을은 밤에 망령의 습격을 받기도 해. 지켜 주면 보답이 있어.");
                            });
                        }
                        (2, Some(eco)) => {
                            egui::Grid::new("citizen_grid").num_columns(5).spacing(Vec2::new(12.0, 5.0)).striped(true).show(ui, |ui| {
                                for h in ["이름", "직업", "지금", "주화", "기분 / 배부름"] {
                                    ui.label(RichText::new(h).small().color(Color32::from_gray(170)));
                                }
                                ui.end_row();
                                for c in &eco.citizens {
                                    ui.label(RichText::new(&c.name).strong());
                                    ui.label(format!("{} {}", c.job.icon(), c.job.label()));
                                    ui.label(RichText::new(crate::game::economy::activity_at(adventure.hour, c).label()).color(Color32::from_gray(200)));
                                    ui.label(format!("{:.1}", c.coins));
                                    ui.horizontal(|ui| {
                                        ui.add(egui::ProgressBar::new(c.happiness).desired_width(70.0).fill(Color32::from_rgb(222, 180, 90)));
                                        ui.add(egui::ProgressBar::new(c.satiety).desired_width(50.0).fill(Color32::from_rgb(200, 120, 70)));
                                    });
                                    ui.end_row();
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(RichText::new("직업별 시간당 수익").small().color(Color32::from_gray(170)));
                            ui.horizontal_wrapped(|ui| {
                                for job in crate::game::economy::Job::ALL {
                                    if job == crate::game::economy::Job::Idle { continue; }
                                    ui.label(RichText::new(format!("{} {:.2}", job.icon(), eco.job_income(job))).small());
                                }
                            });
                            ui.small("주민은 아침마다 벌이가 나은 일을 찾아 직업을 바꿔. 낮에는 일터, 저녁엔 광장, 밤엔 집에 있어.");
                        }
                        _ => {
                            ui.label(format!("완료한 의뢰 {}건", adventure.homestead.commissions));
                            ui.add_space(6.0);
                            for (index, offer) in OFFERS.into_iter().enumerate() {
                                ui.separator();
                                ui.horizontal_wrapped(|ui| {
                                    let cost = offer.cost.iter().map(|&(item, count)| format!("{} {count}", items::definition(item, blocks).map_or("아이템", |d| d.label)))
                                        .collect::<Vec<_>>().join(" + ");
                                    let (item, count) = offer.reward;
                                    ui.label(format!("{cost}  →  {} {count}", items::definition(item, blocks).map_or("아이템", |d| d.label)));
                                    let completed = offer.commission && adventure.homestead.commission_dawn == Some(adventure.dawn);
                                    let label = if completed { "오늘 완료" } else if offer.commission { "오늘의 의뢰" } else { "교환" };
                                    if ui.add_enabled(adventure.homestead.can_trade(hotbar, offer, adventure.dawn), egui::Button::new(label)).clicked() {
                                        cmd = UiCommand::Trade(index);
                                    }
                                });
                            }
                        }
                    }
                });
        }

        ScreenState::Storage => {
            if let Some(chest) = adventure.storage {
                draw_storage(ctx, chest, hotbar, blocks, block_icons, &mut cmd);
            } else {
                cmd = UiCommand::Resume;
            }
        }

        ScreenState::Inscription => {
            draw_inscription(ctx, &adventure, hotbar, blocks, block_icons, &mut cmd);
        }

        ScreenState::City => {
            if let Some(city) = adventure.city {
                draw_city_hall(ctx, city, hotbar, blocks, block_icons, &adventure, ui_state, player_pos, &mut cmd);
            } else {
                cmd = UiCommand::Resume;
            }
        }

        ScreenState::Journal => {
            egui::Window::new("journal_panel")
                .title_bar(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(glass_frame())
                .show(ctx, |ui| {
                    ui.set_width(480.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("📖 탐험 일지").size(22.0).strong().color(Color32::from_rgb(252, 224, 152)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("닫기 (J / Esc)").clicked() {
                                cmd = UiCommand::Resume;
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ui_state.journal_tab, 0, "📜 기록");
                        ui.selectable_value(&mut ui_state.journal_tab, 1,
                            format!("🏆 도전과제 {}/{}", adventure.challenges.count(), Challenge::ALL.len()));
                    });
                    ui.separator();
                    if ui_state.journal_tab == 1 {
                        draw_challenge_grid(ui, adventure.challenges);
                        return;
                    }
                    let stat = |ui: &mut egui::Ui, icon: &str, label: &str, value: String| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(icon).size(15.0));
                            ui.label(RichText::new(label).color(Color32::from_gray(190)));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(value).strong().color(Color32::from_rgb(255, 232, 186)));
                            });
                        });
                    };
                    stat(ui, "🌐", "현재 차원", format!("{} ({})", dimension.name_ko(), dimension.name_en()));
                    if let Some(biome) = biome {
                        stat(ui, "🌲", "현재 바이옴", biome.name_ko().to_string());
                    }
                    stat(ui, "🗺", "발견한 바이옴", format!("{} / {}", journal.discovered_biomes.len(), Biome::COUNT));
                    stat(ui, "📍", "발견한 랜드마크", format!("{} / 12", journal.discovered_landmarks.len()));
                    stat(ui, "🏠", "설치 / 부순 블록", format!("{} / {}", journal.blocks_placed, journal.blocks_broken));
                    stat(ui, "🔨", "제작한 물건", journal.items_crafted.to_string());
                    stat(ui, "⚔", "쓰러뜨린 생물", journal.creatures_defeated.to_string());
                    stat(ui, "🔑", "연 보물 상자", journal.treasures_opened.to_string());
                    stat(ui, "🎣", "낚은 횟수", journal.fish_caught.to_string());
                    stat(ui, "👣", "이동 거리", format!("{:.0} m", journal.travel_distance));
                    stat(ui, "📷", "저장된 사진", format!("{} 장", journal.photos.len()));
                    ui.add_space(8.0);
                    ui.separator();
                    ui.label(RichText::new("💡 모험 팁").strong().color(Color32::from_rgb(252, 224, 152)));
                    ui.small("• 돌 성채·피라미드·감시탑 같은 유적 안에는 보물 상자가 숨어 있어.");
                    ui.small("• 탐험 나침반을 들면 화면 위 나침반에 가까운 유적이 📍로 표시돼.");
                    ui.small("• 차원문을 바라보고 상호작용 키를 길게 눌러 공명시켜.");
                });
        }

        ScreenState::PhotoMode => {
            if !photo.hide_hud {
                egui::Area::new("photo_strip".into())
                    .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0))
                    .show(ctx, |ui| {
                        glass_frame().show(ui, |ui| {
                            ui.set_width(540.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("📷 포토 모드").strong().color(Color32::from_rgb(252, 224, 152)));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button("나가기 (F6 / Esc)").clicked() {
                                        cmd = UiCommand::Resume;
                                    }
                                    if ui.button("📸 촬영 (F2)").clicked() {
                                        cmd = UiCommand::CapturePhoto;
                                    }
                                });
                            });
                            ui.add(egui::Slider::new(&mut photo.fov_override, 30.0..=95.0).text("화각 (FOV)"));
                            ui.add(egui::Slider::new(&mut photo.exposure_override, -2.0..=2.0).text("노출 (EV)"));
                            let mut t = photo.time_override.unwrap_or_else(|| clock.ticks());
                            if ui.add(egui::Slider::new(&mut t, 0.0..=24000.0).text("태양 시간 프리뷰")).changed() {
                                photo.time_override = Some(t);
                            }
                            ui.horizontal(|ui| {
                                ui.label("날씨 프리뷰:");
                                for ph in [WeatherPhase::Clear, WeatherPhase::Cloudy, WeatherPhase::GentleRain, WeatherPhase::Clearing] {
                                    if ui.selectable_label(photo.weather_override == Some(ph), ph.label_ko()).clicked() {
                                        photo.weather_override = Some(ph);
                                        weather_ctrl.set_phase(ph);
                                    }
                                }
                                ui.checkbox(&mut photo.hide_hud, "UI 숨기기 (F1)");
                            });
                            ui.horizontal(|ui| {
                                if ui.small_button("↺ 시간 원래대로").clicked() {
                                    photo.time_override = None;
                                }
                                ui.label(
                                    RichText::new("우클릭 누른 채 둘러보기 · WASD/Space/Shift 이동 · Ctrl 빠르게")
                                        .small()
                                        .color(Color32::from_gray(190)),
                                );
                            });
                        });
                    });
            }
        }
    }

    if !hide_hud && matches!(screen, ScreenState::Playing | ScreenState::Chat) {
        draw_adventure_hud(ctx, &adventure);
        draw_play_hud(ctx, &adventure.play, adventure.mode, adventure.homestead.health, adventure.challenges, blocks, block_icons);
    }
    if !matches!(screen, ScreenState::Title | ScreenState::WorldSelect) {
        draw_achievement(ctx, ui_state);
    }
    if let Some(msg) = &ui_state.toast_text {
        egui::Area::new("toast".into())
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 22.0))
            .show(ctx, |ui| {
                pill_frame().show(ui, |ui| {
                    ui.label(RichText::new(msg).size(14.0).color(Color32::from_rgb(255, 232, 165)));
                });
            });
    }

    cmd
}

/// A row of ten pips filled up to `value / max`, with half pips.
fn pip_row(painter: &egui::Painter, origin: egui::Pos2, value: f32, max: f32, glyph: &str, full: Color32, low: bool, pulse: f32) {
    let fill = (value / max * 10.0).clamp(0.0, 10.0);
    painter.text(origin + Vec2::new(0.0, 6.0), Align2::LEFT_CENTER, glyph, egui::FontId::proportional(13.0), full);
    for i in 0..10 {
        let shake = if low { ((pulse * 18.0 + i as f32 * 1.7).sin() * 1.2).round() } else { 0.0 };
        let r = egui::Rect::from_min_size(origin + Vec2::new(20.0 + i as f32 * 14.0, 1.0 + shake), Vec2::new(12.0, 10.0));
        painter.rect_filled(r, 3.0, Color32::from_rgba_unmultiplied(8, 10, 16, 200));
        let amount = (fill - i as f32).clamp(0.0, 1.0);
        if amount > 0.0 {
            let mut inner = r.shrink(1.5);
            inner.set_width(inner.width() * if amount < 1.0 { 0.5 } else { 1.0 });
            painter.rect_filled(inner, 2.0, full);
            let mut shine = inner;
            shine.set_height(2.0);
            painter.rect_filled(shine, 1.0, Color32::from_white_alpha(70));
        }
    }
}

fn draw_adventure_hud(ctx: &egui::Context, state: &AdventureUi<'_>) {
    let time = ctx.input(|i| i.time) as f32;
    let screen = ctx.screen_rect();
    if !state.mode.creative() {
        egui::Area::new("adventure_vitals".into())
            .anchor(Align2::LEFT_BOTTOM, Vec2::new(17.0, -20.0))
            .interactable(false)
            .show(ctx, |ui| {
                pill_frame().show(ui, |ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(166.0, 58.0), egui::Sense::hover());
                    let p = ui.painter();
                    let hp = state.homestead.health;
                    let hunger = state.homestead.hunger;
                    pip_row(p, rect.left_top(), hp, MAX_HEALTH, "❤", Color32::from_rgb(226, 72, 82), hp <= 6.0, time);
                    pip_row(p, rect.left_top() + Vec2::new(0.0, 18.0), hunger, MAX_HUNGER, "🍖",
                        if hunger <= 6.0 { Color32::from_rgb(200, 104, 54) } else { Color32::from_rgb(226, 160, 72) }, hunger <= 3.0, time);
                    // Stamina bar
                    let bar = egui::Rect::from_min_size(rect.left_top() + Vec2::new(20.0, 40.0), Vec2::new(138.0, 6.0));
                    p.text(rect.left_top() + Vec2::new(0.0, 43.0), Align2::LEFT_CENTER, "⚡", egui::FontId::proportional(12.0),
                        Color32::from_rgb(112, 206, 160));
                    p.rect_filled(bar, 3.0, Color32::from_rgba_unmultiplied(8, 10, 16, 200));
                    let mut fg = bar;
                    fg.set_width(bar.width() * (state.stamina / MAX_STAMINA).clamp(0.0, 1.0));
                    p.rect_filled(fg, 3.0, Color32::from_rgb(92, 182, 140));
                    if state.air < 9.95 {
                        let bubbles = (state.air / 10.0 * 10.0).ceil() as i32;
                        p.text(rect.right_top() + Vec2::new(8.0, 9.0), Align2::LEFT_CENTER,
                            format!("💧{}", "●".repeat(bubbles.max(0) as usize)),
                            egui::FontId::proportional(11.0), Color32::from_rgb(130, 200, 255));
                    }
                    if state.armor != items::EMPTY {
                        let pct = items::armor_protection(state.armor) * 100.0;
                        let tint = if state.armor == item::DIAMOND_ARMOR { Color32::from_rgb(120, 226, 232) } else { Color32::from_rgb(214, 214, 210) };
                        p.text(rect.left_top() + Vec2::new(0.0, 56.0), Align2::LEFT_CENTER, format!("🛡 -{pct:.0}%"),
                            egui::FontId::proportional(11.0), tint);
                    }
                });
            });
    }
    if !state.mode.creative() {
        // Experience bar above the hotbar.
        let (level, progress) = crate::game::alchemy::level_of(state.homestead.experience);
        let width = 360.0_f32.min(screen.width() - 40.0);
        let bar = egui::Rect::from_center_size(egui::pos2(screen.center().x, screen.bottom() - 116.0), Vec2::new(width, 5.0));
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "xp_bar".into()));
        p.rect_filled(bar, 2.5, Color32::from_rgba_unmultiplied(8, 12, 10, 190));
        let mut fg = bar;
        fg.set_width(bar.width() * progress.clamp(0.0, 1.0));
        p.rect_filled(fg, 2.5, Color32::from_rgb(146, 226, 96));
        if level > 0 {
            p.text(bar.center_top() + Vec2::new(0.0, -8.0), Align2::CENTER_CENTER, format!("{level}"),
                egui::FontId::proportional(13.0), Color32::from_rgb(170, 246, 110));
        }
    }
    if !state.homestead.effects.active.is_empty() {
        egui::Area::new("potion_effects".into())
            .anchor(Align2::RIGHT_TOP, Vec2::new(-14.0, 190.0))
            .interactable(false)
            .show(ctx, |ui| {
                pill_frame().show(ui, |ui| {
                    for a in &state.homestead.effects.active {
                        let [r, g, b] = a.effect.color();
                        let secs = a.seconds.max(0.0) as u32;
                        ui.label(RichText::new(format!("{} {}  {}:{:02}", a.effect.icon(), a.effect.label(), secs / 60, secs % 60))
                            .color(Color32::from_rgb(r, g, b)));
                    }
                });
            });
    }
    // Context prompt above the hotbar
    if let Some(prompt) = state.prompt {
        egui::Area::new("adventure_context".into())
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -112.0))
            .interactable(false)
            .show(ctx, |ui| { pill_frame().show(ui, |ui| {
                ui.label(RichText::new(prompt).color(Color32::from_rgb(255, 236, 196)));
            }); });
    }
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, "hud_overlays".into()));
    let center = screen.center();
    // Mining progress ring around the crosshair
    if state.mining > 0.0 {
        let steps = 40;
        let end = (state.mining.clamp(0.0, 1.0) * steps as f32) as usize;
        let pts: Vec<egui::Pos2> = (0..=end).map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 / steps as f32 * std::f32::consts::TAU;
            center + Vec2::new(a.cos(), a.sin()) * 15.0
        }).collect();
        painter.circle_stroke(center, 15.0, Stroke::new(3.0_f32, Color32::from_black_alpha(110)));
        if pts.len() > 1 {
            painter.add(egui::Shape::line(pts, Stroke::new(2.5_f32, Color32::from_rgb(242, 196, 110))));
        }
    }
    // Bow draw indicator
    if state.bow_charge > 0.0 {
        let power = crate::game::quests::bow_power(state.bow_charge);
        let w = 64.0;
        let bar = egui::Rect::from_center_size(center + Vec2::new(0.0, 26.0), Vec2::new(w, 5.0));
        painter.rect_filled(bar, 2.5, Color32::from_black_alpha(150));
        let mut fg = bar;
        fg.set_width(w * power);
        painter.rect_filled(fg, 2.5, if power >= 0.99 { Color32::from_rgb(255, 214, 96) } else { Color32::from_rgb(220, 220, 220) });
    }
    // Fishing line state
    if let Some(biting) = state.fishing {
        let (text, col) = if biting {
            ("🎣 입질! 우클릭!", Color32::from_rgb(255, 120, 96))
        } else {
            ("🎣 찌를 지켜보는 중…", Color32::from_rgb(200, 220, 240))
        };
        painter.text(center + Vec2::new(0.0, 40.0), Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), col);
    }
    // Spyglass lens: dark surround with a soft ring
    if state.spyglass {
        let r = screen.height().min(screen.width()) * 0.42;
        let dark = Color32::from_black_alpha(235);
        let ring = 2.0 * r;
        // Four rects around the lens square, then a thick ring to round it off.
        painter.rect_filled(egui::Rect::from_min_max(screen.min, egui::pos2(screen.max.x, center.y - r)), 0.0, dark);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(screen.min.x, center.y + r), screen.max), 0.0, dark);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(screen.min.x, center.y - r), egui::pos2(center.x - r, center.y + r)), 0.0, dark);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(center.x + r, center.y - r), egui::pos2(screen.max.x, center.y + r)), 0.0, dark);
        painter.circle_stroke(center, r + ring * 0.2, Stroke::new(ring * 0.42, dark));
        painter.circle_stroke(center, r, Stroke::new(3.0_f32, Color32::from_rgb(120, 92, 56)));
    }
}

/// Slide-in card for a freshly unlocked challenge.
fn draw_achievement(ctx: &egui::Context, ui_state: &UiState) {
    let Some((icon, title, goal)) = ui_state.achievement else { return };
    let t = ui_state.achievement_timer;
    let slide = ((4.5 - t) / 0.35).clamp(0.0, 1.0).min((t / 0.35).clamp(0.0, 1.0));
    egui::Area::new("achievement_card".into())
        .anchor(Align2::RIGHT_TOP, Vec2::new(-14.0 + (1.0 - slide) * 320.0, 112.0))
        .interactable(false)
        .show(ctx, |ui| {
            Frame::new()
                .fill(Color32::from_rgba_unmultiplied(22, 20, 14, 238))
                .stroke(Stroke::new(1.5_f32, Color32::from_rgb(240, 196, 98)))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icon).size(28.0));
                        ui.vertical(|ui| {
                            ui.label(RichText::new("🏆 도전과제 달성!").size(11.0).color(Color32::from_rgb(240, 196, 98)));
                            ui.label(RichText::new(title).size(16.0).strong().color(Color32::from_rgb(255, 240, 210)));
                            ui.label(RichText::new(goal).size(11.0).color(Color32::from_gray(200)));
                        });
                    });
                });
        });
}

/// Journal challenge grid.
fn draw_challenge_grid(ui: &mut egui::Ui, book: crate::game::quests::ChallengeBook) {
    let done = book.count();
    ui.add(egui::ProgressBar::new(done as f32 / Challenge::ALL.len() as f32)
        .fill(Color32::from_rgb(222, 165, 74))
        .text(format!("도전과제 {done} / {}", Challenge::ALL.len())));
    ui.add_space(6.0);
    egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
        egui::Grid::new("challenge_grid").num_columns(2).spacing(Vec2::new(8.0, 8.0)).show(ui, |ui| {
            for (i, c) in Challenge::ALL.iter().enumerate() {
                let unlocked = book.has(*c);
                Frame::new()
                    .fill(if unlocked { Color32::from_rgba_unmultiplied(60, 48, 24, 230) } else { Color32::from_rgba_unmultiplied(28, 32, 42, 220) })
                    .stroke(Stroke::new(1.0_f32, if unlocked { Color32::from_rgb(222, 178, 92) } else { Color32::from_white_alpha(28) }))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(214.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(if unlocked { c.icon() } else { "🔒" }).size(20.0));
                            ui.vertical(|ui| {
                                ui.label(RichText::new(c.title()).strong().color(if unlocked {
                                    Color32::from_rgb(255, 230, 170)
                                } else {
                                    Color32::from_gray(170)
                                }));
                                ui.label(RichText::new(c.goal()).size(11.0).color(Color32::from_gray(if unlocked { 210 } else { 140 })));
                            });
                        });
                    });
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    });
}

pub(super) fn paint_item_icon(painter: &egui::Painter, rect: egui::Rect, def: ItemDefinition, icons: &[egui::TextureHandle]) {
    if let Some(tex) = crate::render::icons::icon_index(def.id).and_then(|i| icons.get(i)) {
        painter.image(tex.id(), rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
    } else {
        painter.rect_filled(rect.shrink(6.0), 4.0, Color32::from_rgb(def.color[0], def.color[1], def.color[2]));
    }
}

fn draw_item_tile(
    ui: &mut egui::Ui, def: ItemDefinition, mode: WorldMode,
    inventory: &HotbarState, icons: &[egui::TextureHandle],
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(81.0, 70.0), egui::Sense::click());
    let equipped = inventory.selected_item() == def.id;
    let painter = ui.painter();
    let bg = if equipped { Color32::from_rgb(68, 55, 32) } else if response.hovered() {
        Color32::from_rgb(48, 57, 70)
    } else { Color32::from_rgb(29, 35, 48) };
    painter.rect_filled(rect, 7.0, bg);
    painter.rect_stroke(rect, 7.0, Stroke::new(1.0_f32, if equipped { Color32::GOLD } else {
        Color32::from_white_alpha(33)
    }), egui::StrokeKind::Inside);
    let icon = egui::Rect::from_center_size(rect.center_top() + Vec2::new(0.0, 25.0), Vec2::splat(39.0));
    paint_item_icon(painter, icon, def, icons);
    let font = egui::FontId::proportional(11.0);
    painter.text(rect.center_bottom() - Vec2::new(0.0, 12.0), Align2::CENTER_CENTER,
        def.label, font.clone(), Color32::from_rgb(238, 242, 248));
    if !mode.creative() {
        painter.text(rect.right_top() + Vec2::new(-5.0, 4.0), Align2::RIGHT_TOP,
            inventory.count(def.id), font, Color32::from_rgb(255, 224, 156));
    }
    response.on_hover_text(format!("{}
{}", def.label, def.hint)).clicked()
}

fn draw_hotbar(
    ctx: &egui::Context,
    hotbar: &HotbarState,
    blocks: &BlockRegistry,
    icons: &[egui::TextureHandle],
    mode: WorldMode,
) {
    let name = items::definition(hotbar.selected_item(), blocks).map_or("빈손", |item| item.label);
    egui::Area::new("hotbar".into())
        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -16.0))
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(16, 20, 28, 150))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 3))
                    .show(ui, |ui| {
                        ui.label(RichText::new(name).size(13.0).strong().color(Color32::from_rgb(252, 240, 200)));
                    });
                ui.add_space(4.0);
                pill_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let size = (ctx.screen_rect().width() * 0.085).clamp(27.0, 46.0);
                        for (idx, &id) in hotbar.slots.iter().enumerate() {
                            let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
                            let selected = idx == hotbar.selected;
                        let border = if selected { Stroke::new(2.2_f32, Color32::GOLD) } else {
                                Stroke::new(1.0_f32, Color32::from_white_alpha(47))
                            };
                            let p = ui.painter();
                            if selected {
                                p.rect_filled(rect.expand(3.0), 9.0, Color32::from_rgba_unmultiplied(255, 200, 96, 46));
                            }
                            p.rect_filled(rect, 7.0, if selected {
                                Color32::from_rgba_unmultiplied(64, 52, 30, 225)
                            } else {
                                Color32::from_rgba_unmultiplied(26, 30, 40, 200)
                            });
                            p.rect_stroke(rect, 7.0, border, egui::StrokeKind::Inside);
                            if let Some(def) = items::definition(id, blocks) {
                                paint_item_icon(p, rect.shrink(4.0), def, icons);
                                if !mode.creative() {
                                    p.text(rect.right_bottom() - Vec2::splat(4.0), Align2::RIGHT_BOTTOM,
                                        hotbar.count(id), egui::FontId::proportional(11.0),
                                        Color32::from_rgb(255, 229, 168));
                                }
                            }
                            p.text(rect.left_top() + Vec2::new(4.0, 2.0), Align2::LEFT_TOP,
                                idx + 1, egui::FontId::proportional(10.0), Color32::from_white_alpha(200));
                        }
                    });
                });
            });
        });
}

fn draw_compass_strip(ctx: &egui::Context, yaw: f64, sun_azimuth: f64, is_day: bool, target: Option<(&str, f64, f32)>) {
    let strip_w = 300.0_f32;
    let strip_h = 26.0_f32;
    let wrap_angle = |a: f64| -> f64 {
        (a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
    };
    let markers: [(&str, f64, bool); 8] = [
        ("N", -std::f64::consts::FRAC_PI_2, true),
        ("NE", -std::f64::consts::FRAC_PI_4, false),
        ("E", 0.0, true),
        ("SE", std::f64::consts::FRAC_PI_4, false),
        ("S", std::f64::consts::FRAC_PI_2, true),
        ("SW", 3.0 * std::f64::consts::FRAC_PI_4, false),
        ("W", std::f64::consts::PI, true),
        ("NW", -3.0 * std::f64::consts::FRAC_PI_4, false),
    ];

    egui::Area::new("hud_compass".into())
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 14.0))
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(strip_w, strip_h), egui::Sense::hover());
            let p = ui.painter().with_clip_rect(rect);
            p.rect_filled(rect, CornerRadius::same(10), Color32::from_rgba_unmultiplied(16, 20, 28, 175));
            p.rect_stroke(
                rect,
                CornerRadius::same(10),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 38)),
                egui::StrokeKind::Inside,
            );

            let cx = rect.center().x;
            let cy = rect.center().y;
            let fov_span = std::f64::consts::FRAC_PI_2 * 1.4;
            let px_per_rad = (strip_w * 0.5) as f64 / fov_span;

            for (label, ang, major) in markers {
                let d = wrap_angle(ang - yaw);
                if d.abs() < fov_span {
                    let x = cx + (d * px_per_rad) as f32;
                    let col = if label == "N" {
                        Color32::from_rgb(252, 168, 128)
                    } else if major {
                        Color32::from_rgb(238, 242, 248)
                    } else {
                        Color32::from_rgb(155, 168, 188)
                    };
                    p.text(
                        egui::Pos2::new(x, cy),
                        Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(if major { 12.0 } else { 10.0 }),
                        col,
                    );
                }
            }

            let sun_d = wrap_angle(sun_azimuth - yaw);
            if sun_d.abs() < fov_span {
                let sx = cx + (sun_d * px_per_rad) as f32;
                let (glyph, col) = if is_day {
                    ("☀", Color32::from_rgb(255, 212, 92))
                } else {
                    ("🌙", Color32::from_rgb(176, 205, 255))
                };
                p.text(
                    egui::Pos2::new(sx, cy),
                    Align2::CENTER_CENTER,
                    glyph,
                    egui::FontId::proportional(11.0),
                    col,
                );
            }

            if let Some((_, bearing, _)) = target {
                let d = wrap_angle(bearing - yaw);
                let clamped = d.clamp(-fov_span * 0.97, fov_span * 0.97);
                let x = cx + (clamped * px_per_rad) as f32;
                let col = if d.abs() < 0.12 { Color32::from_rgb(255, 120, 96) } else { Color32::from_rgb(255, 176, 92) };
                p.circle_filled(egui::Pos2::new(x, rect.bottom() - 4.0), 3.2, col);
                p.text(egui::Pos2::new(x, cy - 1.0), Align2::CENTER_CENTER, "📍", egui::FontId::proportional(12.0), col);
            }

            // Center heading tick
            p.line_segment(
                [egui::Pos2::new(cx, rect.top() + 2.0), egui::Pos2::new(cx, rect.top() + 6.0)],
                Stroke::new(1.5_f32, Color32::from_rgb(255, 214, 118)),
            );
            if let Some((label, _, dist)) = target {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(format!("📍 {label} · {dist:.0}m")).size(11.5)
                        .color(Color32::from_rgb(255, 214, 160)));
                });
            }
        });
}

fn chat_tone_color(tone: ChatTone, alpha: u8) -> Color32 {
    match tone {
        ChatTone::Normal => Color32::from_rgba_unmultiplied(244, 246, 250, alpha),
        ChatTone::System => Color32::from_rgba_unmultiplied(178, 206, 238, alpha),
        ChatTone::Success => Color32::from_rgba_unmultiplied(165, 236, 178, alpha),
        ChatTone::Warning => Color32::from_rgba_unmultiplied(252, 208, 120, alpha),
        ChatTone::Error => Color32::from_rgba_unmultiplied(248, 132, 124, alpha),
    }
}

/// `1234567` as `1,234,567`.
fn grouped(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 { out.push(','); }
        out.push(c);
    }
    out
}

/// Mayor's strip under the status pill: key figures and the current milestone.
fn draw_mayor_hud(ctx: &egui::Context, city: &crate::game::city::CityState, key: &str) {
    egui::Area::new("mayor_hud".into()).anchor(Align2::LEFT_TOP, Vec2::new(14.0, 58.0)).show(ctx, |ui| {
        pill_frame().show(ui, |ui| {
            ui.set_max_width(300.0);
            ui.label(RichText::new(format!("🏤 {}  ·  [{key}] 시청", city.name)).size(14.0).strong().color(Color32::from_rgb(190, 220, 255)));
            ui.horizontal(|ui| {
                city_stat(ui, "인구", grouped(city.population()), Color32::WHITE);
                city_stat(ui, "시 금고", format!("{:.0}", city.gov.treasury), Color32::from_rgb(255, 214, 120));
                city_stat(ui, "행복도", format!("{:.0}%", city.mood() * 100.0), Color32::from_rgb(170, 226, 170));
                city_stat(ui, "지지율", format!("{:.0}%", city.gov.approval * 100.0), Color32::from_rgb(244, 176, 214));
            });
            if let Some(m) = city.milestone() {
                ui.add_space(3.0);
                ui.label(RichText::new(format!("🏆 {}", m.title)).size(13.0).color(Color32::from_rgb(255, 226, 150)));
                ui.add(egui::ProgressBar::new((m.progress / m.goal).clamp(0.0, 1.0)).desired_width(270.0).desired_height(14.0)
                    .text(RichText::new(format!("{} / {}", grouped(m.progress.max(0.0) as u32), grouped(m.goal as u32))).size(10.0)));
                ui.label(RichText::new(m.hint).size(11.0).color(Color32::from_gray(190)));
            } else {
                ui.label(RichText::new("🏆 모든 시장 목표를 이뤘어!").size(12.0).color(Color32::from_rgb(255, 226, 150)));
            }
        });
    });
}

fn city_stat(ui: &mut egui::Ui, label: &str, value: String, color: Color32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).small().color(Color32::from_gray(165)));
        ui.label(RichText::new(value).size(17.0).strong().color(color));
    });
}

/// Small line chart of one city statistic over the recorded days.
fn city_sparkline(ui: &mut egui::Ui, values: &[f32], color: Color32, label: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(160.0, 46.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, Color32::from_black_alpha(70));
    painter.text(rect.left_top() + Vec2::new(5.0, 3.0), Align2::LEFT_TOP, label,
        egui::FontId::proportional(11.0), Color32::from_gray(180));
    if values.len() < 2 {
        return;
    }
    let lo = values.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (hi - lo).max(1e-3);
    let pts: Vec<egui::Pos2> = values.iter().enumerate().map(|(i, v)| {
        let t = i as f32 / (values.len() - 1) as f32;
        egui::pos2(rect.left() + 4.0 + t * (rect.width() - 8.0), rect.bottom() - 4.0 - (v - lo) / span * (rect.height() - 20.0))
    }).collect();
    painter.add(egui::Shape::line(pts, egui::Stroke::new(1.8_f32, color)));
}

#[allow(clippy::too_many_arguments)]
fn draw_city_hall(
    ctx: &egui::Context,
    city: &crate::game::city::CityState,
    hotbar: &HotbarState,
    blocks: &BlockRegistry,
    block_icons: &[egui::TextureHandle],
    adventure: &AdventureUi,
    ui_state: &mut UiState,
    player_pos: DVec3,
    cmd: &mut UiCommand,
) {
    use crate::game::city::{CityGood, CityState, BUDGET_LABELS, PARTIES, PARTY_COUNT};
    use crate::world::city::{LotKind, LotState};
    use crate::world::metro::{self, LOT_COUNT};
    let creative = adventure.mode.creative();
    let tokens = hotbar.count(item::TOKEN);
    let gold = Color32::from_rgb(255, 214, 120);
    egui::Window::new("city_hall")
        .title_bar(false).resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
        .show(ctx, |ui| {
            ui.set_width(760.0_f32.min(ctx.screen_rect().width() - 35.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("🏤 {} 시청", city.name)).size(22.0).strong().color(Color32::from_rgb(190, 220, 255)));
                ui.label(RichText::new(format!("보유 주화 {tokens}개")).color(gold));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("닫기").clicked() { *cmd = UiCommand::Resume; }
                });
            });
            ui.horizontal(|ui| {
                for (i, name) in ["📊 개요", "🏭 기업", "🏪 시장", "📮 정치", "🗺 도시계획", "📦 물류 의뢰"].into_iter().enumerate() {
                    ui.selectable_value(&mut ui_state.city_tab, i as u8, name);
                }
            });
            ui.separator();
            match ui_state.city_tab {
                1 => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("💰 쌓인 배당금 {:.1}", city.player_dividends)).color(gold));
                        if ui.add_enabled(city.player_dividends >= 1.0, egui::Button::new("배당금 받기")).clicked() {
                            *cmd = UiCommand::CityClaimDividends;
                        }
                        ui.small("주화 5개로 지분을 사면 매일 이익의 일부가 배당돼.");
                    });
                    egui::ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                        egui::Grid::new("city_firms").num_columns(7).spacing(Vec2::new(10.0, 5.0)).striped(true).show(ui, |ui| {
                            for h in ["회사", "업종", "규모", "직원", "자본", "어제 이익", ""] {
                                ui.label(RichText::new(h).small().color(Color32::from_gray(170)));
                            }
                            ui.end_row();
                            for (i, f) in city.firms.iter().enumerate() {
                                let lot = usize::from(f.lot);
                                ui.label(RichText::new(&f.name).strong());
                                ui.label(format!("{} · {}", f.kind.sector(), f.kind.label()));
                                ui.label(format!("Lv.{}{}", city.lots[lot].state.level,
                                    if f.automation > 0.05 { format!(" 🔧{:.0}%", f.automation * 100.0) } else { String::new() }));
                                ui.label(format!("{}/{}", city.employees(lot), city.jobs_at(lot)));
                                ui.label(format!("{:.0}", f.capital));
                                let pc = if f.last_profit >= 0.0 { Color32::from_rgb(140, 210, 140) } else { Color32::from_rgb(230, 110, 100) };
                                ui.label(RichText::new(format!("{:+.1}", f.last_profit)).color(pc));
                                ui.horizontal(|ui| {
                                    if f.player_shares > 0 {
                                        ui.label(RichText::new(format!("내 지분 {}", f.player_shares)).small().color(gold));
                                    }
                                    if ui.add_enabled(creative || tokens >= 5, egui::Button::new("투자 💰5")).clicked() {
                                        *cmd = UiCommand::CityInvest(i);
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    });
                }
                2 => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("🏦 거래소 자금 {:.0}", city.exchange)).color(Color32::from_rgb(236, 210, 150)));
                        ui.label(RichText::new(format!("⭐ 평판 {:.0} (할인 {:.0}%)", city.reputation, city.discount() * 100.0)).color(Color32::from_rgb(200, 210, 240)));
                    });
                    ui.small("도시 공장이 만든 물건을 사고팔 수 있어. 시세는 재고에 따라 매시간 움직여.");
                    ui.add_space(4.0);
                    egui::Grid::new("city_market").num_columns(6).spacing(Vec2::new(10.0, 6.0)).striped(true).show(ui, |ui| {
                        for h in ["", "재고", "시세", "", "사기", "팔기"] {
                            ui.label(RichText::new(h).small().color(Color32::from_gray(170)));
                        }
                        ui.end_row();
                        for (index, good) in CityGood::ALL.into_iter().enumerate() {
                            let gi = good as usize;
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                            if let Some(def) = items::definition(good.item(), blocks) {
                                paint_item_icon(ui.painter(), r, def, block_icons);
                            }
                            let stock = city.stock[gi];
                            let target = city.reserve(good);
                            let color = if stock < target * 0.35 { Color32::from_rgb(222, 96, 80) }
                                else if stock > target * 1.4 { Color32::from_rgb(120, 170, 220) }
                                else { Color32::from_rgb(140, 200, 130) };
                            ui.add(egui::ProgressBar::new((stock / (target * 2.0)).clamp(0.0, 1.0)).desired_width(110.0).fill(color)
                                .text(format!("{} {:.0}", good.label(), stock)));
                            let price = city.prices[gi];
                            let prev = city.prev_prices[gi];
                            let (arrow, acol) = if price > prev * 1.05 { ("▲", Color32::from_rgb(240, 120, 100)) }
                                else if price < prev * 0.95 { ("▼", Color32::from_rgb(120, 200, 140)) }
                                else { ("–", Color32::from_gray(150)) };
                            ui.label(RichText::new(format!("{price:.2}")).strong().color(Color32::from_rgb(255, 226, 160)));
                            ui.label(RichText::new(arrow).color(acol));
                            let (bu, bt) = city.buy_quote(good);
                            let can_buy = city.can_sell_to_player(good) && (creative || tokens >= bt);
                            if ui.add_enabled(can_buy, egui::Button::new(format!("{bu}개 ← 💰{bt}"))).clicked() {
                                *cmd = UiCommand::CityBuy(index);
                            }
                            let (su, st) = city.sell_quote(good);
                            let can_sell = city.can_buy_from_player(good) && (creative || hotbar.count(good.item()) >= su);
                            if ui.add_enabled(can_sell, egui::Button::new(format!("{su}개 → 💰{st}"))).clicked() {
                                *cmd = UiCommand::CitySell(index);
                            }
                            ui.end_row();
                        }
                    });
                }
                3 => {
                    let g = &city.gov;
                    let party_name = |p: u8| if usize::from(p) < PARTY_COUNT { PARTIES[usize::from(p)].name } else { "무소속(플레이어)" };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("👔 시장 {} ({})", g.mayor, party_name(g.party))).strong());
                        ui.label(format!("지지율 {:.0}%", g.approval * 100.0));
                        let days = (g.next_election - adventure.hour).max(0) / 24;
                        ui.label(format!("다음 선거까지 {days}일"));
                        ui.label(format!("세율 {:.0}%", g.tax_rate * 100.0));
                    });
                    ui.add_space(4.0);
                    egui::Grid::new("city_parties").num_columns(4).spacing(Vec2::new(12.0, 5.0)).striped(true).show(ui, |ui| {
                        for h in ["정당", "공약", "지난 득표", ""] {
                            ui.label(RichText::new(h).small().color(Color32::from_gray(170)));
                        }
                        ui.end_row();
                        for (i, party) in PARTIES.iter().enumerate() {
                            ui.label(RichText::new(format!("{} {}", party.icon, party.name)).strong());
                            ui.label(RichText::new(format!("{} · 세율 {:.0}%", party.pledge, party.tax * 100.0)).small());
                            match g.last_results.get(i).copied() {
                                Some(share) => { ui.add(egui::ProgressBar::new(share).desired_width(80.0).text(format!("{:.0}%", share * 100.0))); }
                                None => { ui.label(RichText::new("선거 전").small().color(Color32::from_gray(150))); }
                            }
                            if ui.add_enabled(creative || tokens >= 3, egui::Button::new("후원 💰3")).clicked() {
                                *cmd = UiCommand::CityDonate(i);
                            }
                            ui.end_row();
                        }
                    });
                    ui.add_space(6.0);
                    if g.player_mayor {
                        ui.label(RichText::new("🏤 시장님의 정책 집무실").strong().color(Color32::from_rgb(190, 220, 255)));
                        let (mut tax, mut budget) = ui_state.city_policy.unwrap_or((g.tax_rate, g.budget));
                        ui.add(egui::Slider::new(&mut tax, 0.0..=0.4).text("세율").custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                        ui.horizontal_wrapped(|ui| {
                            for (b, label) in budget.iter_mut().zip(BUDGET_LABELS) {
                                ui.add(egui::Slider::new(b, 0.0..=1.0).text(label).show_value(false));
                            }
                        });
                        ui_state.city_policy = Some((tax, budget));
                        let sum: f32 = budget.iter().sum::<f32>().max(0.01);
                        ui.small(BUDGET_LABELS.iter().zip(budget).map(|(l, b)| format!("{l} {:.0}%", b / sum * 100.0)).collect::<Vec<_>>().join(" · "));
                        if ui.button("📜 정책 공포").clicked() {
                            *cmd = UiCommand::CityPolicy(tax, budget);
                        }
                    } else if g.player_candidate {
                        ui.label(RichText::new("📮 다음 선거에 후보로 등록돼 있어. 평판과 시민 행복이 득표로 이어져!").color(gold));
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            if ui.add_enabled(city.reputation >= 30.0, egui::Button::new("📮 시장 선거 출마")).clicked() {
                                *cmd = UiCommand::CityRunForMayor;
                            }
                            ui.small(format!("평판 30 이상 필요 (지금 {:.0}). 장사·투자·도시 방어로 평판이 올라.", city.reputation));
                        });
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("🛡 국방: 병력 {}명 · 장비 {:.1} · 방어력 {:.0} / 위협 {:.0} · 격퇴 {} · 패배 {}",
                        city.soldiers() * crate::game::city::PEOPLE_PER_RESIDENT as usize, city.defense.equipment,
                        city.defense_power(), city.defense.threat, city.defense.repelled, city.defense.lost)).small());
                }
                5 => {
                    let (project, good) = city.project();
                    let freight = &city.freight;
                    let goal = city.project_goal();
                    let mint = Color32::from_rgb(123, 219, 192);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(project).size(19.0).strong().color(mint));
                        ui.label(format!("{} 출하   {:.1} / {goal:.0}", good.label(), freight.shipped));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.small(format!("누적 납품 {}건", freight.delivered));
                        });
                    });
                    ui.add(egui::ProgressBar::new(freight.shipped / goal).fill(mint).desired_width(ui.available_width()));
                    ui.small("07~20시에 비상 재고 20%를 남기고 자동 출하해. 목표를 채우면 인프라 +2");
                    ui.horizontal(|ui| {
                        city_stat(ui, "사업 매출", format!("{:.1}", freight.income), gold);
                        city_stat(ui, "시 금고 몫", format!("{:.1}", freight.income * 0.2), mint);
                        city_stat(ui, "필수품 수입비", format!("{:.1}", freight.imports), Color32::LIGHT_RED);
                    });
                    ui.separator();
                    ui.label(RichText::new("오늘의 납품 요청").size(16.0).strong());
                    ui.small("매일 06시에 갱신돼. 물자는 시장 재고에 들어가고 건당 평판이 3 올라.");
                    egui::Grid::new("city_freight").num_columns(6).spacing(Vec2::new(18.0, 10.0)).striped(true).show(ui, |ui| {
                        for (i, order) in freight.orders.iter().enumerate() {
                            let id = order.good.item();
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
                            if let Some(def) = items::definition(id, blocks) {
                                paint_item_icon(ui.painter(), r, def, block_icons);
                                ui.strong(format!("{} ×{}", def.label, order.units));
                            } else { ui.label(order.good.label()); }
                            ui.label(format!("보유 {}", hotbar.count(id)));
                            let ratio = city.stock[order.good as usize] / city.reserve(order.good);
                            ui.colored_label(if ratio < 0.35 { Color32::LIGHT_RED } else { mint }, format!("재고 {:.0}%", ratio * 100.0));
                            if creative { ui.small("무료 지원"); }
                            else { ui.colored_label(gold, format!("주화 {}개", order.reward)); }
                            if order.complete { ui.colored_label(mint, "납품 완료"); }
                            else if ui.add_enabled(order.can_fill(hotbar, creative), egui::Button::new("납품하기")).clicked() {
                                *cmd = UiCommand::CityDelivery(i);
                            }
                            ui.end_row();
                        }
                    });
                    ui.separator();
                    ui.small("모노레일 역이나 시청의 서버 랙에서도 물류 의뢰를 열 수 있어.");
                }
                4 => {
                    ui.horizontal(|ui| {
                        ui.label("지도 색:");
                        for (i, name) in ["용도", "입주율", "회사 이익"].into_iter().enumerate() {
                            ui.selectable_value(&mut ui_state.city_map, i as u8, name);
                        }
                    });
                    ui.horizontal(|ui| {
                        let side = (metro::SPAN as f32).min(ctx.screen_rect().height() - 300.0).max(260.0);
                        let scale = side / metro::SPAN as f32;
                        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::click());
                        let painter = ui.painter_at(rect);
                        let map = |x: f32, z: f32| rect.center() + Vec2::new(x, z) * scale;
                        painter.rect_filled(rect, 4.0, Color32::from_rgb(46, 48, 56));
                        // Boulevards, the river and the monorail ring lie under the lots.
                        let half = metro::HALF as f32;
                        for g in metro::WIDE_GAPS {
                            let at = metro::gap_center(g) as f32;
                            let road = Stroke::new(metro::BOULEVARD as f32 * scale, Color32::from_rgb(86, 90, 100));
                            painter.line_segment([map(at, -half), map(at, half)], road);
                            painter.line_segment([map(-half, at), map(half, at)], road);
                        }
                        for x in (-metro::HALF..metro::HALF).step_by(6) {
                            let (mid, wide) = metro::river(city.seed, f64::from(x));
                            painter.rect_filled(egui::Rect::from_min_max(map(x as f32, (mid - wide) as f32), map(x as f32 + 6.5, (mid + wide) as f32)),
                                0.0, Color32::from_rgb(52, 140, 196));
                        }
                        for g in metro::WIDE_GAPS {
                            let at = metro::gap_center(g) as f32;
                            painter.line_segment([map(at, -146.0), map(at, -66.0)], Stroke::new(4.0_f32, Color32::from_rgb(214, 220, 230)));
                        }
                        let mut tenants = vec![0usize; LOT_COUNT];
                        for r in &city.residents { tenants[usize::from(r.home)] += 1; }
                        let heat = |t: f32| {
                            let t = t.clamp(0.0, 1.0);
                            Color32::from_rgb((224.0 - 150.0 * t) as u8, (84.0 + 124.0 * t) as u8, (76.0 + 40.0 * t) as u8)
                        };
                        for i in 0..LOT_COUNT {
                            let lot = &city.lots[i];
                            let kind = lot.state.kind;
                            if kind == LotKind::Wild || kind == LotKind::Landmark { continue; }
                            let o = metro::lot_origin(IVec3::new(0, 0, 0), i);
                            let r = egui::Rect::from_min_max(map(o.x as f32 + 0.5, o.z as f32 + 0.5), map(o.x as f32 + 15.5, o.z as f32 + 15.5));
                            let [cr, cg, cb] = kind.map_color();
                            let gray = Color32::from_rgb(74, 78, 88);
                            let color = match ui_state.city_map {
                                1 if lot.housing_capacity() > 0 => heat(tenants[i] as f32 / lot.housing_capacity() as f32),
                                2 => city.firm_at(i).map_or(gray, |f| heat(0.5 + city.firms[f].last_profit * 0.06)),
                                1 => gray,
                                _ => Color32::from_rgb(cr, cg, cb),
                            };
                            painter.rect_filled(r, 2.0, color);
                            if ui_state.city_map == 0 && kind.buildable() && lot.state.level > 1 {
                                painter.text(r.center(), Align2::CENTER_CENTER, lot.state.level.to_string(), egui::FontId::proportional(9.0), Color32::from_black_alpha(190));
                            } else if !kind.buildable() && kind != LotKind::Vacant && !kind.corridor() {
                                painter.text(r.center(), Align2::CENTER_CENTER, kind.icon(), egui::FontId::proportional(11.0), Color32::WHITE);
                            }
                            if lot.construction.is_some() {
                                painter.rect_stroke(r, 2.0, Stroke::new(2.0_f32, Color32::from_rgb(250, 200, 60)), egui::StrokeKind::Inside);
                            }
                            if i == ui_state.city_lot {
                                painter.rect_stroke(r.expand(1.5), 2.0, Stroke::new(2.0_f32, Color32::WHITE), egui::StrokeKind::Outside);
                            }
                            if resp.clicked() && resp.interact_pointer_pos().is_some_and(|p| r.expand(scale * 2.0).contains(p)) {
                                ui_state.city_lot = i;
                                ui_state.city_policy = None;
                            }
                        }
                        let (near, far) = (metro::gap_center(3) as f32, metro::gap_center(18) as f32);
                        painter.rect_stroke(egui::Rect::from_min_max(map(near, near), map(far, far)), 4.0,
                            Stroke::new(1.5_f32, Color32::from_rgb(110, 236, 255)), egui::StrokeKind::Middle);
                        for site in metro::Site::ALL {
                            let (x, z) = site.center();
                            painter.text(map(x as f32, z as f32), Align2::CENTER_CENTER, site.label(), egui::FontId::proportional(11.0), Color32::from_rgb(255, 236, 170));
                        }
                        let me = map(player_pos.x as f32 - metro::CENTER.x as f32, player_pos.z as f32 - metro::CENTER.z as f32);
                        painter.circle(me, 4.0, Color32::from_rgb(255, 92, 92), Stroke::new(1.5_f32, Color32::WHITE));
                        ui.vertical(|ui| {
                            let i = ui_state.city_lot.min(LOT_COUNT - 1);
                            let lot = &city.lots[i];
                            let o = metro::lot_origin(metro::CENTER, i);
                            ui.colored_label(gold, metro::district(i));
                            ui.small(format!("X {}   Z {}", o.x + 8, o.z + 8));
                            if lot.state.kind.corridor() {
                                ui.strong(lot.state.kind.label());
                                ui.label("공공 구역은 공사로 바꿀 수 없어.");
                                return;
                            }
                            if lot.state.kind == LotKind::Observatory {
                                ui.small("가운데 사다리로 올라가면 위쪽 전망층에 보물 상자가 있어.");
                            }
                            ui.label(RichText::new(format!("{} {} Lv.{}", lot.state.kind.icon(), lot.state.kind.label(), lot.state.level)).size(17.0).strong());
                            if let Some(f) = city.firm_at(i) {
                                ui.label(format!("🏢 {} · 직원 {}/{}", city.firms[f].name, city.employees(i), city.jobs_at(i)));
                            }
                            if lot.state.kind == LotKind::Housing {
                                let living = city.residents.iter().filter(|r| usize::from(r.home) == i).count();
                                ui.label(format!("🏠 입주 {}/{}가구", living, lot.housing_capacity()));
                            }
                            if let Some(c) = &lot.construction {
                                let done = 1.0 - c.hours_left / c.total_hours.max(0.1);
                                let label = if c.target.kind == LotKind::Vacant { "🚧 철거 중".to_string() } else { format!("🔨 {} Lv.{} 공사", c.target.kind.label(), c.target.level) };
                                ui.add(egui::ProgressBar::new(done.clamp(0.0, 1.0)).desired_width(220.0).text(label));
                                if c.stalled {
                                    ui.label(RichText::new("자재(강재·콘크리트)가 모자라 공사가 멈췄어").small().color(Color32::from_rgb(230, 120, 100)));
                                }
                            }
                            ui.add_space(6.0);
                            if lot.state.kind == LotKind::Vacant && lot.construction.is_none() {
                                ui.label(RichText::new("빈 땅에 건물 의뢰하기").small().color(Color32::from_gray(180)));
                                ui.horizontal_wrapped(|ui| {
                                    for (k, kind) in LotKind::ALL.into_iter().enumerate() {
                                        if !kind.buildable() { continue; }
                                        let cost = CityState::commission_cost(kind);
                                        if ui.add_enabled(creative || tokens >= cost, egui::Button::new(format!("{}{} 💰{cost}", kind.icon(), kind.label()))).clicked() {
                                            *cmd = UiCommand::CityCommission(i, k);
                                        }
                                    }
                                });
                            }
                            if city.gov.player_mayor && lot.construction.is_none() {
                                ui.add_space(4.0);
                                ui.label(RichText::new(format!("시장 권한 · 시 금고 {:.0}", city.gov.treasury)).small().color(Color32::from_rgb(190, 220, 255)));
                                ui.horizontal_wrapped(|ui| {
                                    let kind = lot.state.kind;
                                    if kind.buildable() && ui.button("🚧 철거").clicked() {
                                        *cmd = UiCommand::CityDemolish(i);
                                    }
                                    if kind.buildable() && lot.state.level < kind.max_level() {
                                        let k = LotKind::ALL.iter().position(|&x| x == kind).unwrap_or(0);
                                        let cost = CityState::public_cost(LotState::new(kind, lot.state.level + 1, 0));
                                        if ui.add_enabled(city.gov.treasury >= cost, egui::Button::new(format!("⬆ 재건축 Lv.{} ({cost:.0})", lot.state.level + 1))).clicked() {
                                            *cmd = UiCommand::CityBuild(i, k);
                                        }
                                    }
                                    if kind == LotKind::Vacant {
                                        for (k, kind) in LotKind::ALL.into_iter().enumerate() {
                                            let cost = CityState::public_cost(LotState::new(kind, 1, 0));
                                            if kind.buildable() && ui.add_enabled(city.gov.treasury >= cost, egui::Button::new(format!("{}{} {cost:.0}", kind.icon(), kind.label()))).clicked() {
                                                *cmd = UiCommand::CityBuild(i, k);
                                            }
                                        }
                                    }
                                });
                            }
                        });
                    });
                    ui.small("북쪽 ↑   푸른 띠는 강, 하늘색 선은 모노레일, 빨간 점은 나, 노란 테두리는 공사 중인 구획이야.");
                }
                _ => {
                    ui.horizontal_wrapped(|ui| {
                        city_stat(ui, "인구", format!("{}명", grouped(city.population())), Color32::WHITE);
                        city_stat(ui, "도시 총생산", format!("{:.0}", city.gdp()), gold);
                        city_stat(ui, "실업률", format!("{:.0}%", city.unemployment() * 100.0),
                            if city.unemployment() > 0.25 { Color32::from_rgb(230, 120, 100) } else { Color32::from_rgb(150, 215, 150) });
                        city_stat(ui, "행복도", format!("{:.0}%", city.mood() * 100.0), Color32::from_rgb(170, 226, 170));
                        city_stat(ui, "시 금고", format!("{:.0}", city.gov.treasury), Color32::from_rgb(190, 220, 255));
                        city_stat(ui, "방어력/위협", format!("{:.0}/{:.0}", city.defense_power(), city.defense.threat),
                            if city.defense_power() >= city.defense.threat { Color32::from_rgb(150, 215, 150) } else { Color32::from_rgb(230, 120, 100) });
                    });
                    ui.add_space(4.0);
                    let hist = &city.history[city.history.len().saturating_sub(14)..];
                    ui.horizontal(|ui| {
                        city_sparkline(ui, &hist.iter().map(|d| d.gdp).collect::<Vec<_>>(), gold, "총생산");
                        city_sparkline(ui, &hist.iter().map(|d| d.population as f32).collect::<Vec<_>>(), Color32::WHITE, "인구");
                        city_sparkline(ui, &hist.iter().map(|d| d.unemployment).collect::<Vec<_>>(), Color32::from_rgb(230, 120, 100), "실업률");
                    });
                    ui.add_space(4.0);
                    let mut sectors: Vec<(&str, usize)> = Vec::new();
                    for f in &city.firms {
                        let jobs = city.employees(usize::from(f.lot));
                        match sectors.iter_mut().find(|(s, _)| *s == f.kind.sector()) {
                            Some(e) => e.1 += jobs,
                            None => sectors.push((f.kind.sector(), jobs)),
                        }
                    }
                    let soldiers = city.soldiers();
                    ui.label(RichText::new(format!("산업별 일자리: {} · 공공/국방 {}",
                        sectors.iter().map(|(s, n)| format!("{s} {}", n * crate::game::city::PEOPLE_PER_RESIDENT as usize)).collect::<Vec<_>>().join(" · "),
                        soldiers * crate::game::city::PEOPLE_PER_RESIDENT as usize)).small());
                    ui.add_space(4.0);
                    ui.label(RichText::new("📰 도시 소식").strong());
                    egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                        for line in city.news.iter().rev() {
                            ui.label(RichText::new(line).small());
                        }
                        if city.news.is_empty() {
                            ui.small("아직 조용한 도시야.");
                        }
                    });
                }
            }
        });
}

fn draw_storage(
    ctx: &egui::Context,
    chest: &crate::game::alchemy::StorageBox,
    hotbar: &HotbarState,
    blocks: &BlockRegistry,
    block_icons: &[egui::TextureHandle],
    cmd: &mut UiCommand,
) {
    egui::Window::new("storage_box")
        .title_bar(false).resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
        .show(ctx, |ui| {
            ui.set_width(620.0_f32.min(ctx.screen_rect().width() - 35.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new("📦 보관함").size(22.0).strong().color(Color32::from_rgb(252, 224, 152)));
                ui.label(RichText::new(format!("{}/{} 종류", chest.items.len(), crate::game::alchemy::STORAGE_TYPES))
                    .color(Color32::from_gray(190)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("닫기").clicked() { *cmd = UiCommand::Resume; }
                });
            });
            ui.small("왼쪽 클릭: 전부 옮기기 · 오른쪽 클릭: 하나만 옮기기");
            ui.separator();
            let mut grid = |ui: &mut egui::Ui, id: &str, stacks: &[items::ItemStack], store: bool| {
                egui::ScrollArea::vertical().id_salt(id).max_height(300.0).show(ui, |ui| {
                    if stacks.is_empty() {
                        ui.label(RichText::new("비어 있어").color(Color32::from_gray(140)));
                    }
                    egui::Grid::new(id).spacing(Vec2::new(4.0, 4.0)).show(ui, |ui| {
                        for (i, stack) in stacks.iter().enumerate() {
                            let Some(def) = items::definition(stack.item, blocks) else { continue };
                            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::click());
                            let hover = resp.hovered();
                            ui.painter().rect_filled(rect, 6.0, if hover { Color32::from_rgba_unmultiplied(90, 80, 60, 200) }
                                else { Color32::from_rgba_unmultiplied(20, 22, 28, 190) });
                            paint_item_icon(ui.painter(), rect.shrink(7.0), def, block_icons);
                            ui.painter().text(rect.right_bottom() + Vec2::new(-3.0, -2.0), Align2::RIGHT_BOTTOM,
                                stack.count.to_string(), egui::FontId::proportional(11.0), Color32::WHITE);
                            let resp = resp.on_hover_text(def.label);
                            if resp.clicked() {
                                *cmd = if store { UiCommand::StorageStore(stack.item, stack.count) } else { UiCommand::StorageTake(stack.item, stack.count) };
                            } else if resp.secondary_clicked() {
                                *cmd = if store { UiCommand::StorageStore(stack.item, 1) } else { UiCommand::StorageTake(stack.item, 1) };
                            }
                            if (i + 1) % 6 == 0 { ui.end_row(); }
                        }
                    });
                });
            };
            ui.columns(2, |cols| {
                cols[0].label(RichText::new("보관함 안").strong());
                grid(&mut cols[0], "storage_inside", &chest.items, false);
                cols[1].label(RichText::new("내 가방").strong());
                grid(&mut cols[1], "storage_bag", hotbar.contents(), true);
            });
        });
}

fn draw_inscription(
    ctx: &egui::Context,
    adventure: &AdventureUi<'_>,
    hotbar: &HotbarState,
    blocks: &BlockRegistry,
    block_icons: &[egui::TextureHandle],
    cmd: &mut UiCommand,
) {
    use crate::game::alchemy::{level_of, max_rank_for_shelves, Rune, MAX_RANK};
    egui::Window::new("inscription_table")
        .title_bar(false).resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
        .show(ctx, |ui| {
            ui.set_width(520.0_f32.min(ctx.screen_rect().width() - 35.0));
            let (level, _) = level_of(adventure.homestead.experience);
            let limit = max_rank_for_shelves(adventure.shelves);
            ui.horizontal(|ui| {
                ui.label(RichText::new("📜 각인대").size(22.0).strong().color(Color32::from_rgb(200, 170, 255)));
                ui.label(RichText::new(format!("레벨 {level} · 서가 {}개 (최대 {limit}단계)", adventure.shelves))
                    .color(Color32::from_rgb(170, 246, 110)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("닫기").clicked() { *cmd = UiCommand::Resume; }
                });
            });
            let held = hotbar.selected_item();
            ui.horizontal(|ui| {
                ui.label("새길 도구:");
                match items::definition(held, blocks) {
                    Some(def) if held != items::EMPTY => {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::hover());
                        paint_item_icon(ui.painter(), rect, def, block_icons);
                        ui.label(RichText::new(def.label).strong());
                    }
                    _ => { ui.label(RichText::new("손에 도구를 들고 열어 줘").color(Color32::from_gray(150))); }
                }
            });
            ui.small("서가를 각인대 주변 2칸 안에 4개 두면 2단계, 8개 두면 3단계까지 새길 수 있어.");
            ui.separator();
            let mut any = false;
            for (index, rune) in Rune::ALL.into_iter().enumerate() {
                if !rune.fits(held) { continue; }
                any = true;
                let rank = adventure.homestead.rune_rank(held, rune);
                let next = rank + 1;
                let (levels, shards) = Rune::cost(next);
                let creative = adventure.mode.creative();
                let affordable = creative || (level >= levels && hotbar.count(item::DUSK_SHARD) >= shards);
                let ready = next <= MAX_RANK && next <= limit && affordable;
                ui.horizontal(|ui| {
                    let stars: String = (1..=MAX_RANK).map(|i| if i <= rank { '★' } else { '☆' }).collect();
                    ui.label(RichText::new(format!("{} {}", rune.label(), stars)).strong().color(Color32::from_rgb(216, 196, 255)));
                    ui.small(rune.describe());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let text = if next > MAX_RANK { "완성".to_string() }
                            else if creative { format!("{next}단계 새기기") }
                            else { format!("{next}단계 · Lv{levels} · 조각{shards}") };
                        if ui.add_enabled(ready, egui::Button::new(text)).clicked() {
                            *cmd = UiCommand::Inscribe(index);
                        }
                    });
                });
            }
            if !any {
                ui.label(RichText::new("이 물건에는 새길 수 있는 룬이 없어. 곡괭이·검·활·갑옷·낚싯대를 들어 봐.")
                    .color(Color32::from_gray(160)));
            }
        });
}
