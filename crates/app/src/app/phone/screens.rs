//! Ana ekranlar: giriş, "Müziğim", liste/albüm/tür içi ve şarkı ekleme.
//! Bütün konumlar elle hesaplanır; ölçüler telefondakiyle aynıdır.

use std::rc::Rc;

use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Key, Rect, ScrollArea, Sense, Ui, UiBuilder};
use oxitune_core::{fmt_time, tr, Track};

use super::draw::{self, *};
use super::home::section_title;
use super::shell::pill_button;
use super::{collections, length_text, matches, same_song, songs_text, Card, Confirm, ListId, NameFor, Sheet, Sort, Tab, View};
use crate::app::{App, PlayState};

/// Geniş pencerede içerik bu genişlikleri aşmaz ve ortada durur.
pub(super) const HOME_W: f32 = 1060.0;
const DETAIL_W: f32 = 760.0;
pub(super) const SIDE: f32 = 20.0;

/// Satırın en sağında ne durduğu.
#[derive(Clone, Copy, PartialEq)]
enum Trail {
    More,
    Plus,
    Check,
    Busy,
}

enum Hit {
    None,
    Open,
    Trail,
}

struct Row<'a> {
    index: usize,
    track: &'a Track,
    subtitle: &'a str,
    cover: bool,
    trail: Trail,
}

impl Row<'_> {
    fn height(cover: bool) -> f32 {
        match (glass(), cover) {
            (true, true) => 52.0,
            (true, false) => 44.0,
            (false, true) => 62.0,
            (false, false) => 56.0,
        }
    }
}

/// Sayfa için siyah zeminli alt yüzey; alttaki ekrana tıklama geçirmez.
pub(super) fn page(ui: &mut Ui, name: &str, rect: Rect) -> Ui {
    let clip = ui.clip_rect().intersect(rect);
    let mut child = ui.new_child(UiBuilder::new().id_salt(name).max_rect(rect));
    child.set_clip_rect(clip);
    child.painter().rect_filled(rect, 0.0, BG);
    child.interact(rect, Id::new(("phone-page", name)), Sense::click_and_drag());
    child
}

/// Ortalanmış, kaydırılabilen sütun. `add` sol, sağ ve üst kenarı alır,
/// içeriğin bittiği yüksekliği döndürür.
pub(super) fn column(ui: &mut Ui, salt: impl std::hash::Hash, max_w: f32, add: impl FnOnce(&mut Ui, f32, f32, f32) -> f32) {
    ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(ui, |ui| {
        let area = ui.available_rect_before_wrap();
        let width = (area.width() - 2.0 * SIDE).min(max_w);
        let x0 = (area.center().x - width / 2.0).round();
        let bottom = add(ui, x0, x0 + width, area.top() + top_inset());
        ui.allocate_rect(Rect::from_min_max(area.min, pos2(area.right(), bottom)), Sense::hover());
    });
}

fn subtitle(track: &Track) -> String {
    [track.artist.as_str(), track.album.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

impl App {
    pub(in crate::app) fn ui_phone(&mut self, ctx: &egui::Context) {
        set_glass(self.is_glass());
        if self.is_glass() {
            return self.ui_glass(ctx);
        }
        set_accent(ACCENT);
        self.covers.begin_frame(ctx);
        self.phone_refresh();
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)).show(ctx, |ui| {
            let full = ui.max_rect();
            if !self.server.connected() && !self.phone.local_only {
                self.login_screen(ui, full);
            } else {
                self.main_screens(ui, full);
            }
        });
        self.ui_mini(ctx);
        self.ui_now(ctx);
        self.ui_sheet(ctx);
        self.ui_toast(ctx);
    }

    /// iOS tarzı itme geçişi: yeni sayfa sağdan gelir, alttaki hafifçe sola kayıp kararır.
    fn main_screens(&mut self, ui: &mut Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        if self.phone.now.progress(&ctx) >= 1.0 {
            return; // Çalan ekranı her şeyi örtüyor.
        }
        let detail = self.phone.detail_slide.progress(&ctx);
        let settings = self.phone.settings.progress(&ctx);
        let adder = self.phone.adder.progress(&ctx);
        let upload = self.upload.slide.progress(&ctx);
        let vinyra = self.vinyra.slide.progress(&ctx);
        let rule = self.phone.rule_slide.progress(&ctx);
        let w = full.width();
        let under = |ui: &Ui, rect: Rect, t: f32| {
            if t > 0.0 {
                ui.painter().rect_filled(rect, 0.0, alpha(BG, (150.0 * t) as u8));
            }
        };

        if adder < 1.0 && upload < 1.0 && vinyra < 1.0 && rule < 1.0 {
            if detail < 1.0 && settings < 1.0 {
                let shift = detail.max(settings) * w / 4.0;
                let mut home = page(ui, "home", full.translate(vec2(-shift.round(), 0.0)));
                self.home_screen(&mut home);
                under(ui, full, detail.max(settings));
            }
            if detail > 0.0 && settings < 1.0 {
                let mut page = page(ui, "detail", full.translate(vec2(((1.0 - detail) * w).round(), 0.0)));
                match self.phone.detail.clone() {
                    Some(View::Folder(id)) => self.folder_screen(&mut page, &id),
                    _ => self.detail_screen(&mut page),
                }
            }
            if settings > 0.0 {
                let mut page = page(ui, "settings", full.translate(vec2(((1.0 - settings) * w).round(), 0.0)));
                self.settings_screen(&mut page);
            }
        }
        if adder > 0.0 {
            let mut page = page(ui, "adder", full.translate(vec2(0.0, ((1.0 - adder) * full.height()).round())));
            self.adder_screen(&mut page);
        }
        if rule > 0.0 {
            let mut page = page(ui, "rule", full.translate(vec2(0.0, ((1.0 - rule) * full.height()).round())));
            self.rule_screen(&mut page);
        }
        if upload > 0.0 {
            let mut page = page(ui, "upload", full.translate(vec2(0.0, ((1.0 - upload) * full.height()).round())));
            self.upload_screen(&mut page);
        }
        if vinyra > 0.0 {
            let mut page = page(ui, "vinyra", full.translate(vec2(0.0, ((1.0 - vinyra) * full.height()).round())));
            self.vinyra_screen(&mut page);
        }
    }

    /// Listelerin altında mini çalara yer bırakır.
    pub(super) fn bottom_pad(&self) -> f32 {
        if glass() {
            return if self.glass.bar_below { 108.0 } else { 32.0 };
        }
        if self.has_track() {
            96.0
        } else {
            24.0
        }
    }

    pub(super) fn has_track(&self) -> bool {
        self.now_playing.is_some() && self.playing.is_some()
    }

    // ---------------------------------------------------------------- giriş

    pub(super) fn login_screen(&mut self, ui: &mut Ui, full: Rect) {
        let now = ui.input(|i| i.time);
        let height = 470.0 + if self.phone.show_server { 50.0 } else { 0.0 };
        let mut submit = false;
        column(ui, "login", 332.0, |ui, x0, x1, top| {
            let cx = (x0 + x1) / 2.0;
            let width = x1 - x0;
            let mut y = (top + (full.height() - height) / 2.0).max(top + 24.0);
            logo(ui, Rect::from_min_size(pos2(cx - 46.0, y), vec2(92.0, 92.0)), 21.0);
            y += 112.0;
            y = text(ui, pos2(cx, y), Align2::CENTER_TOP, "Oxitune", 34.0, Weight::Bold, WHITE, width).bottom() + 4.0;
            let slogan = tr("Your music, everywhere.", "Müziğin, her yerde.");
            y = text(ui, pos2(cx, y), Align2::CENTER_TOP, slogan, 17.0, Weight::Regular, secondary(), width).bottom() + 32.0;

            // Hatalı girişte alanlar iki yana sallanır.
            let shake = self.phone.shake_at.map_or(0.0, |at| {
                let t = ((now - at) / 0.33) as f32;
                if (0.0..1.0).contains(&t) {
                    ui.ctx().request_repaint();
                    (t * 5.0 * std::f32::consts::PI).sin() * 14.0 * (1.0 - t)
                } else {
                    0.0
                }
            });
            let rows = if self.phone.show_server { 3 } else { 2 };
            let group = Rect::from_min_size(pos2(x0 + shake, y), vec2(width, 50.0 * rows as f32));
            ui.painter().rect_filled(group, 12.0, elevated());
            let cell = |i: usize| {
                let min = pos2(group.left() + 16.0, group.top() + 50.0 * i as f32);
                Rect::from_min_size(min, vec2(width - 32.0, 50.0))
            };
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            let hint = tertiary();
            let user = field(ui, Id::new("login-user"), cell(0), &mut self.server.form_user, tr("Username", "Kullanıcı adı"), hint, false);
            let password_id = Id::new("login-password");
            if user.lost_focus() && enter {
                ui.memory_mut(|m| m.request_focus(password_id));
            }
            hairline(ui, group.left() + 16.0, group.right(), group.top() + 50.0);
            let password = field(ui, password_id, cell(1), &mut self.server.form_password, tr("Password", "Parola"), hint, true);
            submit |= password.lost_focus() && enter;
            if self.phone.show_server {
                hairline(ui, group.left() + 16.0, group.right(), group.top() + 100.0);
                let label = tr("Server address", "Sunucu adresi");
                let server = field(ui, Id::new("login-server"), cell(2), &mut self.server.form_url, label, hint, false);
                submit |= server.lost_focus() && enter;
            }
            y = group.bottom() + 10.0;
            let error = paragraph(ui, pos2(cx, y), &self.server.note, 14.0, Weight::Regular, accent(), width);
            y += error.max(20.0) + 8.0;

            let busy = self.server.syncing();
            let button = Rect::from_min_size(pos2(x0, y), vec2(width, 50.0));
            let response = tap(ui, Id::new("login-go"), button);
            let scale = if busy { 1.0 } else { bounce(ui, &response, 0.97) };
            ui.painter().rect_filled(scaled(button, scale), 12.0, if busy { alpha(accent(), 153) } else { accent() });
            if busy {
                spinner(ui, button.center(), 20.0, 2.5, WHITE);
            } else {
                let label = tr("Sign In", "Giriş Yap");
                text(ui, button.center(), Align2::CENTER_CENTER, label, 17.0, Weight::Semi, WHITE, width);
            }
            submit |= response.clicked();
            submit &= !busy;
            y += 50.0 + 26.0;

            let toggle = if self.phone.show_server {
                tr("Hide server address", "Sunucu adresini gizle")
            } else {
                tr("Server address", "Sunucu adresi")
            };
            if link(ui, Id::new("login-server-toggle"), pos2(cx, y), Align2::CENTER_TOP, toggle, 13.0, Weight::Regular, secondary()) {
                self.phone.show_server = !self.phone.show_server;
            }
            y += 34.0;
            let offline = tr("Use without a server", "Sunucusuz kullan");
            if link(ui, Id::new("login-local"), pos2(cx, y), Align2::CENTER_TOP, offline, 13.0, Weight::Regular, secondary()) {
                self.phone.local_only = true;
            }
            y + 40.0
        });
        if submit {
            self.submit_sign_in();
        }
    }

    // ---------------------------------------------------------------- ana ekran

    fn home_screen(&mut self, ui: &mut Ui) {
        let tab = self.phone.tab;
        let searching = !self.phone.query.trim().is_empty();
        let salt = if searching { "search".to_string() } else { format!("{tab:?}") };
        column(ui, salt, HOME_W, |ui, x0, x1, top| {
            let mut y = top + 28.0;
            let title = tr("My Music", "Müziğim");
            let title = text(ui, pos2(x0, y), Align2::LEFT_TOP, title, 34.0, Weight::Bold, WHITE, x1 - x0 - 94.0);
            let gear = pos2(x1 - 17.0, title.center().y + 2.0);
            let response = tap(ui, Id::new("phone-settings"), Rect::from_center_size(gear, vec2(34.0, 34.0)));
            let scale = bounce(ui, &response, 0.9);
            ui.painter().circle_filled(gear, 17.0 * scale, if response.hovered() { alpha(WHITE, 48) } else { ELEVATED2 });
            icon_scaled(ui, Icon::Settings, gear, 20.0, accent(), scale);
            if response.on_hover_text(tr("Settings", "Ayarlar")).clicked() {
                self.phone.visit += 1;
                self.phone.settings.set(true, ui.ctx());
            }
            let get = gear - vec2(44.0, 0.0);
            let response = tap(ui, Id::new("phone-vinyra"), Rect::from_center_size(get, vec2(34.0, 34.0)));
            let scale = bounce(ui, &response, 0.9);
            ui.painter().circle_filled(get, 17.0 * scale, if response.hovered() { alpha(WHITE, 48) } else { ELEVATED2 });
            icon_scaled(ui, Icon::Download, get, 20.0, accent(), scale);
            if self.vinyra.running {
                spinner(ui, get, 38.0, 2.0, accent());
            }
            if response.on_hover_text(tr("Download songs (Vinyra)", "Şarkı indir (Vinyra)")).clicked() {
                self.open_vinyra();
            }
            y = title.bottom() + 10.0;

            // İçerik önce çizilir; arama alanı kaydırılınca üstte sabit kalır.
            let search = y;
            y += 54.0;
            let bottom = if searching {
                self.search_results(ui, x0, x1, y)
            } else if self.search_is_active(ui) && !self.phone.kept.searches.is_empty() {
                self.recent_searches(ui, x0, x1, y + 4.0)
            } else {
                y = self.chip_bar(ui, x0, x1, y) + 18.0;
                self.tab_page(ui, tab, x0, x1, y)
            };
            self.pinned_search(ui, x0, x1, search);
            bottom + self.bottom_pad()
        });
    }

    pub(super) fn tab_page(&mut self, ui: &mut Ui, tab: Tab, x0: f32, x1: f32, mut y: f32) -> f32 {
        match tab {
            Tab::Home => self.home_page(ui, x0, x1, y),
            Tab::Playlists => self.playlists_page(ui, x0, x1, y),
            Tab::Songs => {
                let rows = self.rows("songs", None, "", Sort::Title);
                y = self.play_buttons(ui, "songs", x0, x1, y, &rows) + 12.0;
                let count = songs_text(rows.len());
                y = text(ui, pos2(x0, y), Align2::LEFT_TOP, &count, 13.0, Weight::Regular, secondary(), 300.0).bottom() + 10.0;
                self.song_rows(ui, "songs", x0, x1, y, &rows)
            }
            Tab::Albums | Tab::Artists | Tab::Genres => {
                let cards = self.cards(tab).to_vec();
                if cards.is_empty() {
                    let message = self.empty_message();
                    return y + self.empty(ui, x0, x1, y, &message);
                }
                self.card_grid(ui, tab.label(), &cards, x0, x1, y)
            }
        }
    }

    /// Arama alanında mı? Son aramalara tıklarken odak kaybolsa da liste
    /// tıklama bitene kadar durur.
    pub(super) fn search_is_active(&mut self, ui: &Ui) -> bool {
        let now = ui.input(|i| i.time);
        let last = self.phone.search_at;
        let recent = last.is_some_and(|at| now - at < 0.25);
        if ui.memory(|m| m.has_focus(Id::new("phone-home-search"))) || (last.is_some() && ui.input(|i| i.pointer.any_down())) {
            self.phone.search_at = Some(now);
            return true;
        }
        if recent {
            ui.ctx().request_repaint();
        } else {
            self.phone.search_at = None;
        }
        recent
    }

    fn pinned_search(&mut self, ui: &mut Ui, x0: f32, x1: f32, natural: f32) {
        let y = natural.max(ui.clip_rect().top() + 4.0);
        let rect = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 40.0));
        if y > natural {
            // Alttan geçen satırlar görünmesin, tıklanmasın.
            let back = Rect::from_min_max(pos2(x0 - SIDE, y - 4.0), pos2(x1 + SIDE, y + 54.0));
            ui.interact(back, Id::new("phone-search-back"), Sense::click());
            ui.painter().rect_filled(back, 0.0, BG);
        }
        let hint = tr("Search songs, albums, artists, playlists", "Şarkı, albüm, sanatçı, liste ara");
        let response = search_field(ui, Id::new("phone-home-search"), rect, &mut self.phone.query, hint, tr("Clear", "Temizle"));
        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.remember_search();
        }
    }

    pub(super) fn empty(&self, ui: &Ui, x0: f32, x1: f32, y: f32, message: &str) -> f32 {
        let top = pos2((x0 + x1) / 2.0, y + 56.0);
        112.0 + paragraph(ui, top, message, 16.0, Weight::Regular, secondary(), x1 - x0 - 32.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn tab_bar(&mut self, ui: &Ui, x0: f32, x1: f32, y: f32, tabs: &[Tab], selected: Tab, pick: impl Fn(&mut Self, Tab)) -> f32 {
        let bar = Rect::from_min_max(pos2(x0, y), pos2(x1, y + 40.0));
        ui.painter().rect_filled(bar, 10.0, fill());
        let inner = bar.shrink(3.0);
        let w = inner.width() / tabs.len() as f32;
        for (i, tab) in tabs.iter().enumerate() {
            let cell = Rect::from_min_size(pos2(inner.left() + w * i as f32, inner.top()), vec2(w, 34.0));
            let response = tap(ui, Id::new(("phone-tab", tabs.len(), i)), cell);
            let active = *tab == selected;
            if active {
                ui.painter().rect_filled(cell, 8.0, TAB);
            } else if response.hovered() {
                ui.painter().rect_filled(cell, 8.0, alpha(WHITE, 10));
            }
            let weight = if active { Weight::Semi } else { Weight::Regular };
            text(ui, cell.center(), Align2::CENTER_CENTER, tab.label(), 14.0, weight, WHITE, w - 6.0);
            if response.clicked() {
                pick(self, *tab);
            }
        }
        bar.bottom()
    }

    /// "Çal" ve "Karıştır"; altındaki yüksekliği döndürür.
    fn play_buttons(&mut self, ui: &Ui, id: &str, x0: f32, x1: f32, y: f32, rows: &Rc<Vec<Track>>) -> f32 {
        let w = (x1 - x0 - 14.0) / 2.0;
        let enabled = !rows.is_empty();
        if glass() {
            let button = |i: f32| Rect::from_min_size(pos2(x0 + i * 134.0, y), vec2(124.0, 36.0));
            if pill_button(ui, Id::new((id, "play")), button(0.0), Icon::Play, tr("Play", "Çal"), true, enabled) {
                self.play_all(rows, false);
            }
            if pill_button(ui, Id::new((id, "shuffle")), button(1.0), Icon::Shuffle, tr("Shuffle", "Karıştır"), false, enabled) {
                self.play_all(rows, true);
            }
            return y + 36.0;
        }
        let left = Rect::from_min_size(pos2(x0, y), vec2(w, 48.0));
        let right = Rect::from_min_size(pos2(x1 - w, y), vec2(w, 48.0));
        if tinted_button(ui, Id::new((id, "play")), left, Icon::Play, tr("Play", "Çal"), enabled) {
            self.play_all(rows, false);
        }
        if tinted_button(ui, Id::new((id, "shuffle")), right, Icon::Shuffle, tr("Shuffle", "Karıştır"), enabled) {
            self.play_all(rows, true);
        }
        y + 48.0
    }

    /// Arama sonuçları ve "Şarkılar" sekmesi: kapaklı satırlar.
    pub(super) fn song_rows(&mut self, ui: &Ui, id: &str, x0: f32, x1: f32, top: f32, rows: &Rc<Vec<Track>>) -> f32 {
        let h = Row::height(true);
        for i in visible(ui, top, h, rows.len()) {
            let track = &rows[i];
            let row = Row { index: i, track, subtitle: &subtitle(track), cover: true, trail: Trail::More };
            match self.track_row(ui, Id::new((id, "row", i)), x0, x1, top + i as f32 * h, row) {
                Hit::Open => {
                    if id == "search" {
                        self.remember_search();
                    }
                    self.play_rows(rows, i, None);
                }
                Hit::Trail => self.open_sheet(Sheet::Track { track: Box::new(track.clone()), from: None }),
                Hit::None => {}
            }
        }
        top + rows.len() as f32 * h
    }

    /// Cam görünümünün satırı: ad, sanatçı ve albüm ayrı sütunlarda.
    fn wide_row(&mut self, ui: &Ui, id: Id, x0: f32, x1: f32, y: f32, row: Row) -> Hit {
        let track = row.track;
        let h = Row::height(row.cover);
        let rect = Rect::from_min_max(pos2(x0, y), pos2(x1, y + h));
        let shape = rect.shrink2(vec2(0.0, 1.0));
        let response = tap(ui, id, rect);
        let hot = ui.rect_contains_pointer(rect);
        let mut hit = if response.clicked() {
            Hit::Open
        } else if response.secondary_clicked() && row.trail == Trail::More {
            Hit::Trail
        } else {
            Hit::None
        };
        let playing = self.has_track() && self.now_playing.as_ref().is_some_and(|t| same_song(t, track));
        if playing {
            ui.painter().rect_filled(shape, 9.0, alpha(accent(), 46));
        } else if hot {
            ui.painter().rect_filled(shape, 9.0, alpha(WHITE, 20));
        } else if row.index % 2 == 0 {
            ui.painter().rect_filled(shape, 9.0, alpha(WHITE, 8));
        }
        let cy = rect.center().y;
        let mark = pos2(x0 + if row.cover { 30.0 } else { 24.0 }, cy);
        let animate = self.state == PlayState::Playing;
        if row.cover {
            let cover = Rect::from_center_size(mark, vec2(38.0, 38.0));
            artwork(ui, &mut self.covers, Some(&track.path), &track.title, cover, 6.0);
            if playing || hot {
                ui.painter().rect_filled(cover, 6.0, alpha(BG, 130));
            }
        }
        if playing {
            playing_bars(ui, mark, animate);
        } else if hot && row.trail == Trail::More {
            icon(ui, Icon::Play, mark, 20.0, WHITE);
        } else if !row.cover {
            let number = track.track_no.unwrap_or(row.index as u32 + 1).to_string();
            text(ui, mark, Align2::CENTER_CENTER, &number, 15.0, Weight::Regular, secondary(), 36.0);
        }

        let end = pos2(x1 - 22.0, cy);
        match row.trail {
            Trail::More if hot => {
                if icon_button(ui, id.with("more"), end, 34.0, Icon::More, 20.0, WHITE, tr("Options", "Seçenekler")) {
                    hit = Hit::Trail;
                }
            }
            Trail::More => {}
            Trail::Plus => icon(ui, Icon::Plus, end, 23.0, accent()),
            Trail::Check => icon(ui, Icon::Check, end, 21.0, secondary()),
            Trail::Busy => spinner(ui, end, 16.0, 2.0, secondary()),
        }
        let time = text(ui, pos2(x1 - 46.0, cy), Align2::RIGHT_CENTER, &fmt_time(track.duration_secs), 14.0, Weight::Regular, secondary(), 80.0);

        let left = x0 + if row.cover { 60.0 } else { 50.0 };
        // Süre bir saati aşmadıkça sütunların yeri bütün satırlarda aynıdır.
        let right = time.left().min(x1 - 92.0) - 20.0;
        let color = if playing { accent() } else { WHITE };
        // Albümün kendi sayfasında albüm sütunu gereksizdir.
        let album = row.cover && right - left > 460.0 && !track.album.is_empty();
        let split = if album { left + (right - left) * 0.56 } else { right };
        if row.cover {
            let mut sub = left;
            if self.is_downloaded(track) {
                icon(ui, Icon::Downloaded, pos2(left + 6.0, cy + 9.5), 12.0, accent());
                sub += 16.0;
            }
            text(ui, pos2(left, cy - 1.0), Align2::LEFT_BOTTOM, &track.title, 17.0, Weight::Regular, color, split - left - 20.0);
            text(ui, pos2(sub, cy + 2.0), Align2::LEFT_TOP, &track.artist, 14.0, Weight::Regular, secondary(), split - sub - 20.0);
        } else {
            // Derlemelerde şarkının kendi sanatçısı da görünür.
            let guest = track.artist != track.album_artist_or_artist() && right - left > 380.0;
            let room = if guest { (right - left) * 0.6 } else { right - left };
            let name = text(ui, pos2(left, cy), Align2::LEFT_CENTER, &track.title, 17.0, Weight::Regular, color, room - 24.0);
            if self.is_downloaded(track) {
                icon(ui, Icon::Downloaded, pos2(name.right() + 14.0, cy), 12.0, accent());
            }
            if guest {
                text(ui, pos2(left + room, cy), Align2::LEFT_CENTER, &track.artist, 14.0, Weight::Regular, secondary(), right - left - room);
            }
        }
        if album {
            text(ui, pos2(split, cy), Align2::LEFT_CENTER, &track.album, 14.5, Weight::Regular, secondary(), right - split);
        }
        hit
    }

    fn track_row(&mut self, ui: &Ui, id: Id, x0: f32, x1: f32, y: f32, row: Row) -> Hit {
        if glass() {
            return self.wide_row(ui, id, x0, x1, y, row);
        }
        let track = row.track;
        let h = Row::height(row.cover);
        let rect = Rect::from_min_max(pos2(x0, y), pos2(x1, y + h));
        let response = tap(ui, id, rect.expand2(vec2(8.0, 0.0)));
        let mut hit = if response.clicked() {
            Hit::Open
        } else if response.secondary_clicked() && row.trail == Trail::More {
            Hit::Trail
        } else {
            Hit::None
        };
        let gutter = if row.cover { 46.0 } else { 28.0 };
        if row.index > 0 {
            hairline(ui, x0 + gutter + 12.0, x1, y);
        }
        if response.hovered() {
            let strength = if response.is_pointer_button_down_on() { 22 } else { 13 };
            ui.painter().rect_filled(rect.expand2(vec2(8.0, -1.0)), 8.0, alpha(WHITE, strength));
        }

        let playing = self.has_track() && self.now_playing.as_ref().is_some_and(|t| same_song(t, track));
        let animate = self.state == PlayState::Playing;
        let cy = rect.center().y;
        let mark = pos2(x0 + gutter / 2.0, cy);
        if row.cover {
            let cover = Rect::from_center_size(mark, vec2(46.0, 46.0));
            artwork(ui, &mut self.covers, Some(&track.path), &track.title, cover, 6.0);
            if playing {
                ui.painter().rect_filled(cover, 6.0, alpha(BG, 153));
            }
        }
        if playing {
            playing_bars(ui, mark, animate);
        } else if !row.cover {
            text(ui, mark, Align2::CENTER_CENTER, &(row.index + 1).to_string(), 16.0, Weight::Regular, secondary(), gutter);
        }

        // Sağdan sola: düğme, süre, ad.
        let at = pos2(x1 - 12.0, cy);
        match row.trail {
            Trail::More => {
                if icon_button(ui, id.with("more"), at, 40.0, Icon::More, 22.0, secondary(), tr("Options", "Seçenekler")) {
                    hit = Hit::Trail;
                }
            }
            Trail::Plus => icon(ui, Icon::Plus, at, 26.0, accent()),
            Trail::Check => icon(ui, Icon::Check, at, 24.0, secondary()),
            Trail::Busy => spinner(ui, at, 18.0, 2.0, secondary()),
        }
        let time = fmt_time(track.duration_secs);
        let time = text(ui, pos2(x1 - 36.0, cy), Align2::RIGHT_CENTER, &time, 15.0, Weight::Regular, secondary(), 80.0);

        let left = x0 + gutter + 12.0;
        let max_w = time.left() - 12.0 - left;
        let color = if playing { accent() } else { WHITE };
        text(ui, pos2(left, cy - 1.0), Align2::LEFT_BOTTOM, &track.title, 17.0, Weight::Regular, color, max_w);
        let mut sub = pos2(left, cy + 2.0);
        if self.is_downloaded(track) {
            icon(ui, Icon::Downloaded, pos2(left + 6.5, cy + 11.5), 13.0, accent());
            sub.x += 17.0;
        }
        text(ui, sub, Align2::LEFT_TOP, row.subtitle, 13.0, Weight::Regular, secondary(), max_w - (sub.x - left));
        hit
    }

    // ---------------------------------------------------------------- liste içi

    pub(super) fn detail_screen(&mut self, ui: &mut Ui) {
        let Some(view) = self.phone.detail.clone() else { return };
        let header = self.card(&view);
        let all = self.rows("detail-all", Some(view.clone()), "", Sort::ListOrder);
        let query = self.phone.detail_query.clone();
        let shown = self.rows("detail", Some(view.clone()), &query, self.phone.sort);
        let list = match &view {
            View::List(id) => Some(id.clone()),
            _ => None,
        };
        let is_album = matches!(view, View::Album(_));

        let max_w = if glass() { 1180.0 } else { DETAIL_W };
        column(ui, ("detail", self.phone.detail_visit), max_w, |ui, x0, x1, top| {
            let nav = top + 6.0 + 22.0;
            if self.phone.arranging {
                if link(ui, Id::new("arrange-done"), pos2(x1, nav), Align2::RIGHT_CENTER, tr("Done", "Bitti"), 17.0, Weight::Semi, accent()) {
                    self.phone.arranging = false;
                }
                let title = tr("Edit order", "Sırayı düzenle");
                text(ui, pos2((x0 + x1) / 2.0, nav), Align2::CENTER_CENTER, title, 17.0, Weight::Semi, WHITE, x1 - x0 - 160.0);
                let bottom = match &list {
                    Some(id) => self.arrange_rows(ui, id, x0, x1, top + 64.0, &all),
                    None => top,
                };
                return bottom + self.bottom_pad();
            }
            // Geniş başlık önce çizilir ki sağ üstteki düğmeler onun üstünde kalsın.
            let wide = match &header {
                Some(header) if glass() && !self.phone.searching => Some(self.wide_hero(ui, x0, x1, top, header, list.as_ref(), &all, &shown)),
                _ => None,
            };
            if nav_back(ui, Id::new("detail-back"), x0, nav, &self.back_label()) {
                self.close_detail();
            }
            // Sanatçı başlığının renkli zemininde beyaz simge okunur.
            let ink = if wide.is_some() && matches!(view, View::Artist(_)) { WHITE } else { accent() };
            let mut right = x1 - 14.0;
            if matches!(view, View::List(_) | View::Rule(_)) {
                if icon_button(ui, Id::new("detail-more"), pos2(right, nav), 44.0, Icon::More, 26.0, ink, tr("Options", "Seçenekler")) {
                    self.open_sheet(Sheet::Card(view.clone()));
                }
                right -= 44.0;
            }
            if Self::can_love(&view) {
                let loved = self.is_loved(&view);
                let (heart, hint) = if loved {
                    (Icon::Heart, tr("Remove from Favorites", "Favorilerden çıkar"))
                } else {
                    (Icon::HeartOutline, tr("Add to Favorites", "Favorilere ekle"))
                };
                if icon_button(ui, Id::new("detail-heart"), pos2(right, nav), 44.0, heart, 24.0, ink, hint) {
                    self.toggle_loved(&view);
                }
                right -= 44.0;
            }
            if !is_album && !all.is_empty() {
                let label = tr("Sort", "Sırala");
                if icon_button(ui, Id::new("detail-sort"), pos2(right, nav), 44.0, Icon::Sort, 24.0, ink, label) {
                    self.open_sheet(Sheet::Sort);
                }
                right -= 44.0;
                let label = tr("Search", "Ara");
                if icon_button(ui, Id::new("detail-find"), pos2(right, nav), 44.0, Icon::Search, 24.0, ink, label) {
                    self.phone.searching = !self.phone.searching;
                    self.phone.detail_query.clear();
                    if self.phone.searching {
                        ui.memory_mut(|m| m.request_focus(Id::new("phone-detail-search")));
                    }
                }
                right -= 44.0;
            }
            self.download_button(ui, pos2(right, nav), &view, &all);

            let mut y = top + 56.0;
            if self.phone.searching {
                let rect = Rect::from_min_size(pos2(x0, y), vec2(x1 - x0, 40.0));
                let hint = tr("Search songs or artists", "Parça veya sanatçı ara");
                search_field(ui, Id::new("phone-detail-search"), rect, &mut self.phone.detail_query, hint, tr("Clear", "Temizle"));
                y += 50.0;
            } else if let Some(header) = &header {
                y = wide.unwrap_or_else(|| self.hero(ui, x0, x1, y, header, list.as_ref(), &all, &shown));
                if matches!(view, View::Artist(_)) {
                    let albums = collections::artist_albums(&self.phone.albums, &all);
                    let before = y;
                    y = self.shelf(ui, tr("Albums", "Albümler"), &albums, None, true, x0, x1, y);
                    if y > before {
                        y = section_title(ui, x0, x1, y, tr("Songs", "Şarkılar"));
                    }
                }
            }

            if all.is_empty() {
                let message = match &list {
                    Some(_) => tr("This playlist is empty.\nPress Add Songs to fill it.", "Bu çalma listesi boş.\nŞarkı Ekle ile doldurmaya başla."),
                    None if matches!(view, View::Smart(_)) => tr("Nothing here yet.", "Burada henüz bir şey yok."),
                    None if matches!(view, View::Rule(_)) => tr("No songs match these rules.", "Bu kurallara uyan şarkı yok."),
                    None => tr("Loading…", "Yükleniyor…"),
                };
                y += self.empty(ui, x0, x1, y, message);
            } else if shown.is_empty() {
                y += self.empty(ui, x0, x1, y, tr("No results.", "Sonuç bulunamadı."));
            } else {
                let h = Row::height(!is_album);
                for i in visible(ui, y, h, shown.len()) {
                    let track = &shown[i];
                    let row = Row { index: i, track, subtitle: &track.artist, cover: !is_album, trail: Trail::More };
                    match self.track_row(ui, Id::new(("detail-row", i)), x0, x1, y + i as f32 * h, row) {
                        Hit::Open => self.play_rows(&shown, i, None),
                        Hit::Trail => self.open_sheet(Sheet::Track { track: Box::new(track.clone()), from: list.clone() }),
                        Hit::None => {}
                    }
                }
                y += shown.len() as f32 * h;
            }

            y + self.bottom_pad()
        });
    }

    /// Sürüklenerek sıralanan satırlar.
    fn arrange_rows(&mut self, ui: &mut Ui, id: &ListId, x0: f32, x1: f32, top: f32, rows: &Rc<Vec<Track>>) -> f32 {
        let hint = tr("Drag songs to reorder them.", "Şarkıları sürükleyerek sırala.");
        let top = text(ui, pos2(x0, top), Align2::LEFT_TOP, hint, 13.0, Weight::Regular, secondary(), x1 - x0).bottom() + 10.0;
        let h = Row::height(true);
        let bottom = top + rows.len() as f32 * h;
        let area = Rect::from_min_max(pos2(x0, top), pos2(x1, bottom));
        let last = rows.len().saturating_sub(1);
        let response = ui.interact(area, Id::new("arrange"), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        if let Some(at) = response.interact_pointer_pos().filter(|_| response.drag_started()) {
            // Sürükleme eşiği aşılana kadar imleç komşu satıra kaymış olabilir.
            let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(at);
            self.phone.dragged = Some(((((from.y - top) / h).max(0.0) as usize).min(last), 0.0));
        }
        if let Some((_, offset)) = self.phone.dragged.as_mut().filter(|_| response.dragged()) {
            *offset += response.drag_delta().y;
            // Kenara gelince liste kayar; sürüklenen satır imlecin altında kalır.
            let (clip, y) = (ui.clip_rect(), response.interact_pointer_pos().map_or(0.0, |p| p.y));
            let speed = if y < clip.top() + 60.0 && top < clip.top() {
                -8.0
            } else if y > clip.bottom() - 100.0 && bottom + 100.0 > clip.bottom() {
                8.0
            } else {
                0.0
            };
            if speed != 0.0 {
                *offset += speed;
                ui.scroll_with_delta_animation(vec2(0.0, -speed), egui::style::ScrollAnimation::none());
                ui.ctx().request_repaint();
            }
        }
        let moving = self.phone.dragged.map(|(from, offset)| {
            let y = (from as f32 * h + offset).clamp(0.0, last as f32 * h);
            (from, ((y / h).round() as usize).min(last), y)
        });
        for i in visible(ui, top - h, h, rows.len() + 1).filter(|i| *i < rows.len()) {
            let place = match moving {
                Some((from, _, _)) if i == from => continue,
                Some((from, to, _)) if from < i && i <= to => i - 1,
                Some((from, to, _)) if to <= i && i < from => i + 1,
                _ => i,
            };
            let y = ui.ctx().animate_value_with_time(Id::new(("arrange", i)), place as f32 * h, if moving.is_some() { 0.15 } else { 0.0 });
            self.arrange_row(ui, i, &rows[i], x0, x1, top + y);
        }
        let Some((from, to, y)) = moving else { return bottom };
        let lifted = Rect::from_min_max(pos2(x0 - 8.0, top + y), pos2(x1 + 8.0, top + y + h));
        shadow(ui, lifted, 10.0, 16.0);
        ui.painter().rect_filled(lifted, 10.0, ELEVATED2);
        self.arrange_row(ui, from, &rows[from], x0, x1, top + y);
        if !response.dragged() {
            self.phone.dragged = None;
            if let Some(list) = self.list_index(id) {
                self.move_in_list(list, from, to);
            }
        }
        bottom
    }

    fn arrange_row(&mut self, ui: &Ui, i: usize, track: &Track, x0: f32, x1: f32, y: f32) {
        let cy = y + Row::height(true) / 2.0;
        let cover = Rect::from_center_size(pos2(x0 + 20.0, cy), vec2(40.0, 40.0));
        artwork(ui, &mut self.covers, Some(&track.path), &track.title, cover, 6.0);
        let (left, room) = (x0 + 52.0, x1 - x0 - 90.0);
        text(ui, pos2(left, cy - 1.0), Align2::LEFT_BOTTOM, &track.title, 17.0, Weight::Regular, WHITE, room);
        text(ui, pos2(left, cy + 2.0), Align2::LEFT_TOP, &track.artist, 13.0, Weight::Regular, secondary(), room);
        icon(ui, Icon::Grip, pos2(x1 - 12.0, cy), 24.0, secondary());
        if i > 0 {
            hairline(ui, left, x1, y);
        }
    }

    /// Kapak, ad, parça sayısı ve düğmeler; altındaki yüksekliği döndürür.
    #[allow(clippy::too_many_arguments)]
    fn hero(&mut self, ui: &Ui, x0: f32, x1: f32, top: f32, card: &Card, list: Option<&ListId>, all: &Rc<Vec<Track>>, shown: &Rc<Vec<Track>>) -> f32 {
        let (cx, width) = ((x0 + x1) / 2.0, x1 - x0);
        let mut y = top + 8.0;
        let size = (width * 0.62).min(260.0).round();
        let rect = Rect::from_min_size(pos2((cx - size / 2.0).round(), y), vec2(size, size));
        collage(ui, &mut self.covers, &card.covers, &card.title, rect, 12.0);
        y += size + 18.0;

        let galley = line(ui, card.shown_title(), 22.0, Weight::Bold, WHITE, width - 60.0);
        let title = Rect::from_center_size(pos2(cx, y + galley.size().y / 2.0), galley.size());
        if let Some(id) = list {
            let area = title.expand2(vec2(30.0, 4.0));
            let response = tap(ui, Id::new("detail-rename"), area).on_hover_text(tr("Rename", "Adını değiştir"));
            icon(ui, Icon::Edit, pos2(title.right() + 17.0, title.center().y), 18.0, accent());
            if response.clicked() {
                self.open_sheet(Sheet::Name { purpose: NameFor::Rename(id.clone()), text: card.title.clone() });
            }
        }
        ui.painter().galley(title.min, galley, WHITE);
        y = title.bottom();
        if !card.artist.is_empty() {
            y = text(ui, pos2(cx, y), Align2::CENTER_TOP, &card.artist, 17.0, Weight::Regular, accent(), width).bottom();
        }
        y += 2.0;
        let mut info = format!("{} · {}", songs_text(all.len()), length_text(card.secs));
        if card.year > 0 {
            info = format!("{} · {info}", card.year);
        }
        y = text(ui, pos2(cx, y), Align2::CENTER_TOP, &info, 15.0, Weight::Regular, secondary(), width).bottom();
        if let Some((status, retry)) = self.download_status(&card.view, all) {
            y += 4.0;
            if retry {
                if link(ui, Id::new("detail-retry"), pos2(cx, y), Align2::CENTER_TOP, &status, 13.0, Weight::Regular, accent()) {
                    self.retry_downloads();
                }
                y += 18.0;
            } else {
                y = text(ui, pos2(cx, y), Align2::CENTER_TOP, &status, 13.0, Weight::Regular, secondary(), width).bottom();
            }
        }
        y += 18.0;

        let half = width.min(420.0) / 2.0;
        y = self.play_buttons(ui, "detail", cx - half, cx + half, y, shown);
        if list.is_some() {
            y += 12.0;
            let rect = Rect::from_min_max(pos2(cx - half, y), pos2(cx + half, y + 48.0));
            if tinted_button(ui, Id::new("detail-add"), rect, Icon::Plus, tr("Add Songs", "Şarkı Ekle"), true) {
                self.open_adder();
            }
            y += 48.0;
        }
        y + 22.0
    }

    /// Sağ üstteki indirme düğmesi: ok → ilerleme halkası → onay işareti.
    fn download_button(&mut self, ui: &Ui, at: egui::Pos2, view: &View, tracks: &[Track]) {
        let (done, total) = self.download_count(tracks);
        if total == 0 {
            return; // Dosyalar zaten bu bilgisayarda.
        }
        let id = Id::new("detail-download");
        if !self.is_pinned(view) {
            if icon_button(ui, id, at, 44.0, Icon::Download, 24.0, accent(), tr("Download", "İndir")) {
                self.open_sheet(Sheet::Quality(view.clone()));
            }
            return;
        }
        let clicked = if done >= total {
            icon_button(ui, id, at, 44.0, Icon::Downloaded, 24.0, accent(), tr("Downloaded", "İndirildi"))
        } else {
            let turn = std::f32::consts::TAU;
            arc(ui, at, 11.5, 0.0, turn, 2.5, fill());
            arc(ui, at, 11.5, -turn / 4.0, turn * done as f32 / total as f32, 2.5, accent());
            icon_button(ui, id, at, 44.0, Icon::Download, 13.0, accent(), "")
        };
        if clicked {
            self.open_sheet(Sheet::Confirm(Confirm::RemoveDownload(view.clone())));
        }
    }

    // ---------------------------------------------------------------- şarkı ekle

    pub(super) fn adder_screen(&mut self, ui: &mut Ui) {
        let Some(View::List(list)) = self.phone.detail.clone() else { return };
        let Some(open) = self.list_index(&list) else { return };
        let tab = self.phone.adder_tab;
        let pick = self.phone.adder_pick.clone();
        let query = self.phone.adder_query.clone();
        let name = self.playlists[open].name.clone();
        let in_list: std::collections::HashSet<_> = self.playlists[open].tracks.iter().map(song_id).collect();

        let full = ui.max_rect();
        let width = (full.width() - 2.0 * SIDE).min(DETAIL_W);
        let (x0, x1) = ((full.center().x - width / 2.0).round(), (full.center().x + width / 2.0).round());
        let y = full.top() + 10.0;
        text(ui, pos2(x0, y), Align2::LEFT_TOP, tr("Add Songs", "Şarkı Ekle"), 20.0, Weight::Bold, WHITE, width - 90.0);
        text(ui, pos2(x0, y + 26.0), Align2::LEFT_TOP, &name, 13.0, Weight::Regular, secondary(), width - 90.0);
        if link(ui, Id::new("adder-done"), pos2(x1, y + 22.0), Align2::RIGHT_CENTER, tr("Done", "Bitti"), 17.0, Weight::Semi, accent()) {
            self.phone.adder.set(false, ui.ctx());
        }
        let mut y = y + 56.0;
        let rect = Rect::from_min_size(pos2(x0, y), vec2(width, 40.0));
        let hint = tr("Search songs or artists", "Parça veya sanatçı ara");
        search_field(ui, Id::new("phone-adder-search"), rect, &mut self.phone.adder_query, hint, tr("Clear", "Temizle"));
        y += 52.0;
        y = self.tab_bar(ui, x0, x1, y, &[Tab::Songs, Tab::Genres, Tab::Playlists], tab, |app, tab| {
            app.phone.adder_tab = tab;
            app.phone.adder_pick = None;
            app.phone.adder_query.clear();
        });
        if let Some(card) = pick.as_ref().and_then(|v| self.card(v)) {
            if nav_back(ui, Id::new("adder-back"), x0, y + 26.0, card.shown_title()) {
                self.phone.adder_pick = None;
                self.phone.adder_query.clear();
            }
            y += 48.0;
        }
        y += 8.0;

        let mut body = ui.new_child(UiBuilder::new().id_salt("adder-body").max_rect(Rect::from_min_max(pos2(full.left(), y), full.max)));
        let salt = ("adder", self.phone.visit, tab, pick.as_ref().map(View::key));
        let no_results = tr("No results.", "Sonuç bulunamadı.");
        column(&mut body, salt, DETAIL_W, |ui, x0, x1, top| {
            if tab != Tab::Songs && pick.is_none() {
                let own = View::List(list.clone());
                // Akıllı listeler kullanıcının listelerinden önce gelir.
                let smart: &[Card] = if tab == Tab::Playlists { &self.phone.smart } else { &[] };
                let rules: &[Card] = if tab == Tab::Playlists { &self.phone.rules } else { &[] };
                let groups: Vec<Card> = smart
                    .iter()
                    .chain(rules)
                    .chain(self.cards(tab))
                    .filter(|c| c.view != own && matches(&query, c.shown_title())).cloned().collect();
                const H: f32 = 72.0;
                for i in visible(ui, top, H, groups.len()) {
                    let card = &groups[i];
                    let rect = Rect::from_min_max(pos2(x0, top + i as f32 * H), pos2(x1, top + (i + 1) as f32 * H));
                    let response = tap(ui, Id::new(("adder-group", i)), rect);
                    if response.hovered() {
                        ui.painter().rect_filled(rect.expand2(vec2(8.0, -2.0)), 8.0, alpha(WHITE, 13));
                    }
                    let cover = Rect::from_min_size(rect.min + vec2(0.0, 8.0), vec2(56.0, 56.0));
                    collage(ui, &mut self.covers, &card.covers, &card.title, cover, 8.0);
                    let (left, w) = (x0 + 70.0, x1 - x0 - 70.0);
                    text(ui, pos2(left, rect.center().y - 1.0), Align2::LEFT_BOTTOM, card.shown_title(), 17.0, Weight::Regular, WHITE, w);
                    let count = songs_text(card.count);
                    text(ui, pos2(left, rect.center().y + 2.0), Align2::LEFT_TOP, &count, 13.0, Weight::Regular, secondary(), w);
                    if response.clicked() {
                        self.phone.adder_pick = Some(card.view.clone());
                        self.phone.adder_query.clear();
                    }
                }
                if groups.is_empty() {
                    return top + self.empty(ui, x0, x1, top, no_results);
                }
                return top + groups.len() as f32 * H + 40.0;
            }
            let rows = self.rows("adder", pick.clone(), &query, Sort::ListOrder);
            if rows.is_empty() {
                return top + self.empty(ui, x0, x1, top, no_results);
            }
            let h = Row::height(true);
            for i in visible(ui, top, h, rows.len()) {
                let track = &rows[i];
                let trail = if self.phone.adding.contains(&track.path) {
                    Trail::Busy
                } else if in_list.contains(&song_id(track)) {
                    Trail::Check
                } else {
                    Trail::Plus
                };
                let row = Row { index: i, track, subtitle: &track.artist, cover: true, trail };
                if let Hit::Open = self.track_row(ui, Id::new(("adder-row", i)), x0, x1, top + i as f32 * h, row) {
                    self.add_from_adder(&list, track);
                }
            }
            top + rows.len() as f32 * h + 40.0
        });
    }
}

fn song_id(track: &Track) -> String {
    track.remote.as_ref().map_or_else(|| track.path.to_string_lossy().into_owned(), |r| r.id.clone())
}

/// Sol üstteki "‹ Listeler" düğmesi.
pub(super) fn nav_back(ui: &Ui, id: Id, x0: f32, y: f32, label: &str) -> bool {
    // Cam görünümünde geri düğmesi oynatıcı çubuğundadır.
    if glass() {
        return false;
    }
    let galley = draw::line(ui, label, 17.0, Weight::Regular, accent(), 260.0);
    let rect = Rect::from_min_size(pos2(x0 - 8.0, y - 22.0), vec2(30.0 + galley.size().x + 8.0, 44.0));
    let response = tap(ui, id, rect);
    let color: Color32 = if response.is_pointer_button_down_on() { alpha(accent(), 150) } else { accent() };
    icon(ui, Icon::Back, pos2(x0 + 7.0, y), 30.0, color);
    ui.painter().galley_with_override_text_color(pos2(x0 + 22.0, y - galley.size().y / 2.0), galley, color);
    response.clicked()
}

/// Eşit yükseklikteki satırlardan ekranda görünenler.
pub(super) fn visible(ui: &Ui, top: f32, height: f32, count: usize) -> std::ops::Range<usize> {
    let clip = ui.clip_rect();
    let first = ((clip.top() - top) / height).floor().max(0.0) as usize;
    let last = ((clip.bottom() - top) / height).ceil().max(0.0) as usize;
    first.min(count)..last.min(count)
}
