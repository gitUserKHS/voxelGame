//! Screens and overlays around play itself: title, world selection, danger and reward
//! feedback, the death screen and the creative building toolbox.

use super::ui::{glass_frame, paint_item_icon, pill_frame, title_family, UiCommand, UiState, WorldDialog};
use crate::app::state::ScreenState;
use crate::app::world_catalog::{WorldMeta, WORLD_NAME_LIMIT};
use crate::game::build::{volume, BuildCommand, BuildTools, Fill, Stamp};
use crate::game::items::{self, ItemId, WorldMode};
use crate::game::player::HotbarState;
use crate::game::quests::{Challenge, ChallengeBook};
use crate::world::block::BlockRegistry;
use crate::world::terrain::TerrainPreset;
use egui::{Align2, Color32, CornerRadius, FontId, Frame, Pos2, Rect, RichText, Stroke, Vec2};

const GOLD: Color32 = Color32::from_rgb(252, 224, 152);

/// A number floating over the world, already projected to the screen (0..1).
pub struct FloatLabel {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub color: [u8; 3],
    pub alpha: f32,
    pub size: f32,
}

pub struct DeathInfo {
    pub cause: &'static str,
    pub day: u64,
    pub minutes: f32,
    pub level: u32,
    pub at: [i32; 3],
    /// How many item stacks were left behind.
    pub dropped: usize,
}

pub struct PlayHud<'a> {
    pub floats: &'a [FloatLabel],
    /// Item, amount and seconds left on screen.
    pub pickups: &'a [(ItemId, u16, f32)],
    /// Red flash after losing health (0..1).
    pub hurt: f32,
    pub boss: Option<(f32, f32)>,
    pub red_moon: bool,
    pub tools: &'a BuildTools,
    pub death: Option<&'a DeathInfo>,
}

/// Darkens or tints the screen from its edges inward.
fn vignette(p: &egui::Painter, screen: Rect, color: Color32, depth: f32) {
    let (w, h) = (screen.width() * depth, screen.height() * depth);
    let inner = Rect::from_min_max(screen.min + Vec2::new(w, h), screen.max - Vec2::new(w, h));
    let mut mesh = egui::Mesh::default();
    for r in [screen, inner] {
        let c = if r == screen { color } else { Color32::TRANSPARENT };
        for pos in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()] {
            mesh.colored_vertex(pos, c);
        }
    }
    for i in 0..4u32 {
        let j = (i + 1) % 4;
        mesh.add_triangle(i, j, i + 4);
        mesh.add_triangle(j, j + 4, i + 4);
    }
    p.add(egui::Shape::mesh(mesh));
}

/// Horizontal gradient from `color` on the left to clear.
fn left_shade(p: &egui::Painter, screen: Rect, width: f32, color: Color32) {
    let mut mesh = egui::Mesh::default();
    let right = screen.left() + width;
    for (x, c) in [(screen.left(), color), (right, Color32::TRANSPARENT)] {
        mesh.colored_vertex(Pos2::new(x, screen.top()), c);
        mesh.colored_vertex(Pos2::new(x, screen.bottom()), c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(egui::Shape::mesh(mesh));
}

fn mode_icon(mode: WorldMode) -> &'static str {
    match mode {
        WorldMode::Survival => "⚔",
        WorldMode::Creative => "🔨",
        WorldMode::City => "🌆",
    }
}

fn mode_color(mode: WorldMode) -> Color32 {
    match mode {
        WorldMode::Survival => Color32::from_rgb(236, 122, 96),
        WorldMode::Creative => Color32::from_rgb(110, 196, 236),
        WorldMode::City => Color32::from_rgb(188, 150, 246),
    }
}

/// A wide menu row that lights up under the mouse.
fn menu_button(ui: &mut egui::Ui, icon: &str, text: &str, note: &str, primary: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(330.0, if primary { 58.0 } else { 44.0 }), egui::Sense::click());
    let hot = r.hovered();
    let p = ui.painter();
    let fill = match (primary, hot) {
        (true, false) => Color32::from_rgba_unmultiplied(206, 142, 52, 225),
        (true, true) => Color32::from_rgb(232, 170, 74),
        (false, false) => Color32::from_rgba_unmultiplied(18, 22, 32, 190),
        (false, true) => Color32::from_rgba_unmultiplied(52, 58, 76, 230),
    };
    p.rect_filled(rect, 11.0, fill);
    p.rect_stroke(rect, 11.0, Stroke::new(1.2_f32, if hot { GOLD } else { Color32::from_white_alpha(38) }), egui::StrokeKind::Inside);
    let left = rect.left_center();
    let ink = if primary { Color32::from_rgb(30, 20, 8) } else { Color32::from_rgb(240, 242, 246) };
    p.text(left + Vec2::new(26.0, 0.0), Align2::CENTER_CENTER, icon, FontId::proportional(18.0), ink);
    let up = if note.is_empty() { 0.0 } else { -9.0 };
    p.text(left + Vec2::new(50.0, up), Align2::LEFT_CENTER, text, FontId::proportional(if primary { 18.0 } else { 15.0 }), ink);
    if !note.is_empty() {
        p.text(left + Vec2::new(50.0, 12.0), Align2::LEFT_CENTER, note, FontId::proportional(12.0), ink.gamma_multiply(0.78));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub(super) fn draw_title(ctx: &egui::Context, worlds: &[WorldMeta], active: &str, gpu: &str, cmd: &mut UiCommand) {
    let screen = ctx.screen_rect();
    let back = ctx.layer_painter(egui::LayerId::background());
    left_shade(&back, screen, screen.width() * 0.62, Color32::from_rgba_unmultiplied(6, 8, 16, 215));
    vignette(&back, screen, Color32::from_black_alpha(120), 0.22);
    egui::Area::new("title_menu".into()).anchor(Align2::LEFT_CENTER, Vec2::new((screen.width() * 0.07).max(24.0), 0.0)).show(ctx, |ui| {
        ui.set_width(460.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(460.0, 86.0), egui::Sense::hover());
        let p = ui.painter();
        // Stacked copies give the letters a carved block edge.
        for i in (1..=6).rev() {
            let shade = 74 - i * 7;
            p.text(rect.left_top() + Vec2::new(i as f32 * 0.9, i as f32 * 1.1), Align2::LEFT_TOP, "KOAVOXEL",
                FontId::new(66.0, title_family()), Color32::from_rgb(shade as u8 + 40, shade as u8 + 8, 12));
        }
        p.text(rect.left_top(), Align2::LEFT_TOP, "KOAVOXEL", FontId::new(66.0, title_family()), Color32::from_rgb(255, 226, 150));
        ui.label(RichText::new("캐고, 짓고, 밤을 버티는 나만의 세계").size(16.0).color(Color32::from_rgb(222, 228, 238)));
        ui.add_space(26.0);
        ui.spacing_mut().item_spacing.y = 9.0;
        let world = worlds.iter().find(|w| w.id == active);
        let note = world.map_or(String::new(), |w| format!("{}  ·  {}", w.name, w.mode.label()));
        if menu_button(ui, "▶", "계속하기", &note, true) {
            *cmd = UiCommand::EnterWorld;
        }
        if menu_button(ui, "🌍", "월드 고르기 / 새 월드", "", false) {
            *cmd = UiCommand::OpenScreen(ScreenState::WorldSelect);
        }
        if menu_button(ui, "✨", "설정", "", false) {
            *cmd = UiCommand::OpenScreen(ScreenState::Settings);
        }
        if menu_button(ui, "×", "게임 종료", "", false) {
            *cmd = UiCommand::SaveAndQuit;
        }
        ui.add_space(18.0);
        ui.label(RichText::new(gpu).size(11.0).color(Color32::from_white_alpha(110)));
    });
}

fn mode_card(ui: &mut egui::Ui, mode: WorldMode, selected: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(196.0, 118.0), egui::Sense::click());
    let tint = mode_color(mode);
    let p = ui.painter();
    p.rect_filled(rect, 12.0, if selected { tint.gamma_multiply(0.30) } else if r.hovered() {
        Color32::from_rgb(44, 50, 64)
    } else { Color32::from_rgb(27, 32, 44) });
    p.rect_stroke(rect, 12.0, Stroke::new(if selected { 2.4_f32 } else { 1.0 }, if selected { tint } else { Color32::from_white_alpha(34) }),
        egui::StrokeKind::Inside);
    p.text(rect.left_top() + Vec2::new(24.0, 24.0), Align2::CENTER_CENTER, mode_icon(mode), FontId::proportional(22.0), tint);
    p.text(rect.left_top() + Vec2::new(44.0, 24.0), Align2::LEFT_CENTER, mode.label(), FontId::proportional(17.0), Color32::WHITE);
    let text = p.layout(mode.pitch().to_string(), FontId::proportional(12.0), Color32::from_gray(205), rect.width() - 24.0);
    p.galley(rect.left_top() + Vec2::new(12.0, 45.0), text, Color32::WHITE);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn ago(secs: u64) -> String {
    if secs == 0 {
        return "아직 안 열어 봄".into();
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    match now.saturating_sub(secs) {
        0..=119 => "방금 전".into(),
        s if s < 7200 => format!("{}분 전", s / 60),
        s if s < 172_800 => format!("{}시간 전", s / 3600),
        s => format!("{}일 전", s / 86_400),
    }
}

pub(super) fn draw_world_select(ctx: &egui::Context, ui_state: &mut UiState, worlds: &[WorldMeta], active: &str, cmd: &mut UiCommand) {
    let screen = ctx.screen_rect();
    ctx.layer_painter(egui::LayerId::background()).rect_filled(screen, 0.0, Color32::from_black_alpha(130));
    egui::Window::new("world_select").title_bar(false).resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
        .show(ctx, |ui| {
            ui.set_width(612.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("🌍 월드").size(23.0).strong().color(GOLD));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("← 뒤로 (Esc)").clicked() {
                        *cmd = UiCommand::OpenScreen(ScreenState::Title);
                    }
                });
            });
            let trash = ui_state.show_deleted && !ui_state.deleted_worlds.is_empty();
            ui.horizontal(|ui| {
                ui.selectable_value(&mut ui_state.world_mode_filter, None, "전체");
                for mode in WorldMode::ALL {
                    ui.selectable_value(&mut ui_state.world_mode_filter, Some(mode), format!("{} {}", mode_icon(mode), mode.label()));
                }
                if !ui_state.deleted_worlds.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.toggle_value(&mut ui_state.show_deleted, format!("🗑 휴지통 {}", ui_state.deleted_worlds.len()));
                    });
                }
            });
            ui.add_space(4.0);
            let filter = ui_state.world_mode_filter;
            let deleted = if trash { ui_state.deleted_worlds.clone() } else { Vec::new() };
            let list = if trash { &deleted[..] } else { worlds };
            egui::ScrollArea::vertical().max_height((screen.height() - 500.0).clamp(96.0, 260.0)).auto_shrink([false, true]).show(ui, |ui| {
                for w in list.iter().filter(|w| filter.is_none_or(|m| m == w.mode)) {
                    let (rect, r) = ui.allocate_exact_size(Vec2::new(600.0, 48.0), if trash { egui::Sense::hover() } else { egui::Sense::click() });
                    let p = ui.painter();
                    let current = !trash && w.id == active;
                    p.rect_filled(rect, 9.0, if r.hovered() { Color32::from_rgb(48, 55, 70) } else { Color32::from_rgb(28, 33, 45) });
                    if current { p.rect_stroke(rect, 9.0, Stroke::new(1.4_f32, GOLD), egui::StrokeKind::Inside); }
                    p.text(rect.left_center() + Vec2::new(24.0, 0.0), Align2::CENTER_CENTER, mode_icon(w.mode), FontId::proportional(18.0), mode_color(w.mode));
                    p.text(rect.left_center() + Vec2::new(48.0, -9.0), Align2::LEFT_CENTER, &w.name, FontId::proportional(15.0), Color32::WHITE);
                    p.text(rect.left_center() + Vec2::new(48.0, 11.0), Align2::LEFT_CENTER,
                        format!("{}  ·  {}  ·  시드 {}", w.mode.label(), w.preset.label_ko(), w.seed), FontId::proportional(11.0), Color32::from_gray(165));
                    p.text(rect.right_center() - Vec2::new(92.0, 0.0), Align2::RIGHT_CENTER, ago(w.last_played_secs), FontId::proportional(12.0), Color32::from_gray(175));
                    let side = |n: f32| Rect::from_center_size(rect.right_center() - Vec2::new(24.0 + n * 40.0, 0.0), Vec2::splat(34.0));
                    if trash {
                        if row_button(ui, side(1.0), (&w.id, "back"), "↩", "이 월드 되살리기", false) {
                            *cmd = UiCommand::RestoreWorld(w.id.clone());
                        }
                        if row_button(ui, side(0.0), (&w.id, "purge"), "🗑", "완전히 지우기", true) {
                            ui_state.world_dialog = Some(WorldDialog::Purge { id: w.id.clone() });
                        }
                        continue;
                    }
                    let edit = row_button(ui, side(1.0), (&w.id, "edit"), "✏", "이름·모드 바꾸기", false);
                    let delete = row_button(ui, side(0.0), (&w.id, "delete"), "🗑", "월드 지우기", true);
                    if edit {
                        ui_state.world_dialog = Some(WorldDialog::Edit { id: w.id.clone(), name: w.name.clone(), mode: w.mode });
                    } else if delete {
                        ui_state.world_dialog = Some(WorldDialog::Delete { id: w.id.clone() });
                    } else if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        *cmd = if current { UiCommand::EnterWorld } else { UiCommand::SwitchWorld(w.id.clone()) };
                    }
                }
            });
            ui.separator();
            ui.label(RichText::new("새 월드 만들기").size(16.0).strong().color(GOLD));
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                for mode in WorldMode::ALL {
                    if mode_card(ui, mode, ui_state.new_world_mode == mode) {
                        ui_state.new_world_mode = mode;
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("이름");
                ui.add(egui::TextEdit::singleline(&mut ui_state.new_world_name).desired_width(210.0));
                ui.label("시드");
                ui.add(egui::TextEdit::singleline(&mut ui_state.new_world_seed).desired_width(210.0).hint_text("비우면 랜덤"));
            });
            ui.horizontal(|ui| {
                ui.label("지형");
                for preset in TerrainPreset::CHOICES {
                    ui.selectable_value(&mut ui_state.new_world_preset, preset, preset.label_ko());
                }
            });
            ui.add_space(6.0);
            if ui.add_sized(Vec2::new(600.0, 40.0), egui::Button::new(RichText::new("✨ 만들고 바로 시작").size(16.0).strong().color(Color32::from_rgb(30, 20, 8)))
                .fill(Color32::from_rgb(222, 165, 74))).clicked()
            {
                *cmd = UiCommand::CreateWorld {
                    name: ui_state.new_world_name.clone(),
                    seed: ui_state.new_world_seed.clone(),
                    preset: ui_state.new_world_preset,
                    mode: ui_state.new_world_mode,
                };
            }
        });
    draw_world_dialog(ctx, ui_state, worlds, cmd);
}

/// A small square button painted inside a world row.
fn row_button(ui: &egui::Ui, rect: Rect, id: impl std::hash::Hash, icon: &str, tip: &str, danger: bool) -> bool {
    let r = ui.interact(rect, ui.id().with(id), egui::Sense::click());
    let hot = r.hovered();
    let fill = match (hot, danger) {
        (false, _) => Color32::from_white_alpha(12),
        (true, false) => Color32::from_rgb(92, 84, 58),
        (true, true) => Color32::from_rgb(142, 46, 46),
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::proportional(16.0),
        if hot { Color32::WHITE } else if danger { Color32::from_rgb(226, 150, 142) } else { Color32::from_rgb(226, 214, 180) });
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked()
}

/// Editing or deleting one world. The rest of the screen waits until it is answered.
fn draw_world_dialog(ctx: &egui::Context, ui_state: &mut UiState, worlds: &[WorldMeta], cmd: &mut UiCommand) {
    let Some(mut dialog) = ui_state.world_dialog.take() else { return };
    let id = match &dialog { WorldDialog::Edit { id, .. } | WorldDialog::Delete { id } | WorldDialog::Purge { id } => id.clone() };
    let pool = if matches!(dialog, WorldDialog::Purge { .. }) { &ui_state.deleted_worlds[..] } else { worlds };
    let Some(world) = pool.iter().find(|w| w.id == id) else { return };
    let mut open = true;
    egui::Modal::new("world_dialog".into()).frame(glass_frame()).show(ctx, |ui| {
        ui.set_width(430.0);
        let title = |ui: &mut egui::Ui, text: &str| ui.label(RichText::new(text).size(20.0).strong().color(GOLD));
        let mut confirm = false;
        let (text, danger) = match &mut dialog {
            WorldDialog::Edit { name, mode, .. } => {
                title(ui, "✏ 월드 바꾸기");
                ui.add_space(6.0);
                ui.label("이름");
                let field = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY).char_limit(WORLD_NAME_LIMIT).font(FontId::proportional(16.0)));
                confirm = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(6.0);
                ui.label("모드");
                if world.mode.city() {
                    ui.label(RichText::new("도시 시뮬 월드는 지형부터 달라서 모드를 바꿀 수 없어.").size(12.0).color(Color32::from_gray(175)));
                } else {
                    ui.horizontal(|ui| {
                        for m in [WorldMode::Survival, WorldMode::Creative] {
                            ui.selectable_value(mode, m, RichText::new(format!("{} {}", mode_icon(m), m.label())).size(15.0));
                        }
                    });
                    if *mode != world.mode {
                        ui.label(RichText::new(if mode.creative() { "날아다니고 블록을 끝없이 쓸 수 있게 돼. 가방은 그대로 있어." }
                            else { "이제부터 체력과 허기가 생기고, 가방에 있는 물건만 쓸 수 있어." }).size(12.0).color(Color32::from_rgb(240, 206, 140)));
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("지형 {}  ·  시드 {}", world.preset.label_ko(), world.seed)).size(12.0).color(Color32::from_gray(175)));
                    if ui.small_button("시드 복사").clicked() { ui.ctx().copy_text(world.seed.to_string()); }
                });
                ("저장", false)
            }
            WorldDialog::Delete { .. } => {
                title(ui, "🗑 월드 지우기");
                ui.add_space(6.0);
                ui.label(RichText::new(format!("'{}' 월드를 지울까?", world.name)).size(16.0));
                ui.label(RichText::new("휴지통으로 옮겨져. 이 화면의 휴지통에서 다시 되살릴 수 있어.").color(Color32::from_gray(190)));
                if worlds.len() == 1 {
                    ui.label(RichText::new("마지막 월드라서, 지우면 새 서바이벌 월드를 하나 만들어 둘게.").color(Color32::from_rgb(240, 206, 140)));
                }
                ("지우기", true)
            }
            WorldDialog::Purge { .. } => {
                title(ui, "🗑 완전히 지우기");
                ui.add_space(6.0);
                ui.label(RichText::new(format!("'{}' 월드를 완전히 지울까?", world.name)).size(16.0));
                ui.label(RichText::new("지은 것과 가방까지 모두 사라지고, 다시는 되돌릴 수 없어.").color(Color32::from_rgb(244, 150, 136)));
                ("완전히 지우기", true)
            }
        };
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let size = Vec2::new(210.0, 36.0);
            if ui.add_sized(size, egui::Button::new(RichText::new("취소").size(15.0))).clicked() { open = false; }
            let (fill, ink) = if danger { (Color32::from_rgb(170, 52, 50), Color32::WHITE) } else { (Color32::from_rgb(222, 165, 74), Color32::from_rgb(30, 20, 8)) };
            confirm |= ui.add_sized(size, egui::Button::new(RichText::new(text).size(15.0).strong().color(ink)).fill(fill)).clicked();
        });
        if confirm {
            open = false;
            *cmd = match &dialog {
                WorldDialog::Edit { id, name, mode } => UiCommand::EditWorld { id: id.clone(), name: name.clone(), mode: *mode },
                WorldDialog::Delete { id } => UiCommand::DeleteWorld(id.clone()),
                WorldDialog::Purge { id } => UiCommand::PurgeWorld(id.clone()),
            };
        }
    });
    if open { ui_state.world_dialog = Some(dialog); }
}

/// Danger, rewards and goals drawn over the world.
pub(super) fn draw_play_hud(
    ctx: &egui::Context, hud: &PlayHud<'_>, mode: WorldMode, health: f32, book: ChallengeBook,
    blocks: &BlockRegistry, icons: &[egui::TextureHandle],
) {
    let screen = ctx.screen_rect();
    let time = ctx.input(|i| i.time) as f32;
    let back = ctx.layer_painter(egui::LayerId::background());
    if !mode.creative() {
        let low = ((6.0 - health) / 6.0).clamp(0.0, 1.0) * (0.55 + 0.25 * (time * 5.0).sin());
        let a = hud.hurt.max(low * 0.7);
        if a > 0.01 {
            vignette(&back, screen, Color32::from_rgba_unmultiplied(196, 14, 20, (a * 190.0) as u8), 0.30);
        }
    }
    for f in hud.floats {
        let at = Pos2::new(screen.left() + f.x * screen.width(), screen.top() + f.y * screen.height());
        let a = (f.alpha * 255.0) as u8;
        let font = FontId::proportional(f.size);
        for o in [Vec2::new(1.5, 1.5), Vec2::new(-1.0, 1.0), Vec2::new(1.0, -1.0)] {
            back.text(at + o, Align2::CENTER_CENTER, &f.text, font.clone(), Color32::from_black_alpha(a / 2 + a / 4));
        }
        let [r, g, b] = f.color;
        back.text(at, Align2::CENTER_CENTER, &f.text, font, Color32::from_rgba_unmultiplied(r, g, b, a));
    }
    if let Some((hp, max)) = hud.boss {
        let w = 460.0_f32.min(screen.width() - 60.0);
        let bar = Rect::from_center_size(Pos2::new(screen.center().x, screen.top() + 88.0), Vec2::new(w, 13.0));
        back.text(bar.center_top() - Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, "👑 어스름 군주", FontId::proportional(16.0), Color32::from_rgb(226, 186, 255));
        back.rect_filled(bar.expand(3.0), 7.0, Color32::from_black_alpha(190));
        let mut fg = bar;
        fg.set_width(bar.width() * (hp / max.max(1.0)).clamp(0.0, 1.0));
        back.rect_filled(fg, 5.0, Color32::from_rgb(168, 66, 226));
        fg.set_height(4.0);
        back.rect_filled(fg, 4.0, Color32::from_white_alpha(70));
    }
    if !hud.pickups.is_empty() {
        let mut y = screen.bottom() - 40.0;
        for &(id, count, left) in hud.pickups.iter().rev() {
            let Some(def) = items::definition(id, blocks) else { continue };
            let a = (left / 0.5).clamp(0.0, 1.0);
            let text = format!("+{count}  {}", def.label);
            let ink = Color32::from_rgba_unmultiplied(255, 240, 206, (a * 255.0) as u8);
            let galley = back.layout_no_wrap(text, FontId::proportional(14.0), ink);
            let row = Rect::from_min_max(Pos2::new(screen.right() - galley.size().x - 58.0, y - 14.0), Pos2::new(screen.right() - 14.0, y + 14.0));
            back.rect_filled(row, 8.0, Color32::from_rgba_unmultiplied(14, 18, 26, (a * 175.0) as u8));
            if a > 0.5 {
                paint_item_icon(&back, Rect::from_center_size(row.left_center() + Vec2::new(18.0, 0.0), Vec2::splat(24.0)), def, icons);
            }
            back.galley(Pos2::new(row.left() + 36.0, y - galley.size().y * 0.5), galley, ink);
            y -= 32.0;
        }
    }
    if hud.red_moon {
        let pulse = (0.75 + 0.25 * (time * 2.0).sin()) * 255.0;
        let ink = Color32::from_rgba_unmultiplied(255, 128, 110, pulse as u8);
        let galley = back.layout_no_wrap("● 붉은 달의 밤".to_owned(), FontId::proportional(15.0), ink);
        let pill = Rect::from_min_size(screen.left_top() + Vec2::new(14.0, 54.0), galley.size() + Vec2::new(24.0, 12.0));
        back.rect_filled(pill, 10.0, Color32::from_rgba_unmultiplied(40, 8, 12, 215));
        back.galley(pill.min + Vec2::new(12.0, 6.0), galley, ink);
    }
    if !mode.creative() {
        if let Some(next) = Challenge::PATH.iter().find(|c| !book.has(**c)) {
            egui::Area::new("next_goal".into()).anchor(Align2::RIGHT_TOP, Vec2::new(-14.0, 54.0)).interactable(false).show(ctx, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                pill_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(next.icon()).size(20.0));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(RichText::new(format!("다음 목표 · {}", next.title())).size(13.0).strong().color(GOLD));
                            ui.label(RichText::new(next.goal()).size(12.0).color(Color32::from_gray(215)));
                        });
                    });
                });
            });
        }
    }
}

pub(super) fn draw_death(ctx: &egui::Context, info: &DeathInfo, cmd: &mut UiCommand) {
    let screen = ctx.screen_rect();
    let back = ctx.layer_painter(egui::LayerId::background());
    back.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(48, 4, 8, 150));
    vignette(&back, screen, Color32::from_rgba_unmultiplied(20, 0, 2, 235), 0.42);
    egui::Area::new("death_screen".into()).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("쓰러졌어…").font(FontId::new(50.0, title_family())).color(Color32::from_rgb(255, 122, 104)));
            ui.add_space(4.0);
            ui.label(RichText::new(info.cause).size(18.0).color(Color32::from_rgb(255, 226, 214)));
            ui.add_space(18.0);
            Frame::new().fill(Color32::from_black_alpha(130)).corner_radius(CornerRadius::same(12)).inner_margin(egui::Margin::symmetric(20, 12)).show(ui, |ui| {
                ui.label(RichText::new(format!("{}일째   ·   {:.0}분 생존   ·   레벨 {}", info.day, info.minutes.floor(), info.level)).size(15.0));
                let [x, y, z] = info.at;
                if info.dropped > 0 {
                    ui.label(RichText::new(format!("물건 {}종류가 ({x}, {y}, {z})에 떨어져 있어.\n5분 안에 주우러 가면 모두 되찾을 수 있어.", info.dropped))
                        .size(13.0).color(Color32::from_gray(200)));
                }
            });
            ui.add_space(20.0);
            if menu_button(ui, "❤", "다시 일어나기", "", true) {
                *cmd = UiCommand::Respawn;
            }
            ui.add_space(4.0);
            if menu_button(ui, "💾", "저장하고 타이틀로", "", false) {
                *cmd = UiCommand::SaveAndReturnTitle;
            }
        });
    });
}

pub(super) fn draw_toolbox(
    ctx: &egui::Context, ui_state: &mut UiState, tools: &BuildTools, hotbar: &HotbarState,
    blocks: &BlockRegistry, icons: &[egui::TextureHandle], cmd: &mut UiCommand,
) {
    if items::placeable_block(hotbar.selected_item()).is_some() && ui_state.build_block.is_none() {
        ui_state.build_block = items::placeable_block(hotbar.selected_item());
    }
    let material = ui_state.build_block.unwrap_or(crate::world::block::block_id::OAK_PLANKS);
    let name = items::definition(material, blocks).map_or("블록", |d| d.label);
    let mut act = |c: BuildCommand| *cmd = UiCommand::Build(c);
    let mut close = false;
    egui::Window::new("toolbox").title_bar(false).resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
        .show(ctx, |ui| {
            ui.set_width(700.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("📐 설계 도구").size(22.0).strong().color(GOLD));
                let state = if tools.busy() { format!("짓는 중… {}블록 남음", tools.remaining()) } else {
                    match tools.selection() {
                        Some((lo, hi)) => format!("선택 {}×{}×{}  ·  {}칸", hi.x - lo.x + 1, hi.y - lo.y + 1, hi.z - lo.z + 1, volume(lo, hi)),
                        None => "설계 봉으로 두 모서리를 찍으면 시작!".into(),
                    }
                };
                ui.label(RichText::new(state).color(Color32::from_rgb(150, 214, 246)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("닫기 (V)").clicked() { close = true; }
                    if ui.button("설계 봉 들기").clicked() { act(BuildCommand::GiveRod); close = true; }
                });
            });
            ui.small("설계 봉: 좌클릭 = 첫 모서리, 우클릭 = 반대쪽 모서리");
            ui.separator();
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                let head = |ui: &mut egui::Ui, t: &str| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(t).strong().color(GOLD));
                };
                let ready = tools.selection().is_some() && !tools.busy();
                let size = Vec2::new(60.0, 30.0);
                head(ui, "선택 영역에 짓기");
                ui.horizontal_wrapped(|ui| {
                    for fill in Fill::ALL {
                        if ui.add_enabled(ready, egui::Button::new(fill.label()).min_size(size)).clicked() {
                            act(BuildCommand::Fill(fill, material));
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(ready, egui::Button::new("재질 바꾸기")).on_hover_text("빈칸은 그대로 두고 블록 종류만 바꿔").clicked() {
                        act(BuildCommand::ReplaceAll(material));
                    }
                    if ui.add_enabled(ready, egui::Button::new("모두 지우기")).clicked() { act(BuildCommand::Erase); }
                    if ui.add_enabled(ready, egui::Button::new("선택 해제")).clicked() { act(BuildCommand::Deselect); }
                });
                head(ui, "복사와 붙여넣기");
                ui.horizontal(|ui| {
                    if ui.add_enabled(ready, egui::Button::new("📋 복사")).clicked() { act(BuildCommand::Copy); }
                    let n = tools.clipboard_len();
                    if ui.add_enabled(n > 0, egui::Button::new(format!("붙여넣기 ({n})"))).clicked() { act(BuildCommand::Paste); }
                    if ui.button(format!("↻ 돌리기 {}°", u32::from(tools.turns) * 90)).clicked() { act(BuildCommand::Rotate); }
                });
                head(ui, "건물 도장");
                ui.horizontal_wrapped(|ui| {
                    for stamp in Stamp::ALL {
                        if ui.add(egui::Button::new(stamp.label()).min_size(size)).clicked() { act(BuildCommand::Stamp(stamp)); }
                    }
                });
                head(ui, "대칭으로 짓기");
                ui.horizontal(|ui| {
                    if ui.selectable_label(tools.mirror_x, "동서 대칭").clicked() { act(BuildCommand::MirrorX); }
                    if ui.selectable_label(tools.mirror_z, "남북 대칭").clicked() { act(BuildCommand::MirrorZ); }
                    if ui.button("중심을 여기로").clicked() { act(BuildCommand::MirrorHere); }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(tools.undo_depth().0 > 0, egui::Button::new("↩ 되돌리기 (Ctrl+Z)")).clicked() { act(BuildCommand::Undo); }
                    if ui.add_enabled(tools.undo_depth().1 > 0, egui::Button::new("↪ 다시 하기 (Ctrl+Y)")).clicked() { act(BuildCommand::Redo); }
                });

                let ui = &mut cols[1];
                head(ui, &format!("재질 · {name}"));
                egui::ScrollArea::vertical().id_salt("materials").max_height(330.0).show(ui, |ui| {
                    egui::Grid::new("material_grid").spacing(Vec2::new(4.0, 4.0)).show(ui, |ui| {
                        for (i, def) in blocks.placeable_blocks().filter_map(|b| items::definition(b.id, blocks)).enumerate() {
                            let (rect, r) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
                            let on = def.id == material;
                            ui.painter().rect_filled(rect, 6.0, if on { Color32::from_rgb(92, 70, 32) } else if r.hovered() {
                                Color32::from_rgb(54, 62, 78)
                            } else { Color32::from_rgb(29, 35, 48) });
                            if on { ui.painter().rect_stroke(rect, 6.0, Stroke::new(2.0_f32, GOLD), egui::StrokeKind::Inside); }
                            paint_item_icon(ui.painter(), rect.shrink(3.0), def, icons);
                            if r.on_hover_text(def.label).clicked() { ui_state.build_block = Some(def.id); }
                            if i % 8 == 7 { ui.end_row(); }
                        }
                    });
                });
            });
        });
    if close && matches!(cmd, UiCommand::None) { *cmd = UiCommand::Resume; }
}
