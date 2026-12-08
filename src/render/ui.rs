use crate::app::input::{keycode_to_str, Action, ControlsConfig};
use crate::app::settings::{CloudStyle, ColorMood, GraphicsPreset, Settings};
use crate::app::state::ScreenState;
use crate::app::world_catalog::WorldMeta;
use crate::game::clock::WorldClock;
use crate::game::commands::{ChatState, ChatTone};
use crate::game::homestead::{Homestead, MAX_HEALTH, MAX_STAMINA, OFFERS};
use crate::game::items::{self, item, ItemCategory, ItemDefinition, WorldMode, EQUIPMENT_AND_RESOURCES, RECIPES};
use crate::game::photo::PhotoModeState;
use crate::game::player::{HotbarState, MovementMode};
use crate::game::weather::{WeatherController, WeatherPhase, WeatherSample};
use crate::world::adventure::JournalState;
use crate::world::block::{block_id, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::terrain::{Biome, TerrainPreset};
use crate::world::types::DVec3;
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
    Blocks,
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
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            settings_tab: SettingsTab::GraphicsShader,
            inv_filter: InventoryFilter::All,
            inv_search: String::new(),
            show_recipes: false,
            world_mode_filter: None,
            new_world_mode: WorldMode::Creative,
            new_world_name: "새 모험 월드".into(),
            new_world_seed: String::new(),
            new_world_preset: TerrainPreset::Balanced,
            rebinding_action: None,
            toast_text: None,
            toast_timer: 0.0,
            biome_banner: None,
            biome_banner_timer: 0.0,
            chat: ChatState::default(),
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

    pub fn tick(&mut self, dt: f32) {
        self.chat.tick(dt);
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

fn glass_frame() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(14, 18, 26, 236))
        .stroke(Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(245, 206, 132, 130)))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::same(20))
}

fn pill_frame() -> Frame {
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
        ScreenState::Title => {
            egui::Window::new("title_menu")
                .title_bar(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(glass_frame())
                .show(ctx, |ui| {
                    ui.set_width(360.0);
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("KOAVOXEL")
                                .size(34.0)
                                .strong()
                                .color(Color32::from_rgb(252, 224, 152)),
                        );
                        ui.label(
                            RichText::new("따뜻한 빛과 바람이 머무는 순수 Rust 복셀 샌드박스")
                                .size(13.0)
                                .color(Color32::from_rgb(205, 214, 226)),
                        );
                        ui.add_space(18.0);

                        let btn_size = Vec2::new(300.0, 40.0);
                        if ui.add_sized(btn_size, egui::Button::new(RichText::new("▶  계속 탐험하기").size(16.0))).clicked() {
                            cmd = UiCommand::EnterWorld;
                        }
                        ui.add_space(8.0);
                        if ui.add_sized(btn_size, egui::Button::new(RichText::new("🌍  월드 목록 / 새 월드").size(15.0))).clicked() {
                            cmd = UiCommand::OpenScreen(ScreenState::WorldSelect);
                        }
                        ui.add_space(8.0);
                        if ui.add_sized(btn_size, egui::Button::new(RichText::new("✨  셰이더 & 설정 (F10)").size(15.0))).clicked() {
                            cmd = UiCommand::OpenScreen(ScreenState::Settings);
                        }
                        ui.add_space(8.0);
                        if ui.add_sized(btn_size, egui::Button::new(RichText::new("종료").size(15.0))).clicked() {
                            cmd = UiCommand::SaveAndQuit;
                        }
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!("GPU: {gpu_name} ({backend_name}) · Made for Dayun"))
                                .size(11.0)
                                .color(Color32::from_rgb(150, 160, 175)),
                        );
                    });
                });
        }

        ScreenState::WorldSelect => {
            egui::Window::new("world_select")
                .title_bar(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(glass_frame())
                .show(ctx, |ui| {
                    ui.set_width(520.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("월드 목록").size(22.0).strong().color(Color32::from_rgb(252, 224, 152)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("← 뒤로 (Esc)").clicked() {
                                cmd = UiCommand::OpenScreen(ScreenState::Title);
                            }
                        });
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ui_state.world_mode_filter, None, "전체");
                        for mode in WorldMode::ALL {
                            ui.selectable_value(&mut ui_state.world_mode_filter, Some(mode), mode.label());
                        }
                    });

                    egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                        for w in worlds.iter().filter(|w| ui_state.world_mode_filter.is_none_or(|m| m == w.mode)) {
                            let active = w.id == active_world_id;
                            ui.horizontal(|ui| {
                                let label = if active {
                                    format!("★ {}  ·  {}  ·  {}", w.name, w.mode.label(), w.preset.label_ko())
                                } else {
                                    format!("{}  ·  {}  ·  {}", w.name, w.mode.label(), w.preset.label_ko())
                                };
                                if ui.selectable_label(active, label).clicked() {
                                    cmd = UiCommand::SwitchWorld(w.id.clone());
                                }
                            });
                        }
                    });

                    ui.separator();
                    ui.label(RichText::new("새 월드 만들기").size(16.0).strong());
                    ui.horizontal(|ui| {
                        ui.label("이름:");
                        ui.text_edit_singleline(&mut ui_state.new_world_name);
                    });
                    ui.horizontal(|ui| {
                        ui.label("시드:");
                        ui.text_edit_singleline(&mut ui_state.new_world_seed);
                        ui.label("(비우면 랜덤)");
                    });
                    ui.horizontal(|ui| {
                        ui.label("지형:");
                        for preset in [TerrainPreset::Balanced, TerrainPreset::Highlands, TerrainPreset::Archipelago] {
                            ui.selectable_value(&mut ui_state.new_world_preset, preset, preset.label_ko());
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("게임 모드");
                        for mode in WorldMode::ALL {
                            ui.selectable_value(&mut ui_state.new_world_mode, mode, mode.label());
                        }
                    });
                    ui.label(if ui_state.new_world_mode.creative() {
                        "자유 비행과 전체 아이템 목록을 사용할 수 있어."
                    } else {
                        "빈손으로 시작해. 자원을 직접 모으며 체력과 기력을 관리해."
                    });
                    ui.add_space(6.0);
                    if ui.button("✨ 새 월드 생성 및 입장").clicked() {
                        cmd = UiCommand::CreateWorld {
                            name: ui_state.new_world_name.clone(),
                            seed: ui_state.new_world_seed.clone(),
                            preset: ui_state.new_world_preset,
                            mode: ui_state.new_world_mode,
                        };
                    }
                });
        }

        ScreenState::Playing | ScreenState::Chat => {
            if !hide_hud {
                // Minimalist crisp crosshair & optional target entity nameplate
                if screen == ScreenState::Playing && settings.show_crosshair {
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

                // Top-center minimalist frosted-glass compass strip + sun/moon marker
                draw_compass_strip(ctx, yaw, sun_azimuth, is_day);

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
                        pill_frame().show(ui, |ui| {
                            ui.label(
                                RichText::new(if adventure.mode.creative() {
                                    "Space×2 비행 · Shift 하강/웅크리기 · E 인벤토리 · J 일지"
                                } else {
                                    "Space 점프 · Ctrl 달리기 · Q 버리기 · E 인벤토리 · J 일지"
                                })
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
            egui::Window::new("pause_menu")
                .title_bar(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .frame(glass_frame())
                .show(ctx, |ui| {
                    ui.set_width(320.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("일시정지").size(24.0).strong().color(Color32::from_rgb(252, 224, 152)));
                        ui.add_space(12.0);
                        let bs = Vec2::new(260.0, 36.0);
                        if ui.add_sized(bs, egui::Button::new("▶  계속하기 (Esc)")).clicked() {
                            cmd = UiCommand::Resume;
                        }
                        ui.add_space(6.0);
                        if ui.add_sized(bs, egui::Button::new("✨  셰이더 & 그래픽 설정 (F10)")).clicked() {
                            cmd = UiCommand::OpenScreen(ScreenState::Settings);
                        }
                        ui.add_space(6.0);
                        if ui.add_sized(bs, egui::Button::new("인벤토리 (E)")).clicked() {
                            cmd = UiCommand::OpenScreen(ScreenState::Inventory);
                        }
                        ui.add_space(6.0);
                        if ui.add_sized(bs, egui::Button::new("📖  탐험 일지 (J)")).clicked() {
                            cmd = UiCommand::OpenScreen(ScreenState::Journal);
                        }
                        ui.add_space(6.0);
                        if ui.add_sized(bs, egui::Button::new("📷  포토 모드 (F6)")).clicked() {
                            cmd = UiCommand::OpenScreen(ScreenState::PhotoMode);
                        }
                        ui.add_space(10.0);
                        if ui.add_sized(bs, egui::Button::new("타이틀 화면으로 저장 후 이동")).clicked() {
                            cmd = UiCommand::SaveAndReturnTitle;
                        }
                        ui.add_space(6.0);
                        if ui.add_sized(bs, egui::Button::new("저장 후 게임 종료")).clicked() {
                            cmd = UiCommand::SaveAndQuit;
                        }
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
                            if ui.button("✕ 닫기 (Esc)").clicked() {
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
                        for (filter, label) in [(InventoryFilter::All, "전체"), (InventoryFilter::Blocks, "블록"),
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
                            InventoryFilter::Blocks => matches!(def.category, ItemCategory::Nature | ItemCategory::Building | ItemCategory::Decoration),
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
                            let mut recipes: Vec<_> = RECIPES.iter().enumerate()
                                .filter(|(_, recipe)| recipe.result.item != block_id::OAK_PLANKS
                                    || recipe.inputs[0].0 == block_id::LOG
                                    || hotbar.count(recipe.inputs[0].0) > 0)
                                .map(|(index, recipe)| (index, recipe, hotbar.can_exchange(recipe.inputs, recipe.result)))
                                .collect();
                            recipes.sort_by_key(|&(_, _, ready)| !ready);
                            egui::ScrollArea::vertical().id_salt("recipes").max_height(170.0).show(ui, |ui| {
                                for (index, recipe, enough) in recipes {
                                    let Some(result) = items::definition(recipe.result.item, blocks) else { continue };
                                    let cost = recipe.inputs.iter().filter_map(|&(id, count)| {
                                        items::definition(id, blocks).map(|def| format!("{} {}/{}", def.label, hotbar.count(id), count))
                                    }).collect::<Vec<_>>().join(" + ");
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.add_enabled(enough, egui::Button::new(format!("{} ×{}", result.label, recipe.result.count))).clicked() {
                                            cmd = UiCommand::Craft(index);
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
                    ui.set_width(474.0_f32.min(ctx.screen_rect().width() - 35.0));
                    ui.horizontal(|ui| {
                        ui.heading("마을 거래소");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("닫기").clicked() { cmd = UiCommand::Resume; }
                        });
                    });
                    ui.label(format!("보유 주화 {}개 · 완료한 의뢰 {}건",
                        hotbar.count(item::TOKEN), adventure.homestead.commissions));
                    ui.add_space(8.0);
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
                });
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
                        ui.label(RichText::new("모험 탐험 일지").size(22.0).strong().color(Color32::from_rgb(252, 224, 152)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("닫기 (J / Esc)").clicked() {
                                cmd = UiCommand::Resume;
                            }
                        });
                    });
                    ui.separator();
                    ui.label(format!("• 현재 차원: {} ({})", dimension.name_ko(), dimension.name_en()));
                    if let Some(biome) = biome {
                        ui.label(format!("• 현재 바이옴: {}", biome.name_ko()));
                    }
                    ui.label(format!("• 발견한 바이옴: {} / {}", journal.discovered_biomes.len(), Biome::COUNT));
                    ui.label(format!("• 발견한 랜드마크: {} / 12", journal.discovered_landmarks.len()));
                    ui.label(format!("• 설치한 블록: {}   |   부순 블록: {}", journal.blocks_placed, journal.blocks_broken));
                    ui.label(format!("• 탐험 이동 거리: {:.1} m", journal.travel_distance));
                    ui.label(format!("• 저장된 포토: {} 장", journal.photos.len()));
                    ui.add_space(10.0);
                    ui.separator();
                    ui.label("차원문을 바라보고 상호작용 키를 길게 눌러 공명시켜.");
                    ui.label("화산 심연과 하늘섬의 차원문은 지상 세계로 돌아와.");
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
                                ui.checkbox(&mut photo.hide_hud, "UI 숨기기");
                            });
                        });
                    });
            }
        }
    }

    if !hide_hud && matches!(screen, ScreenState::Playing | ScreenState::Chat) {
        draw_adventure_hud(ctx, &adventure);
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

fn draw_adventure_hud(ctx: &egui::Context, state: &AdventureUi<'_>) {
    if !state.mode.creative() {
        egui::Area::new("adventure_vitals".into())
            .anchor(Align2::LEFT_BOTTOM, Vec2::new(17.0, -20.0))
            .interactable(false)
            .show(ctx, |ui| {
                pill_frame().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.add(egui::ProgressBar::new(state.homestead.health / MAX_HEALTH).desired_width(120.0)
                            .fill(Color32::from_rgb(201, 83, 91)).text(format!("체력 {:.0}/20", state.homestead.health)));
                        ui.add(egui::ProgressBar::new(state.stamina / MAX_STAMINA).desired_width(120.0)
                            .fill(Color32::from_rgb(84, 158, 126)).text("기력"));
                    });
                });
            });
    }
    if let Some(prompt) = state.prompt {
        egui::Area::new("adventure_context".into())
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -100.0))
            .interactable(false)
            .show(ctx, |ui| { pill_frame().show(ui, |ui| { ui.label(prompt); }); });
    }
    if state.mining > 0.0 {
        egui::Area::new("mining_progress".into())
            .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, 46.0))
            .interactable(false)
            .show(ctx, |ui| {
                ui.add(egui::ProgressBar::new(state.mining).desired_width(106.0)
                    .fill(Color32::from_rgb(222, 177, 98)));
            });
    }
}

fn paint_item_icon(painter: &egui::Painter, rect: egui::Rect, def: ItemDefinition, icons: &[egui::TextureHandle]) {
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
                ui.label(RichText::new(name).size(13.0).strong().color(Color32::from_rgb(252, 240, 200)));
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
                            p.rect_filled(rect, 7.0, Color32::from_rgba_unmultiplied(26, 30, 40, 200));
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

fn draw_compass_strip(ctx: &egui::Context, yaw: f64, sun_azimuth: f64, is_day: bool) {
    let strip_w = 230.0_f32;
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
                    ("☽", Color32::from_rgb(176, 205, 255))
                };
                p.text(
                    egui::Pos2::new(sx, cy),
                    Align2::CENTER_CENTER,
                    glyph,
                    egui::FontId::proportional(11.0),
                    col,
                );
            }

            // Center heading tick
            p.line_segment(
                [egui::Pos2::new(cx, rect.top() + 2.0), egui::Pos2::new(cx, rect.top() + 6.0)],
                Stroke::new(1.5_f32, Color32::from_rgb(255, 214, 118)),
            );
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
