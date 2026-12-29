//! Screens about things the player carries: the bag with worn equipment and crafting,
//! storage boxes and the inscription table.

use super::ui::{glass_frame, paint_item_icon, AdventureUi, InventoryFilter, UiCommand, UiState};
use crate::game::items::{self, item, EquipSlot, ItemCategory, ItemDefinition, ItemId, ItemStack, Station, WorldMode, EQUIPMENT_AND_RESOURCES, RECIPES};
use crate::game::player::HotbarState;
use crate::world::block::{block_id, BlockRegistry};
use egui::{Align2, Color32, FontId, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

const GOLD: Color32 = Color32::from_rgb(252, 224, 152);
const DIM: Color32 = Color32::from_gray(165);

/// Blocks and icon textures every slot needs.
#[derive(Clone, Copy)]
pub(super) struct Art<'a> {
    pub blocks: &'a BlockRegistry,
    pub icons: &'a [egui::TextureHandle],
}

impl Art<'_> {
    fn def(&self, id: ItemId) -> Option<ItemDefinition> {
        if id == items::EMPTY { None } else { items::definition(id, self.blocks) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Bag,
    Bar(usize),
    Worn(EquipSlot),
    Storage,
    StorageBag,
}

#[derive(Clone, Copy)]
struct Drag {
    from: Place,
    item: ItemId,
    count: u16,
}

impl Drag {
    fn accepts(self, to: Place) -> bool {
        use Place::*;
        match (self.from, to) {
            (Bag | Bar(_) | StorageBag | Storage, Bar(_)) => self.from != to,
            (Bag | Bar(_), Worn(s)) => items::equip_slot(self.item) == Some(s),
            (Bar(_) | Worn(_), Bag) | (StorageBag | Bar(_), Storage) | (Storage, StorageBag) => true,
            _ => false,
        }
    }

    fn command(self, to: Place, hotbar: &mut HotbarState) -> UiCommand {
        use Place::*;
        if !self.accepts(to) { return UiCommand::None; }
        match (self.from, to) {
            (Bar(i), Bar(j)) => {
                hotbar.slots.swap(i, j);
                hotbar.select(j);
            }
            (Storage, Bar(i)) => return UiCommand::StorageTakeTo(self.item, i),
            (Bag | StorageBag, Bar(i)) => { hotbar.assign_slot(i, self.item); }
            (Bar(i), Bag) => { hotbar.assign_slot(i, items::EMPTY); }
            (_, Worn(_)) => return UiCommand::Equip(self.item),
            (Worn(s), Bag) => return UiCommand::Unequip(s),
            _ => {}
        }
        UiCommand::None
    }
}

fn drag_source(r: &Response, from: Place, item: ItemId, count: u16) {
    if item == items::EMPTY { return; }
    if r.hovered() { r.ctx.set_cursor_icon(egui::CursorIcon::Grab); }
    if r.drag_started_by(egui::PointerButton::Primary) {
        r.dnd_set_drag_payload(Drag { from, item, count });
    }
}

// Keep the source intact until a compatible target receives the button release.
fn drop_here(ui: &Ui, rect: Rect, to: Place) -> Option<Drag> {
    let drag = *egui::DragAndDrop::payload::<Drag>(ui.ctx())?;
    if !drag.accepts(to) { return None; }
    let over = ui.rect_contains_pointer(rect);
    let color = if over { Color32::from_rgb(104, 242, 195) } else { GOLD.gamma_multiply(0.65) };
    ui.painter().rect_stroke(rect, 7.0, Stroke::new(if over { 2.5_f32 } else { 1.2 }, color), StrokeKind::Inside);
    if over && ui.input(|i| i.pointer.primary_released()) {
        egui::DragAndDrop::clear_payload(ui.ctx());
        return Some(drag);
    }
    None
}

fn drag_preview(ctx: &egui::Context, art: Art<'_>) {
    let Some(drag) = egui::DragAndDrop::payload::<Drag>(ctx) else { return };
    let Some(def) = art.def(drag.item) else { return };
    let Some(pos) = ctx.pointer_interact_pos() else { return };
    // The preview itself is the pointer. Use the same egui coordinates as drop_here.
    ctx.set_cursor_icon(egui::CursorIcon::None);
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, "drag_item".into()));
    let rect = Rect::from_center_size(pos, Vec2::splat(42.0));
    p.rect_filled(rect, 7.0, Color32::from_black_alpha(188));
    paint_item_icon(&p, rect.shrink(3.0), def, art.icons);
    if drag.count > 1 {
        p.text(rect.right_bottom(), Align2::RIGHT_BOTTOM, drag.count, FontId::proportional(14.0), GOLD);
    }
}

/// A square slot holding `def`, with an optional count in the corner.
fn slot(ui: &mut Ui, size: f32, def: Option<ItemDefinition>, count: Option<u16>, lit: bool, art: Art<'_>) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
    paint_slot(ui, rect, &r, lit);
    if let Some(def) = def {
        paint_item_icon(ui.painter(), rect.shrink(size * 0.11), def, art.icons);
    }
    if let Some(count) = count {
        let at = rect.right_bottom() - Vec2::new(4.0, 2.0);
        ui.painter().text(at + Vec2::splat(1.0), Align2::RIGHT_BOTTOM, count, FontId::proportional(12.0), Color32::BLACK);
        ui.painter().text(at, Align2::RIGHT_BOTTOM, count, FontId::proportional(12.0), Color32::from_rgb(255, 236, 190));
    }
    r
}

fn paint_slot(ui: &Ui, rect: Rect, r: &Response, lit: bool) {
    let p = ui.painter();
    let fill = if lit { Color32::from_rgb(68, 55, 32) } else if r.hovered() { Color32::from_rgb(50, 59, 74) } else { Color32::from_rgb(26, 31, 43) };
    p.rect_filled(rect, 7.0, fill);
    // A darker top edge and a lighter bottom edge make the slot look sunken.
    p.line_segment([rect.left_top() + Vec2::new(6.0, 1.5), rect.right_top() + Vec2::new(-6.0, 1.5)], Stroke::new(2.0_f32, Color32::from_black_alpha(90)));
    p.rect_stroke(rect, 7.0, Stroke::new(if lit { 1.8_f32 } else { 1.0 }, if lit { Color32::GOLD } else { Color32::from_white_alpha(36) }), StrokeKind::Inside);
}

/// Name, numbers and hint of an item.
fn item_tip(ui: &mut Ui, def: &ItemDefinition, note: &str) {
    ui.set_max_width(250.0);
    ui.label(RichText::new(def.label).size(15.0).strong().color(GOLD));
    let armor = items::armor_protection(def.id);
    if armor > 0.0 {
        ui.label(RichText::new(format!("🛡 받는 피해 -{:.0}%", armor * 100.0)).color(Color32::from_rgb(170, 220, 236)));
    }
    let damage = items::attack_damage(def.id);
    if damage > 3.0 {
        ui.label(RichText::new(format!("⚔ 공격력 {damage}")).color(Color32::from_rgb(240, 160, 140)));
    }
    if let Some((hunger, health)) = items::food_value(def.id) {
        ui.label(RichText::new(format!("🍖 허기 +{hunger}  ❤ 체력 +{health}")).color(Color32::from_rgb(240, 200, 140)));
    }
    ui.label(def.hint);
    if !note.is_empty() {
        ui.label(RichText::new(note).small().color(DIM));
    }
}

fn header(ui: &mut Ui, title: &str, note: &str, cmd: &mut UiCommand) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(22.0).strong().color(GOLD));
        ui.label(RichText::new(note).color(DIM));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("× 닫기").clicked() { *cmd = UiCommand::Resume; }
        });
    });
}

pub(super) fn draw_inventory(
    ctx: &egui::Context, ui_state: &mut UiState, hotbar: &mut HotbarState, adventure: &AdventureUi<'_>, art: Art<'_>, cmd: &mut UiCommand,
) {
    let screen = ctx.screen_rect();
    let wide = screen.width() >= 900.0;
    egui::Window::new("inventory").title_bar(false).resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
        .show(ctx, |ui| {
            let items_width = 604.0_f32.min((screen.width() - 60.0).max(240.0));
            if wide {
                ui.set_width(items_width + 256.0);
                header(ui, "가방", adventure.mode.label(), cmd);
                ui.separator();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(236.0);
                        equipment(ui, hotbar, adventure, art, true, cmd);
                    });
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.set_width(items_width);
                        contents(ui, ui_state, hotbar, adventure, art, screen.height() - 330.0, cmd);
                    });
                });
            } else {
                ui.set_width(items_width);
                header(ui, "가방", adventure.mode.label(), cmd);
                ui.separator();
                equipment(ui, hotbar, adventure, art, false, cmd);
                ui.separator();
                contents(ui, ui_state, hotbar, adventure, art, screen.height() - 430.0, cmd);
            }
        });
    drag_preview(ctx, art);
}

fn equip_slot(ui: &mut Ui, slot_kind: EquipSlot, hotbar: &HotbarState, art: Art<'_>, cmd: &mut UiCommand) {
    let worn = art.def(hotbar.worn(slot_kind));
    let r = slot(ui, 50.0, worn, None, false, art);
    drag_source(&r, Place::Worn(slot_kind), hotbar.worn(slot_kind), 1);
    if let Some(drag) = drop_here(ui, r.rect, Place::Worn(slot_kind)) {
        *cmd = UiCommand::Equip(drag.item);
    }
    match worn {
        Some(def) => {
            if r.on_hover_ui(|ui| item_tip(ui, &def, "클릭하면 벗어서 가방에 넣어.")).clicked() {
                *cmd = UiCommand::Unequip(slot_kind);
            }
        }
        None => {
            ui.painter().text(r.rect.center(), Align2::CENTER_CENTER, slot_kind.label(), FontId::proportional(13.0), Color32::from_white_alpha(78));
            r.on_hover_text(match slot_kind {
                EquipSlot::Back => "등: 날개를 다는 자리",
                EquipSlot::Head => "머리: 투구를 쓰는 자리",
                EquipSlot::Chest => "몸통: 갑옷을 입는 자리",
                EquipSlot::Legs => "다리: 각반을 차는 자리",
                EquipSlot::Feet => "발: 장화를 신는 자리",
            });
        }
    }
}

/// The player with everything worn, and the pieces in the bag that could be worn.
fn equipment(ui: &mut Ui, hotbar: &HotbarState, adventure: &AdventureUi<'_>, art: Art<'_>, portrait: bool, cmd: &mut UiCommand) {
    ui.label(RichText::new("장비").size(16.0).strong().color(GOLD));
    if portrait {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            ui.vertical(|ui| {
                for s in [EquipSlot::Head, EquipSlot::Chest, EquipSlot::Legs, EquipSlot::Feet] {
                    equip_slot(ui, s, hotbar, art, cmd);
                }
            });
            let (rect, _) = ui.allocate_exact_size(Vec2::new(112.0, 218.0), Sense::hover());
            ui.painter().rect_filled(rect, 9.0, Color32::from_rgb(20, 26, 38));
            ui.painter().rect_stroke(rect, 9.0, Stroke::new(1.0_f32, Color32::from_white_alpha(28)), StrokeKind::Inside);
            paint_player(ui.painter(), rect.shrink(8.0), hotbar);
            ui.vertical(|ui| {
                equip_slot(ui, EquipSlot::Back, hotbar, art, cmd);
                ui.add_space(106.0);
                let held = hotbar.selected_item();
                let r = slot(ui, 50.0, art.def(held), None, true, art);
                r.on_hover_text("지금 손에 든 물건");
            });
        });
    } else {
        ui.horizontal(|ui| {
            for s in EquipSlot::ALL {
                equip_slot(ui, s, hotbar, art, cmd);
            }
        });
    }
    ui.add_space(4.0);
    let guard = adventure.guard;
    ui.horizontal(|ui| {
        ui.label(RichText::new("🛡").color(Color32::from_rgb(170, 220, 236)));
        ui.add(egui::ProgressBar::new(guard).desired_width(if portrait { 200.0 } else { 240.0 }).fill(Color32::from_rgb(74, 128, 156))
            .text(RichText::new(format!("받는 피해 -{:.0}%", guard * 100.0)).size(12.0).color(Color32::WHITE)));
    });
    let wings = if hotbar.can_glide() { "날개를 달았어. 떨어질 때 Space를 누르고 있으면 활공해." } else { "날개가 없어서 활공할 수 없어." };
    ui.label(RichText::new(wings).size(12.0).color(if hotbar.can_glide() { Color32::from_rgb(150, 214, 240) } else { DIM }));
    ui.add_space(4.0);
    ui.label(RichText::new("입을 수 있는 장비").size(13.0).strong().color(Color32::from_gray(215)));
    let wearable: Vec<_> = EQUIPMENT_AND_RESOURCES.into_iter()
        .filter(|d| items::equip_slot(d.id).is_some_and(|s| hotbar.worn(s) != d.id) && hotbar.can_use(adventure.mode, d.id))
        .collect();
    if wearable.is_empty() {
        ui.label(RichText::new("작업대에서 철 주괴나 금강석으로 갑옷을, 깃털과 양털로 날개를 만들 수 있어.").size(12.0).color(DIM));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(5.0);
        for def in wearable {
            let count = (!adventure.mode.creative()).then(|| hotbar.count(def.id)).filter(|&n| n > 1);
            let r = slot(ui, 42.0, Some(def), count, false, art);
            drag_source(&r, Place::Bag, def.id, count.unwrap_or(1));
            if r.on_hover_ui(|ui| item_tip(ui, &def, "클릭하면 바로 입어.")).clicked() {
                *cmd = UiCommand::Equip(def.id);
            }
        }
    });
}

/// A blocky front view of the player wearing what `hotbar` says.
fn paint_player(p: &egui::Painter, rect: Rect, hotbar: &HotbarState) {
    // One unit is a sixteenth of the head's double width; the figure is 34 units tall.
    let u = (rect.height() / 35.0).min(rect.width() / 24.0);
    let top = Pos2::new(rect.center().x, rect.center().y - 17.0 * u);
    let part = |x: f32, y: f32, w: f32, h: f32, c: [u8; 3]| {
        let r = Rect::from_min_size(top + Vec2::new(x * u, y * u), Vec2::new(w * u, h * u));
        p.rect_filled(r, 1.0, Color32::from_rgb(c[0], c[1], c[2]));
        // Light from the left: a bright edge and a shaded one.
        p.rect_filled(Rect::from_min_size(r.min, Vec2::new(u * 0.6, r.height())), 1.0, Color32::from_white_alpha(26));
        p.rect_filled(Rect::from_min_max(Pos2::new(r.right() - u * 0.9, r.top()), r.max), 1.0, Color32::from_black_alpha(46));
    };
    let metal = |slot: EquipSlot| match hotbar.worn(slot) {
        item::DIAMOND_HELMET | item::DIAMOND_ARMOR | item::DIAMOND_LEGGINGS | item::DIAMOND_BOOTS => Some(([84, 204, 214], [170, 244, 248])),
        items::EMPTY => None,
        _ => Some(([190, 190, 188], [230, 228, 224])),
    };
    p.add(egui::Shape::ellipse_filled(top + Vec2::new(0.0, 34.0 * u), Vec2::new(9.0 * u, 1.5 * u), Color32::from_black_alpha(110)));
    if hotbar.can_glide() {
        for (i, c) in [[236, 240, 244], [170, 218, 240], [126, 198, 232], [96, 178, 220]].into_iter().enumerate() {
            let i = i as f32;
            let (x, h) = (11.4 - i * 1.9, 13.0 + i * 2.4);
            part(x - 1.0, 9.0 - i * 0.4, 2.0, h, c);
            part(-x - 1.0, 9.0 - i * 0.4, 2.0, h, c);
        }
    }
    let (tunic, sleeve, skin, pants, boots) = ([92, 154, 152], [84, 142, 142], [228, 192, 170], [122, 116, 134], [142, 112, 84]);
    // Legs, boots, body, arms, head.
    for x in [-4.1, 0.1] {
        part(x, 20.0, 4.0, 11.0, pants);
        part(x, 30.0, 4.0, 4.0, boots);
        if let Some((c, trim)) = metal(EquipSlot::Legs) {
            part(x - 0.2, 20.0, 4.4, 8.6, c);
            part(x + 0.6, 24.0, 2.8, 1.6, trim);
        }
        if let Some((c, trim)) = metal(EquipSlot::Feet) {
            part(x - 0.3, 29.4, 4.6, 4.6, c);
            part(x - 0.3, 29.0, 4.6, 1.0, trim);
        }
    }
    for x in [-8.2, 4.2] {
        part(x, 9.0, 4.0, 11.0, sleeve);
        part(x, 18.6, 4.0, 2.4, skin);
    }
    part(-4.1, 9.0, 8.2, 11.4, tunic);
    part(-4.1, 18.4, 8.2, 1.6, [212, 176, 92]);
    if let Some((c, trim)) = metal(EquipSlot::Chest) {
        part(-4.4, 8.8, 8.8, 9.6, c);
        part(-8.6, 8.6, 4.4, 4.4, c);
        part(4.2, 8.6, 4.4, 4.4, c);
        part(-2.6, 11.0, 5.2, 1.2, trim);
        part(-0.6, 11.0, 1.2, 6.2, trim);
    }
    part(-4.4, 0.0, 8.8, 8.8, skin);
    part(-4.4, -0.3, 8.8, 2.8, [140, 106, 78]);
    part(-4.4, 2.0, 1.4, 3.4, [140, 106, 78]);
    part(3.0, 2.0, 1.4, 3.4, [140, 106, 78]);
    for x in [-2.6, 1.2] {
        part(x, 4.2, 1.4, 1.5, [58, 66, 92]);
    }
    part(-1.2, 6.8, 2.4, 0.7, [186, 128, 112]);
    if let Some((c, trim)) = metal(EquipSlot::Head) {
        part(-4.8, -0.8, 9.6, 3.6, c);
        part(-4.8, 2.6, 1.8, 5.0, c);
        part(3.0, 2.6, 1.8, 5.0, c);
        part(-4.8, 2.4, 9.6, 0.9, trim);
        part(-0.6, 3.0, 1.2, 2.6, trim);
    }
}

/// Item and recipe lists beside the equipment.
fn contents(ui: &mut Ui, ui_state: &mut UiState, hotbar: &mut HotbarState, adventure: &AdventureUi<'_>, art: Art<'_>, room: f32, cmd: &mut UiCommand) {
    let creative = adventure.mode.creative();
    let crafting = !creative && ui_state.show_recipes;
    ui.horizontal_wrapped(|ui| {
        if !creative {
            ui.selectable_value(&mut ui_state.show_recipes, false, RichText::new("물건").size(15.0));
            ui.selectable_value(&mut ui_state.show_recipes, true, RichText::new("🔨 제작").size(15.0));
            ui.separator();
        }
        for (filter, label) in [(InventoryFilter::All, "전체"), (InventoryFilter::Building, "건축"),
            (InventoryFilter::Nature, "자연"), (InventoryFilter::Decoration, "꾸미기"),
            (InventoryFilter::Tools, "도구"), (InventoryFilter::Resources, "재료")]
        {
            ui.selectable_value(&mut ui_state.inv_filter, filter, label);
        }
        ui.add(egui::TextEdit::singleline(&mut ui_state.inv_search).desired_width(104.0).hint_text("이름으로 검색"));
        if !ui_state.inv_search.is_empty() && ui.small_button("×").on_hover_text("검색어 지우기").clicked() {
            ui_state.inv_search.clear();
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for i in 0..hotbar.slots.len() {
            let id = hotbar.slots[i];
            let count = (!creative && id != items::EMPTY).then(|| hotbar.count(id));
            let r = slot(ui, 42.0, art.def(id), count, hotbar.selected == i, art);
            ui.painter().text(r.rect.left_top() + Vec2::new(4.0, 1.0), Align2::LEFT_TOP, i + 1, FontId::proportional(10.0), Color32::from_white_alpha(170));
            drag_source(&r, Place::Bar(i), id, count.unwrap_or(1));
            if let Some(drag) = drop_here(ui, r.rect, Place::Bar(i)) {
                *cmd = drag.command(Place::Bar(i), hotbar);
            }
            let r = r.on_hover_text(format!("{}번 칸: {}\n왼쪽 클릭: 고르기 · 오른쪽 클릭: 비우기", i + 1, art.def(id).map_or("빈손", |d| d.label)));
            if r.clicked() {
                hotbar.select(i);
            } else if r.secondary_clicked() {
                hotbar.assign_slot(i, items::EMPTY);
            }
        }
        ui.add_space(4.0);
        let hint = match egui::DragAndDrop::payload::<Drag>(ui.ctx()).as_deref().map(|d| d.from) {
            Some(Place::Bar(_)) => "목록에 놓으면\n핫바에서만 빼.",
            Some(Place::Worn(_)) => "목록에 놓으면\n장비를 벗어.",
            _ => "끌어서 놓기 · 칸끼리 교환\n물건 위에서 1~9로 등록",
        };
        ui.label(RichText::new(hint).size(12.0).color(DIM));
    });
    ui.separator();
    let query = ui_state.inv_search.trim().to_lowercase();
    let filter = ui_state.inv_filter;
    let wanted = |def: &ItemDefinition| {
        let category = match filter {
            InventoryFilter::All => true,
            InventoryFilter::Building => def.category == ItemCategory::Building,
            InventoryFilter::Nature => def.category == ItemCategory::Nature,
            InventoryFilter::Decoration => def.category == ItemCategory::Decoration,
            InventoryFilter::Tools => def.category == ItemCategory::Tool,
            InventoryFilter::Resources => def.category == ItemCategory::Resource,
        };
        category && (query.is_empty() || def.label.contains(&query) || def.name.contains(&query))
    };
    let room = room.clamp(150.0, 420.0);
    if crafting {
        let area = ui.vertical(|ui| recipes(ui, hotbar, adventure, art, room, &wanted, cmd));
        if let Some(drag) = drop_here(ui, area.response.rect, Place::Bag) {
            *cmd = drag.command(Place::Bag, hotbar);
        }
        return;
    }
    let mut list: Vec<_> = if creative {
        art.blocks.placeable_blocks().filter_map(|def| items::definition(def.id, art.blocks)).chain(EQUIPMENT_AND_RESOURCES).collect()
    } else {
        hotbar.contents().iter().filter_map(|stack| art.def(stack.item)).collect()
    };
    if !creative {
        list.sort_by_key(|def| def.id);
    }
    list.retain(|d| wanted(d));
    if list.is_empty() {
        ui.label(if hotbar.contents().is_empty() && !creative && query.is_empty() {
            "빈 가방이야. 나무를 길게 눌러 부순 뒤 가까이 가서 통나무를 주워."
        } else { "조건에 맞는 물건이 없어." });
    }
    let columns = ((ui.available_width() + 6.0) / 87.0).floor().clamp(2.0, 7.0) as usize;
    let area = egui::ScrollArea::vertical().id_salt("bag_items").max_height(room).auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("unified_item_grid").spacing(Vec2::new(6.0, 6.0)).show(ui, |ui| {
            for (index, def) in list.into_iter().enumerate() {
                let r = item_tile(ui, def, adventure.mode, hotbar, art);
                drag_source(&r, Place::Bag, def.id, if creative { 1 } else { hotbar.count(def.id) });
                if let Some(i) = hovered_number(ui, &r) {
                    hotbar.assign_slot(i, def.id);
                }
                let wearable = items::equip_slot(def.id).is_some();
                let r = r.on_hover_ui(|ui| item_tip(ui, &def, if wearable { "왼쪽 클릭: 핫바에 놓기 · 오른쪽 클릭: 바로 입기" } else { "클릭하면 고른 핫바 칸에 놓아." }));
                if r.clicked() {
                    hotbar.assign(def.id);
                } else if wearable && r.secondary_clicked() {
                    *cmd = UiCommand::Equip(def.id);
                }
                if (index + 1) % columns == 0 { ui.end_row(); }
            }
        });
    });
    if let Some(drag) = drop_here(ui, area.inner_rect, Place::Bag) {
        *cmd = drag.command(Place::Bag, hotbar);
    }
}

fn item_tile(ui: &mut Ui, def: ItemDefinition, mode: WorldMode, hotbar: &HotbarState, art: Art<'_>) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(81.0, 70.0), Sense::click_and_drag());
    paint_slot(ui, rect, &r, hotbar.selected_item() == def.id);
    let p = ui.painter();
    paint_item_icon(p, Rect::from_center_size(rect.center_top() + Vec2::new(0.0, 26.0), Vec2::splat(40.0)), def, art.icons);
    // Long names shrink to stay inside the tile.
    let mut name = p.layout_no_wrap(def.label.to_string(), FontId::proportional(11.0), Color32::from_rgb(238, 242, 248));
    if name.size().x > 76.0 {
        name = p.layout_no_wrap(def.label.to_string(), FontId::proportional((11.0 * 76.0 / name.size().x).max(8.0)), Color32::from_rgb(238, 242, 248));
    }
    p.galley(rect.center_bottom() - Vec2::new(name.size().x * 0.5, 12.0 + name.size().y * 0.5), name, Color32::WHITE);
    if !mode.creative() {
        p.text(rect.right_top() + Vec2::new(-5.0, 3.0), Align2::RIGHT_TOP, hotbar.count(def.id), FontId::proportional(12.0), Color32::from_rgb(255, 224, 156));
    }
    r
}

/// Recipe cards: what comes out, where it is made and what it takes.
fn recipes(
    ui: &mut Ui, hotbar: &HotbarState, adventure: &AdventureUi<'_>, art: Art<'_>, room: f32,
    wanted: &dyn Fn(&ItemDefinition) -> bool, cmd: &mut UiCommand,
) {
    let stations = adventure.stations;
    ui.horizontal_wrapped(|ui| {
        for (station, near) in [(Station::Workbench, stations.workbench), (Station::Kiln, stations.kiln), (Station::Cauldron, stations.cauldron)] {
            let color = if near { Color32::from_rgb(140, 214, 150) } else { Color32::from_gray(150) };
            ui.label(RichText::new(format!("{} {}", if near { "●" } else { "○" }, station.label())).color(color));
        }
        ui.label(RichText::new("근처 4칸 안에 있으면 쓸 수 있어.").size(12.0).color(DIM));
    });
    let mut list: Vec<_> = RECIPES.iter().enumerate()
        .filter(|(_, r)| r.result.item != block_id::OAK_PLANKS || r.inputs[0].0 == block_id::LOG || hotbar.count(r.inputs[0].0) > 0)
        .filter_map(|(index, r)| {
            let def = art.def(r.result.item).filter(|d| wanted(d))?;
            let enough = hotbar.can_exchange(r.inputs, r.result);
            Some((index, r, def, enough && stations.has(r.station), enough))
        })
        .collect();
    list.sort_by_key(|&(_, r, _, ready, enough)| (!ready, !enough, !stations.has(r.station)));
    if list.is_empty() {
        ui.label("조건에 맞는 제작법이 없어.");
    }
    let two = ui.available_width() > 560.0;
    let width = if two { (ui.available_width() - 18.0) * 0.5 } else { ui.available_width() - 12.0 };
    egui::ScrollArea::vertical().id_salt("recipes").max_height(room - 24.0).min_scrolled_height(room - 24.0).show(ui, |ui| {
        egui::Grid::new("recipe_cards").spacing(Vec2::new(6.0, 6.0)).show(ui, |ui| {
            for (n, &(index, recipe, def, ready, _)) in list.iter().enumerate() {
                let (rect, r) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::click());
                if ui.is_rect_visible(rect) {
                    paint_recipe(ui, rect, &r, recipe, def, ready, hotbar, stations.has(recipe.station), art);
                }
                let note = if ready { "클릭하면 만들어." } else if stations.has(recipe.station) { "재료가 모자라." } else { "필요한 작업 시설이 근처에 없어." };
                let r = r.on_hover_ui(|ui| {
                    item_tip(ui, &def, note);
                    for &(id, need) in recipe.inputs {
                        if let Some(d) = art.def(id) {
                            let have = hotbar.count(id);
                            ui.label(RichText::new(format!("{} {have}/{need}", d.label)).size(12.0)
                                .color(if have >= need { Color32::from_rgb(160, 220, 160) } else { Color32::from_rgb(236, 130, 116) }));
                        }
                    }
                });
                if ready && r.clicked() {
                    *cmd = UiCommand::Craft(index);
                }
                if !two || n % 2 == 1 { ui.end_row(); }
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn paint_recipe(ui: &Ui, rect: Rect, r: &Response, recipe: &items::Recipe, def: ItemDefinition, ready: bool, hotbar: &HotbarState, near: bool, art: Art<'_>) {
    let p = ui.painter();
    p.rect_filled(rect, 8.0, if ready && r.hovered() { Color32::from_rgb(70, 60, 38) } else if ready { Color32::from_rgb(38, 42, 50) } else { Color32::from_rgb(22, 26, 36) });
    p.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, if ready { Color32::from_rgb(214, 168, 86) } else { Color32::from_white_alpha(24) }), StrokeKind::Inside);
    let icon = Rect::from_center_size(rect.left_center() + Vec2::new(28.0, 0.0), Vec2::splat(40.0));
    paint_item_icon(p, icon, def, art.icons);
    if recipe.result.count > 1 {
        p.text(icon.right_bottom() + Vec2::new(3.0, 3.0), Align2::RIGHT_BOTTOM, format!("×{}", recipe.result.count), FontId::proportional(12.0), Color32::from_rgb(255, 236, 190));
    }
    let ink = if ready { Color32::WHITE } else { Color32::from_gray(170) };
    p.text(rect.left_top() + Vec2::new(56.0, 15.0), Align2::LEFT_CENTER, def.label, FontId::proportional(14.0), ink);
    if recipe.station != Station::Hand {
        p.text(rect.right_top() + Vec2::new(-9.0, 15.0), Align2::RIGHT_CENTER, recipe.station.label(), FontId::proportional(11.0),
            if near { Color32::from_rgb(150, 214, 156) } else { Color32::from_rgb(226, 128, 116) });
    }
    let mut x = rect.left() + 56.0;
    for &(id, need) in recipe.inputs {
        let Some(input) = art.def(id) else { continue };
        let at = Rect::from_min_size(Pos2::new(x, rect.top() + 28.0), Vec2::splat(23.0));
        paint_item_icon(p, at, input, art.icons);
        let have = hotbar.count(id);
        let w = p.text(at.right_center() + Vec2::new(2.0, 1.0), Align2::LEFT_CENTER, format!("{}/{need}", have.min(999)), FontId::proportional(12.0),
            if have >= need { Color32::from_rgb(170, 224, 170) } else { Color32::from_rgb(230, 134, 120) }).width();
        x = at.right() + w + 10.0;
    }
}

/// A storage box or treasure chest beside the player's bag and hotbar.
pub(super) fn draw_storage(
    ctx: &egui::Context, chest: &crate::game::alchemy::StorageBox, treasure: bool, hotbar: &mut HotbarState, art: Art<'_>, cmd: &mut UiCommand,
) {
    let types = crate::game::alchemy::STORAGE_TYPES;
    let key = |key| !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(key));
    let matching = chest.items.iter().any(|s| hotbar.count(s.item) > 0);
    if key(egui::Key::R) && !chest.items.is_empty() {
        *cmd = UiCommand::StorageTakeAll;
    } else if key(egui::Key::G) && matching {
        *cmd = UiCommand::StorageStoreMatching;
    }
    egui::Window::new("storage_box").title_bar(false).resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
        .show(ctx, |ui| {
            // Nine slots a row, like the hotbar.
            let size = ((ctx.screen_rect().width() - 90.0) / 9.0 - 5.0).clamp(28.0, 52.0);
            ui.set_width((size + 5.0) * 9.0 + 14.0);
            ui.spacing_mut().item_spacing = Vec2::splat(5.0);
            header(ui, if treasure { "🗝 보물 상자" } else { "📦 보관함" }, &format!("{}/{} 종류", chest.items.len(), types), cmd);
            ui.label(RichText::new("클릭하면 전부 · Shift+클릭 절반 · 우클릭 하나 · 끌어서 옮기기").size(12.0).color(DIM));
            ui.separator();
            let screen = ctx.screen_rect().height();
            let grid = |ui: &mut Ui, id: &str, stacks: &[ItemStack], slots: usize, store: bool, hotbar: &mut HotbarState, cmd: &mut UiCommand| {
                let height = ((screen - 430.0) * 0.5).clamp(size + 6.0, (size + 5.0) * 3.0);
                let side = if store { Place::StorageBag } else { Place::Storage };
                let area = egui::ScrollArea::vertical().id_salt(id).max_height(height).show(ui, |ui| {
                    egui::Grid::new(id).spacing(Vec2::splat(5.0)).show(ui, |ui| {
                        for i in 0..slots.max(stacks.len().div_ceil(9) * 9) {
                            let stack = stacks.get(i).copied();
                            let def = stack.and_then(|s| art.def(s.item));
                            let r = slot(ui, size, def, stack.map(|s| s.count), false, art);
                            if let (Some(def), Some(s)) = (def, stack) {
                                let amount = if ui.input(|i| i.modifiers.shift) { s.count.div_ceil(2) } else { s.count };
                                drag_source(&r, side, s.item, amount);
                                if let Some(slot) = hovered_number(ui, &r) {
                                    if store { hotbar.assign_slot(slot, s.item); } else { *cmd = UiCommand::StorageTakeTo(s.item, slot); }
                                }
                                let r = r.on_hover_ui(|ui| item_tip(ui, &def, if store { "클릭: 상자에 넣기 · 1~9: 핫바에 놓기" } else { "클릭: 가방으로 · 1~9: 핫바로 바로 가져오기" }));
                                let count = if r.clicked() { amount } else if r.secondary_clicked() { 1 } else { 0 };
                                if count > 0 {
                                    *cmd = if store { UiCommand::StorageStore(s.item, count) } else { UiCommand::StorageTake(s.item, count) };
                                }
                            }
                            if (i + 1) % 9 == 0 { ui.end_row(); }
                        }
                    });
                });
                if let Some(drag) = drop_here(ui, area.inner_rect, side) {
                    *cmd = if store { UiCommand::StorageTake(drag.item, drag.count) }
                        else { UiCommand::StorageStore(drag.item, drag.count) };
                }
            };
            let title = |ui: &mut Ui, text: &str, button: &str, tip: &str, ready: bool| {
                let mut hit = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(text).strong().color(GOLD));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        hit = ui.add_enabled(ready, egui::Button::new(button)).on_hover_text(tip).clicked();
                    });
                });
                hit
            };
            if title(ui, if treasure { "상자 안" } else { "보관함 안" }, "모두 가져가기 (R)", "가방에 들어가는 만큼 전부 가져와.", !chest.items.is_empty()) {
                *cmd = UiCommand::StorageTakeAll;
            }
            grid(ui, "storage_inside", &chest.items, types, false, hotbar, cmd);
            ui.add_space(4.0);
            if title(ui, "내 가방", "같은 물건 넣기 (G)", "상자에 이미 있는 종류만 가방에서 옮겨 담아.", matching) {
                *cmd = UiCommand::StorageStoreMatching;
            }
            let bag = hotbar.contents().to_vec();
            grid(ui, "storage_bag", &bag, 18, true, hotbar, cmd);
            ui.add_space(4.0);
            ui.label(RichText::new("핫바").strong().color(GOLD));
            ui.horizontal(|ui| {
                for i in 0..hotbar.slots.len() {
                    let id = hotbar.slots[i];
                    let count = hotbar.count(id);
                    let r = slot(ui, size, art.def(id), (count > 0).then_some(count), i == hotbar.selected, art);
                    ui.painter().text(r.rect.left_top() + Vec2::new(4.0, 1.0), Align2::LEFT_TOP, i + 1, FontId::proportional(10.0), Color32::from_white_alpha(170));
                    drag_source(&r, Place::Bar(i), id, count.max(1));
                    if let Some(drag) = drop_here(ui, r.rect, Place::Bar(i)) {
                        *cmd = drag.command(Place::Bar(i), hotbar);
                    }
                    let r = match art.def(id) {
                        Some(def) => r.on_hover_ui(|ui| item_tip(ui, &def, "클릭하면 이 칸을 골라. 상자로 끌면 넣어.")),
                        None => r,
                    };
                    if r.clicked() { hotbar.select(i); }
                }
            });
        });
    drag_preview(ctx, art);
}

/// Hotbar slot whose number key was pressed over `r`.
fn hovered_number(ui: &Ui, r: &Response) -> Option<usize> {
    use egui::Key::*;
    if !r.hovered() || ui.ctx().wants_keyboard_input() { return None; }
    ui.input(|input| [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9].iter().position(|&key| input.key_pressed(key)))
}

pub(super) fn draw_inscription(ctx: &egui::Context, adventure: &AdventureUi<'_>, hotbar: &mut HotbarState, art: Art<'_>, cmd: &mut UiCommand) {
    use crate::game::alchemy::{level_of, max_rank_for_shelves, Rune, MAX_RANK};
    egui::Window::new("inscription_table").title_bar(false).resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO).frame(glass_frame())
        .show(ctx, |ui| {
            ui.set_width(580.0_f32.min(ctx.screen_rect().width() - 60.0));
            let (level, _) = level_of(adventure.homestead.experience);
            let limit = max_rank_for_shelves(adventure.shelves);
            let creative = adventure.mode.creative();
            header(ui, "📜 각인대", &format!("레벨 {level} · 어스름 조각 {}개", hotbar.count(item::DUSK_SHARD)), cmd);
            ui.label(RichText::new(format!("주변 서가 {}개 · 지금은 {limit}단계까지. 2칸 안에 4개면 2단계, 8개면 3단계야.", adventure.shelves)).size(12.0).color(DIM));
            ui.separator();
            ui.label(RichText::new("새길 도구 고르기").strong().color(GOLD));
            // Everything in the bag (or on the hotbar in creative) that takes a rune.
            let takes_rune = |id: ItemId| Rune::ALL.into_iter().any(|r| r.fits(id));
            let mut tools: Vec<ItemId> = hotbar.contents().iter().map(|s| s.item).chain(hotbar.slots)
                .filter(|&id| takes_rune(id) && hotbar.can_use(adventure.mode, id)).collect();
            tools.sort_unstable();
            tools.dedup();
            let held = hotbar.selected_item();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(5.0);
                for id in tools {
                    let Some(def) = art.def(id) else { continue };
                    if slot(ui, 48.0, Some(def), None, id == held, art).on_hover_ui(|ui| item_tip(ui, &def, "")).clicked() {
                        hotbar.pick(id);
                    }
                }
            });
            ui.add_space(6.0);
            let runes: Vec<_> = Rune::ALL.into_iter().enumerate().filter(|(_, r)| r.fits(held)).collect();
            if runes.is_empty() {
                ui.label(RichText::new("곡괭이·검·활·몸통 갑옷·낚싯대에 룬을 새길 수 있어. 입은 갑옷은 벗어서 골라 줘.").color(DIM));
            }
            for (index, rune) in runes {
                let rank = adventure.homestead.rune_rank(held, rune);
                let next = rank + 1;
                let (levels, shards) = Rune::cost(next);
                let affordable = creative || (level >= levels && hotbar.count(item::DUSK_SHARD) >= shards);
                let ready = next <= MAX_RANK && next <= limit && affordable;
                egui::Frame::new().fill(Color32::from_rgb(28, 26, 44)).corner_radius(8.0).inner_margin(10.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let stars: String = (1..=MAX_RANK).map(|i| if i <= rank { '★' } else { '☆' }).collect();
                            ui.label(RichText::new(format!("{} {stars}", rune.label())).size(16.0).strong().color(Color32::from_rgb(216, 196, 255)));
                            ui.label(RichText::new(rune.describe()).size(12.0).color(Color32::from_gray(200)));
                            if !creative && next <= MAX_RANK {
                                let why = if next > limit { "서가가 더 필요해".to_string() } else { format!("레벨 {levels}, 어스름 조각 {shards}개를 써") };
                                ui.label(RichText::new(why).size(12.0).color(if ready { Color32::from_rgb(160, 220, 160) } else { Color32::from_rgb(230, 134, 120) }));
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let text = if next > MAX_RANK { "완성".to_string() } else { format!("{next}단계 새기기") };
                            if ui.add_enabled(ready, egui::Button::new(text).min_size(Vec2::new(110.0, 34.0))).clicked() {
                                *cmd = UiCommand::Inscribe(index);
                            }
                        });
                    });
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragged_icon_tracks_pointer_center_and_releases_cursor() {
        use egui::{CursorIcon, Event, RawInput, Shape};
        let ctx = egui::Context::default();
        let blocks = BlockRegistry::new();
        let art = Art { blocks: &blocks, icons: &[] };
        let draw = |pos| ctx.run(RawInput {
            events: vec![Event::PointerMoved(pos)], ..Default::default()
        }, |ctx| drag_preview(ctx, art));

        for from in [Place::Bag, Place::Bar(0), Place::Storage, Place::StorageBag] {
            egui::DragAndDrop::set_payload(&ctx, Drag { from, item: block_id::STONE, count: 1 });
            for pos in [Pos2::new(80.5, 90.25), Pos2::new(300.0, 200.0)] {
                let output = draw(pos);
                assert_eq!(output.platform_output.cursor_icon, CursorIcon::None);
                // Without textures the icon and its backing are both painted as rectangles.
                let centers: Vec<_> = output.shapes.iter().filter_map(|s| match &s.shape {
                    Shape::Rect(r) => Some(r.rect.center()),
                    _ => None,
                }).collect();
                assert_eq!(centers, [pos, pos]);
            }
            egui::DragAndDrop::clear_payload(&ctx);
            assert_eq!(draw(Pos2::ZERO).platform_output.cursor_icon, CursorIcon::Default);
        }
    }

    #[test]
    fn drag_from_scrolling_grid_to_bar_only_applies_on_release() {
        use egui::{Event, PointerButton, RawInput};
        let ctx = egui::Context::default();
        let blocks = BlockRegistry::new();
        let art = Art { blocks: &blocks, icons: &[] };
        let mut inv = HotbarState::empty();
        let mut frame = |events| {
            let mut centers = [Pos2::ZERO; 2];
            let _ = ctx.run(RawInput { events, ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let target = slot(ui, 42.0, art.def(inv.slots[0]), None, false, art);
                    centers[0] = target.rect.center();
                    if let Some(drag) = drop_here(ui, target.rect, Place::Bar(0)) {
                        drag.command(Place::Bar(0), &mut inv);
                    }
                    egui::ScrollArea::vertical().max_height(90.0).show(ui, |ui| {
                        let tile = item_tile(ui, art.def(block_id::STONE).unwrap(), WorldMode::Creative, &inv, art);
                        centers[1] = tile.rect.center();
                        drag_source(&tile, Place::Bag, block_id::STONE, 1);
                        ui.add_space(300.0);
                    });
                });
                drag_preview(ctx, art);
            });
            (centers, inv.slots[0])
        };
        let ([to, from], _) = frame(vec![]);
        let button = |pos, pressed| Event::PointerButton {
            pos, button: PointerButton::Primary, pressed, modifiers: Default::default(),
        };
        frame(vec![Event::PointerMoved(from), button(from, true)]);
        frame(vec![Event::PointerMoved(from - Vec2::new(0.0, 16.0))]);
        assert_eq!(frame(vec![Event::PointerMoved(to)]).1, items::EMPTY);
        assert_eq!(frame(vec![button(to, false)]).1, block_id::STONE);
        assert!(!egui::DragAndDrop::has_any_payload(&ctx));
    }

    #[test]
    fn dropping_shortcuts_does_not_move_stock() {
        let mut inv = HotbarState::empty();
        inv.add(ItemStack::new(block_id::STONE, 12));
        inv.assign_slot(1, block_id::STONE);
        let wings = Drag { from: Place::Bag, item: item::GLIDER, count: 1 };
        wings.command(Place::Bar(3), &mut inv);
        let bar = Drag { from: Place::Bar(3), ..wings };
        bar.command(Place::Bar(1), &mut inv);
        assert_eq!(inv.selected_item(), item::GLIDER);
        assert_eq!(inv.slots[3], block_id::STONE);
        assert!(matches!(bar.command(Place::Worn(EquipSlot::Head), &mut inv), UiCommand::None));
        assert!(matches!(wings.command(Place::Worn(EquipSlot::Back), &mut inv), UiCommand::Equip(item::GLIDER)));
        Drag { item: block_id::STONE, ..bar }.command(Place::Bag, &mut inv);
        assert_eq!(inv.slots[3], items::EMPTY);
        assert_eq!(inv.count(block_id::STONE), 12);
        let chest = Drag { from: Place::Storage, ..wings };
        assert!(chest.accepts(Place::StorageBag));
        assert!(!chest.accepts(Place::Storage));
        // Straight from a chest to a hotbar slot, and from the hotbar into the chest.
        assert!(matches!(chest.command(Place::Bar(0), &mut inv), UiCommand::StorageTakeTo(item::GLIDER, 0)));
        assert!(bar.accepts(Place::Storage));
    }
}
