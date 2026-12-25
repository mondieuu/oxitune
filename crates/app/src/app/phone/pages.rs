//! Ayarlar, şarkı yükleme, mini çalar, çalan ekranı ve alttan açılan pencereler.

use std::path::Path;

use eframe::egui::{self, pos2, vec2, Align2, Area, Color32, Id, Key, Order, Rect, ScrollArea, Sense, Ui};
use oxitune_core::{fmt_time, tr, trf, Lang, Repeat, RuleField, RuleOrder, Track};
use oxitune_plugins::jellyfin::ListOp;

use super::draw::*;
use super::rules::{limit_text, LIMITS};
use super::screens::{column, visible, SIDE};
use super::{
    album_key, quality_text, size_text, songs_text, Confirm, ListId, NameFor, Pick, ShareCard, Sheet, Sort, Tab, View, OTHER, QUALITIES,
    QUEUE, TOAST_SECS,
};
use crate::app::upload::{Stage, Target};
use crate::app::{App, PlayState, Sleep, CROSSFADE_CHOICES, SLEEP_CHOICES_MIN};
use crate::theme::{self, ThemeKind};

const UPLOAD_W: f32 = 480.0;
const SHEET_W: f32 = 560.0;
const SHEET_ROW: f32 = 50.0;
/// Cam koyuluğu seçenekleri.
pub(super) const GLASS_TINTS: [(f32, &str, &str); 3] = [(0.15, "Light", "Hafif"), (0.5, "Medium", "Orta"), (0.85, "Dark", "Koyu")];

/// Ayar gruplarını yukarıdan aşağıya dizer (Vinyra ekranı kullanır).
pub(super) struct Settings<'a> {
    pub ui: &'a Ui,
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
}

#[derive(Default)]
pub(super) struct Item<'a> {
    pub title: &'a str,
    pub value: &'a str,
    pub checked: bool,
    pub accent: bool,
    pub tappable: bool,
}

impl<'a> Item<'a> {
    pub fn check(title: &'a str, checked: bool) -> Self {
        Item { title, checked, tappable: true, ..Default::default() }
    }

}

impl Settings<'_> {
    /// Bir grup çizer; tıklanan satırın sırasını döndürür.
    pub fn group(&mut self, title: &str, items: &[Item]) -> Option<usize> {
        const H: f32 = 50.0;
        self.y += 26.0;
        let at = pos2(self.x0 + 16.0, self.y);
        self.y = text(self.ui, at, Align2::LEFT_TOP, title, 13.0, Weight::Regular, secondary(), 500.0).bottom() + 8.0;
        let rect = Rect::from_min_max(pos2(self.x0, self.y), pos2(self.x1, self.y + H * items.len() as f32));
        self.ui.painter().rect_filled(rect, 12.0, elevated());
        let mut clicked = None;
        for (i, item) in items.iter().enumerate() {
            let row = Rect::from_min_size(pos2(self.x0, self.y + H * i as f32), vec2(rect.width(), H));
            if item.tappable {
                let response = tap(self.ui, Id::new(("setting", title, i)), row);
                if response.hovered() {
                    let r = |on: bool| if on { 12.0 } else { 0.0 };
                    let (first, last) = (r(i == 0), r(i + 1 == items.len()));
                    let rounding = egui::Rounding { nw: first, ne: first, sw: last, se: last };
                    self.ui.painter().rect_filled(row, rounding, alpha(WHITE, 10));
                }
                if response.clicked() {
                    clicked = Some(i);
                }
            }
            if i > 0 {
                hairline(self.ui, self.x0 + 16.0, self.x1, row.top());
            }
            let cy = row.center().y;
            let color = if item.accent { accent() } else { WHITE };
            let value = line(self.ui, item.value, 15.0, Weight::Regular, secondary(), rect.width() * 0.6).size().x;
            let room = rect.width() - 48.0 - value - if item.checked { 34.0 } else { 0.0 };
            let name = text(self.ui, pos2(self.x0 + 16.0, cy), Align2::LEFT_CENTER, item.title, 17.0, Weight::Regular, color, room);
            let mut right = self.x1 - 16.0;
            if item.checked {
                icon(self.ui, Icon::Check, pos2(right - 11.0, cy), 22.0, accent());
                right -= 34.0;
            }
            if !item.value.is_empty() {
                let room = right - name.right() - 16.0;
                text(self.ui, pos2(right, cy), Align2::RIGHT_CENTER, item.value, 15.0, Weight::Regular, secondary(), room);
            }
        }
        self.y = rect.bottom();
        clicked
    }

    pub fn note(&mut self, message: &str) {
        let mut job = egui::text::LayoutJob::simple(message.to_string(), font(12.5, Weight::Regular), secondary(), self.x1 - self.x0 - 32.0);
        job.break_on_newline = true;
        let galley = self.ui.fonts(|f| f.layout_job(job));
        self.y += 8.0;
        let height = galley.size().y;
        self.ui.painter().galley(pos2(self.x0 + 16.0, self.y), galley, secondary());
        self.y += height;
    }
}

impl App {
    // ---------------------------------------------------------------- şarkı yükleme

    pub(super) fn upload_screen(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let width = (full.width() - 2.0 * SIDE).min(UPLOAD_W);
        let (x0, x1) = ((full.center().x - width / 2.0).round(), (full.center().x + width / 2.0).round());
        let y = full.top() + 28.0;
        text(ui, pos2(x0, y), Align2::LEFT_CENTER, tr("Upload a song", "Şarkı yükle"), 20.0, Weight::Bold, WHITE, width - 90.0);
        if link(ui, Id::new("upload-close"), pos2(x1, y), Align2::RIGHT_CENTER, tr("Close", "Kapat"), 17.0, Weight::Regular, accent()) {
            self.close_upload();
        }
        let body = Rect::from_min_max(pos2(full.left(), full.top() + 56.0), full.max);
        let mut body = ui.new_child(egui::UiBuilder::new().id_salt("upload-body").max_rect(body));
        column(&mut body, "upload", UPLOAD_W, |ui, x0, x1, top| {
            let (cx, width) = ((x0 + x1) / 2.0, x1 - x0);
            let button = |y: f32| Rect::from_min_size(pos2(x0, y), vec2(width, 48.0));
            let note = |y: f32, message: &str| paragraph(ui, pos2(cx, y), message, 15.0, Weight::Regular, secondary(), width);
            let mut y = top;
            match self.upload.stage {
                Stage::Pick => {
                    y += 40.0;
                    y += note(y, tr(
                        "Add an audio file from this PC to your library. Artist, album and cover are found online.",
                        "Bu bilgisayardaki bir ses dosyasını kitaplığına ekle. Sanatçı, albüm ve kapak internetten bulunur.",
                    ));
                    y += 24.0;
                    if tinted_button(ui, Id::new("upload-pick"), button(y), Icon::Plus, tr("Choose file", "Dosya seç"), true) {
                        self.pick_upload();
                    }
                    y += 48.0;
                }
                Stage::Sending | Stage::Saving => {
                    y += 90.0;
                    spinner(ui, pos2(cx, y + 18.0), 36.0, 3.0, accent());
                    y += 54.0;
                    let percent = (self.upload.progress * 100.0) as u32;
                    let message = if self.upload.stage == Stage::Saving {
                        tr(
                            "Adding to your library… This can take a minute or two. You can close this screen.",
                            "Kitaplığa ekleniyor… Bir iki dakika sürebilir, bu ekranı kapatabilirsin.",
                        )
                        .to_string()
                    } else if percent < 100 {
                        trf!("Uploading · {percent}%", "Yükleniyor · %{percent}")
                    } else {
                        tr("Looking up song details…", "Şarkının bilgileri aranıyor…").to_string()
                    };
                    y += note(y, &message);
                }
                Stage::Done => {
                    y += 60.0;
                    icon(ui, Icon::Downloaded, pos2(cx, y + 28.0), 56.0, accent());
                    y += 72.0;
                    y += paragraph(ui, pos2(cx, y), &self.upload.done_text, 17.0, Weight::Regular, WHITE, width) + 28.0;
                    let label = tr("Upload another", "Başka şarkı yükle");
                    if tinted_button(ui, Id::new("upload-again"), button(y), Icon::Plus, label, true) {
                        self.reset_upload();
                        self.pick_upload();
                    }
                    y += 48.0;
                }
                Stage::Edit => y = self.upload_form(ui, x0, x1, y),
            }
            if !self.upload.error.is_empty() {
                y += 18.0;
                y += paragraph(ui, pos2(cx, y), &self.upload.error, 15.0, Weight::Regular, accent(), width);
            }
            y + 40.0
        });
    }

    fn upload_form(&mut self, ui: &mut Ui, x0: f32, x1: f32, top: f32) -> f32 {
        let (cx, width) = ((x0 + x1) / 2.0, x1 - x0);
        let mut y = top + 12.0;
        let key = |url: &str| (!url.is_empty()).then(|| Path::new(url).to_path_buf());
        let cover = key(&self.upload.song.cover);
        let rect = Rect::from_min_size(pos2(cx - 95.0, y), vec2(190.0, 190.0));
        artwork(ui, &mut self.covers, cover.as_deref(), &self.upload.song.title, rect, 12.0);
        y += 202.0;
        if !self.upload.sure {
            let message = tr(
                "Not sure about this one. Check the details or pick the right song below.",
                "Emin olunamadı; bilgileri kontrol et ya da aşağıdan doğru şarkıyı seç.",
            );
            y += paragraph(ui, pos2(cx, y), message, 13.0, Weight::Regular, secondary(), width);
        }
        let song = &mut self.upload.song;
        for (i, (label, value)) in [
            (tr("Title", "Şarkı"), &mut song.title),
            (tr("Artist", "Sanatçı"), &mut song.artist),
            (tr("Album", "Albüm"), &mut song.album),
        ]
        .into_iter()
        .enumerate()
        {
            y += 12.0;
            y = text(ui, pos2(x0 + 4.0, y), Align2::LEFT_TOP, label, 13.0, Weight::Regular, secondary(), width).bottom() + 4.0;
            let rect = Rect::from_min_size(pos2(x0, y), vec2(width, 46.0));
            ui.painter().rect_filled(rect, 11.0, fill());
            field(ui, Id::new(("upload-field", i)), rect.shrink2(vec2(14.0, 0.0)), value, "", tertiary(), false);
            y += 46.0;
        }
        y += 18.0;
        let ready = !self.upload.song.title.trim().is_empty() && !self.upload.song.artist.trim().is_empty();
        let rect = Rect::from_min_size(pos2(x0, y), vec2(width, 48.0));
        let label = tr("Choose playlist and add", "Liste seç ve ekle");
        if tinted_button(ui, Id::new("upload-save"), rect, Icon::Plus, label, ready) {
            self.open_sheet(Sheet::UploadList);
        }
        y += 48.0 + 26.0;
        text(ui, pos2(x0, y + 12.0), Align2::LEFT_CENTER, tr("Found online", "İnternette bulunanlar"), 13.0, Weight::Regular, secondary(), 240.0);
        if self.upload.searching {
            spinner(ui, pos2(x1 - 10.0, y + 12.0), 16.0, 2.0, secondary());
        } else {
            let label = tr("Search again", "Yeniden ara");
            if link(ui, Id::new("upload-search"), pos2(x1, y + 12.0), Align2::RIGHT_CENTER, label, 15.0, Weight::Regular, accent()) {
                self.search_upload();
            }
        }
        y += 32.0;
        if self.upload.matches.is_empty() && !self.upload.searching {
            y += self.empty(ui, x0, x1, y, tr("No results.", "Sonuç bulunamadı."));
        }
        for i in 0..self.upload.matches.len() {
            let found = self.upload.matches[i].clone();
            let row = Rect::from_min_size(pos2(x0, y), vec2(width, 62.0));
            let response = tap(ui, Id::new(("upload-match", i)), row);
            if response.hovered() {
                ui.painter().rect_filled(row.expand2(vec2(8.0, 0.0)), 8.0, alpha(WHITE, 13));
            }
            let cover = Rect::from_min_size(row.min + vec2(0.0, 7.0), vec2(48.0, 48.0));
            artwork(ui, &mut self.covers, key(&found.cover).as_deref(), &found.title, cover, 6.0);
            let (left, room) = (x0 + 60.0, width - 60.0 - 34.0);
            text(ui, pos2(left, row.center().y - 1.0), Align2::LEFT_BOTTOM, &found.title, 16.0, Weight::Regular, WHITE, room);
            let detail = format!("{} · {}", found.artist, found.album);
            text(ui, pos2(left, row.center().y + 2.0), Align2::LEFT_TOP, &detail, 13.0, Weight::Regular, secondary(), room);
            if self.upload.chosen == Some(i) {
                icon(ui, Icon::Check, pos2(x1 - 11.0, row.center().y), 22.0, accent());
            }
            if response.clicked() {
                self.choose_match(i);
            }
            y += 62.0;
        }
        y
    }

    // ---------------------------------------------------------------- çalar

    pub(super) fn duration(&self) -> f64 {
        self.now_playing.as_ref().map_or(0.0, |t| t.duration_secs)
    }

    fn play_icon(&self) -> Icon {
        if self.state == PlayState::Playing {
            Icon::Pause
        } else {
            Icon::Play
        }
    }

    fn play_pause(&mut self, ui: &Ui, id: Id, center: egui::Pos2, area: f32, size: f32) {
        if self.server.is_waiting() {
            spinner(ui, center, size * 0.6, 2.5, WHITE);
            return;
        }
        let hint = tr("Play / Pause", "Çal / Duraklat");
        if icon_button(ui, id, center, area, self.play_icon(), size, WHITE, hint) {
            self.toggle_play();
        }
    }

    fn volume_slider(&mut self, ui: &Ui, id: Id, rect: Rect) {
        icon(ui, Icon::Volume, pos2(rect.left() + 10.0, rect.center().y), 20.0, secondary());
        let bar = Rect::from_min_max(pos2(rect.left() + 30.0, rect.top()), rect.max);
        if let Some((value, _)) = slider(ui, id, bar, self.volume, 5.0) {
            self.volume = value;
            if let Some(engine) = self.engine.as_mut() {
                engine.set_volume(value);
            }
        }
    }

    pub(super) fn ui_mini(&mut self, ctx: &egui::Context) {
        let covered = self.phone.adder.is_open() || self.phone.rule_slide.is_open() || self.upload.slide.is_open() || self.vinyra.slide.is_open() || self.phone.now.is_open();
        let here = self.server.connected() || self.phone.local_only;
        self.phone.mini.set(self.has_track() && here && !covered, ctx);
        let t = self.phone.mini.progress(ctx);
        if t <= 0.0 {
            return;
        }
        let Some(track) = self.now_playing.clone() else { return };
        let screen = ctx.screen_rect();
        let width = (screen.width() - 16.0).min(720.0).round();
        let min = pos2((screen.center().x - width / 2.0).round(), screen.bottom() - 72.0 + ((1.0 - t) * 90.0).round());
        let rect = Rect::from_min_size(min, vec2(width, 64.0));
        Area::new(Id::new("phone-mini")).order(Order::Middle).fixed_pos(rect.min).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(screen);
            let response = ui.allocate_rect(rect, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            shadow(ui, rect, 16.0, 18.0);
            ui.painter().rect_filled(rect, 16.0, alpha(ELEVATED2, 0xF2));
            // Alt kenardaki ince ilerleme çizgisi; köşe yuvarlaklığının içinde kalır.
            let progress = (self.position() / self.duration().max(0.001)).clamp(0.0, 1.0) as f32;
            let full = ui.painter().with_clip_rect(Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max));
            full.rect_filled(rect, 16.0, alpha(WHITE, 20));
            let x = rect.left() + rect.width() * progress;
            let done = ui.painter().with_clip_rect(Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), pos2(x, rect.bottom())));
            done.rect_filled(rect, 16.0, accent());

            let cy = rect.center().y;
            let cover = Rect::from_center_size(pos2(rect.left() + 30.0, cy), vec2(44.0, 44.0));
            artwork(ui, &mut self.covers, Some(&track.path), &track.album, cover, 8.0);
            let mut right = rect.right() - 30.0;
            if icon_button(ui, Id::new("mini-next"), pos2(right, cy), 44.0, Icon::Next, 30.0, WHITE, tr("Next", "Sonraki")) {
                self.step(true, false);
            }
            right -= 44.0;
            self.play_pause(ui, Id::new("mini-play"), pos2(right, cy), 44.0, 30.0);
            right -= 30.0;
            if width > 520.0 {
                let bar = Rect::from_min_max(pos2(right - 130.0, cy - 14.0), pos2(right - 10.0, cy + 14.0));
                self.volume_slider(ui, Id::new("mini-volume"), bar);
                right -= 150.0;
            }
            let left = cover.right() + 12.0;
            text(ui, pos2(left, cy - 1.0), Align2::LEFT_BOTTOM, &track.title, 15.0, Weight::Semi, WHITE, right - left);
            text(ui, pos2(left, cy + 2.0), Align2::LEFT_TOP, &track.artist, 13.0, Weight::Regular, secondary(), right - left);
            if response.clicked() {
                self.phone.now.set(true, ctx);
                self.phone.now_drag = 0.0;
            }
        });
    }

    pub(super) fn ui_now(&mut self, ctx: &egui::Context) {
        if !self.has_track() {
            self.phone.now.set(false, ctx);
        }
        let t = self.phone.now.progress(ctx);
        let Some(track) = self.now_playing.clone().filter(|_| t > 0.0) else { return };
        let screen = ctx.screen_rect();
        let shift = ((1.0 - t) * screen.height()).max(self.phone.now_drag).round();
        let rect = screen.translate(vec2(0.0, shift));
        Area::new(Id::new("phone-now")).order(Order::Foreground).fixed_pos(pos2(0.0, 0.0)).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(screen);
            // Aşağı çekerek kapatma.
            let drag = ui.allocate_rect(rect, Sense::click_and_drag());
            if drag.dragged() {
                self.phone.now_drag = (self.phone.now_drag + drag.drag_delta().y).max(0.0);
            } else if drag.drag_stopped() && self.phone.now_drag > screen.height() * 0.16 {
                self.phone.now.set(false, ctx);
            } else if self.phone.now.is_open() && self.phone.now_drag > 0.0 {
                self.phone.now_drag = if self.phone.now_drag < 1.0 { 0.0 } else { self.phone.now_drag * 0.75 };
                ctx.request_repaint();
            }
            ui.painter().rect_filled(rect, 0.0, ELEVATED);
            if self.is_glass() {
                // Cam görünümünde renkler addan değil kapaktan gelir.
                let colors = self.field_colors(ctx).map(|c| theme::mix(c, Color32::BLACK, 0.35));
                super::glass::field(ui, rect, theme::mix(colors[0], Color32::from_rgb(10, 10, 14), 0.62), colors, 0.85, 0.0, 1.0);
                ui.painter().rect_filled(rect, 0.0, alpha(Color32::BLACK, 50));
            } else {
                let hue = hue_of(&track.album);
                glow(ui, rect, alpha(hsl(hue, 0.6, 0.30), 191), alpha(hsl(hue + 40.0, 0.5, 0.16), 140));
            }

            let width = (rect.width() - 56.0).min(424.0);
            let (x0, x1) = ((rect.center().x - width / 2.0).round(), (rect.center().x + width / 2.0).round());
            let cx = rect.center().x;
            let handle = Rect::from_center_size(pos2(cx, rect.top() + 17.0), vec2(36.0, 5.0));
            ui.painter().rect_filled(handle, 2.5, alpha(WHITE, 89));
            if tap(ui, Id::new("now-handle"), handle.expand2(vec2(40.0, 14.0))).clicked() {
                self.phone.now.set(false, ctx);
            }

            // Alttan yukarı: düğmeler, ses, denetimler, çubuk, ad. Kalan yer kapağındır.
            let modes = rect.bottom() - 24.0 - 22.0;
            let volume = modes - 22.0 - 22.0;
            let controls = volume - 18.0 - 46.0;
            let times = controls - 46.0 - 14.0;
            let bar = times - 22.0;
            let artist = bar - 32.0;
            let title = artist - 26.0;

            let space = Rect::from_min_max(pos2(x0, rect.top() + 46.0), pos2(x1, title - 46.0));
            if self.phone.lyrics {
                self.now_lyrics(ui, space, &track);
            } else {
                let playing = self.state == PlayState::Playing;
                let scale = ctx.animate_value_with_time(Id::new("now-art"), if playing { 1.0 } else { 0.82 }, 0.35);
                let side = space.height().min(space.width()).min(400.0).max(40.0) * scale;
                let cover = Rect::from_center_size(space.center(), vec2(side, side));
                shadow(ui, cover, 14.0, 40.0 * scale);
                big_artwork(ui, &mut self.covers, self.cover.as_ref(), Some(&track.path), &track.album, cover, 14.0);
            }

            // Adın sağında kalp ve seçenekler durur.
            let names = (title + artist) / 2.0;
            let loved = self.stats.is_favorite(&track);
            let (heart, hint) = if loved {
                (Icon::Heart, tr("Remove from Favorites", "Favorilerden çıkar"))
            } else {
                (Icon::HeartOutline, tr("Add to Favorites", "Favorilere ekle"))
            };
            let round = |x: f32| ui.painter().circle_filled(pos2(x, names), 16.0, alpha(WHITE, 26));
            round(x1 - 16.0);
            if icon_button(ui, Id::new("now-more"), pos2(x1 - 16.0, names), 38.0, Icon::More, 22.0, WHITE, tr("Options", "Seçenekler")) {
                self.open_sheet(Sheet::Track { track: Box::new(track.clone()), from: None });
            }
            round(x1 - 60.0);
            let color = if loved { accent() } else { WHITE };
            if icon_button(ui, Id::new("now-heart"), pos2(x1 - 60.0, names), 38.0, heart, 20.0, color, hint) {
                self.toggle_favorite(&track);
            }
            let room = width - 90.0;
            text(ui, pos2(x0, title), Align2::LEFT_CENTER, &track.title, 22.0, Weight::Bold, WHITE, room);
            let shown = text(ui, pos2(x0, artist), Align2::LEFT_CENTER, &track.artist, 19.0, Weight::Regular, secondary(), room);
            if !track.artist.is_empty() && tap(ui, Id::new("now-artist"), shown.expand(4.0)).on_hover_text(tr("Go to artist", "Sanatçıya git")).clicked() {
                self.go_to(View::Artist(track.album_artist_or_artist().to_string()));
            }

            let duration = self.duration().max(0.001);
            let position = self.seek_preview.unwrap_or_else(|| self.position()).clamp(0.0, duration);
            let seek = Rect::from_center_size(pos2(cx, bar), vec2(width, 28.0));
            if let Some((value, released)) = slider(ui, Id::new("now-seek"), seek, (position / duration) as f32, 7.0) {
                if released {
                    self.seek_preview = None;
                    self.seek_to(value as f64 * duration);
                } else {
                    self.seek_preview = Some(value as f64 * duration);
                }
            }
            let left = fmt_time(position);
            let right = format!("-{}", fmt_time(duration - position));
            text(ui, pos2(x0, times), Align2::LEFT_CENTER, &left, 12.0, Weight::Regular, secondary(), 90.0);
            text(ui, pos2(x1, times), Align2::RIGHT_CENTER, &right, 12.0, Weight::Regular, secondary(), 90.0);

            let side = width / 2.0 - 48.0;
            if icon_button(ui, Id::new("now-prev"), pos2(cx - side, controls), 64.0, Icon::Prev, 44.0, WHITE, tr("Previous", "Önceki")) {
                self.step(false, false);
            }
            self.play_pause(ui, Id::new("now-play"), pos2(cx, controls), 72.0, 60.0);
            if icon_button(ui, Id::new("now-next"), pos2(cx + side, controls), 64.0, Icon::Next, 44.0, WHITE, tr("Next", "Sonraki")) {
                self.step(true, false);
            }
            let slot = Rect::from_center_size(pos2(cx, volume), vec2(width.min(300.0), 28.0));
            self.volume_slider(ui, Id::new("now-volume"), slot);

            let repeat = self.queue.repeat;
            let modes_row = [
                (Icon::Shuffle, tr("Shuffle", "Karıştır"), self.queue.shuffle()),
                (Icon::Lyrics, tr("Lyrics", "Sözler"), self.phone.lyrics),
                (Icon::Queue, tr("Up next", "Sıradakiler"), false),
                (Icon::Moon, tr("Sleep timer", "Uyku zamanlayıcısı"), self.sleep.is_some()),
                (Icon::Speaker, tr("Output device", "Çıkış aygıtı"), self.output_device.is_some()),
                (if repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat }, tr("Repeat", "Tekrarla"), repeat != Repeat::Off),
            ];
            let step = (width - 44.0) / (modes_row.len() - 1) as f32;
            for (i, (which, hint, active)) in modes_row.into_iter().enumerate() {
                if !mode_button(ui, Id::new(("now-mode", i)), pos2(x0 + 22.0 + step * i as f32, modes), which, hint, active) {
                    continue;
                }
                match i {
                    0 => self.toggle_shuffle(),
                    1 => self.phone.lyrics = !self.phone.lyrics,
                    2 => self.open_sheet(Sheet::Queue),
                    3 => self.open_sheet(Sheet::Pick(Pick::Sleep)),
                    4 => self.open_sheet(Sheet::Pick(Pick::Output)),
                    _ => self.cycle_repeat(),
                }
            }
        });
    }

    fn now_lyrics(&mut self, ui: &mut Ui, rect: Rect, track: &Track) {
        let Some(lyrics) = &self.lyrics else {
            let searching = self.enricher.pending() > 0 || self.lyrics_loading;
            let message = if searching {
                tr("Searching for lyrics…", "Söz aranıyor…")
            } else {
                tr("No lyrics found for this song.", "Bu şarkı için söz bulunamadı.")
            };
            paragraph(ui, pos2(rect.center().x, rect.center().y - 20.0), message, 17.0, Weight::Regular, secondary(), rect.width());
            let at = pos2(rect.center().x, rect.center().y + 20.0);
            let label = tr("Search online", "İnternette ara");
            if !searching && link(ui, Id::new("now-find-lyrics"), at, Align2::CENTER_TOP, label, 17.0, Weight::Semi, accent()) {
                self.fetch_lyrics_online();
            }
            return;
        };
        let current = lyrics.current_index(self.position());
        let changed = current != self.lyrics_line;
        self.lyrics_line = current;
        let (lines, synced) = (&lyrics.lines, lyrics.synced);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("now-lyrics").max_rect(rect));
        child.set_clip_rect(rect);
        let mut jump = None;
        ScrollArea::vertical().id_salt("now-lyrics").auto_shrink([false, false]).show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = 14.0;
            ui.add_space(rect.height() * 0.35);
            for (i, line) in lines.iter().enumerate() {
                let text = if line.text.is_empty() { "♪" } else { line.text.as_str() };
                let here = current == Some(i);
                let color = if here || !synced { WHITE } else { alpha(WHITE, 100) };
                let label = egui::Label::new(egui::RichText::new(text).font(font(22.0, Weight::Bold)).color(color)).wrap().selectable(false);
                let response = if let Some(time) = line.time.filter(|_| synced) {
                    // Satıra tıklamak şarkıyı o ana sarar.
                    let response = ui.add(label.sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        jump = Some(time);
                    }
                    response
                } else {
                    ui.add(label)
                };
                if here && changed {
                    response.scroll_to_me(Some(egui::Align::Center));
                }
            }
            ui.add_space(rect.height() * 0.45);
        });
        let texts = || lines.iter().map(|l| l.text.clone()).collect();
        let at = rect.right_top() + vec2(-18.0, 18.0);
        ui.painter().circle_filled(at, 17.0, alpha(ELEVATED2, 0xE0));
        if icon_button(ui, Id::new("now-share"), at, 40.0, Icon::Share, 20.0, WHITE, tr("Share lyrics", "Sözleri paylaş")) {
            let card = Box::new(ShareCard { track: track.clone(), lines: texts() });
            self.open_sheet(Sheet::ShareLines { card, chosen: Vec::new() });
        }
        if let Some(time) = jump {
            self.seek_to(time);
        }
    }

    // ---------------------------------------------------------------- pencereler

    pub(super) fn ui_sheet(&mut self, ctx: &egui::Context) {
        let Some(sheet) = self.phone.sheet.clone() else { return };
        let elapsed = ctx.input(|i| i.time) - self.phone.sheet_at;
        let t = ease((elapsed / 0.36) as f32);
        if t < 1.0 {
            ctx.request_repaint();
        }
        let screen = ctx.screen_rect();
        // Tıklanan katman öne geçer; pencere çalan ekranının arkasında kalmasın.
        ctx.move_to_top(egui::LayerId::new(Order::Foreground, Id::new("phone-sheet")));
        Area::new(Id::new("phone-sheet")).order(Order::Foreground).fixed_pos(pos2(0.0, 0.0)).constrain(false).show(ctx, |ui| {
            ui.set_clip_rect(screen);
            let backdrop = ui.allocate_rect(screen, Sense::click_and_drag());
            // Cam görünümünde menüler sayfayı karartmaz, yalnızca ortadaki pencereler karartır.
            let menu = glass() && !matches!(sheet, Sheet::Name { .. } | Sheet::Confirm(_) | Sheet::Share(_) | Sheet::ShareLines { .. });
            if !menu {
                ui.painter().rect_filled(screen, 0.0, alpha(BG, (150.0 * t) as u8));
            }
            if backdrop.clicked() || menu && backdrop.secondary_clicked() {
                self.phone.sheet = None;
            }
            match sheet {
                Sheet::Name { purpose, text } => self.name_dialog(ui, screen, t, purpose, text),
                Sheet::Confirm(what) => self.confirm_dialog(ui, screen, t, what),
                Sheet::Queue => self.queue_sheet(ui, screen, t),
                Sheet::Share(card) => self.share_sheet(ui, screen, t, &card),
                Sheet::ShareLines { card, chosen } => self.lines_sheet(ui, screen, t, &card, chosen),
                _ => self.bottom_sheet(ui, screen, t, sheet),
            }
        });
    }

    fn bottom_sheet(&mut self, ui: &mut Ui, screen: Rect, t: f32, sheet: Sheet) {
        // Önce satırlar hazırlanır ki yükseklik bilinsin.
        struct Line {
            text: String,
            value: String,
            accent: bool,
            checked: bool,
            heading: bool,
        }
        let line = |text: &str, accent: bool| Line { text: text.into(), value: String::new(), accent, checked: false, heading: false };
        let heading = |text: &str| Line { heading: true, ..line(text, false) };
        /// Şarkı penceresindeki satırın yaptığı iş.
        enum TrackAct {
            None,
            Favorite,
            PlayNext,
            AddToQueue,
            Artist,
            Album,
            Remove,
            /// Listede yukarı (`true`) ya da aşağı taşı.
            Move(bool),
            Edit,
            NewList,
            AddTo(ListId),
            Share,
        }
        /// Liste, klasör ya da albüm penceresindeki satırın yaptığı iş.
        #[derive(Clone, Copy)]
        enum CardAct {
            Play(bool),
            Love,
            Rename,
            Arrange,
            Rules,
            Cover,
            NoCover,
            Move,
            Take,
            Export,
            Delete,
        }
        let mut card_acts: Vec<CardAct> = Vec::new();
        let folders: Vec<(String, String)> = self.phone.kept.collections.folders.iter().map(|f| (f.id.clone(), f.name.clone())).collect();
        let devices = if let Sheet::Pick(Pick::Output) = &sheet { self.output_devices() } else { Vec::new() };
        let genres: Vec<String> = self.phone.genres.iter().map(|c| c.title.clone()).filter(|g| g != OTHER).collect();
        let mut acts: Vec<TrackAct> = Vec::new();
        let lists: Vec<(ListId, String)> = self
            .cards(Tab::Playlists)
            .iter()
            .filter_map(|c| match &c.view {
                View::List(id) => Some((id.clone(), c.title.clone())),
                _ => None,
            })
            .collect();
        let (title, hint, lines): (String, String, Vec<Line>) = match &sheet {
            Sheet::Track { track, from } => {
                let mut lines = Vec::new();
                let mut add = |line: Line, act: TrackAct| {
                    lines.push(line);
                    acts.push(act);
                };
                let favorite = if self.stats.is_favorite(track) {
                    tr("Remove from Favorites", "Favorilerden çıkar")
                } else {
                    tr("Add to Favorites", "Favorilere ekle")
                };
                add(line(favorite, true), TrackAct::Favorite);
                add(line(tr("Play next", "Sıradaki çal"), false), TrackAct::PlayNext);
                add(line(tr("Add to queue", "Sıraya ekle"), false), TrackAct::AddToQueue);
                if !track.album_artist_or_artist().is_empty() {
                    add(line(tr("Go to artist", "Sanatçıya git"), false), TrackAct::Artist);
                }
                if album_key(track).is_some() {
                    add(line(tr("Go to album", "Albüme git"), false), TrackAct::Album);
                }
                add(line(tr("Share song", "Şarkıyı paylaş"), false), TrackAct::Share);
                if track.remote.is_none() {
                    add(line(tr("Edit tags…", "Etiketleri düzenle…"), false), TrackAct::Edit);
                }
                if from.is_some() {
                    // Taşıma yalnızca liste kendi sırasıyla görünürken anlamlıdır.
                    if self.phone.sort == Sort::ListOrder && self.phone.detail_query.trim().is_empty() {
                        add(line(tr("Move up", "Yukarı taşı"), false), TrackAct::Move(true));
                        add(line(tr("Move down", "Aşağı taşı"), false), TrackAct::Move(false));
                    }
                    add(line(tr("Remove from this playlist", "Bu listeden çıkar"), true), TrackAct::Remove);
                }
                add(heading(tr("Add to playlist", "Çalma listesine ekle")), TrackAct::None);
                add(line(tr("New playlist…", "Yeni liste…"), true), TrackAct::NewList);
                for (id, name) in lists.iter().filter(|l| Some(&l.0) != from.as_ref()) {
                    add(line(name, false), TrackAct::AddTo(id.clone()));
                }
                (track.title.clone(), track.artist.clone(), lines)
            }
            Sheet::Sort => {
                let selected = self.phone.sort;
                let lines = Sort::ALL.iter().map(|s| Line { checked: *s == selected, ..line(s.label(), *s == selected) }).collect();
                (tr("Sort", "Sırala").into(), String::new(), lines)
            }
            Sheet::Quality(view) => {
                let selected = self.server.quality;
                let secs: f64 = self.view_tracks(view).iter().map(|t| t.duration_secs).sum();
                let lines = QUALITIES.iter().map(|q| {
                    // Özgün dosyalar ortalama 285 kbps sayılır; kesin boyut inince belli olur.
                    let bytes = secs * if *q > 0 { *q as f64 } else { 285.0 } * 125.0;
                    let chosen = *q == selected;
                    Line { value: format!("~{}", size_text(bytes as u64)), checked: chosen, ..line(&quality_text(*q), chosen) }
                });
                let hint = tr("Lower quality takes less space on this PC.", "Düşük kalite bilgisayarda daha az yer kaplar.");
                (tr("Download quality", "İndirme kalitesi").into(), hint.into(), lines.collect())
            }
            Sheet::Card(view) => {
                let mut lines = Vec::new();
                let mut add = |label: &str, accent: bool, act: CardAct| {
                    lines.push(line(label, accent));
                    card_acts.push(act);
                };
                let Some(card) = self.card(view) else {
                    self.phone.sheet = None;
                    return;
                };
                if card.count > 0 && !matches!(view, View::Folder(_)) {
                    add(tr("Play", "Çal"), false, CardAct::Play(false));
                    add(tr("Shuffle", "Karıştır"), false, CardAct::Play(true));
                }
                if Self::can_love(view) {
                    let loved = self.is_loved(view);
                    let label = if loved { tr("Remove from Favorites", "Favorilerden çıkar") } else { tr("Add to Favorites", "Favorilere ekle") };
                    add(label, true, CardAct::Love);
                }
                if let View::Rule(_) = view {
                    add(tr("Edit rules", "Kuralları düzenle"), false, CardAct::Rules);
                }
                if matches!(view, View::List(_) | View::Folder(_)) {
                    add(tr("Rename", "Adını değiştir"), false, CardAct::Rename);
                }
                if let View::List(id) = view {
                    if card.count > 1 {
                        add(tr("Edit order", "Sırayı düzenle"), false, CardAct::Arrange);
                    }
                    if let ListId::Server(_) = id {
                        add(tr("Change cover…", "Kapağı değiştir…"), false, CardAct::Cover);
                        if self.list_index(id).is_some_and(|i| self.playlists[i].image_tag.is_some()) {
                            add(tr("Remove cover", "Kapağı kaldır"), false, CardAct::NoCover);
                        }
                    }
                }
                if matches!(view, View::List(_) | View::Rule(_)) {
                    add(tr("Move to folder", "Klasöre taşı"), false, CardAct::Move);
                    if self.phone.kept.collections.folder_of(&view.key()).is_some() {
                        add(tr("Remove from folder", "Klasörden çıkar"), false, CardAct::Take);
                    }
                }
                match view {
                    View::List(_) => {
                        add(tr("Export as M3U", "M3U olarak dışa aktar"), false, CardAct::Export);
                        add(tr("Delete Playlist", "Çalma Listesini Sil"), true, CardAct::Delete);
                    }
                    View::Rule(_) => add(tr("Delete smart playlist", "Akıllı listeyi sil"), true, CardAct::Delete),
                    View::Folder(_) => add(tr("Delete folder", "Klasörü sil"), true, CardAct::Delete),
                    _ => {}
                }
                let hint = match view {
                    View::Folder(_) => super::collections::lists_text(card.count),
                    _ => card.subtitle(),
                };
                (card.shown_title().to_string(), hint, lines)
            }
            Sheet::Create => {
                let lines = [tr("New Playlist", "Yeni Liste"), tr("New smart playlist", "Yeni akıllı liste"), tr("New folder", "Yeni klasör")];
                let hint = tr("A smart playlist fills itself from rules you choose.", "Akıllı liste, seçtiğin kurallara göre kendiliğinden dolar.");
                (tr("Create", "Oluştur").into(), hint.into(), lines.iter().map(|l| line(l, false)).collect())
            }
            Sheet::MoveTo(view) => {
                let current = self.phone.kept.collections.folder_of(&view.key()).map(|f| f.id.clone());
                let mut lines = vec![line(tr("New folder", "Yeni klasör"), true)];
                lines.extend(folders.iter().map(|(id, name)| Line { checked: current.as_ref() == Some(id), ..line(name, false) }));
                (tr("Move to folder", "Klasöre taşı").into(), String::new(), lines)
            }
            Sheet::Pick(pick) => {
                let choice = |text: &str, on: bool| Line { checked: on, ..line(text, on) };
                let rule = |i: usize| self.phone.draft.rules.get(i);
                let (title, lines): (&str, Vec<Line>) = match *pick {
                    Pick::Theme => (tr("Theme", "Tema"), ThemeKind::ALL.iter().map(|k| choice(k.label(), *k == self.theme)).collect()),
                    Pick::Language => {
                        let on = |lang: Lang| !self.lang_auto && self.lang == lang;
                        let system = choice(tr("Windows language", "Bilgisayarın dili"), self.lang_auto);
                        (tr("Language", "Dil"), vec![system, choice("Türkçe", on(Lang::Tr)), choice("English", on(Lang::En))])
                    }
                    Pick::Crossfade => {
                        let label = |s: f32| if s <= 0.0 { tr("Off (gapless)", "Kapalı (boşluksuz)").to_string() } else { trf!("{s} seconds", "{s} saniye") };
                        let lines = CROSSFADE_CHOICES.iter().map(|s| choice(&label(*s), *s == self.crossfade_secs)).collect();
                        (tr("Crossfade between songs", "Şarkılar arası geçiş"), lines)
                    }
                    Pick::Sleep => {
                        let mut lines = vec![choice(tr("Off", "Kapalı"), self.sleep.is_none())];
                        lines.extend(SLEEP_CHOICES_MIN.iter().map(|m| line(&trf!("{m} minutes", "{m} dakika"), false)));
                        lines.push(choice(tr("End of this song", "Bu şarkının sonunda"), self.sleep == Some(Sleep::EndOfTrack)));
                        (tr("Sleep timer", "Uyku zamanlayıcısı"), lines)
                    }
                    Pick::Output => {
                        let mut lines = vec![choice(tr("Windows default", "Windows varsayılanı"), self.output_device.is_none())];
                        lines.extend(devices.iter().map(|d| choice(d, self.output_device.as_ref() == Some(d))));
                        (tr("Output device", "Çıkış aygıtı"), lines)
                    }
                    Pick::Quality => {
                        let lines = QUALITIES.iter().map(|q| choice(&quality_text(*q), *q == self.server.quality)).collect();
                        (tr("Download quality", "İndirme kalitesi"), lines)
                    }
                    Pick::Field(i) => {
                        let now = rule(i).map(|r| r.field);
                        (tr("Rules", "Kurallar"), RuleField::ALL.iter().map(|f| choice(f.label(), Some(*f) == now)).collect())
                    }
                    Pick::Genre(i) => {
                        let now = rule(i).map(|r| r.text.as_str());
                        (tr("Choose genre", "Tür seç"), genres.iter().map(|g| choice(g, Some(g.as_str()) == now)).collect())
                    }
                    Pick::Order => {
                        (tr("Order", "Sıralama"), RuleOrder::ALL.iter().map(|o| choice(o.label(), *o == self.phone.draft.order)).collect())
                    }
                    Pick::Tint => {
                        let lines = GLASS_TINTS.iter().map(|(value, en, turkish)| choice(tr(en, turkish), *value == self.glass.tint)).collect();
                        (tr("Glass tint", "Cam koyuluğu"), lines)
                    }
                    Pick::Limit => (tr("Limit", "En fazla"), LIMITS.iter().map(|l| choice(&limit_text(*l), *l == self.phone.draft.limit)).collect()),
                };
                let hint = match pick {
                    Pick::Sleep if matches!(self.sleep, Some(Sleep::At(_))) => self.sleep_text(),
                    Pick::Genre(_) if genres.is_empty() => tr("Your songs have no genre yet.", "Şarkılarında henüz tür bilgisi yok.").into(),
                    _ => String::new(),
                };
                (title.to_string(), hint, lines)
            }
            Sheet::UploadList => {
                let mut lines = vec![
                    line(tr("New Playlist", "Yeni Çalma Listesi"), true),
                    line(tr("No playlist, library only", "Listeye ekleme, yalnızca kitaplığa"), true),
                ];
                lines.extend(lists.iter().filter(|l| matches!(l.0, ListId::Server(_))).map(|l| line(&l.1, false)));
                (tr("Add to which playlist?", "Hangi listeye eklensin?").into(), String::new(), lines)
            }
            _ => return,
        };

        let menu = glass();
        let row_h = |l: &Line| match (menu, l.heading) {
            (true, true) => 28.0,
            (true, false) => 34.0,
            (false, true) => 34.0,
            (false, false) => SHEET_ROW,
        };
        let content: f32 = lines.iter().map(row_h).sum();
        let (head, width, rect);
        if menu {
            // Tıklanan yerde açılan cam menü; ekrandan taşmaz.
            head = if hint.is_empty() { 42.0 } else { 58.0 };
            width = 280.0;
            let height = (head + content + 10.0).min(screen.height() - 24.0);
            let from = self.phone.sheet_from.unwrap_or(screen.center());
            let x = if from.x + width + 12.0 > screen.right() { from.x - width } else { from.x };
            let min = pos2(x.max(12.0).round(), (from.y + 4.0).min(screen.bottom() - 12.0 - height).max(12.0).round());
            rect = Rect::from_min_size(min, vec2(width, height));
            super::glass::pane(ui, &self.glass, rect, 14.0, t);
        } else {
            head = if hint.is_empty() { 66.0 } else { 88.0 };
            width = (screen.width()).min(SHEET_W);
            let height = (head + content + 20.0).min(screen.height() * 0.82);
            let top = screen.bottom() - height * t;
            rect = Rect::from_min_size(pos2((screen.center().x - width / 2.0).round(), top.round()), vec2(width, height));
            let round = egui::Rounding { nw: 24.0, ne: 24.0, sw: 0.0, se: 0.0 };
            ui.painter().rect_filled(rect, round, ELEVATED);
            let handle = Rect::from_center_size(pos2(rect.center().x, rect.top() + 14.0), vec2(32.0, 4.0));
            ui.painter().rect_filled(handle, 2.0, secondary());
        }
        ui.interact(rect, Id::new("sheet-body"), Sense::click_and_drag());
        let (x0, room) = (rect.left() + if menu { 14.0 } else { 20.0 }, width - if menu { 28.0 } else { 40.0 });
        let (title_y, hint_y) = if menu { (13.0, 33.0) } else { (32.0, 56.0) };
        text(ui, pos2(x0, rect.top() + title_y), Align2::LEFT_TOP, &title, 17.0, Weight::Semi, WHITE, room);
        text(ui, pos2(x0, rect.top() + hint_y), Align2::LEFT_TOP, &hint, 14.0, Weight::Regular, secondary(), room);

        let mut picked = None;
        let body = Rect::from_min_max(pos2(rect.left(), rect.top() + head), rect.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("sheet-list").max_rect(body));
        child.set_clip_rect(body.intersect(screen));
        ScrollArea::vertical().id_salt(("sheet", &title)).auto_shrink([false, false]).show(&mut child, |ui| {
            let area = ui.available_rect_before_wrap();
            let mut y = area.top();
            for (i, l) in lines.iter().enumerate() {
                let row = Rect::from_min_size(pos2(rect.left(), y), vec2(width, row_h(l)));
                y = row.bottom();
                if l.heading {
                    text(ui, pos2(x0, row.bottom() - 6.0), Align2::LEFT_BOTTOM, &l.text, 13.0, Weight::Regular, secondary(), room);
                    continue;
                }
                let response = tap(ui, Id::new(("sheet-row", i)), row);
                if response.hovered() {
                    let (shape, round) = if menu { (row.shrink2(vec2(6.0, 1.0)), 8.0) } else { (row, 0.0) };
                    ui.painter().rect_filled(shape, round, alpha(WHITE, if menu { 28 } else { 12 }));
                }
                let color = if l.accent { accent() } else { WHITE };
                let cy = row.center().y;
                let mut right = rect.right() - if menu { 12.0 } else { 20.0 };
                if l.checked {
                    icon(ui, Icon::Check, pos2(right - 11.0, cy), 22.0, accent());
                }
                if !l.value.is_empty() {
                    right -= 32.0;
                    text(ui, pos2(right, cy), Align2::RIGHT_CENTER, &l.value, 15.0, Weight::Regular, secondary(), 100.0);
                    right -= 90.0;
                } else if l.checked {
                    right -= 32.0;
                }
                text(ui, pos2(x0, cy), Align2::LEFT_CENTER, &l.text, 17.0, Weight::Regular, color, right - x0);
                if response.clicked() {
                    picked = Some(i);
                }
            }
            ui.allocate_rect(Rect::from_min_max(area.min, pos2(area.right(), y + if menu { 6.0 } else { 20.0 })), Sense::hover());
        });

        let Some(i) = picked else { return };
        self.phone.sheet = None;
        match sheet {
            Sheet::Track { track, from } => match acts.swap_remove(i) {
                TrackAct::None => {}
                TrackAct::Favorite => self.toggle_favorite(&track),
                TrackAct::PlayNext => self.play_next(&track),
                TrackAct::AddToQueue => self.add_to_queue(&track),
                TrackAct::Artist => self.go_to(View::Artist(track.album_artist_or_artist().to_string())),
                TrackAct::Album => {
                    if let Some(key) = album_key(&track) {
                        self.go_to(View::Album(key));
                    }
                }
                TrackAct::Remove => {
                    if let Some(id) = &from {
                        self.remove_from_list(id, &track);
                    }
                }
                TrackAct::Move(up) => {
                    if let Some(id) = &from {
                        self.nudge_in_list(id, &track, up);
                    }
                }
                TrackAct::Edit => self.open_tag_editor(&track),
                TrackAct::Share => self.share_song(&track),
                TrackAct::NewList => {
                    self.open_sheet(Sheet::Name { purpose: NameFor::NewList { with: Some(track) }, text: String::new() })
                }
                TrackAct::AddTo(id) => self.add_to_list(&id, &track),
            },
            Sheet::Sort => self.phone.sort = Sort::ALL[i],
            Sheet::Card(view) => {
                let title = self.card(&view).map(|c| c.title).unwrap_or_default();
                match (card_acts[i], &view) {
                    (CardAct::Play(shuffle), _) => {
                        let rows = std::rc::Rc::new(self.view_tracks(&view));
                        self.play_all(&rows, shuffle);
                    }
                    (CardAct::Love, _) => self.toggle_loved(&view),
                    (CardAct::Rules, View::Rule(id)) => self.open_rule_editor(Some(id)),
                    (CardAct::Rename, View::List(id)) => self.open_sheet(Sheet::Name { purpose: NameFor::Rename(id.clone()), text: title }),
                    (CardAct::Rename, View::Folder(id)) => {
                        self.open_sheet(Sheet::Name { purpose: NameFor::RenameFolder(id.clone()), text: title })
                    }
                    (CardAct::Arrange, _) => {
                        if self.phone.detail.as_ref() != Some(&view) || !self.phone.detail_slide.is_open() {
                            self.open_view(view);
                        }
                        self.settle_detail();
                        self.phone.sort = Sort::ListOrder;
                        self.phone.arranging = true;
                    }
                    (CardAct::Cover, View::List(ListId::Server(id))) => self.pick_list_cover(id),
                    (CardAct::NoCover, View::List(ListId::Server(id))) => self.server_op(ListOp::RemoveCover { id: id.clone() }),
                    (CardAct::Move, _) if folders.is_empty() => self.ask_folder_name(Some(view)),
                    (CardAct::Move, _) => self.open_sheet(Sheet::MoveTo(view)),
                    (CardAct::Take, _) => self.move_to_folder(&view, None),
                    (CardAct::Export, View::List(id)) => {
                        if let Some(index) = self.list_index(id) {
                            self.export_m3u(index);
                        }
                    }
                    (CardAct::Delete, View::List(id)) => self.open_sheet(Sheet::Confirm(Confirm::DeleteList(id.clone(), title))),
                    (CardAct::Delete, View::Rule(id)) => self.open_sheet(Sheet::Confirm(Confirm::DeleteRule(id.clone(), title))),
                    (CardAct::Delete, View::Folder(id)) => self.open_sheet(Sheet::Confirm(Confirm::DeleteFolder(id.clone(), title))),
                    _ => {}
                }
            }
            Sheet::Create => match i {
                0 => self.open_sheet(Sheet::Name { purpose: NameFor::NewList { with: None }, text: String::new() }),
                1 => self.open_rule_editor(None),
                _ => self.ask_folder_name(None),
            },
            Sheet::MoveTo(view) => match i.checked_sub(1).and_then(|i| folders.get(i)) {
                Some((id, _)) => self.move_to_folder(&view, Some(id)),
                None => self.ask_folder_name(Some(view)),
            },
            Sheet::Pick(pick) => match pick {
                Pick::Theme => {
                    let ctx = self.ctx.clone();
                    self.set_theme(&ctx, ThemeKind::ALL[i]);
                }
                Pick::Language => self.choose_language([None, Some(Lang::Tr), Some(Lang::En)][i]),
                Pick::Crossfade => self.set_crossfade(CROSSFADE_CHOICES[i]),
                Pick::Sleep => self.set_sleep(match i {
                    0 => None,
                    i => Some(SLEEP_CHOICES_MIN.get(i - 1).map_or(Sleep::EndOfTrack, |m| {
                        Sleep::At(std::time::Instant::now() + std::time::Duration::from_secs(m * 60))
                    })),
                }),
                Pick::Output => self.set_output_device(i.checked_sub(1).and_then(|i| devices.get(i).cloned())),
                Pick::Quality => self.set_quality(QUALITIES[i]),
                Pick::Field(rule) => self.set_rule_field(rule, RuleField::ALL[i]),
                Pick::Genre(rule) => {
                    if let Some(rule) = self.phone.draft.rules.get_mut(rule) {
                        rule.text = genres[i].clone();
                    }
                }
                Pick::Order => self.phone.draft.order = RuleOrder::ALL[i],
                Pick::Limit => self.phone.draft.limit = LIMITS[i],
                Pick::Tint => self.glass.tint = GLASS_TINTS[i].0,
            },
            Sheet::Quality(view) => {
                self.set_quality(QUALITIES[i]);
                self.pin_download(&view);
            }
            Sheet::UploadList => match i {
                0 => self.open_sheet(Sheet::Name { purpose: NameFor::Upload, text: String::new() }),
                1 => self.save_upload(Target::LibraryOnly),
                _ => {
                    if let Some((ListId::Server(id), name)) =
                        lists.into_iter().filter(|l| matches!(l.0, ListId::Server(_))).nth(i - 2)
                    {
                        self.save_upload(Target::List { id, name });
                    }
                }
            },
            _ => {}
        }
    }

    /// Açık ekranları kapatıp verilen sanatçıyı ya da albümü açar.
    fn go_to(&mut self, view: View) {
        let ctx = self.ctx.clone();
        self.phone.now.set(false, &ctx);
        self.phone.settings.set(false, &ctx);
        self.phone.query.clear();
        self.open_view(view);
    }

    /// Sırada bekleyen şarkılar: dokununca çalar; yukarı/aşağı taşınır, çıkarılır.
    fn queue_sheet(&mut self, ui: &mut Ui, screen: Rect, t: f32) {
        const H: f32 = 56.0;
        enum Act {
            Play(usize),
            Nudge(usize, bool),
            Remove(usize),
        }
        let current = self.playing.filter(|(pl, _)| *pl == QUEUE).map(|(_, i)| i);
        let upcoming = current.map(|c| self.queue.upcoming(c)).unwrap_or_default();
        let head = 88.0;
        let height = (head + upcoming.len().max(1) as f32 * H + 20.0).min(screen.height() * 0.82);
        let width = screen.width().min(SHEET_W);
        let top = screen.bottom() - height * t;
        let rect = Rect::from_min_size(pos2((screen.center().x - width / 2.0).round(), top.round()), vec2(width, height));
        ui.interact(rect, Id::new("sheet-body"), Sense::click_and_drag());
        let round = egui::Rounding { nw: 24.0, ne: 24.0, sw: 0.0, se: 0.0 };
        ui.painter().rect_filled(rect, round, ELEVATED);
        let handle = Rect::from_center_size(pos2(rect.center().x, rect.top() + 14.0), vec2(32.0, 4.0));
        ui.painter().rect_filled(handle, 2.0, secondary());
        let (x0, x1) = (rect.left() + 20.0, rect.right() - 8.0);
        text(ui, pos2(x0, rect.top() + 32.0), Align2::LEFT_TOP, tr("Up next", "Sıradakiler"), 17.0, Weight::Semi, WHITE, width - 40.0);
        let hint = if upcoming.is_empty() { tr("Nothing else is queued.", "Sırada başka şarkı yok.").to_string() } else { songs_text(upcoming.len()) };
        text(ui, pos2(x0, rect.top() + 56.0), Align2::LEFT_TOP, &hint, 14.0, Weight::Regular, secondary(), width - 40.0);

        let mut act = None;
        let body = Rect::from_min_max(pos2(rect.left(), rect.top() + head), rect.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("queue-list").max_rect(body));
        child.set_clip_rect(body.intersect(screen));
        ScrollArea::vertical().id_salt("queue-sheet").auto_shrink([false, false]).show(&mut child, |ui| {
            let area = ui.available_rect_before_wrap();
            for row in visible(ui, area.top(), H, upcoming.len()) {
                let index = upcoming[row];
                let Some(track) = self.queue.tracks.get(index) else { continue };
                let y = area.top() + row as f32 * H;
                let cy = y + H / 2.0;
                let names = Rect::from_min_max(pos2(rect.left(), y), pos2(x1 - 122.0, y + H));
                let response = tap(ui, Id::new(("queue-row", index)), names);
                if response.hovered() {
                    ui.painter().rect_filled(names, 0.0, alpha(WHITE, 12));
                }
                if row > 0 {
                    hairline(ui, x0, rect.right(), y);
                }
                let room = names.right() - x0 - 8.0;
                text(ui, pos2(x0, cy - 1.0), Align2::LEFT_BOTTOM, &track.title, 16.0, Weight::Regular, WHITE, room);
                text(ui, pos2(x0, cy + 2.0), Align2::LEFT_TOP, &track.artist, 13.0, Weight::Regular, secondary(), room);
                if response.clicked() {
                    act = Some(Act::Play(index));
                }
                let button = |ui: &Ui, name: &str, x: f32, which: Icon, hint: &str| {
                    icon_button(ui, Id::new((name, index)), pos2(x, cy), 38.0, which, 22.0, secondary(), hint)
                };
                if row > 0 && button(ui, "queue-up", x1 - 100.0, Icon::Up, tr("Move up", "Yukarı taşı")) {
                    act = Some(Act::Nudge(index, true));
                }
                if row + 1 < upcoming.len() && button(ui, "queue-down", x1 - 60.0, Icon::Down, tr("Move down", "Aşağı taşı")) {
                    act = Some(Act::Nudge(index, false));
                }
                if button(ui, "queue-remove", x1 - 20.0, Icon::Close, tr("Remove from the queue", "Sıradan çıkar")) {
                    act = Some(Act::Remove(index));
                }
            }
            let bottom = area.top() + upcoming.len() as f32 * H + 20.0;
            ui.allocate_rect(Rect::from_min_max(area.min, pos2(area.right(), bottom)), Sense::hover());
        });
        match act {
            Some(Act::Play(index)) => {
                self.phone.sheet = None;
                self.play_at(QUEUE, index);
            }
            Some(Act::Nudge(index, earlier)) => self.queue.nudge(index, earlier),
            Some(Act::Remove(index)) => self.remove_from_queue(index),
            None => {}
        }
    }

    fn name_dialog(&mut self, ui: &mut Ui, screen: Rect, t: f32, purpose: NameFor, mut value: String) {
        let (title, confirm) = match &purpose {
            NameFor::Rename(_) | NameFor::RenameFolder(_) => (tr("Rename", "Adını değiştir"), tr("Save", "Kaydet")),
            NameFor::NewFolder { .. } => (tr("New folder", "Yeni klasör"), tr("Create", "Oluştur")),
            NameFor::Token => (tr("ListenBrainz token", "ListenBrainz belirteci"), tr("Save", "Kaydet")),
            _ => (tr("New Playlist", "Yeni Çalma Listesi"), tr("Create", "Oluştur")),
        };
        let rect = dialog(ui, &self.glass, screen, t, 196.0);
        text(ui, rect.min + vec2(24.0, 22.0), Align2::LEFT_TOP, title, 20.0, Weight::Semi, WHITE, rect.width() - 48.0);
        let cell = Rect::from_min_size(rect.min + vec2(24.0, 66.0), vec2(rect.width() - 48.0, 50.0));
        ui.painter().rect_filled(cell, 10.0, ELEVATED2);
        let id = Id::new("phone-name");
        let token = matches!(purpose, NameFor::Token);
        let hint = match purpose {
            NameFor::Token => tr("Leave empty to turn off", "Kapatmak için boş bırak"),
            NameFor::NewFolder { .. } | NameFor::RenameFolder(_) => tr("Folder name", "Klasör adı"),
            _ => tr("Playlist name", "Liste adı"),
        };
        let response = field(ui, id, cell.shrink2(vec2(16.0, 0.0)), &mut value, hint, tertiary(), token);
        if t < 1.0 && !response.has_focus() {
            response.request_focus();
        }
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let (ok, cancel) = dialog_buttons(ui, rect, confirm);
        if (ok || enter) && (token || !value.trim().is_empty()) {
            self.phone.sheet = None;
            match purpose {
                NameFor::NewList { with } => self.create_list(&value, with.map(|t| *t)),
                NameFor::Rename(id) => self.rename_list(&id, &value),
                NameFor::NewFolder { with } => self.create_folder(&value, with.as_ref()),
                NameFor::RenameFolder(id) => self.rename_folder(&id, &value),
                NameFor::Upload => self.save_upload(Target::NewList(value.trim().to_string())),
                NameFor::Token => self.listenbrainz = value.trim().to_string(),
            }
        } else if cancel {
            self.phone.sheet = None;
        } else if self.phone.sheet.is_some() {
            self.phone.sheet = Some(Sheet::Name { purpose, text: value });
        }
    }

    fn confirm_dialog(&mut self, ui: &mut Ui, screen: Rect, t: f32, what: Confirm) {
        let keep = tr("Songs are only removed from this PC. They stay in your library.", "Şarkılar yalnızca bu bilgisayardan silinir. Liste ve şarkılar kitaplığında kalır.");
        let (title, message, confirm) = match &what {
            Confirm::DeleteList(_, name) => (
                trf!("Delete “{name}”?", "“{name}” silinsin mi?"),
                tr("The playlist is deleted permanently. Its songs stay in your library.", "Liste kalıcı olarak silinir. Şarkılar kitaplığında kalır."),
                tr("Delete", "Sil"),
            ),
            Confirm::RemoveDownload(_) => (tr("Remove download?", "İndirme kaldırılsın mı?").into(), keep, tr("Remove", "Kaldır")),
            Confirm::RemoveAllDownloads => {
                (tr("Remove all downloads", "Bütün indirmeleri kaldır").to_string(), keep, tr("Remove", "Kaldır"))
            }
            Confirm::DeleteRule(_, name) => (
                trf!("Delete “{name}”?", "“{name}” silinsin mi?"),
                tr("Only the rules are deleted; your songs stay in the library.", "Yalnızca kural silinir; şarkılar kitaplıkta kalır."),
                tr("Delete", "Sil"),
            ),
            Confirm::DeleteFolder(_, name) => (
                trf!("Delete “{name}”?", "“{name}” silinsin mi?"),
                tr("The playlists inside aren't deleted; they move out of the folder.", "İçindeki listeler silinmez, klasörün dışına çıkar."),
                tr("Delete", "Sil"),
            ),
            Confirm::SignOut => (
                tr("Sign out?", "Çıkış yapılsın mı?").into(),
                tr("Your playlists stay on the server. You need your password to sign in again.", "Listelerin sunucuda kalır. Yeniden girmek için parolan gerekir."),
                tr("Sign Out", "Çıkış Yap"),
            ),
        };
        let rect = dialog(ui, &self.glass, screen, t, 178.0);
        let room = rect.width() - 48.0;
        text(ui, rect.min + vec2(24.0, 22.0), Align2::LEFT_TOP, &title, 20.0, Weight::Semi, WHITE, room);
        let galley = ui.fonts(|f| f.layout(message.to_string(), font(15.0, Weight::Regular), secondary(), room));
        ui.painter().galley(rect.min + vec2(24.0, 60.0), galley, secondary());
        let (ok, cancel) = dialog_buttons(ui, rect, confirm);
        if ok || cancel {
            self.phone.sheet = None;
        }
        if ok {
            match what {
                Confirm::DeleteList(id, name) => self.delete_list(&id, &name),
                Confirm::RemoveDownload(view) => self.unpin_download(&view),
                Confirm::RemoveAllDownloads => self.remove_all_downloads(),
                Confirm::DeleteRule(id, _) => self.delete_rule(&id),
                Confirm::DeleteFolder(id, _) => self.delete_folder(&id),
                Confirm::SignOut => {
                    self.phone.settings.set(false, ui.ctx());
                    self.sign_out_server();
                }
            }
        }
    }

    pub(super) fn ui_toast(&mut self, ctx: &egui::Context) {
        let Some((message, at)) = self.phone.toast.clone() else { return };
        let elapsed = ctx.input(|i| i.time) - at;
        if elapsed > TOAST_SECS {
            self.phone.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
        let fade = ((elapsed / 0.18).min((TOAST_SECS - elapsed) / 0.3)).clamp(0.0, 1.0) as f32;
        let tint = |c: Color32| c.gamma_multiply(fade);
        let painter = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("phone-toast")));
        let screen = ctx.screen_rect();
        let width = (screen.width() - 60.0).min(460.0);
        let mut job = egui::text::LayoutJob::simple(message, font(14.0, Weight::Regular), tint(WHITE), width);
        job.halign = egui::Align::Center;
        let galley = ctx.fonts(|f| f.layout_job(job));
        let size = galley.size() + vec2(32.0, 20.0);
        let raised = if glass() { self.glass.bar_below } else { self.has_track() };
        let bottom = screen.bottom() - if raised { 88.0 } else { 28.0 };
        let rect = Rect::from_min_size(pos2(screen.center().x - size.x / 2.0, bottom - size.y), size);
        painter.rect_filled(rect, size.y.min(44.0) / 2.0, tint(Color32::from_rgb(0x3A, 0x3A, 0x3C)));
        painter.galley(pos2(rect.center().x, rect.top() + 10.0), galley, tint(WHITE));
    }
}

/// Ortadaki pencerenin zemini.
fn dialog(ui: &Ui, look: &super::glass::GlassSettings, screen: Rect, t: f32, height: f32) -> Rect {
    let width = (screen.width() - 48.0).min(360.0);
    let rect = Rect::from_center_size(screen.center() + vec2(0.0, (1.0 - t) * 24.0), vec2(width, height));
    ui.interact(rect, Id::new("dialog-body"), Sense::click_and_drag());
    if glass() {
        super::glass::pane(ui, look, rect, 22.0, t);
    } else {
        ui.painter().rect_filled(rect, 24.0, ELEVATED);
    }
    rect
}

/// Sağ alttaki iki düğme: (onay, vazgeç).
fn dialog_buttons(ui: &Ui, rect: Rect, confirm: &str) -> (bool, bool) {
    let at = rect.max - vec2(30.0, 34.0);
    let width = line(ui, confirm, 17.0, Weight::Semi, accent(), 200.0).size().x;
    let ok = link(ui, Id::new("dialog-ok"), at, Align2::RIGHT_CENTER, confirm, 17.0, Weight::Semi, accent());
    let before = at - vec2(width + 30.0, 0.0);
    let cancel = tr("Cancel", "Vazgeç");
    (ok, link(ui, Id::new("dialog-cancel"), before, Align2::RIGHT_CENTER, cancel, 17.0, Weight::Semi, secondary()))
}

fn mode_button(ui: &Ui, id: Id, center: egui::Pos2, which: Icon, hint: &str, active: bool) -> bool {
    let rect = Rect::from_center_size(center, vec2(44.0, 44.0));
    let response = tap(ui, id, rect);
    let scale = bounce(ui, &response, 0.9);
    if active {
        ui.painter().rect_filled(scaled(rect, scale), 12.0, alpha(accent(), 46));
    } else if response.hovered() {
        ui.painter().rect_filled(scaled(rect, scale), 12.0, alpha(WHITE, 14));
    }
    icon_scaled(ui, which, center, 24.0, if active { accent() } else { secondary() }, scale);
    response.on_hover_text(hint).clicked()
}

/// Yukarıdan aşağıya renk geçişi.
fn glow(ui: &Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(mesh);
}
