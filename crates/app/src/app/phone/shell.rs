//! Cam görünümü: solda yüzen kenar çubuğu, üstte (ya da altta) oynatıcı, sağda
//! açılan "Sıradakiler" paneli. Ortadaki sayfalar Oxitune görünümüyle ortaktır.

use std::path::PathBuf;
use std::rc::Rc;

use eframe::egui::{self, pos2, vec2, Align2, Area, Color32, Id, Key, Order, Rect, ScrollArea, Sense, Ui, UiBuilder};
use oxitune_core::{fmt_time, tr, Repeat, SmartKind, Track};

use super::draw::*;
use super::glass::{self, pane};
use super::screens::{column, visible};
use super::{album_key, hsl_colors, length_text, songs_text, Card, ListId, NameFor, Sheet, Sort, Tab, View, QUEUE};
use crate::app::{App, PlayState};
use crate::theme::{luma, mix, normalize_accent};

/// Pencerenin zemini.
pub(super) const BASE: Color32 = Color32::from_rgb(0x13, 0x13, 0x16);
/// Panellerle pencere kenarı arasındaki boşluk.
const GAP: f32 = 12.0;
const BAR_H: f32 = 64.0;
const SIDEBAR_W: f32 = 244.0;
const SIDEBAR_NARROW: f32 = 68.0;
const DRAWER_W: f32 = 320.0;
/// Pencere bundan darsa kenar çubuğu kendiliğinden daralır.
const NARROW_BELOW: f32 = 900.0;
const NAV_H: f32 = 34.0;
const PAGE_W: f32 = 1400.0;

/// Kapaktan gelen vurgu rengi koyu zeminde simge ve yazı olarak da seçilsin.
fn readable(color: Color32) -> Color32 {
    const MIN: f32 = 0.45;
    let light = luma(color);
    if light < MIN {
        mix(color, Color32::WHITE, (MIN - light) / (1.0 - light))
    } else {
        color
    }
}

/// Sayfaların üstünde yüzen panel; altındaki sayfaya tıklama geçirmez.
fn float(ctx: &egui::Context, name: &str, rect: Rect, add: impl FnOnce(&mut Ui)) {
    Area::new(Id::new(name)).order(Order::Middle).fixed_pos(rect.min).constrain(false).show(ctx, |ui| {
        ui.set_clip_rect(ctx.screen_rect());
        ui.allocate_rect(rect, Sense::click_and_drag());
        add(ui);
    });
}

/// İnce ilerleme çubuğu; düğmesi yalnızca üzerine gelince görünür.
/// Dönen: yeni oran ve farenin bırakılıp bırakılmadığı.
pub(super) fn thin_slider(ui: &Ui, id: Id, rect: Rect, value: f32) -> Option<(f32, bool)> {
    let response = ui.interact(rect, id, Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let at = |p: egui::Pos2| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    let change = response.interact_pointer_pos().map(|p| (at(p), response.drag_stopped() || response.clicked()));
    let hot = response.hovered() || response.dragged();
    let (y, x) = (rect.center().y, rect.left() + rect.width() * change.map_or(value, |c| c.0));
    let half = if hot { 2.5 } else { 1.5 };
    let bar = |x1: f32, color| {
        ui.painter().rect_filled(Rect::from_min_max(pos2(rect.left(), y - half), pos2(x1, y + half)), half, color);
    };
    bar(rect.right(), alpha(WHITE, 46));
    bar(x, if hot { WHITE } else { alpha(WHITE, 190) });
    if hot {
        ui.painter().circle_filled(pos2(x, y), 5.5, WHITE);
    }
    change.filter(|c| c.1 || response.dragged() || response.is_pointer_button_down_on())
}

/// Panel içindeki düz düğme: cam üstüne cam konmaz.
#[allow(clippy::too_many_arguments)]
pub(super) fn flat_button(ui: &Ui, id: Id, center: egui::Pos2, area: f32, which: Icon, size: f32, on: bool, hint: &str) -> bool {
    let rect = Rect::from_center_size(center, vec2(area, area));
    let response = tap(ui, id, rect);
    let scale = bounce(ui, &response, 0.9);
    if response.hovered() {
        ui.painter().rect_filled(scaled(rect, scale), 9.0, alpha(WHITE, 20));
    }
    let color = if on { accent() } else { alpha(WHITE, 220) };
    icon_scaled(ui, which, center, size, color, scale);
    response.on_hover_text(hint).clicked()
}

/// Dolu ya da saydam küçük düğme (Çal, Karıştır, Şarkı ekle).
pub(super) fn pill_button(ui: &Ui, id: Id, rect: Rect, which: Icon, label: &str, filled: bool, enabled: bool) -> bool {
    let response = if enabled { tap(ui, id, rect) } else { ui.interact(rect, id, Sense::hover()) };
    let r = scaled(rect, if enabled { bounce(ui, &response, 0.96) } else { 1.0 });
    let back = if filled { accent() } else { alpha(WHITE, 26) };
    ui.painter().rect_filled(r, 9.0, if enabled { back } else { back.gamma_multiply(0.45) });
    if enabled && response.hovered() {
        ui.painter().rect_filled(r, 9.0, alpha(WHITE, 22));
    }
    let color = if enabled { WHITE } else { alpha(WHITE, 120) };
    let galley = line(ui, label, 16.0, Weight::Semi, color, rect.width() - 40.0);
    let x = r.center().x - (18.0 + 6.0 + galley.size().x) / 2.0;
    icon(ui, which, pos2(x + 9.0, r.center().y), 18.0, color);
    ui.painter().galley(pos2(x + 24.0, r.center().y - galley.size().y / 2.0), galley, color);
    enabled && response.clicked()
}

/// Kenar çubuğundaki bir satırın sol yanı.
enum Mark<'a> {
    Icon(Icon),
    Cover(&'a Card),
}

impl App {
    pub(super) fn ui_glass(&mut self, ctx: &egui::Context) {
        self.covers.begin_frame(ctx);
        self.phone_refresh();
        set_accent(match self.accent.filter(|_| self.glass.cover_accent) {
            Some(color) => readable(normalize_accent(color)),
            None => ACCENT,
        });
        let screen = ctx.screen_rect();
        let inside = self.server.connected() || self.phone.local_only;
        let covered = self.phone.now.progress(ctx) >= 1.0 && self.has_track();
        let secs = if self.glass.still { 0.0 } else { 0.2 };

        let narrow = self.glass.narrow || screen.width() < NARROW_BELOW;
        let side = ctx.animate_value_with_time(Id::new("glass-side"), if narrow { SIDEBAR_NARROW } else { SIDEBAR_W }, secs);
        let sidebar = Rect::from_min_max(pos2(GAP, GAP), pos2(GAP + side, screen.bottom() - GAP));
        let drawer = ctx.animate_value_with_time(Id::new("glass-drawer"), if self.phone.drawer { 1.0 } else { 0.0 }, secs);
        // Geniş pencerede sayfa panele yer açar, dar pencerede panel sayfanın üstüne gelir.
        let room = if screen.width() - side > 1100.0 { (DRAWER_W + GAP) * drawer } else { 0.0 };
        let area = Rect::from_min_max(pos2(sidebar.right(), 0.0), pos2(screen.right() - room, screen.bottom()));
        let bar_y = if self.glass.bar_below { screen.bottom() - GAP - BAR_H } else { GAP };
        let bar = Rect::from_min_max(pos2(sidebar.right() + GAP, bar_y), pos2(screen.right() - GAP, bar_y + BAR_H));

        egui::CentralPanel::default().frame(egui::Frame::none().fill(BASE)).show(ctx, |ui| {
            if covered {
                return; // Çalan ekranı her şeyi örtüyor.
            }
            let colors = self.field_colors(ctx);
            glass::field(ui, ui.max_rect(), BASE, colors, 0.17, 0.0, 1.0);
            if inside {
                self.glass_page(ui, area);
            } else {
                let full = ui.max_rect();
                desktop_page(0.0, || self.login_screen(ui, full));
            }
        });
        if inside && !covered {
            float(ctx, "glass-sidebar", sidebar, |ui| self.sidebar(ui, sidebar, side < 160.0));
            float(ctx, "glass-bar", bar, |ui| self.player_bar(ui, bar));
            if side < 160.0 && (self.phone.finding.is_some() || !self.phone.query.trim().is_empty()) {
                let top = if self.glass.bar_below { GAP } else { bar.bottom() + 8.0 };
                let rect = Rect::from_min_size(pos2(screen.right() - GAP - 300.0, top), vec2(300.0, 48.0));
                float(ctx, "glass-find", rect, |ui| self.find_panel(ui, rect));
            }
            if drawer > 0.0 {
                let (top, bottom) = if self.glass.bar_below { (GAP, bar.top() - GAP) } else { (bar.bottom() + GAP, screen.bottom() - GAP) };
                let x = screen.right() - GAP - DRAWER_W + (1.0 - drawer) * (DRAWER_W + 2.0 * GAP);
                let rect = Rect::from_min_max(pos2(x, top), pos2(x + DRAWER_W, bottom));
                float(ctx, "glass-drawer", rect, |ui| self.queue_drawer(ui, rect));
            }
        }
        if inside {
            self.glass_now(ctx);
        }
        desktop_page(0.0, || self.ui_sheet(ctx));
        self.ui_toast(ctx);
    }

    /// Zeminin renkleri; şarkı değişince yumuşakça geçer.
    pub(super) fn field_colors(&self, ctx: &egui::Context) -> [Color32; 3] {
        let seed = self.now_playing.as_ref().map(|t| if t.album.is_empty() { t.title.as_str() } else { t.album.as_str() });
        let target = self.cover_colors.unwrap_or_else(|| hsl_colors(seed));
        let secs = if self.glass.still { 0.0 } else { 0.9 };
        let mut k = 0;
        target.map(|c| {
            k += 1;
            let [r, g, b, _] = c.to_array();
            let mut channel = 0;
            let [r, g, b] = [r, g, b].map(|v| {
                channel += 1;
                ctx.animate_value_with_time(Id::new(("glass-field", k, channel)), v as f32, secs) as u8
            });
            Color32::from_rgb(r, g, b)
        })
    }

    // ---------------------------------------------------------------- gezinme

    /// Açık bütün sayfaları kapatır; altta sekmenin kendisi kalır.
    fn leave_pages(&mut self) {
        let ctx = self.ctx.clone();
        for slide in [&mut self.phone.settings, &mut self.phone.adder, &mut self.phone.rule_slide, &mut self.phone.detail_slide] {
            slide.set(false, &ctx);
        }
        if self.upload.slide.is_open() {
            self.close_upload();
        }
        self.close_vinyra();
        self.phone.trail.clear();
        self.phone.future.clear();
        self.settle_detail();
    }

    fn go_tab(&mut self, tab: Tab) {
        self.leave_pages();
        self.phone.query.clear();
        self.phone.tab = tab;
    }

    fn go_view(&mut self, view: View) {
        self.leave_pages();
        self.phone.query.clear();
        self.open_view(view);
    }

    /// Geri gidilen sayfayı yeniden açar.
    pub(super) fn phone_forward(&mut self) {
        while let Some(view) = self.phone.future.pop() {
            if self.card(&view).is_some() {
                let rest = std::mem::take(&mut self.phone.future);
                self.open_view(view);
                self.phone.future = rest;
                return;
            }
        }
    }

    fn can_go_back(&self) -> bool {
        self.phone.detail_slide.is_open()
            || self.phone.settings.is_open()
            || self.phone.adder.is_open()
            || self.phone.rule_slide.is_open()
            || self.upload.slide.is_open()
            || self.vinyra.slide.is_open()
            || !self.phone.query.trim().is_empty()
    }

    // ---------------------------------------------------------------- sayfa

    fn glass_page(&mut self, ui: &mut Ui, area: Rect) {
        let searching = !self.phone.query.trim().is_empty();
        // Üstteki sayfa: ötekiler çizilmez, geçiş kısa bir belirmedir.
        let (name, visit) = if self.vinyra.slide.is_open() {
            ("vinyra", 0)
        } else if self.upload.slide.is_open() {
            ("upload", 0)
        } else if self.phone.rule_slide.is_open() {
            ("rule", 0)
        } else if self.phone.adder.is_open() {
            ("adder", self.phone.visit)
        } else if self.phone.settings.is_open() {
            ("settings", 0)
        } else if self.phone.detail_slide.is_open() {
            ("detail", self.phone.detail_visit)
        } else if searching {
            ("search", 0)
        } else {
            ("tab", self.phone.tab as u32)
        };
        let id = Id::new("glass-page");
        let now = ui.input(|i| i.time);
        let (shown, since): ((&'static str, u32), f64) = ui.data_mut(|d| d.get_temp(id)).unwrap_or(((name, visit), now - 1.0));
        let since = if shown == (name, visit) { since } else { now };
        ui.data_mut(|d| d.insert_temp(id, ((name, visit), since)));
        let t = if self.glass.still { 1.0 } else { ease(((now - since) / 0.28) as f32) };
        if t < 1.0 {
            ui.ctx().request_repaint();
        }

        let bar = BAR_H + 2.0 * GAP;
        // Başlığı sabit duran sayfalar çubuğun altından başlar, ötekiler altından kayarak geçer.
        let fixed = matches!(name, "vinyra" | "upload" | "rule" | "adder");
        let mut rect = area;
        if fixed && self.glass.bar_below {
            rect.max.y -= bar;
        } else if fixed {
            rect.min.y += bar - 8.0;
        }
        let inset = if fixed {
            0.0
        } else if self.glass.bar_below {
            GAP
        } else {
            bar + 4.0
        };
        let mut page = ui.new_child(UiBuilder::new().id_salt(("glass-page", name)).max_rect(rect.translate(vec2(0.0, (1.0 - t) * 12.0))));
        page.set_clip_rect(rect);
        page.multiply_opacity(t);
        desktop_page(inset, || match name {
            "vinyra" => self.vinyra_screen(&mut page),
            "upload" => self.upload_screen(&mut page),
            "rule" => self.rule_screen(&mut page),
            "adder" => self.adder_screen(&mut page),
            "settings" => self.settings_screen(&mut page),
            "detail" => match self.phone.detail.clone() {
                Some(View::Folder(id)) => self.folder_screen(&mut page, &id),
                _ => self.detail_screen(&mut page),
            },
            _ => self.glass_tab(&mut page, searching),
        });
    }

    /// Arama alanı boşken sekmenin yerinde son aramalar mı görünüyor?
    fn recent_shown(&mut self, ui: &Ui) -> bool {
        self.phone.query.trim().is_empty() && self.search_is_active(ui) && !self.phone.kept.searches.is_empty()
    }

    fn glass_tab(&mut self, ui: &mut Ui, searching: bool) {
        let tab = self.phone.tab;
        let recent = self.recent_shown(ui);
        let salt = if searching || recent { "glass-search".to_string() } else { format!("glass-{tab:?}") };
        column(ui, salt, PAGE_W, |ui, x0, x1, top| {
            let title = if searching || recent { tr("Search", "Ara") } else { tab.label() };
            let title = text(ui, pos2(x0, top + 10.0), Align2::LEFT_TOP, title, 30.0, Weight::Bold, WHITE, x1 - x0);
            let y = title.bottom() + 18.0;
            let bottom = if searching {
                self.search_results(ui, x0, x1, y)
            } else if recent {
                self.recent_searches(ui, x0, x1.min(x0 + 560.0), y)
            } else {
                self.tab_page(ui, tab, x0, x1, y)
            };
            bottom + self.bottom_pad()
        });
    }

    // ---------------------------------------------------------------- kenar çubuğu

    fn sidebar(&mut self, ui: &mut Ui, rect: Rect, narrow: bool) {
        pane(ui, &self.glass, rect, 20.0, 1.0);
        ui.set_clip_rect(rect);
        let (x0, x1) = (rect.left() + 10.0, rect.right() - 10.0);
        let mut y = rect.top() + 14.0;
        let forced = ui.ctx().screen_rect().width() < NARROW_BELOW;
        let toggle = if narrow { tr("Widen the sidebar", "Kenar çubuğunu genişlet") } else { tr("Narrow the sidebar", "Kenar çubuğunu daralt") };
        if narrow {
            logo(ui, Rect::from_center_size(pos2(rect.center().x, y + 14.0), vec2(28.0, 28.0)), 7.0);
            y += 38.0;
            if !forced && flat_button(ui, Id::new("side-toggle"), pos2(rect.center().x, y + 14.0), 34.0, Icon::Menu, 20.0, false, toggle) {
                self.glass.narrow = false;
            }
            y += if forced { 0.0 } else { 34.0 };
            if flat_button(ui, Id::new("side-find"), pos2(rect.center().x, y + 14.0), 34.0, Icon::Search, 20.0, false, tr("Search", "Ara")) {
                self.phone.finding = Some(ui.input(|i| i.time));
                ui.memory_mut(|m| m.request_focus(Id::new("phone-home-search")));
            }
            y += 38.0;
        } else {
            logo(ui, Rect::from_min_size(pos2(x0 + 4.0, y), vec2(28.0, 28.0)), 7.0);
            text(ui, pos2(x0 + 42.0, y + 14.0), Align2::LEFT_CENTER, "Oxitune", 16.0, Weight::Bold, WHITE, 120.0);
            if flat_button(ui, Id::new("side-toggle"), pos2(x1 - 15.0, y + 14.0), 30.0, Icon::Menu, 19.0, false, toggle) {
                self.glass.narrow = true;
            }
            y += 42.0;
        }
        // Dar çubukta arama alanı kendi panelinde açılır.
        if !narrow {
            self.side_search(ui, Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 34.0)));
            y += 46.0;
        }

        // Alttaki sabit satırlar.
        let scanning = self.pending_scans > 0 || self.server.syncing();
        let foot = NAV_H * 3.0 + 14.0 + if scanning && !narrow { 24.0 } else { 0.0 };
        let mut fy = rect.bottom() - foot;
        let middle = Rect::from_min_max(pos2(rect.left(), y), pos2(rect.right(), fy - 6.0));
        hairline(ui, x0 + 4.0, x1 - 4.0, fy - 4.0);
        if scanning && !narrow {
            spinner(ui, pos2(x0 + 18.0, fy + 12.0), 13.0, 2.0, accent());
            let label = if self.pending_scans > 0 { tr("Scanning files…", "Dosyalar taranıyor…") } else { tr("Syncing…", "Eşitleniyor…") };
            text(ui, pos2(x0 + 34.0, fy + 12.0), Align2::LEFT_CENTER, label, 12.0, Weight::Regular, secondary(), x1 - x0 - 40.0);
            fy += 24.0;
        }
        let row = |i: usize| Rect::from_min_size(pos2(x0, fy + 2.0 + i as f32 * NAV_H), vec2(x1 - x0, NAV_H));
        if self.nav_row(ui, "side-get", row(0), Mark::Icon(Icon::Download), tr("Download songs", "Şarkı indir"), self.vinyra.slide.is_open(), narrow) {
            self.leave_pages();
            self.open_vinyra();
        }
        if self.nav_row(ui, "side-folder", row(1), Mark::Icon(Icon::FolderPlus), tr("Add folder…", "Klasör ekle…"), false, narrow) {
            self.pick_library_folder();
        }
        if self.nav_row(ui, "side-settings", row(2), Mark::Icon(Icon::Settings), tr("Settings", "Ayarlar"), self.phone.settings.is_open(), narrow) {
            self.leave_pages();
            self.phone.visit += 1;
            self.phone.settings.set(true, ui.ctx());
        }

        let mut list = ui.new_child(UiBuilder::new().id_salt("side-list").max_rect(middle));
        list.set_clip_rect(middle);
        list.style_mut().spacing.scroll = egui::style::ScrollStyle::thin();
        ScrollArea::vertical().id_salt("side-scroll").auto_shrink([false, false]).show(&mut list, |ui| {
            let area = ui.available_rect_before_wrap();
            let bottom = self.side_links(ui, x0, x1, area.top(), narrow);
            ui.allocate_rect(Rect::from_min_max(area.min, pos2(area.right(), bottom + 6.0)), Sense::hover());
        });
    }

    /// Daraltılmış kenar çubuğunun yanında açılan arama alanı.
    fn find_panel(&mut self, ui: &mut Ui, rect: Rect) {
        pane(ui, &self.glass, rect, 16.0, 1.0);
        self.side_search(ui, rect.shrink(7.0));
        // Paneli açan tıklama "dışarı tıklandı" sayılmasın.
        let settled = self.phone.finding.is_some_and(|at| ui.input(|i| i.time) - at > 0.2);
        let away = settled && ui.input(|i| i.pointer.any_pressed()) && !ui.rect_contains_pointer(rect);
        if (away || ui.input(|i| i.key_pressed(Key::Escape))) && self.phone.query.trim().is_empty() {
            self.phone.finding = None;
        }
    }

    fn side_search(&mut self, ui: &mut Ui, field: Rect) {
        let before = self.phone.query.clone();
        let hint = tr("Search…", "Ara…");
        let id = Id::new("phone-home-search");
        let response = desktop_page(0.0, || search_field(ui, id, field, &mut self.phone.query, hint, tr("Clear", "Temizle")));
        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.remember_search();
        }
        if self.phone.query != before && !self.phone.query.trim().is_empty() {
            self.leave_pages();
        }
    }

    /// Kenar çubuğunun kayan bölümü; altındaki yüksekliği döndürür.
    fn side_links(&mut self, ui: &mut Ui, x0: f32, x1: f32, top: f32, narrow: bool) -> f32 {
        let mut y = top;
        let row = |y: &mut f32| {
            let rect = Rect::from_min_size(pos2(x0, *y), vec2(x1 - x0, NAV_H));
            *y += NAV_H;
            rect
        };
        let open = self.phone.detail.clone().filter(|_| self.phone.detail_slide.is_open());
        let on_tab = !self.can_go_back() && self.phone.query.trim().is_empty() && !self.recent_shown(ui);
        let added = View::Smart(SmartKind::RecentlyAdded);
        if self.nav_row(ui, "side-home", row(&mut y), Mark::Icon(Icon::Home), Tab::Home.label(), on_tab && self.phone.tab == Tab::Home, narrow) {
            self.go_tab(Tab::Home);
        }
        if self.nav_row(ui, "side-new", row(&mut y), Mark::Icon(Icon::Clock), SmartKind::RecentlyAdded.label(), open == Some(added.clone()), narrow) {
            self.go_view(added);
        }

        y = self.side_heading(ui, x0, x1, y, tr("LIBRARY", "KÜTÜPHANE"), narrow);
        for (tab, which) in [(Tab::Artists, Icon::Person), (Tab::Albums, Icon::Album), (Tab::Songs, Icon::Note), (Tab::Genres, Icon::Tag)] {
            if self.nav_row(ui, tab.label(), row(&mut y), Mark::Icon(which), tab.label(), on_tab && self.phone.tab == tab, narrow) {
                self.go_tab(tab);
            }
        }

        let head = y;
        y = self.side_heading(ui, x0, x1, y, tr("PLAYLISTS", "ÇALMA LİSTELERİ"), narrow);
        if !narrow {
            let at = (head + y) / 2.0 + 4.0;
            if flat_button(ui, Id::new("side-new-list"), pos2(x1 - 12.0, at), 26.0, Icon::Plus, 18.0, false, tr("Create", "Oluştur")) {
                self.open_sheet(Sheet::Create);
            }
            if flat_button(ui, Id::new("side-import"), pos2(x1 - 40.0, at), 26.0, Icon::Import, 16.0, false, tr("Import a playlist (M3U)", "Çalma listesi içe aktar (M3U)")) {
                self.import_m3u();
            }
        }
        if self.nav_row(ui, "side-lists", row(&mut y), Mark::Icon(Icon::Queue), tr("All playlists", "Tüm listeler"), on_tab && self.phone.tab == Tab::Playlists, narrow) {
            self.go_tab(Tab::Playlists);
        }
        let loved = View::Smart(SmartKind::Favorites);
        if self.nav_row(ui, "side-loved", row(&mut y), Mark::Icon(Icon::Heart), SmartKind::Favorites.label(), open == Some(loved.clone()), narrow) {
            self.go_view(loved);
        }
        let cards: Vec<Card> = self.phone.rules.iter().chain(&self.phone.playlists).cloned().collect();
        for i in visible(ui, y, NAV_H, cards.len()) {
            let card = &cards[i];
            let rect = Rect::from_min_size(pos2(x0, y + i as f32 * NAV_H), vec2(x1 - x0, NAV_H));
            if self.nav_row(ui, &card.view.key(), rect, Mark::Cover(card), card.shown_title(), open.as_ref() == Some(&card.view), narrow) {
                self.go_view(card.view.clone());
            }
            if ui.input(|i| i.pointer.secondary_clicked()) && ui.rect_contains_pointer(rect) {
                self.open_sheet(Sheet::Card(card.view.clone()));
            }
        }
        y + cards.len() as f32 * NAV_H
    }

    fn side_heading(&self, ui: &Ui, x0: f32, x1: f32, y: f32, label: &str, narrow: bool) -> f32 {
        if narrow {
            hairline(ui, x0 + 8.0, x1 - 8.0, y + 8.0);
            return y + 17.0;
        }
        text(ui, pos2(x0 + 10.0, y + 22.0), Align2::LEFT_CENTER, label, 10.5, Weight::Semi, tertiary(), x1 - x0 - 80.0);
        y + 36.0
    }

    #[allow(clippy::too_many_arguments)]
    fn nav_row(&mut self, ui: &Ui, id: &str, rect: Rect, mark: Mark, label: &str, on: bool, narrow: bool) -> bool {
        let response = tap(ui, Id::new(("side", id)), rect.shrink2(vec2(0.0, 1.0)));
        let shape = rect.shrink2(vec2(0.0, 1.0));
        if on {
            ui.painter().rect_filled(shape, 9.0, alpha(WHITE, 30));
        } else if response.hovered() {
            ui.painter().rect_filled(shape, 9.0, alpha(WHITE, 14));
        }
        let x = if narrow { rect.center().x } else { rect.left() + 20.0 };
        let cy = rect.center().y;
        match mark {
            Mark::Icon(which) => icon(ui, which, pos2(x, cy), 19.0, accent()),
            Mark::Cover(card) => {
                let cover = Rect::from_center_size(pos2(x, cy), vec2(22.0, 22.0));
                collage(ui, &mut self.covers, &card.covers, &card.title, cover, 5.0);
            }
        }
        if narrow {
            return response.on_hover_text(label).clicked();
        }
        let weight = if on { Weight::Semi } else { Weight::Regular };
        text(ui, pos2(rect.left() + 38.0, cy), Align2::LEFT_CENTER, label, 13.5, weight, WHITE, rect.width() - 46.0);
        response.clicked()
    }

    // ---------------------------------------------------------------- oynatıcı çubuğu

    fn player_bar(&mut self, ui: &mut Ui, rect: Rect) {
        pane(ui, &self.glass, rect, if self.glass.bar_below { 32.0 } else { 18.0 }, 1.0);
        let cy = rect.center().y;
        let w = rect.width();
        let mut x = rect.left() + if self.glass.bar_below { 26.0 } else { 14.0 };
        let mut place = |step: f32| {
            let at = pos2(x + step / 2.0, cy);
            x += step;
            at
        };
        if w > 640.0 {
            let (back, next) = (self.can_go_back(), !self.phone.future.is_empty());
            let at = place(32.0);
            if back {
                if flat_button(ui, Id::new("bar-back"), at, 30.0, Icon::Back, 22.0, false, tr("Back", "Geri")) {
                    self.phone_back();
                }
            } else {
                icon(ui, Icon::Back, at, 22.0, alpha(WHITE, 60));
            }
            let at = place(32.0);
            if next {
                if flat_button(ui, Id::new("bar-forward"), at, 30.0, Icon::Right, 22.0, false, tr("Forward", "İleri")) {
                    self.phone_forward();
                }
            } else {
                icon(ui, Icon::Right, at, 22.0, alpha(WHITE, 60));
            }
            place(12.0);
        }
        let modes = w > 700.0;
        // En dar pencerede yer şarkıya kalır; ötekiler çalan ekranında da var.
        let compact = w < 400.0;
        if modes && flat_button(ui, Id::new("bar-shuffle"), place(34.0), 32.0, Icon::Shuffle, 18.0, self.queue.shuffle(), tr("Shuffle", "Karıştır")) {
            self.toggle_shuffle();
        }
        if !compact && flat_button(ui, Id::new("bar-prev"), place(38.0), 36.0, Icon::Prev, 25.0, false, tr("Previous", "Önceki")) {
            self.step(false, false);
        }
        let playing = self.state == PlayState::Playing;
        let (which, hint) = if playing { (Icon::Pause, tr("Pause", "Duraklat")) } else { (Icon::Play, tr("Play", "Çal")) };
        if flat_button(ui, Id::new("bar-play"), place(46.0), 44.0, which, 33.0, false, hint) {
            self.toggle_play();
        }
        if flat_button(ui, Id::new("bar-next"), place(38.0), 36.0, Icon::Next, 25.0, false, tr("Next", "Sonraki")) {
            self.step(true, false);
        }
        let repeat = self.queue.repeat;
        let which = if repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if modes && flat_button(ui, Id::new("bar-repeat"), place(34.0), 32.0, which, 18.0, repeat != Repeat::Off, tr("Repeat", "Tekrarla")) {
            self.cycle_repeat();
        }
        let left = x + 10.0;

        // Sağ: ses, sözler, sıradakiler.
        let mut right = rect.right() - if self.glass.bar_below { 30.0 } else { 26.0 };
        if !compact && flat_button(ui, Id::new("bar-queue"), pos2(right, cy), 34.0, Icon::Queue, 21.0, self.phone.drawer, tr("Up next", "Sıradakiler")) {
            self.phone.drawer = !self.phone.drawer;
        }
        right -= 36.0;
        if !compact && self.has_track() && flat_button(ui, Id::new("bar-lyrics"), pos2(right, cy), 34.0, Icon::Lyrics, 20.0, false, tr("Lyrics", "Sözler")) {
            self.phone.side = Side::Lyrics;
            self.phone.now.set(true, ui.ctx());
        }
        right -= 24.0;
        if compact {
            right = rect.right() - 4.0;
        }
        if w > 780.0 {
            self.bar_volume(ui, Rect::from_min_max(pos2(right - 122.0, cy - 14.0), pos2(right - 6.0, cy + 14.0)), "bar-volume");
            right -= 134.0;
        }
        let room = right - left - 6.0;
        if room > 60.0 {
            let width = room.min(600.0);
            let mid = ((left + right) / 2.0).round();
            self.display(ui, Rect::from_center_size(pos2(mid, cy), vec2(width, 50.0)));
        }
    }

    /// Ses simgesi (tıklayınca susturur) ve sürgüsü.
    pub(super) fn bar_volume(&mut self, ui: &Ui, rect: Rect, id: &str) {
        let muted = self.volume <= 0.001;
        let which = if muted { Icon::VolumeOff } else { Icon::Volume };
        let hint = if muted { tr("Unmute", "Sesi aç") } else { tr("Mute", "Sessize al") };
        let mut wanted = None;
        if flat_button(ui, Id::new((id, "mute")), pos2(rect.left() + 11.0, rect.center().y), 28.0, which, 18.0, false, hint) {
            wanted = Some(if muted { self.phone.loud.max(0.1) } else { 0.0 });
            if !muted {
                self.phone.loud = self.volume;
            }
        }
        let bar = Rect::from_min_max(pos2(rect.left() + 30.0, rect.top()), rect.max);
        if let Some((value, _)) = thin_slider(ui, Id::new((id, "slider")), bar, self.volume) {
            wanted = Some(value);
        }
        if let Some(volume) = wanted {
            self.volume = volume;
            if let Some(engine) = self.engine.as_mut() {
                engine.set_volume(volume);
            }
        }
    }

    /// Ortadaki gösterge: kapak, ad, sanatçı — albüm ve ilerleme.
    fn display(&mut self, ui: &mut Ui, rect: Rect) {
        ui.painter().rect_filled(rect, 10.0, alpha(WHITE, 15));
        let Some(track) = self.now_playing.clone().filter(|_| self.has_track()) else {
            logo(ui, Rect::from_center_size(rect.center(), vec2(26.0, 26.0)), 6.0);
            return;
        };
        let cover = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(42.0, 42.0));
        artwork(ui, &mut self.covers, Some(&track.path), &track.album, cover, 7.0);
        let response = tap(ui, Id::new("bar-cover"), cover);
        if response.hovered() {
            ui.painter().rect_filled(cover, 7.0, alpha(BG, 120));
            icon(ui, Icon::Up, cover.center(), 24.0, WHITE);
        }
        if response.on_hover_text(tr("Now playing", "Şimdi çalan")).clicked() {
            self.phone.now.set(true, ui.ctx());
        }
        let inner = Rect::from_min_max(pos2(cover.right() + 10.0, rect.top()), pos2(rect.right() - 10.0, rect.bottom()));
        if inner.width() < 40.0 {
            return;
        }
        let duration = self.duration().max(0.001);
        let position = self.seek_preview.unwrap_or_else(|| self.position()).clamp(0.0, duration);
        let (mut x0, mut x1) = (inner.left(), inner.right());
        let y = rect.bottom() - 8.0;
        if inner.width() > 180.0 {
            text(ui, pos2(x0, y), Align2::LEFT_CENTER, &fmt_time(position), 10.0, Weight::Regular, secondary(), 50.0);
            text(ui, pos2(x1, y), Align2::RIGHT_CENTER, &format!("-{}", fmt_time(duration - position)), 10.0, Weight::Regular, secondary(), 50.0);
            x0 += 38.0;
            x1 -= 38.0;
        }
        let bar = Rect::from_min_max(pos2(x0, y - 6.0), pos2(x1, y + 6.0));
        self.seek_bar(ui, Id::new("bar-seek"), bar, (position / duration) as f32, duration);

        let cx = inner.center().x;
        let title = text(ui, pos2(cx, rect.top() + 13.0), Align2::CENTER_CENTER, &track.title, 13.0, Weight::Semi, WHITE, inner.width());
        let album = album_key(&track).map(View::Album);
        if tap(ui, Id::new("bar-title"), title).on_hover_text(tr("Go to album", "Albüme git")).clicked() {
            if let Some(view) = album.clone() {
                self.go_view(view);
            }
        }
        self.artist_album(ui, "bar", pos2(cx, rect.top() + 28.0), Align2::CENTER_CENTER, 11.0, inner.width(), &track, album);
    }

    pub(super) fn seek_bar(&mut self, ui: &Ui, id: Id, rect: Rect, value: f32, duration: f64) {
        if let Some((value, released)) = thin_slider(ui, id, rect, value) {
            let secs = value as f64 * duration;
            self.seek_preview = (!released).then_some(secs);
            if released {
                self.seek_to(secs);
            }
        }
    }

    /// "Sanatçı — Albüm"; ikisi ayrı ayrı tıklanır.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn artist_album(&mut self, ui: &Ui, id: &str, at: egui::Pos2, anchor: Align2, size: f32, room: f32, track: &Track, album: Option<View>) {
        let artist = line(ui, &track.artist, size, Weight::Regular, secondary(), room);
        let dash = line(ui, " — ", size, Weight::Regular, tertiary(), 60.0);
        let left = room - artist.size().x - dash.size().x;
        let name = (!track.album.is_empty() && left > 30.0 && !track.artist.is_empty()).then(|| line(ui, &track.album, size, Weight::Regular, secondary(), left));
        let width = artist.size().x + name.as_ref().map_or(0.0, |n| dash.size().x + n.size().x);
        let min = anchor.anchor_size(at, vec2(width, artist.size().y)).min;
        let first = Rect::from_min_size(min, artist.size());
        let mut go = None;
        let underline = |rect: Rect| ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, egui::Stroke::new(1.0_f32, secondary()));
        let response = tap(ui, Id::new((id, "artist")), first);
        if response.hovered() {
            underline(first);
        }
        if response.on_hover_text(tr("Go to artist", "Sanatçıya git")).clicked() {
            go = Some(View::Artist(track.album_artist_or_artist().to_string()));
        }
        ui.painter().galley(first.min, artist, WHITE);
        if let Some(name) = name {
            let second = Rect::from_min_size(pos2(first.right() + dash.size().x, min.y), name.size());
            ui.painter().galley(first.right_top(), dash, WHITE);
            let response = tap(ui, Id::new((id, "album")), second);
            if response.hovered() {
                underline(second);
            }
            if response.on_hover_text(tr("Go to album", "Albüme git")).clicked() {
                go = album;
            }
            ui.painter().galley(second.min, name, WHITE);
        }
        if let Some(view) = go {
            self.phone.now.set(false, ui.ctx());
            self.go_view(view);
        }
    }

    // ---------------------------------------------------------------- sıradakiler

    fn queue_drawer(&mut self, ui: &mut Ui, rect: Rect) {
        pane(ui, &self.glass, rect, 20.0, 1.0);
        let (x0, x1) = (rect.left() + 18.0, rect.right() - 14.0);
        text(ui, pos2(x0, rect.top() + 26.0), Align2::LEFT_CENTER, tr("Up next", "Sıradakiler"), 17.0, Weight::Bold, WHITE, 200.0);
        if flat_button(ui, Id::new("drawer-close"), pos2(x1 - 10.0, rect.top() + 26.0), 30.0, Icon::Close, 19.0, false, tr("Close", "Kapat")) {
            self.phone.drawer = false;
        }
        let list = Rect::from_min_max(pos2(rect.left() + 8.0, rect.top() + 52.0), pos2(rect.right() - 8.0, rect.bottom() - 8.0));
        self.queue_list(ui, "drawer", list);
    }

    /// Sırada bekleyen şarkılar: tıklayınca çalar; üzerine gelince taşınır ya da çıkarılır.
    pub(super) fn queue_list(&mut self, ui: &mut Ui, id: &'static str, rect: Rect) {
        const H: f32 = 50.0;
        enum Act {
            Play(usize),
            Nudge(usize, bool),
            Remove(usize),
        }
        let current = self.playing.filter(|(pl, _)| *pl == QUEUE).map(|(_, i)| i);
        let mut upcoming = current.map(|c| self.queue.upcoming(c)).unwrap_or_default();
        // Liste tekrar ediyorsa sondan sonra baştaki şarkılar gelir; onlar yalnızca gösterilir.
        let movable = upcoming.len();
        if self.queue.repeat == Repeat::All {
            let mut at = upcoming.last().copied().or(current);
            while let Some(next) = at.and_then(|i| self.queue.next(i, false)).filter(|i| !upcoming.contains(i) && Some(*i) != current) {
                upcoming.push(next);
                at = Some(next);
            }
        }
        if upcoming.is_empty() {
            let message = tr("Nothing else is queued.", "Sırada başka şarkı yok.");
            paragraph(ui, pos2(rect.center().x, rect.top() + 40.0), message, 13.5, Weight::Regular, secondary(), rect.width() - 40.0);
            return;
        }
        let mut act = None;
        let mut child = ui.new_child(UiBuilder::new().id_salt((id, "queue")).max_rect(rect));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        child.style_mut().spacing.scroll = egui::style::ScrollStyle::thin();
        ScrollArea::vertical().id_salt((id, "queue-scroll")).auto_shrink([false, false]).show(&mut child, |ui| {
            let area = ui.available_rect_before_wrap();
            for row in visible(ui, area.top(), H, upcoming.len()) {
                let index = upcoming[row];
                let Some(track) = self.queue.tracks.get(index).cloned() else { continue };
                let line = Rect::from_min_size(pos2(area.left(), area.top() + row as f32 * H), vec2(area.width(), H));
                let response = tap(ui, Id::new((id, "queue-row", index)), line);
                let hot = ui.rect_contains_pointer(line);
                if hot {
                    ui.painter().rect_filled(line.shrink2(vec2(0.0, 1.0)), 9.0, alpha(WHITE, 18));
                }
                if response.double_clicked() || response.clicked() {
                    act = Some(Act::Play(index));
                }
                let cy = line.center().y;
                let cover = Rect::from_center_size(pos2(line.left() + 28.0, cy), vec2(36.0, 36.0));
                artwork(ui, &mut self.covers, Some(&track.path), &track.title, cover, 6.0);
                let tools = hot && row < movable;
                let room = line.width() - 58.0 - if tools { 92.0 } else { 12.0 };
                text(ui, pos2(line.left() + 56.0, cy - 1.0), Align2::LEFT_BOTTOM, &track.title, 13.5, Weight::Regular, WHITE, room);
                text(ui, pos2(line.left() + 56.0, cy + 1.0), Align2::LEFT_TOP, &track.artist, 11.5, Weight::Regular, secondary(), room);
                if !tools {
                    continue;
                }
                let button = |name: &str, x: f32, which: Icon, hint: &str| {
                    flat_button(ui, Id::new((id, name, index)), pos2(line.right() - x, cy), 26.0, which, 18.0, false, hint)
                };
                if row > 0 && button("queue-up", 74.0, Icon::Up, tr("Move up", "Yukarı taşı")) {
                    act = Some(Act::Nudge(index, true));
                }
                if row + 1 < movable && button("queue-down", 46.0, Icon::Down, tr("Move down", "Aşağı taşı")) {
                    act = Some(Act::Nudge(index, false));
                }
                if button("queue-remove", 18.0, Icon::Close, tr("Remove from the queue", "Sıradan çıkar")) {
                    act = Some(Act::Remove(index));
                }
            }
            let bottom = area.top() + upcoming.len() as f32 * H + 10.0;
            ui.allocate_rect(Rect::from_min_max(area.min, pos2(area.right(), bottom)), Sense::hover());
        });
        match act {
            Some(Act::Play(index)) => self.play_at(QUEUE, index),
            Some(Act::Nudge(index, earlier)) => self.queue.nudge(index, earlier),
            Some(Act::Remove(index)) => self.remove_from_queue(index),
            None => {}
        }
    }

    // ---------------------------------------------------------------- liste, albüm ve sanatçı başlığı

    /// Geniş sayfa başlığı: solda kapak, sağında ad ve düğmeler.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn wide_hero(&mut self, ui: &mut Ui, x0: f32, x1: f32, top: f32, card: &Card, list: Option<&ListId>, all: &Rc<Vec<Track>>, shown: &Rc<Vec<Track>>) -> f32 {
        let artist_page = matches!(card.view, View::Artist(_));
        let size = if artist_page { 176.0 } else { 224.0_f32.min((x1 - x0) * 0.4) };
        let mut left = x0;
        let mut y = top + 6.0;
        let mut bottom = y + size;
        if artist_page {
            // Sanatçının kapağı bulanıklaşıp başlığın zemini olur.
            let band = Rect::from_min_max(pos2(x0, y), pos2(x1, y + 264.0));
            artwork(ui, &mut self.covers, card.covers.first().map(PathBuf::as_path), &card.title, band, 20.0);
            glass::frost(ui, &self.glass, band, 20.0);
            left += 32.0;
            y = band.bottom() - 32.0 - size;
            bottom = band.bottom() - 32.0;
        }
        let cover = Rect::from_min_size(pos2(left, y), vec2(size, size));
        shadow(ui, cover, if artist_page { size / 2.0 } else { 12.0 }, 34.0);
        if artist_page {
            artwork(ui, &mut self.covers, card.covers.first().map(PathBuf::as_path), &card.title, cover, size / 2.0);
        } else {
            collage(ui, &mut self.covers, &card.covers, &card.title, cover, 12.0);
        }

        let tx = cover.right() + 28.0;
        let room = x1 - tx - if artist_page { 24.0 } else { 0.0 };
        // Yazılar ve düğmeler kapağın altına yaslanır.
        let button_y = bottom - 36.0;
        let mut line_y = button_y - 16.0;
        if let Some((status, retry)) = self.download_status(&card.view, all) {
            let color = if retry { accent() } else { secondary() };
            if link(ui, Id::new("wide-retry"), pos2(tx, line_y), Align2::LEFT_BOTTOM, &status, 14.0, Weight::Regular, color) && retry {
                self.retry_downloads();
            }
            line_y -= 20.0;
        }
        let mut info = format!("{} · {}", songs_text(all.len()), length_text(card.secs));
        if card.year > 0 {
            info = format!("{} · {info}", card.year);
        }
        line_y = text(ui, pos2(tx, line_y), Align2::LEFT_BOTTOM, &info, 15.0, Weight::Regular, secondary(), room).top() - 5.0;
        if !card.artist.is_empty() {
            let artist = line(ui, &card.artist, 20.0, Weight::Semi, accent(), room);
            let rect = Align2::LEFT_BOTTOM.anchor_size(pos2(tx, line_y), artist.size());
            if tap(ui, Id::new("wide-artist"), rect).on_hover_text(tr("Go to artist", "Sanatçıya git")).clicked() {
                self.open_view(View::Artist(card.artist.clone()));
            }
            ui.painter().galley(rect.min, artist, WHITE);
            line_y = rect.top() - 4.0;
        }
        // Uzun ad kesilmek yerine önce küçülür.
        let title_room = room - if list.is_some() { 34.0 } else { 0.0 };
        let sizes: &[f32] = if artist_page { &[40.0, 32.0, 26.0, 22.0] } else { &[31.0, 26.0, 22.0] };
        let fits = |size: &&f32| line(ui, card.shown_title(), **size, Weight::Bold, WHITE, f32::INFINITY).size().x <= title_room;
        let title_size = sizes.iter().find(fits).copied().unwrap_or(22.0);
        let title = line(ui, card.shown_title(), title_size, Weight::Bold, WHITE, title_room);
        let rect = Align2::LEFT_BOTTOM.anchor_size(pos2(tx, line_y), title.size());
        ui.painter().galley(rect.min, title, WHITE);
        if let Some(id) = list {
            let at = pos2(rect.right() + 18.0, rect.center().y);
            if flat_button(ui, Id::new("wide-rename"), at, 30.0, Icon::Edit, 17.0, true, tr("Rename", "Adını değiştir")) {
                self.open_sheet(Sheet::Name { purpose: NameFor::Rename(id.clone()), text: card.title.clone() });
            }
        }

        let button = |i: f32, w: f32| Rect::from_min_size(pos2(tx + i * 134.0, button_y), vec2(w, 36.0));
        let enabled = !shown.is_empty();
        if pill_button(ui, Id::new("wide-play"), button(0.0, 124.0), Icon::Play, tr("Play", "Çal"), true, enabled) {
            self.play_all(shown, false);
        }
        if pill_button(ui, Id::new("wide-shuffle"), button(1.0, 124.0), Icon::Shuffle, tr("Shuffle", "Karıştır"), false, enabled) {
            self.play_all(shown, true);
        }
        if list.is_some() && room > 410.0 && pill_button(ui, Id::new("wide-add"), button(2.0, 138.0), Icon::Plus, tr("Add Songs", "Şarkı Ekle"), false, true) {
            self.open_adder();
        }
        bottom + if artist_page { 32.0 + 24.0 } else { 28.0 }
    }

    /// Kartın şarkılarını hemen çalar.
    pub(super) fn play_card(&mut self, view: &View) {
        let rows = self.rows("card", Some(view.clone()), "", Sort::ListOrder);
        self.play_all(&rows, false);
    }
}

/// Çalan ekranının sağında ne gösterildiği.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Side {
    #[default]
    Lyrics,
    Queue,
    Album,
}

/// Söz satırının, söylenen satıra uzaklığına göre opaklığı.
fn lyric_alpha(distance: usize) -> f32 {
    match distance {
        0 => 1.0,
        1 => 0.46,
        2 => 0.36,
        3 => 0.28,
        _ => 0.2,
    }
}

impl App {
    // ---------------------------------------------------------------- çalan ekranı

    fn glass_now(&mut self, ctx: &egui::Context) {
        if self.phone.now.is_open() && !self.has_track() {
            self.phone.now.set(false, ctx);
        }
        // Dar pencerede telefonun tek sütunlu çalan ekranı kullanılır.
        if ctx.screen_rect().width() < NARROW_BELOW {
            return desktop_page(0.0, || self.ui_now(ctx));
        }
        let t = if self.glass.still { f32::from(self.phone.now.is_open()) } else { self.phone.now.progress(ctx) };
        let Some(track) = self.now_playing.clone().filter(|_| t > 0.0) else { return };
        let screen = ctx.screen_rect();
        // Zemin yalnızca çalarken akar; duraklatınca olduğu yerde kalır.
        let id = Id::new("glass-now-time");
        let mut time: f64 = ctx.data_mut(|d| d.get_temp(id)).unwrap_or(0.0);
        if self.state == PlayState::Playing && !self.glass.still {
            time += ctx.input(|i| i.stable_dt).min(0.1) as f64;
            ctx.data_mut(|d| d.insert_temp(id, time));
        }
        let colors = self.field_colors(ctx).map(|c| mix(c, Color32::BLACK, 0.25));
        let rect = screen.translate(vec2(0.0, ((1.0 - t) * screen.height()).round()));
        Area::new(Id::new("glass-now")).order(Order::Foreground).fixed_pos(pos2(0.0, 0.0)).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(screen);
            ui.allocate_rect(rect, Sense::click_and_drag());
            glass::field(ui, rect, mix(colors[0], Color32::from_rgb(10, 10, 14), 0.62), colors, 0.85, time, 1.0);
            // Yazılar parlak kapaklarda da okunsun.
            ui.painter().rect_filled(rect, 0.0, alpha(Color32::BLACK, 70));

            let close = pos2(rect.left() + 34.0, rect.top() + 32.0);
            if flat_button(ui, Id::new("glass-now-close"), close, 38.0, Icon::Down, 28.0, false, tr("Close (Esc)", "Kapat (Esc)")) {
                self.phone.now.set(false, ctx);
            }
            let tabs = 74.0;
            let width = (screen.width() * 0.34).min(440.0).min(screen.height() - tabs - 270.0).max(380.0);
            let art = width.min(screen.height() - tabs - 270.0).max(120.0);
            let cx = rect.left() + screen.width() * 0.27;
            let column = Rect::from_center_size(pos2(cx.round(), rect.top() + (screen.height() - tabs * 0.4) / 2.0), vec2(width, art + 186.0));
            self.now_column(ui, column, art, &track);

            let side = Rect::from_min_max(
                pos2(rect.left() + screen.width() * 0.52, rect.top() + 48.0),
                pos2(rect.right() - 48.0, rect.bottom() - tabs - 18.0),
            );
            match self.phone.side {
                Side::Lyrics => self.big_lyrics(ui, side),
                Side::Queue => self.queue_list(ui, "now", side.shrink2(vec2(0.0, 12.0))),
                Side::Album => self.now_album(ui, side.shrink2(vec2(0.0, 12.0)), &track),
            }
            self.side_tabs(ui, pos2(side.center().x, rect.bottom() - 46.0));
        });
    }

    /// Kapak, ad, ilerleme ve tek satırda bütün düğmeler.
    fn now_column(&mut self, ui: &mut Ui, rect: Rect, art: f32, track: &Track) {
        let (x0, x1, cx) = (rect.left(), rect.right(), rect.center().x);
        let playing = self.state == PlayState::Playing;
        let secs = if self.glass.still { 0.0 } else { 0.3 };
        let scale = ui.ctx().animate_value_with_time(Id::new("glass-now-art"), if playing { 1.0 } else { 0.9 }, secs);
        let cover = Rect::from_center_size(pos2(cx, rect.top() + art / 2.0), vec2(art, art) * scale);
        shadow(ui, cover, 14.0, 60.0 * scale);
        big_artwork(ui, &mut self.covers, self.cover.as_ref(), Some(&track.path), &track.album, cover, 14.0);

        let mut y = rect.top() + art + 34.0;
        let album = album_key(track).map(View::Album);
        let title = text(ui, pos2(x0, y), Align2::LEFT_CENTER, &track.title, 22.0, Weight::Bold, WHITE, x1 - x0);
        if tap(ui, Id::new("glass-now-title"), title).on_hover_text(tr("Go to album", "Albüme git")).clicked() {
            if let Some(view) = album.clone() {
                self.phone.now.set(false, ui.ctx());
                self.go_view(view);
            }
        }
        y += 26.0;
        self.artist_album(ui, "glass-now", pos2(x0, y), Align2::LEFT_CENTER, 15.0, x1 - x0, track, album);
        y += 32.0;
        let duration = self.duration().max(0.001);
        let position = self.seek_preview.unwrap_or_else(|| self.position()).clamp(0.0, duration);
        let bar = Rect::from_center_size(pos2(cx, y), vec2(x1 - x0, 18.0));
        self.seek_bar(ui, Id::new("glass-now-seek"), bar, (position / duration) as f32, duration);
        y += 16.0;
        text(ui, pos2(x0, y), Align2::LEFT_CENTER, &fmt_time(position), 11.0, Weight::Regular, secondary(), 80.0);
        text(ui, pos2(x1, y), Align2::RIGHT_CENTER, &format!("-{}", fmt_time(duration - position)), 11.0, Weight::Regular, secondary(), 80.0);

        y += 42.0;
        self.bar_volume(ui, Rect::from_min_max(pos2(x0 - 4.0, y - 14.0), pos2(x0 + 84.0, y + 14.0)), "glass-now-volume");
        let repeat = self.queue.repeat;
        let at = |dx: f32| pos2(cx + dx, y);
        if flat_button(ui, Id::new("gn-shuffle"), at(-84.0), 34.0, Icon::Shuffle, 19.0, self.queue.shuffle(), tr("Shuffle", "Karıştır")) {
            self.toggle_shuffle();
        }
        if flat_button(ui, Id::new("gn-prev"), at(-46.0), 40.0, Icon::Prev, 30.0, false, tr("Previous", "Önceki")) {
            self.step(false, false);
        }
        let (which, hint) = if playing { (Icon::Pause, tr("Pause", "Duraklat")) } else { (Icon::Play, tr("Play", "Çal")) };
        if flat_button(ui, Id::new("gn-play"), at(0.0), 50.0, which, 42.0, false, hint) {
            self.toggle_play();
        }
        if flat_button(ui, Id::new("gn-next"), at(46.0), 40.0, Icon::Next, 30.0, false, tr("Next", "Sonraki")) {
            self.step(true, false);
        }
        let which = if repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if flat_button(ui, Id::new("gn-repeat"), at(84.0), 34.0, which, 19.0, repeat != Repeat::Off, tr("Repeat", "Tekrarla")) {
            self.cycle_repeat();
        }
        let loved = self.stats.is_favorite(track);
        let (which, hint) = if loved { (Icon::Heart, tr("Remove from Favorites", "Favorilerden çıkar")) } else { (Icon::HeartOutline, tr("Add to Favorites", "Favorilere ekle")) };
        if flat_button(ui, Id::new("gn-heart"), pos2(x1 - 48.0, y), 34.0, which, 20.0, loved, hint) {
            self.toggle_favorite(track);
        }
        if flat_button(ui, Id::new("gn-more"), pos2(x1 - 13.0, y), 34.0, Icon::More, 21.0, false, tr("Options", "Seçenekler")) {
            self.open_sheet(Sheet::Track { track: Box::new(track.clone()), from: None });
        }
    }

    /// Alttaki üçlü cam sekme.
    fn side_tabs(&mut self, ui: &mut Ui, center: egui::Pos2) {
        const W: f32 = 104.0;
        let tabs = [
            (Side::Lyrics, tr("Lyrics", "Sözler")),
            (Side::Queue, tr("Up next", "Sıradakiler")),
            (Side::Album, tr("Album", "Albüm")),
        ];
        let rect = Rect::from_center_size(center, vec2(W * 3.0 + 8.0, 40.0));
        pane(ui, &self.glass, rect, 20.0, 1.0);
        let at = tabs.iter().position(|(side, _)| *side == self.phone.side).unwrap_or(0);
        let secs = if self.glass.still { 0.0 } else { 0.18 };
        let x = ui.ctx().animate_value_with_time(Id::new("glass-side-tab"), at as f32, secs);
        let marker = Rect::from_min_size(rect.min + vec2(4.0 + x * W, 4.0), vec2(W, 32.0));
        ui.painter().rect_filled(marker, 16.0, alpha(WHITE, 46));
        for (i, (side, label)) in tabs.into_iter().enumerate() {
            let cell = Rect::from_min_size(rect.min + vec2(4.0 + i as f32 * W, 4.0), vec2(W, 32.0));
            let color = if i == at { WHITE } else { alpha(WHITE, 170) };
            text(ui, cell.center(), Align2::CENTER_CENTER, label, 13.0, Weight::Semi, color, W - 10.0);
            if tap(ui, Id::new(("glass-side", i)), cell).clicked() {
                self.phone.side = side;
            }
        }
    }

    /// Çalan şarkının albümü; çalan parça vurgulu.
    fn now_album(&mut self, ui: &mut Ui, rect: Rect, track: &Track) {
        const H: f32 = 44.0;
        let Some(key) = album_key(track) else {
            let message = tr("This song has no album.", "Bu şarkının albüm bilgisi yok.");
            paragraph(ui, pos2(rect.center().x, rect.center().y - 10.0), message, 16.0, Weight::Regular, secondary(), rect.width());
            return;
        };
        let rows = self.rows("now-album", Some(View::Album(key)), "", Sort::ListOrder);
        let mut play = None;
        let mut child = ui.new_child(UiBuilder::new().id_salt("now-album").max_rect(rect));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        child.style_mut().spacing.scroll = egui::style::ScrollStyle::thin();
        ScrollArea::vertical().id_salt("now-album-scroll").auto_shrink([false, false]).show(&mut child, |ui| {
            let area = ui.available_rect_before_wrap();
            for i in visible(ui, area.top(), H, rows.len()) {
                let row = Rect::from_min_size(pos2(area.left(), area.top() + i as f32 * H), vec2(area.width() - 10.0, H));
                let response = tap(ui, Id::new(("now-album-row", i)), row);
                let here = super::same_song(&rows[i], track);
                if here || response.hovered() {
                    ui.painter().rect_filled(row.shrink2(vec2(0.0, 1.0)), 9.0, alpha(WHITE, if here { 38 } else { 18 }));
                }
                let cy = row.center().y;
                if here {
                    playing_bars(ui, pos2(row.left() + 22.0, cy), self.state == PlayState::Playing);
                } else {
                    let number = rows[i].track_no.unwrap_or(i as u32 + 1).to_string();
                    text(ui, pos2(row.left() + 22.0, cy), Align2::CENTER_CENTER, &number, 13.0, Weight::Regular, secondary(), 40.0);
                }
                let time = text(ui, pos2(row.right() - 14.0, cy), Align2::RIGHT_CENTER, &fmt_time(rows[i].duration_secs), 12.0, Weight::Regular, secondary(), 70.0);
                let weight = if here { Weight::Semi } else { Weight::Regular };
                text(ui, pos2(row.left() + 46.0, cy), Align2::LEFT_CENTER, &rows[i].title, 14.5, weight, WHITE, time.left() - row.left() - 60.0);
                if response.clicked() {
                    play = Some(i);
                }
            }
            ui.allocate_rect(Rect::from_min_size(area.min, vec2(area.width(), rows.len() as f32 * H + 10.0)), Sense::hover());
        });
        if let Some(i) = play {
            self.play_rows(&rows, i, None);
        }
    }

    /// Büyük, kendiliğinden ortalanan sözler. Satıra tıklamak o ana sarar.
    fn big_lyrics(&mut self, ui: &mut Ui, rect: Rect) {
        const GAP_Y: f32 = 20.0;
        let Some(lyrics) = &self.lyrics else {
            let searching = self.enricher.pending() > 0 || self.lyrics_loading;
            let message = if searching { tr("Searching for lyrics…", "Söz aranıyor…") } else { tr("No lyrics found for this song.", "Bu şarkı için söz bulunamadı.") };
            paragraph(ui, pos2(rect.center().x, rect.center().y - 30.0), message, 17.0, Weight::Regular, secondary(), rect.width());
            let button = Rect::from_center_size(pos2(rect.center().x, rect.center().y + 24.0), vec2(180.0, 36.0));
            if !searching && pill_button(ui, Id::new("glass-find-lyrics"), button, Icon::Search, tr("Search online", "İnternette ara"), false, true) {
                self.fetch_lyrics_online();
            }
            return;
        };
        let synced = lyrics.synced;
        let current = lyrics.current_index(self.position()).filter(|_| synced);
        let size = if synced { 28.0 } else { 20.0 };
        let room = rect.width() - 24.0;
        let ctx = ui.ctx().clone();

        let mut tops = Vec::with_capacity(lyrics.lines.len());
        let mut height = 0.0;
        let galleys: Vec<_> = lyrics
            .lines
            .iter()
            .map(|l| {
                let words = if l.text.is_empty() { "♪" } else { l.text.as_str() };
                let galley = ui.fonts(|f| f.layout(words.to_string(), font(size, Weight::Bold), egui::Color32::PLACEHOLDER, room));
                tops.push(height);
                height += galley.size().y + if synced { GAP_Y } else { 8.0 };
                galley
            })
            .collect();

        // Fareyle kaydırınca birkaç saniye serbest kalır, sonra çalan satıra döner.
        let id = Id::new("glass-lyrics");
        let track = self.now_playing.as_ref().map(|t| t.path.clone());
        let (mut offset, mut free, owner): (f32, f64, Option<PathBuf>) = ctx.data_mut(|d| d.get_temp(id)).unwrap_or((0.0, 0.0, None));
        let now = ui.input(|i| i.time);
        let middle = rect.height() * 0.38;
        let end = (height - rect.height() * 0.5).max(0.0);
        let target = current.map_or(-24.0, |i| tops[i] + galleys[i].size().y / 2.0 - middle);
        if owner != track {
            (offset, free) = (target, 0.0);
        }
        if ui.rect_contains_pointer(rect) {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                offset = (offset - wheel).clamp(-middle, end.max(0.0));
                free = now + 3.5;
            }
        }
        if synced && now >= free && current.is_some() {
            let dt = ui.input(|i| i.stable_dt).min(0.05);
            let step = if self.glass.still { 1.0 } else { 1.0 - (-dt * 7.0).exp() };
            offset += (target - offset) * step;
            if (target - offset).abs() > 0.4 {
                ctx.request_repaint();
            }
        }
        ctx.data_mut(|d| d.insert_temp(id, (offset, free, track)));

        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let mut jump = None;
        for (i, galley) in galleys.into_iter().enumerate() {
            let line = Rect::from_min_size(pos2(rect.left() + 12.0, rect.top() + tops[i] - offset), galley.size());
            if line.bottom() < rect.top() || line.top() > rect.bottom() {
                continue;
            }
            let away = current.map_or(1, |c| c.abs_diff(i));
            let wanted = if !synced { 0.92 } else { lyric_alpha(away) };
            let mut strength = ctx.animate_value_with_time(id.with(i), wanted, if self.glass.still { 0.0 } else { 0.3 });
            if let Some(time) = lyrics.lines[i].time.filter(|_| synced) {
                let response = tap(ui, id.with(("line", i)), line.expand2(vec2(10.0, GAP_Y / 2.0)).intersect(rect));
                if response.hovered() {
                    strength = strength.max(0.75);
                }
                if response.clicked() {
                    jump = Some(time);
                }
            }
            // Üst ve alt kenarda yumuşakça kaybolur.
            let edge = ((line.center().y - rect.top()) / 70.0).min((rect.bottom() - line.center().y) / 90.0).clamp(0.0, 1.0);
            painter.galley_with_override_text_color(line.min, galley, WHITE.gamma_multiply(strength * edge));
        }
        if let Some(time) = jump {
            ctx.data_mut(|d| d.insert_temp(id, (offset, 0.0f64, self.now_playing.as_ref().map(|t| t.path.clone()))));
            self.seek_to(time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_accents_stay_readable() {
        for color in [Color32::from_rgb(10, 40, 110), Color32::from_rgb(90, 10, 10), Color32::from_rgb(200, 170, 90)] {
            assert!(luma(readable(color)) >= 0.44, "{color:?}");
        }
        assert_eq!(readable(Color32::from_rgb(200, 170, 90)), Color32::from_rgb(200, 170, 90));
    }

    #[test]
    fn lyrics_fade_with_distance() {
        let steps: Vec<f32> = (0..6).map(lyric_alpha).collect();
        assert_eq!(steps[0], 1.0);
        assert!(steps.windows(2).all(|w| w[0] >= w[1]) && steps[5] > 0.1);
    }
}
