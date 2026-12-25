//! Akıllı liste oluşturma ve düzenleme ekranı.

use eframe::egui::{self, pos2, vec2, Align2, Id, Rect, Ui};
use oxitune_core::{tr, trf, Rule, RuleField, RuleInput};

use super::draw::*;
use super::screens::{column, SIDE};
use super::{songs_text, Pick, Sheet};
use crate::app::App;

const WIDTH: f32 = 560.0;
const ROW: f32 = 50.0;
pub(super) const LIMITS: [usize; 5] = [0, 25, 50, 100, 250];

pub(super) fn limit_text(limit: usize) -> String {
    if limit == 0 {
        tr("No limit", "Sınırsız").to_string()
    } else {
        songs_text(limit)
    }
}

/// Basılı tutulunca hızlanarak ilerleyen artı / eksi düğmesi.
fn step_button(ui: &Ui, id: Id, center: egui::Pos2, plus: bool) -> bool {
    let rect = Rect::from_center_size(center, vec2(44.0, 32.0));
    let response = tap(ui, id, rect);
    ui.painter().rect_filled(rect, 8.0, if response.hovered() { alpha(WHITE, 40) } else { fill() });
    let bar = |size| ui.painter().rect_filled(Rect::from_center_size(center, size), 1.0, WHITE);
    bar(vec2(14.0, 2.0));
    if plus {
        bar(vec2(2.0, 14.0));
    }
    let now = ui.input(|i| i.time);
    if response.is_pointer_button_down_on() {
        ui.ctx().request_repaint();
        let held = now - ui.input(|i| i.pointer.press_start_time()).unwrap_or(now);
        let last: f64 = ui.data_mut(|d| d.get_temp(id)).unwrap_or(0.0);
        if held > 0.4 && now - last > 0.05 {
            ui.data_mut(|d| d.insert_temp(id, now));
            return true;
        }
        return false;
    }
    // Basılı tutup ilerlettikten sonra bırakmak bir adım daha saymasın.
    let last: f64 = ui.data_mut(|d| d.get_temp(id)).unwrap_or(-1.0);
    response.clicked() && now - last > 0.2
}

impl App {
    /// Taslağa uyan şarkı sayısı; taslak ya da kitaplık değişmedikçe yeniden hesaplanmaz.
    fn draft_count(&mut self) -> usize {
        let fresh = self.phone.draft_count.as_ref().is_some_and(|(rule, rev, _)| *rev == self.phone.rev && *rule == self.phone.draft);
        if !fresh {
            let count = self.rule_tracks(&self.phone.draft).len();
            self.phone.draft_count = Some((self.phone.draft.clone(), self.phone.rev, count));
        }
        self.phone.draft_count.as_ref().map_or(0, |c| c.2)
    }

    pub(super) fn rule_screen(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let width = (full.width() - 2.0 * SIDE).min(WIDTH);
        let (x0, x1) = ((full.center().x - width / 2.0).round(), (full.center().x + width / 2.0).round());
        let y = full.top() + 28.0;
        let title = if self.phone.draft.id.is_empty() { tr("New smart playlist", "Yeni akıllı liste") } else { tr("Edit rules", "Kuralları düzenle") };
        text(ui, pos2(full.center().x, y), Align2::CENTER_CENTER, title, 17.0, Weight::Semi, WHITE, width - 180.0);
        if link(ui, Id::new("rule-cancel"), pos2(x0, y), Align2::LEFT_CENTER, tr("Cancel", "Vazgeç"), 17.0, Weight::Regular, accent()) {
            self.phone.rule_slide.set(false, ui.ctx());
        }
        let ready = !self.phone.draft.name.trim().is_empty();
        let color = if ready { accent() } else { alpha(accent(), 89) };
        if link(ui, Id::new("rule-save"), pos2(x1, y), Align2::RIGHT_CENTER, tr("Save", "Kaydet"), 17.0, Weight::Semi, color) && ready {
            self.save_rule();
        }
        let body = Rect::from_min_max(pos2(full.left(), full.top() + 56.0), full.max);
        let mut body = ui.new_child(egui::UiBuilder::new().id_salt("rule-body").max_rect(body));
        column(&mut body, ("rule", self.phone.visit), WIDTH, |ui, x0, x1, top| {
            let width = x1 - x0;
            let mut y = top + 8.0;
            let cell = Rect::from_min_size(pos2(x0, y), vec2(width, ROW));
            ui.painter().rect_filled(cell, 12.0, elevated());
            let hint = tr("Playlist name", "Liste adı");
            field(ui, Id::new("rule-name"), cell.shrink2(vec2(16.0, 0.0)), &mut self.phone.draft.name, hint, tertiary(), false);
            y = cell.bottom() + 26.0;

            y = text(ui, pos2(x0 + 16.0, y), Align2::LEFT_TOP, tr("Rules", "Kurallar"), 13.0, Weight::Regular, secondary(), 300.0).bottom() + 8.0;
            let count = self.phone.draft.rules.len();
            let extra = |rule: &Rule| if rule.field.input() == RuleInput::None { 0.0 } else { 44.0 };
            let height: f32 = self.phone.draft.rules.iter().map(|r| ROW + extra(r)).sum::<f32>() + ROW + if count > 1 { 56.0 } else { 0.0 };
            ui.painter().rect_filled(Rect::from_min_size(pos2(x0, y), vec2(width, height)), 12.0, elevated());
            if count > 1 {
                let bar = Rect::from_min_size(pos2(x0 + 12.0, y + 11.0), vec2(width - 24.0, 34.0));
                ui.painter().rect_filled(bar, 9.0, fill());
                let half = vec2(bar.width() / 2.0, bar.height());
                for (i, label) in [tr("Match all", "Tümüne uyanlar"), tr("Match any", "Herhangi birine uyanlar")].into_iter().enumerate() {
                    let part = Rect::from_min_size(bar.min + vec2(half.x * i as f32, 0.0), half);
                    let response = tap(ui, Id::new(("rule-match", i)), part);
                    let on = self.phone.draft.match_all == (i == 0);
                    if on {
                        ui.painter().rect_filled(part.shrink(2.0), 7.0, TAB);
                    }
                    let weight = if on { Weight::Semi } else { Weight::Regular };
                    text(ui, part.center(), Align2::CENTER_CENTER, label, 14.0, weight, WHITE, half.x - 10.0);
                    if response.clicked() {
                        self.phone.draft.match_all = i == 0;
                    }
                }
                y += 56.0;
            }
            let mut remove = None;
            for i in 0..count {
                let rule = self.phone.draft.rules[i].clone();
                if i > 0 {
                    hairline(ui, x0 + 16.0, x1, y);
                }
                let row = Rect::from_min_size(pos2(x0, y), vec2(width - 48.0, ROW));
                if self.pick_row(ui, ("rule-field", i), row, rule.field.label(), "") {
                    self.open_sheet(Sheet::Pick(Pick::Field(i)));
                }
                let at = pos2(x1 - 26.0, row.center().y);
                if count > 1 && icon_button(ui, Id::new(("rule-remove", i)), at, 40.0, Icon::Close, 20.0, secondary(), tr("Remove rule", "Kuralı kaldır")) {
                    remove = Some(i);
                }
                y += ROW;
                let line = Rect::from_min_size(pos2(x0 + 16.0, y - 4.0), vec2(width - 32.0, 40.0));
                match rule.field.input() {
                    RuleInput::Text => {
                        ui.painter().rect_filled(line, 9.0, fill());
                        let hint = tr("Text to match", "Aranacak yazı");
                        let value = &mut self.phone.draft.rules[i].text;
                        field(ui, Id::new(("rule-text", i)), line.shrink2(vec2(12.0, 0.0)), value, hint, tertiary(), false);
                    }
                    RuleInput::Genre => {
                        let label = if rule.text.is_empty() { tr("Choose genre", "Tür seç") } else { &rule.text };
                        ui.painter().rect_filled(line, 9.0, fill());
                        if self.pick_row(ui, ("rule-genre", i), line, label, "") {
                            self.open_sheet(Sheet::Pick(Pick::Genre(i)));
                        }
                    }
                    RuleInput::Number => {
                        let label = rule.field.number_text(rule.number);
                        text(ui, pos2(line.left(), line.center().y), Align2::LEFT_CENTER, &label, 17.0, Weight::Regular, secondary(), 240.0);
                        let (low, high) = rule.field.number_range();
                        let number = &mut self.phone.draft.rules[i].number;
                        if step_button(ui, Id::new(("rule-less", i)), pos2(line.right() - 70.0, line.center().y), false) {
                            *number = number.saturating_sub(1).max(low);
                        }
                        if step_button(ui, Id::new(("rule-more", i)), pos2(line.right() - 22.0, line.center().y), true) {
                            *number = (*number + 1).min(high);
                        }
                    }
                    RuleInput::None => {}
                }
                y += extra(&rule);
            }
            if let Some(i) = remove {
                self.phone.draft.rules.remove(i);
            }
            hairline(ui, x0 + 16.0, x1, y);
            let row = Rect::from_min_size(pos2(x0, y), vec2(width, ROW));
            icon(ui, Icon::Plus, pos2(x0 + 27.0, row.center().y), 24.0, accent());
            text(ui, pos2(x0 + 46.0, row.center().y), Align2::LEFT_CENTER, tr("Add rule", "Kural ekle"), 17.0, Weight::Regular, accent(), 300.0);
            if tap(ui, Id::new("rule-add"), row).clicked() {
                self.phone.draft.rules.push(Rule::default());
            }
            y = row.bottom() + 26.0;

            ui.painter().rect_filled(Rect::from_min_size(pos2(x0, y), vec2(width, ROW * 2.0)), 12.0, elevated());
            let (order, limit) = (self.phone.draft.order.label(), limit_text(self.phone.draft.limit));
            for (i, (title, value, what)) in
                [(tr("Order", "Sıralama"), order, Pick::Order), (tr("Limit", "En fazla"), limit.as_str(), Pick::Limit)].into_iter().enumerate()
            {
                let row = Rect::from_min_size(pos2(x0, y), vec2(width, ROW));
                if self.pick_row(ui, ("rule-option", i), row, title, value) {
                    self.open_sheet(Sheet::Pick(what));
                }
                y += ROW;
                if i == 0 {
                    hairline(ui, x0 + 16.0, x1, y);
                }
            }
            let note = tr(
                "Smart playlists live on this PC and update as your library changes. Your other devices don't show them.",
                "Akıllı listeler bu bilgisayarda durur ve kitaplık değiştikçe kendiliğinden güncellenir. Öteki cihazlarında görünmez.",
            );
            let galley = ui.fonts(|f| f.layout(note.to_string(), font(12.5, Weight::Regular), secondary(), width - 32.0));
            let height = galley.size().y;
            ui.painter().galley(pos2(x0 + 16.0, y + 8.0), galley, secondary());
            y += height + 34.0;

            let row = Rect::from_min_size(pos2(x0, y), vec2(width, ROW));
            ui.painter().rect_filled(row, 12.0, elevated());
            let label = match self.draft_count() {
                1 => tr("1 song matches", "1 şarkı uyuyor").to_string(),
                n => trf!("{n} songs match", "{n} şarkı uyuyor"),
            };
            text(ui, pos2(x0 + 16.0, row.center().y), Align2::LEFT_CENTER, &label, 17.0, Weight::Regular, secondary(), width - 32.0);
            row.bottom() + 40.0
        });
    }

    /// Seçenek listesi açan satır; değer yoksa ok, adın hemen yanında durur.
    fn pick_row(&self, ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug, row: Rect, title: &str, value: &str) -> bool {
        let response = tap(ui, Id::new(id), row);
        if response.hovered() {
            ui.painter().rect_filled(row.shrink(3.0), 9.0, alpha(WHITE, 10));
        }
        let cy = row.center().y;
        let name = text(ui, pos2(row.left() + 16.0, cy), Align2::LEFT_CENTER, title, 17.0, Weight::Regular, WHITE, row.width() - 60.0);
        if value.is_empty() {
            icon(ui, Icon::UpDown, pos2(name.right() + 14.0, cy), 18.0, tertiary());
        } else {
            icon(ui, Icon::UpDown, pos2(row.right() - 21.0, cy), 18.0, tertiary());
            text(ui, pos2(row.right() - 36.0, cy), Align2::RIGHT_CENTER, value, 15.0, Weight::Regular, secondary(), row.right() - name.right() - 60.0);
        }
        response.clicked()
    }

    pub(super) fn set_rule_field(&mut self, index: usize, new: RuleField) {
        let Some(rule) = self.phone.draft.rules.get_mut(index) else { return };
        if new.input() != rule.field.input() {
            rule.text.clear();
        }
        rule.number = new.default_number();
        rule.field = new;
    }
}
