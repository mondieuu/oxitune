//! Ana ekranın parçaları: sekme düğmeleri, Ana Sayfa rafları, çalma listeleri,
//! arama sonuçları ve klasörün içi.

use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Sense, Ui, UiBuilder};
use oxitune_core::{tr, SmartKind};

use super::collections::lists_text;
use super::draw::*;
use super::screens::{column, nav_back, visible, HOME_W};
use super::{Card, NameFor, Sheet, Sort, Tab, View};
use crate::app::App;

const CARD_MIN: f32 = 148.0;
const CARD_GAP: f32 = 16.0;
const CARD_CAPTION: f32 = 8.0 + 20.0 + 18.0 + 22.0;
const SHELF_CARD: f32 = 140.0;
const SHELF_GAP: f32 = 14.0;
/// Bölümler arasındaki boşluk.
const SECTION: f32 = 26.0;

/// Karta ne yapıldığı.
enum Tapped {
    Open(View),
    Menu(View),
    Play(View),
}

/// Yana kaydırılan şeridin durumu.
struct Strip {
    ui: Ui,
    /// İçeriğin sola kaydığı miktar.
    offset: f32,
    id: Id,
    max: f32,
}

/// Yana kaydırılan bir şerit açar: farenin yatay tekerleği, sürükleme ve
/// kenarlardaki oklarla ilerler.
fn strip(ui: &mut Ui, id: Id, rect: Rect, content: f32) -> Strip {
    let max = (content - rect.width()).max(0.0);
    let mut target: f32 = ui.data_mut(|d| d.get_temp(id)).unwrap_or(0.0);
    if max > 0.0 {
        target -= ui.interact(rect, id, Sense::drag()).drag_delta().x;
        if ui.rect_contains_pointer(rect) {
            target -= ui.input(|i| i.smooth_scroll_delta.x);
        }
    }
    target = target.clamp(0.0, max);
    ui.data_mut(|d| d.insert_temp(id, target));
    let offset = ui.ctx().animate_value_with_time(id.with("at"), target, 0.22);
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    Strip { ui: child, offset, id, max }
}

impl Strip {
    /// Üzerine gelince kenarlarda beliren oklar.
    fn arrows(&self, rect: Rect, middle: f32) {
        let ui = &self.ui;
        if self.max <= 0.0 || !ui.rect_contains_pointer(rect) {
            return;
        }
        let page = (rect.width() - SHELF_CARD).max(SHELF_CARD);
        let hints = [
            (rect.left() + 22.0, Icon::Back, -page, self.offset > 1.0, tr("Scroll left", "Sola kaydır")),
            (rect.right() - 22.0, Icon::Right, page, self.offset < self.max - 1.0, tr("Scroll right", "Sağa kaydır")),
        ];
        for (x, which, step, shown, hint) in hints {
            if !shown {
                continue;
            }
            let at = pos2(x, middle);
            let response = tap(ui, self.id.with(hint), Rect::from_center_size(at, vec2(36.0, 36.0)));
            ui.painter().circle_filled(at, 17.0, alpha(ELEVATED2, 0xF2));
            icon(ui, which, at, 22.0, WHITE);
            if response.on_hover_text(hint).clicked() {
                let target: f32 = ui.data_mut(|d| d.get_temp(self.id)).unwrap_or(0.0);
                ui.data_mut(|d| d.insert_temp(self.id, (target + step).clamp(0.0, self.max)));
            }
        }
    }
}

/// Bölüm başlığı; altındaki yüksekliği döndürür.
pub(super) fn section_title(ui: &Ui, x0: f32, x1: f32, y: f32, title: &str) -> f32 {
    text(ui, pos2(x0, y), Align2::LEFT_TOP, title, 20.0, Weight::Bold, WHITE, x1 - x0 - 90.0).bottom() + 10.0
}

fn smart_look(kind: SmartKind) -> (Icon, Color32) {
    match kind {
        SmartKind::Favorites => (Icon::Heart, accent()),
        SmartKind::MostPlayed => (Icon::Chart, ORANGE),
        SmartKind::RecentlyPlayed => (Icon::Clock, BLUE),
        SmartKind::RecentlyAdded => (Icon::Sparkle, PURPLE),
    }
}

impl App {
    /// Ana ekranın sekmeleri; sığmazsa yana kayar.
    pub(super) fn chip_bar(&mut self, ui: &mut Ui, x0: f32, x1: f32, y: f32) -> f32 {
        const H: f32 = 36.0;
        const GAP: f32 = 8.0;
        let widths = Tab::ALL.map(|tab| line(ui, tab.label(), 15.0, Weight::Semi, WHITE, 300.0).size().x + 30.0);
        let total = widths.iter().sum::<f32>() + GAP * (Tab::ALL.len() - 1) as f32;
        let rect = Rect::from_min_max(pos2(x0, y), pos2(x1, y + H));
        let strip = strip(ui, Id::new("phone-chips"), rect, total);
        let mut x = x0 - strip.offset;
        for (tab, w) in Tab::ALL.into_iter().zip(widths) {
            let chip = Rect::from_min_size(pos2(x, y), vec2(w, H));
            x += w + GAP;
            let ui = &strip.ui;
            let response = tap(ui, Id::new(("phone-chip", tab)), chip);
            let on = self.phone.tab == tab;
            let shape = scaled(chip, bounce(ui, &response, 0.96));
            ui.painter().rect_filled(shape, H / 2.0, if on { accent() } else { fill() });
            if response.hovered() && !on {
                ui.painter().rect_filled(shape, H / 2.0, alpha(WHITE, 12));
            }
            text(ui, chip.center(), Align2::CENTER_CENTER, tab.label(), 15.0, Weight::Semi, WHITE, w - 20.0);
            if response.clicked() {
                self.phone.tab = tab;
            }
        }
        y + H
    }

    fn on_card(&mut self, tapped: Option<Tapped>) {
        match tapped {
            Some(Tapped::Open(view)) => {
                if !self.phone.query.trim().is_empty() {
                    self.remember_search();
                }
                self.open_view(view);
            }
            Some(Tapped::Menu(view)) => self.open_sheet(Sheet::Card(view)),
            Some(Tapped::Play(view)) => self.play_card(&view),
            None => {}
        }
    }

    /// Kapaklı kart. Sağ tık seçeneklerini açar.
    fn draw_card(&mut self, ui: &Ui, id: Id, min: egui::Pos2, w: f32, card: &Card, subtitle: &str) -> Option<Tapped> {
        let whole = Rect::from_min_size(min, vec2(w, w + CARD_CAPTION - 22.0));
        let response = tap(ui, id, whole.expand2(vec2(0.0, 4.0)));
        let scale = bounce(ui, &response, 0.96);
        // Kart, ortasından küçülür.
        let shrink = |p: egui::Pos2| whole.center() + (p - whole.center()) * scale;
        let cover = Rect::from_min_max(shrink(min), shrink(min + vec2(w, w)));
        collage(ui, &mut self.covers, &card.covers, &card.title, cover, 10.0);
        if response.hovered() {
            ui.painter().rect_filled(cover, 10.0, alpha(WHITE, 14));
        }
        let mut play = false;
        if glass() && ui.rect_contains_pointer(whole) && card.count > 0 && !matches!(card.view, View::Folder(_)) {
            let badge = Rect::from_center_size(cover.right_bottom() - vec2(27.0, 27.0), vec2(38.0, 38.0));
            super::glass::clear_pane(ui, &self.glass, badge, 19.0);
            let response = tap(ui, id.with("play"), badge);
            icon(ui, Icon::Play, badge.center(), if response.hovered() { 26.0 } else { 23.0 }, WHITE);
            play = response.clicked();
        }
        let at = shrink(pos2(min.x, min.y + w + 8.0));
        text(ui, at, Align2::LEFT_TOP, card.shown_title(), 15.0, Weight::Semi, WHITE, w);
        text(ui, at + vec2(0.0, 20.0), Align2::LEFT_TOP, subtitle, 13.0, Weight::Regular, secondary(), w);
        if play {
            Some(Tapped::Play(card.view.clone()))
        } else if response.clicked() {
            Some(Tapped::Open(card.view.clone()))
        } else if response.secondary_clicked() {
            Some(Tapped::Menu(card.view.clone()))
        } else {
            None
        }
    }

    pub(super) fn card_grid(&mut self, ui: &Ui, id: &str, cards: &[Card], x0: f32, x1: f32, top: f32) -> f32 {
        let (min_w, gap) = if glass() { (164.0, 20.0) } else { (CARD_MIN, CARD_GAP) };
        let columns = crate::app::modern::grid_columns(x1 - x0, min_w, gap);
        let w = (x1 - x0 - gap * (columns - 1) as f32) / columns as f32;
        let h = w + CARD_CAPTION;
        let mut tapped = None;
        for (i, card) in cards.iter().enumerate() {
            let min = pos2(x0 + (i % columns) as f32 * (w + gap), top + (i / columns) as f32 * h);
            if ui.is_rect_visible(Rect::from_min_size(min, vec2(w, h))) {
                let id = Id::new(("phone-card", id, &card.view));
                tapped = self.draw_card(ui, id, min, w, card, &card.subtitle()).or(tapped);
            }
        }
        self.on_card(tapped);
        top + cards.len().div_ceil(columns) as f32 * h
    }

    /// Yana kayan kart rafı. `all`: "Tümü" bağlantısının götürdüğü sekme;
    /// `years`: kartın altında sanatçı yerine yıl yazar.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn shelf(&mut self, ui: &mut Ui, title: &str, cards: &[Card], all: Option<Tab>, years: bool, x0: f32, x1: f32, top: f32) -> f32 {
        if cards.is_empty() {
            return top;
        }
        let y = section_title(ui, x0, x1, top, title);
        if let Some(tab) = all {
            let at = pos2(x1, y - 10.0);
            if link(ui, Id::new(("shelf-all", tab)), at, Align2::RIGHT_BOTTOM, tr("See All", "Tümü"), 15.0, Weight::Regular, accent()) {
                self.phone.tab = tab;
            }
        }
        let card_w = if glass() { 172.0 } else { SHELF_CARD };
        let height = card_w + CARD_CAPTION - 22.0;
        let rect = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, height));
        if !ui.is_rect_visible(rect) {
            return rect.bottom() + SECTION;
        }
        let step = card_w + if glass() { 20.0 } else { SHELF_GAP };
        let strip = strip(ui, Id::new(("phone-shelf", title)), rect, cards.len() as f32 * step - (step - card_w));
        let mut tapped = None;
        for (i, card) in cards.iter().enumerate() {
            let x = x0 + i as f32 * step - strip.offset;
            if x > x1 || x + card_w < x0 {
                continue;
            }
            let subtitle = if years && card.year > 0 { card.year.to_string() } else { card.subtitle() };
            let id = Id::new(("shelf-card", title, &card.view));
            tapped = self.draw_card(&strip.ui, id, pos2(x, y), card_w, card, &subtitle).or(tapped);
        }
        strip.arrows(rect, y + card_w / 2.0);
        self.on_card(tapped);
        rect.bottom() + SECTION
    }

    /// Hazır listelere kısayollar, son çalınanlar, yeni albümler, favoriler ve listeler.
    pub(super) fn home_page(&mut self, ui: &mut Ui, x0: f32, x1: f32, top: f32) -> f32 {
        const GAP: f32 = 12.0;
        const H: f32 = 56.0;
        let mut y = top;
        let smart = self.phone.smart.clone();
        if !smart.is_empty() {
            let columns = if x1 - x0 > 720.0 { 4 } else { 2 };
            let w = (x1 - x0 - GAP * (columns - 1) as f32) / columns as f32;
            let mut tapped = None;
            for (i, card) in smart.iter().enumerate() {
                let View::Smart(kind) = card.view else { continue };
                let min = pos2(x0 + (i % columns) as f32 * (w + GAP), y + (i / columns) as f32 * (H + GAP));
                let tile = Rect::from_min_size(min, vec2(w, H));
                let response = tap(ui, Id::new(("home-tile", i)), tile);
                let tile = scaled(tile, bounce(ui, &response, 0.96));
                ui.painter().rect_filled(tile, 14.0, if response.hovered() { elevated_hot() } else { elevated() });
                let (which, color) = smart_look(kind);
                let square = Rect::from_min_size(tile.min + vec2(9.0, 9.0), vec2(38.0, 38.0));
                shaded_rect(ui, square, 9.0, color);
                icon(ui, which, square.center(), 22.0, WHITE);
                let left = square.right() + 10.0;
                // Sığmayan ad ikinci satıra geçer.
                let mut job = egui::text::LayoutJob::simple(card.title.clone(), font(15.0, Weight::Semi), WHITE, tile.right() - left - 9.0);
                job.wrap.max_rows = 2;
                let title = ui.fonts(|f| f.layout_job(job));
                ui.painter().galley(pos2(left, tile.center().y - title.size().y / 2.0), title, WHITE);
                if response.clicked() {
                    tapped = Some(Tapped::Open(card.view.clone()));
                } else if response.secondary_clicked() {
                    tapped = Some(Tapped::Menu(card.view.clone()));
                }
            }
            self.on_card(tapped);
            y += smart.len().div_ceil(columns) as f32 * (H + GAP) - GAP + SECTION;
        }
        let (recent, new, loved, lists) =
            (self.phone.recent.clone(), self.phone.new.clone(), self.phone.loved.clone(), self.phone.playlists.clone());
        y = self.shelf(ui, tr("Recently Played", "Son çalınanlar"), &recent, None, false, x0, x1, y);
        y = self.shelf(ui, tr("Recently Added Albums", "Son eklenen albümler"), &new, Some(Tab::Albums), false, x0, x1, y);
        y = self.shelf(ui, tr("Favorite Albums & Artists", "Favori albüm ve sanatçılar"), &loved, None, false, x0, x1, y);
        y = self.shelf(ui, tr("Your Playlists", "Çalma listelerin"), &lists, Some(Tab::Playlists), false, x0, x1, y);
        if smart.is_empty() && self.library.tracks.is_empty() {
            let message = self.empty_message();
            y += self.empty(ui, x0, x1, y, &message);
            if self.server.offline {
                y = self.retry(ui, x0, x1, y);
            }
        }
        y
    }

    /// Hiçbir şey yokken yazan: yükleniyor, hata ya da ne yapılacağı.
    pub(super) fn empty_message(&self) -> String {
        if self.server.syncing() {
            tr("Loading…", "Yükleniyor…").to_string()
        } else if !self.server.note.is_empty() {
            self.server.note.clone()
        } else {
            tr("Nothing here yet.\nAdd a folder from Settings.", "Burada henüz bir şey yok.\nAyarlar'dan klasör ekleyebilirsin.").into()
        }
    }

    fn retry(&mut self, ui: &Ui, x0: f32, x1: f32, y: f32) -> f32 {
        let at = pos2((x0 + x1) / 2.0, y);
        if link(ui, Id::new("home-retry"), at, Align2::CENTER_TOP, tr("Try again", "Tekrar dene"), 17.0, Weight::Semi, accent()) {
            self.sync_server();
        }
        y + 40.0
    }

    /// "Listeler" sekmesi: Oluştur düğmesi, klasörler, akıllı listeler ve listeler.
    pub(super) fn playlists_page(&mut self, ui: &mut Ui, x0: f32, x1: f32, top: f32) -> f32 {
        let button = Rect::from_min_max(pos2(x0, top), pos2(x1, top + 48.0));
        if tinted_button(ui, Id::new("phone-create"), button, Icon::Plus, tr("Create", "Oluştur"), true) {
            self.open_sheet(Sheet::Create);
        }
        let mut y = button.bottom() + 22.0;
        let folders = self.folder_cards();
        if !folders.is_empty() {
            const H: f32 = 48.0;
            y = section_title(ui, x0, x1, y, tr("Folders", "Klasörler"));
            let mut tapped = None;
            for (i, folder) in folders.iter().enumerate() {
                let row = Rect::from_min_max(pos2(x0, y), pos2(x1, y + H));
                y += H;
                if i > 0 {
                    hairline(ui, x0 + 54.0, x1, row.top());
                }
                let response = tap(ui, Id::new(("phone-folder", &folder.view)), row);
                if response.hovered() {
                    ui.painter().rect_filled(row.expand2(vec2(8.0, -1.0)), 8.0, alpha(WHITE, 13));
                }
                let cy = row.center().y;
                icon(ui, Icon::Folder, pos2(x0 + 20.0, cy), 28.0, accent());
                icon(ui, Icon::Right, pos2(x1 - 8.0, cy), 20.0, tertiary());
                let count = text(ui, pos2(x1 - 24.0, cy), Align2::RIGHT_CENTER, &lists_text(folder.count), 14.0, Weight::Regular, secondary(), 120.0);
                text(ui, pos2(x0 + 54.0, cy), Align2::LEFT_CENTER, &folder.title, 17.0, Weight::Regular, WHITE, count.left() - x0 - 66.0);
                if response.clicked() {
                    tapped = Some(Tapped::Open(folder.view.clone()));
                } else if response.secondary_clicked() {
                    tapped = Some(Tapped::Menu(folder.view.clone()));
                }
            }
            self.on_card(tapped);
            y += 22.0;
        }
        // Klasördeki listeler yalnızca klasörün içinde görünür.
        let kept = &self.phone.kept.collections;
        let loose = |cards: &[Card]| -> Vec<Card> { cards.iter().filter(|c| kept.folder_of(&c.view.key()).is_none()).cloned().collect() };
        let (rules, lists) = (loose(&self.phone.rules), loose(&self.phone.playlists));
        if !rules.is_empty() {
            y = section_title(ui, x0, x1, y, tr("Smart Playlists", "Akıllı listeler"));
            y = self.card_grid(ui, "rules", &rules, x0, x1, y);
        }
        if !lists.is_empty() {
            if !folders.is_empty() || !rules.is_empty() {
                y = section_title(ui, x0, x1, y, tr("Your Playlists", "Çalma listelerin"));
            }
            y = self.card_grid(ui, "lists", &lists, x0, x1, y);
        }
        if self.phone.playlists.is_empty() && rules.is_empty() && folders.is_empty() {
            let message = if self.server.syncing() || !self.server.note.is_empty() {
                self.empty_message()
            } else {
                tr("You have no playlists yet.\nPress Create to make one.", "Henüz çalma listen yok.\nOluştur ile ilkini yap.").into()
            };
            y += self.empty(ui, x0, x1, y, &message);
            if self.server.offline {
                y = self.retry(ui, x0, x1, y);
            }
        }
        y
    }

    /// Arama alanı boşken görünen son aramalar.
    pub(super) fn recent_searches(&mut self, ui: &Ui, x0: f32, x1: f32, top: f32) -> f32 {
        const H: f32 = 46.0;
        let mut y = section_title(ui, x0, x1, top, tr("Recent Searches", "Son aramalar")) - 4.0;
        let at = pos2(x1, y - 6.0);
        if link(ui, Id::new("searches-clear"), at, Align2::RIGHT_BOTTOM, tr("Clear", "Temizle"), 15.0, Weight::Regular, accent()) {
            self.phone.kept.searches.clear();
        }
        for (i, search) in self.phone.kept.searches.clone().into_iter().enumerate() {
            let row = Rect::from_min_max(pos2(x0, y), pos2(x1, y + H));
            let response = tap(ui, Id::new(("recent-search", i)), row);
            if response.hovered() {
                ui.painter().rect_filled(row.expand2(vec2(8.0, -1.0)), 8.0, alpha(WHITE, 13));
            }
            icon(ui, Icon::Clock, pos2(x0 + 11.0, row.center().y), 20.0, secondary());
            text(ui, pos2(x0 + 34.0, row.center().y), Align2::LEFT_CENTER, &search, 17.0, Weight::Regular, WHITE, x1 - x0 - 40.0);
            hairline(ui, x0, x1, row.bottom());
            if response.clicked() {
                self.phone.query = search;
            }
            y += H;
        }
        y
    }

    /// Şarkıların üstünde görünen sanatçı, albüm ve liste sonuçları.
    pub(super) fn found_rows(&mut self, ui: &Ui, cards: &[Card], x0: f32, x1: f32, top: f32) -> f32 {
        const H: f32 = 62.0;
        let mut tapped = None;
        for i in visible(ui, top, H, cards.len()) {
            let card = &cards[i];
            let row = Rect::from_min_size(pos2(x0, top + i as f32 * H), vec2(x1 - x0, H));
            let response = tap(ui, Id::new(("found", i)), row);
            if response.hovered() {
                ui.painter().rect_filled(row.expand2(vec2(8.0, -1.0)), 8.0, alpha(WHITE, 13));
            }
            let cy = row.center().y;
            let cover = Rect::from_center_size(pos2(x0 + 24.0, cy), vec2(48.0, 48.0));
            // Sanatçılar yuvarlak kapakla ayrılır.
            if matches!(card.view, View::Artist(_)) {
                artwork(ui, &mut self.covers, card.covers.first().map(|p| p.as_path()), &card.title, cover, 24.0);
            } else {
                collage(ui, &mut self.covers, &card.covers, &card.title, cover, 6.0);
            }
            icon(ui, Icon::Right, pos2(x1 - 8.0, cy), 20.0, tertiary());
            let (left, room) = (cover.right() + 12.0, x1 - x0 - 90.0);
            text(ui, pos2(left, cy - 1.0), Align2::LEFT_BOTTOM, card.shown_title(), 17.0, Weight::Regular, WHITE, room);
            let kind = match card.view {
                View::Artist(_) => tr("Artist", "Sanatçı"),
                View::Album(_) => tr("Album", "Albüm"),
                View::Rule(_) => tr("Smart playlist", "Akıllı liste"),
                _ => tr("Playlist", "Çalma listesi"),
            };
            let detail = if card.artist.is_empty() { kind.to_string() } else { format!("{kind} · {}", card.artist) };
            text(ui, pos2(left, cy + 2.0), Align2::LEFT_TOP, &detail, 13.0, Weight::Regular, secondary(), room);
            if response.clicked() {
                tapped = Some(Tapped::Open(card.view.clone()));
            } else if response.secondary_clicked() {
                tapped = Some(Tapped::Menu(card.view.clone()));
            }
        }
        self.on_card(tapped);
        top + cards.len() as f32 * H
    }

    pub(super) fn search_results(&mut self, ui: &Ui, x0: f32, x1: f32, top: f32) -> f32 {
        let query = self.phone.query.clone();
        let found = self.found_cards(&query);
        let songs = self.rows("search", None, &query, Sort::Title);
        if songs.is_empty() && found.is_empty() {
            return top + self.empty(ui, x0, x1, top, tr("No results.", "Sonuç bulunamadı."));
        }
        let mut y = self.found_rows(ui, &found, x0, x1, top);
        if !found.is_empty() && !songs.is_empty() {
            y = text(ui, pos2(x0, y + 14.0), Align2::LEFT_TOP, tr("Songs", "Şarkılar"), 13.0, Weight::Semi, secondary(), 200.0).bottom() + 4.0;
        }
        self.song_rows(ui, "search", x0, x1, y, &songs)
    }

    /// Klasörün içi: listelerin kartları.
    pub(super) fn folder_screen(&mut self, ui: &mut Ui, id: &str) {
        let Some(folder) = self.folder(id).cloned() else { return };
        let lists = self.folder_content(&folder);
        column(ui, ("folder", self.phone.detail_visit), HOME_W, |ui, x0, x1, top| {
            let nav = top + 28.0;
            if nav_back(ui, Id::new("detail-back"), x0, nav, &self.back_label()) {
                self.close_detail();
            }
            if icon_button(ui, Id::new("detail-more"), pos2(x1 - 14.0, nav), 44.0, Icon::More, 26.0, accent(), tr("Options", "Seçenekler")) {
                self.open_sheet(Sheet::Card(View::Folder(id.to_string())));
            }
            let title_y = if glass() { 10.0 } else { 56.0 };
            let title = text(ui, pos2(x0, top + title_y), Align2::LEFT_TOP, &folder.name, 34.0, Weight::Bold, WHITE, x1 - x0);
            let count = lists_text(lists.len());
            let y = text(ui, pos2(x0, title.bottom()), Align2::LEFT_TOP, &count, 15.0, Weight::Regular, secondary(), 300.0).bottom() + 20.0;
            let bottom = if lists.is_empty() {
                let message = tr(
                    "This folder is empty.\nRight-click a playlist and choose “Move to folder”.",
                    "Bu klasör boş.\nBir listeye sağ tıklayıp “Klasöre taşı”yı seç.",
                );
                y + self.empty(ui, x0, x1, y, message)
            } else {
                self.card_grid(ui, "folder", &lists, x0, x1, y)
            };
            bottom + self.bottom_pad()
        });
    }

    /// Geri düğmesinde yazan: önceki sayfanın adı ya da sekme.
    pub(super) fn back_label(&self) -> String {
        let before = self.phone.trail.last().and_then(|(view, _)| self.card(view));
        before.map_or_else(|| self.phone.tab.label().to_string(), |card| card.shown_title().to_string())
    }

    pub(super) fn ask_folder_name(&mut self, with: Option<View>) {
        self.open_sheet(Sheet::Name { purpose: NameFor::NewFolder { with }, text: String::new() });
    }
}
