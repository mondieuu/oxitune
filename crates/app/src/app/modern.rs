//! Modern tema düzeni (foobar2000 için Eole temasından esinlenilmiştir):
//! üstte sekmeler, kütüphanede sanatçı listesi + albüm kapak ızgarası,
//! kapaklı gruplara ayrılmış çalma listesi, kapak ve biyografili "çalan
//! parça" sayfası, altta ince ilerleme çizgili kontrol çubuğu.

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use std::path::{Path, PathBuf};

use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, FontId, Layout, Margin, Painter, Rect, RichText, Sense, Stroke, Ui,
    Vec2,
};
use oxitune_core::{fmt_time, fold, PlaybackOrder, PlaylistKind, Track};

use super::{App, BgMsg, LibAction, PlayState, RowAction};
use crate::covers::CoverCache;
use crate::enrich;
use crate::theme::{self, alpha, mix, Palette};

const DEFAULT_ACCENT: Color32 = Color32::from_rgb(15, 177, 255);
pub const HEADER_H: f32 = 90.0;
pub const ROW_H: f32 = 30.0;
const COVER: f32 = 150.0;
const GAP: f32 = 24.0;
const CAPTION_H: f32 = 52.0;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ModernTab {
    #[default]
    Library,
    Playlist,
    NowPlaying,
}

/// Kütüphanedeki bir albüm (aynı sanatçı + albüm adı).
#[derive(Debug, Clone, PartialEq)]
pub struct AlbumEntry {
    pub artist: String,
    pub album: String,
    pub year: Option<u32>,
    /// `Library::tracks` indeksleri.
    pub indices: Vec<usize>,
    /// Kapak için temsilci dosya (albümün ilk parçası).
    pub rep: PathBuf,
    pub duration: f64,
    /// Arama için küçük harfli sanatçı, albüm ve parça adları.
    pub search: String,
}

#[derive(Default)]
pub struct BioState {
    pub artist: String,
    pub text: Option<String>,
    pub source: String,
    pub note: String,
    pub loading: bool,
}

#[derive(Default)]
pub struct ModernState {
    pub tab: ModernTab,
    pub albums: Vec<AlbumEntry>,
    pub selected_artist: Option<String>,
    /// `albums` içinde açık (parça listesi gösterilen) albüm.
    pub expanded: Option<usize>,
    pub bio: BioState,
}

// ------------------------------------------------------------------ saf mantık

/// Kütüphane (sanatçı/albüm/parça sırasına göre sıralı) parçalarını albümlere ayırır.
pub fn group_albums(tracks: &[Track]) -> Vec<AlbumEntry> {
    let mut albums: Vec<AlbumEntry> = Vec::new();
    for (index, track) in tracks.iter().enumerate() {
        let (artist, album) = (track.artist_or_unknown(), track.album_or_unknown());
        match albums.last_mut() {
            Some(last) if last.artist == artist && last.album == album => {
                last.indices.push(index);
                last.duration += track.duration_secs;
                last.search.push(' ');
                last.search.push_str(&fold(&track.title));
                if last.year.is_none() {
                    last.year = track.year;
                }
            }
            _ => albums.push(AlbumEntry {
                artist: artist.to_string(),
                album: album.to_string(),
                year: track.year,
                indices: vec![index],
                rep: track.path.clone(),
                duration: track.duration_secs,
                search: format!("{} {} {}", fold(artist), fold(album), fold(&track.title)),
            }),
        }
    }
    albums
}

/// Izgarada bir satıra sığan kapak sayısı.
pub fn grid_columns(available: f32, cover: f32, gap: f32) -> usize {
    (((available + gap) / (cover + gap)).floor() as usize).max(1)
}

#[derive(Debug, Clone, PartialEq)]
pub enum RowKind {
    /// Albüm başlığı: `first..end` aralığındaki parçaları kapsar.
    Header { first: usize, end: usize },
    Track(usize),
}

#[derive(Debug, Clone)]
pub struct RowInfo {
    pub kind: RowKind,
    pub y: f32,
    pub h: f32,
}

/// Çalma listesini görüntülenecek satırlara (albüm başlıkları + parçalar)
/// ve toplam yüksekliğe çevirir. Albümü olmayan parçalar başlıksızdır.
pub fn build_rows(tracks: &[Track]) -> (Vec<RowInfo>, f32) {
    let mut rows = Vec::with_capacity(tracks.len() + tracks.len() / 8);
    let mut y = 0.0;
    let mut i = 0;
    while i < tracks.len() {
        if tracks[i].album.is_empty() {
            rows.push(RowInfo { kind: RowKind::Track(i), y, h: ROW_H });
            y += ROW_H;
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < tracks.len() && tracks[end].album == tracks[i].album {
            end += 1;
        }
        rows.push(RowInfo { kind: RowKind::Header { first: i, end }, y, h: HEADER_H });
        y += HEADER_H;
        for j in i..end {
            rows.push(RowInfo { kind: RowKind::Track(j), y, h: ROW_H });
            y += ROW_H;
        }
        i = end;
    }
    (rows, y)
}

// ------------------------------------------------------------------ çizim yardımcıları

#[derive(Clone, Copy)]
enum Icon {
    Play,
    Pause,
    Prev,
    Next,
    Stop,
    /// Görselleştirici düğmesi: üç çubuk.
    Bars,
}

fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let p = |x: f32, y: f32| rect.min + vec2(x * rect.width(), y * rect.height());
    let bar = |x0: f32, y0: f32, x1: f32, y1: f32| {
        painter.rect_filled(Rect::from_two_pos(p(x0, y0), p(x1, y1)), 1.0, color);
    };
    let tri = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
        painter.add(egui::Shape::convex_polygon(vec![p(a.0, a.1), p(b.0, b.1), p(c.0, c.1)], color, Stroke::NONE));
    };
    match icon {
        Icon::Play => tri((0.32, 0.18), (0.32, 0.82), (0.82, 0.50)),
        Icon::Pause => {
            bar(0.26, 0.20, 0.43, 0.80);
            bar(0.57, 0.20, 0.74, 0.80);
        }
        Icon::Stop => bar(0.25, 0.25, 0.75, 0.75),
        Icon::Bars => {
            bar(0.16, 0.52, 0.34, 0.82);
            bar(0.41, 0.22, 0.59, 0.82);
            bar(0.66, 0.38, 0.84, 0.82);
        }
        Icon::Prev => {
            bar(0.20, 0.22, 0.31, 0.78);
            tri((0.80, 0.22), (0.80, 0.78), (0.36, 0.50));
        }
        Icon::Next => {
            bar(0.69, 0.22, 0.80, 0.78);
            tri((0.20, 0.22), (0.20, 0.78), (0.64, 0.50));
        }
    }
}

fn icon_button(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size + 10.0), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.circle_filled(rect.center(), rect.width() / 2.0, alpha(color, 28));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    paint_icon(painter, Rect::from_center_size(rect.center(), Vec2::splat(size)), icon, color);
    response
}

/// `text`'i `max_w` genişliğe sığacak şekilde sonuna "…" koyarak kısaltır.
fn fit(ui: &Ui, text: &str, font: &FontId, max_w: f32) -> String {
    ui.fonts(|fonts| {
        let width = |s: &str| fonts.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE).size().x;
        if width(text) <= max_w {
            return text.to_owned();
        }
        let chars: Vec<char> = text.chars().collect();
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let candidate: String = chars[..mid].iter().collect::<String>() + "…";
            if width(&candidate) <= max_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        chars[..lo].iter().collect::<String>() + "…"
    })
}

#[allow(clippy::too_many_arguments)]
fn text_at(ui: &Ui, pos: egui::Pos2, anchor: Align2, text: &str, size: f32, color: Color32, max_w: f32) {
    let font = FontId::proportional(size);
    let shown = fit(ui, text, &font, max_w);
    ui.painter().text(pos, anchor, shown, font, color);
}

fn paint_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Kapağı `rect` içine (oranı koruyarak) çizer; yoksa yer tutucu çizer.
/// Kapağın baskın rengini döndürür.
fn draw_cover(painter: &Painter, covers: &mut CoverCache, key: &Path, rect: Rect, pal: &Palette) -> Option<Color32> {
    match covers.get(key) {
        Some(cover) => {
            let scale = (rect.width() / cover.size.x).min(rect.height() / cover.size.y);
            let shown = Rect::from_center_size(rect.center(), cover.size * scale);
            painter.image(cover.id, shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            cover.accent
        }
        None => {
            painter.rect_filled(rect, 2.0, mix(pal.bg, pal.text, 0.09));
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "♪",
                FontId::proportional(rect.width() / 3.0),
                alpha(pal.text, 40),
            );
            None
        }
    }
}

// ------------------------------------------------------------------ düzen

impl App {
    pub(super) fn rebuild_modern_albums(&mut self) {
        self.modern.albums = group_albums(&self.library.tracks);
        self.modern.expanded = None;
    }

    pub(super) fn ui_modern(&mut self, ctx: &egui::Context) {
        let pal = theme::palette(self.theme);
        let accent = theme::normalize_accent(self.accent.unwrap_or(DEFAULT_ACCENT));
        self.covers.begin_frame(ctx);
        self.ensure_bio();

        let flat = |fill: Color32, margin: Margin| egui::Frame::none().fill(fill).inner_margin(margin);
        egui::TopBottomPanel::top("menu")
            .frame(flat(pal.bg, Margin::symmetric(10.0, 4.0)))
            .show(ctx, |ui| self.ui_menu(ui));
        egui::TopBottomPanel::top("modern_tabs")
            .frame(flat(pal.bg, Margin::symmetric(18.0, 10.0)))
            .show(ctx, |ui| self.modern_tabs(ui, &pal, accent));
        egui::TopBottomPanel::bottom("modern_controls")
            .exact_height(98.0)
            .frame(flat(pal.panel, Margin::ZERO))
            .show(ctx, |ui| self.modern_controls(ui, &pal, accent));
        if self.show_visualizer {
            // Kontrol çubuğunun hemen üstünde; yüksekliği sürüklenerek ayarlanır.
            egui::TopBottomPanel::bottom("modern_visualizer")
                .resizable(true)
                .default_height(120.0)
                .height_range(50.0..=360.0)
                .frame(flat(pal.bg, Margin::symmetric(14.0, 8.0)))
                .show(ctx, |ui| self.ui_visualizer(ui));
        }

        let tab = self.modern.tab;
        let wide = ctx.screen_rect().width() > 1050.0;
        if wide && matches!(tab, ModernTab::Library | ModernTab::Playlist) {
            egui::SidePanel::right("modern_side")
                .default_width(290.0)
                .width_range(220.0..=440.0)
                .frame(flat(pal.panel, Margin::same(14.0)))
                .show(ctx, |ui| self.modern_side(ui, &pal, accent));
        }
        if tab == ModernTab::Library {
            egui::SidePanel::left("modern_artists")
                .default_width(220.0)
                .width_range(150.0..=380.0)
                .frame(flat(pal.panel, Margin::symmetric(0.0, 8.0)))
                .show(ctx, |ui| self.modern_artists(ui, &pal));
        }
        egui::CentralPanel::default().frame(flat(pal.bg, Margin::ZERO)).show(ctx, |ui| match tab {
            ModernTab::Library => self.modern_library(ui, &pal, accent),
            ModernTab::Playlist => self.modern_playlist(ui, &pal, accent),
            ModernTab::NowPlaying => self.modern_now_playing(ui, &pal, accent),
        });
    }

    fn modern_tabs(&mut self, ui: &mut Ui, pal: &Palette, accent: Color32) {
        ui.horizontal(|ui| {
            let tabs = [
                (ModernTab::Library, tr("Library", "Kütüphane")),
                (ModernTab::Playlist, tr("Playlist", "Çalma listesi")),
                (ModernTab::NowPlaying, tr("Now playing", "Çalan parça")),
            ];
            for (tab, label) in tabs {
                let active = self.modern.tab == tab;
                let response = ui.add(
                    egui::Label::new(RichText::new(label).size(15.0).color(if active { pal.full } else { pal.faded }))
                        .sense(Sense::click()),
                );
                if active {
                    let y = response.rect.bottom() + 3.0;
                    ui.painter().line_segment(
                        [pos2(response.rect.left(), y), pos2(response.rect.right(), y)],
                        Stroke::new(2.0_f32, accent),
                    );
                }
                if response.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if response.clicked() {
                    self.modern.tab = tab;
                }
                ui.add_space(30.0);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.lib_filter).hint_text(tr("Search…", "Ara…")).desired_width(210.0));
                ui.add(egui::Label::new(RichText::new(&self.status).small().color(pal.faded)).truncate());
            });
        });
    }

    // -------------------------------------------------------------- kontrol çubuğu

    fn modern_seek_bar(&mut self, ui: &mut Ui, rect: Rect, pal: &Palette, accent: Color32) {
        let active = self.state != PlayState::Stopped;
        let duration = if active { self.now_playing.as_ref().map_or(0.0, |t| t.duration_secs) } else { 0.0 };
        let response = ui.interact(rect, ui.id().with("modern_seek"), Sense::click_and_drag());
        let to_secs = |x: f32| ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * duration;

        if active && duration > 0.0 {
            if response.dragged() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    self.seek_preview = Some(to_secs(pointer.x));
                }
            }
            let target = if response.drag_stopped() {
                self.seek_preview.take()
            } else if response.clicked() {
                response.interact_pointer_pos().map(|p| to_secs(p.x))
            } else {
                None
            };
            if let (Some(secs), Some(engine)) = (target, &self.engine) {
                if let Err(e) = engine.seek(secs) {
                    self.status = e;
                }
            }
        }

        let shown = self.seek_preview.unwrap_or_else(|| self.position());
        let fraction = if duration > 0.0 { (shown / duration).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let hot = response.hovered() || response.dragged();
        let thickness = if hot { 4.0 } else { 2.0 };
        let y = rect.center().y;
        let painter = ui.painter();
        painter.rect_filled(
            Rect::from_min_max(pos2(rect.left(), y - thickness / 2.0), pos2(rect.right(), y + thickness / 2.0)),
            1.0,
            alpha(pal.text, 38),
        );
        let x = rect.left() + rect.width() * fraction;
        if active {
            painter.rect_filled(
                Rect::from_min_max(pos2(rect.left(), y - thickness / 2.0), pos2(x, y + thickness / 2.0)),
                1.0,
                accent,
            );
            painter.circle_filled(pos2(x, y), if hot { 7.0 } else { 5.0 }, accent);
        }
        if response.hovered() && active {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    fn modern_controls(&mut self, ui: &mut Ui, pal: &Palette, accent: Color32) {
        ui.add_space(8.0);
        let (seek_rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
        self.modern_seek_bar(ui, seek_rect.shrink2(vec2(14.0, 0.0)), pal, accent);
        ui.add_space(4.0);

        let active = self.state != PlayState::Stopped;
        let playing = self.state == PlayState::Playing;
        let row = vec2(ui.available_width(), 52.0);
        ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
            ui.add_space(14.0);
            if let (Some(texture), true) = (&self.cover, active) {
                ui.add(egui::Image::new((texture.id(), vec2(46.0, 46.0))).rounding(3.0));
                ui.add_space(8.0);
            }
            if icon_button(ui, Icon::Prev, 20.0, pal.text).on_hover_text(tr("Previous", "Önceki")).clicked() {
                self.step(false, false);
            }
            let (icon, hint) = if playing { (Icon::Pause, tr("Pause (Space)", "Duraklat (Boşluk)")) } else { (Icon::Play, tr("Play (Space)", "Çal (Boşluk)")) };
            if icon_button(ui, icon, 28.0, pal.full).on_hover_text(hint).clicked() {
                self.toggle_play();
            }
            if icon_button(ui, Icon::Next, 20.0, pal.text).on_hover_text(tr("Next", "Sonraki")).clicked() {
                self.step(true, false);
            }
            if icon_button(ui, Icon::Stop, 16.0, pal.faded).on_hover_text(tr("Stop", "Durdur")).clicked() {
                self.stop();
            }
            ui.add_space(14.0);

            let right_w = 500.0;
            let text_w = (ui.available_width() - right_w).max(140.0);
            ui.allocate_ui_with_layout(vec2(text_w, 52.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(text_w);
                ui.add_space(6.0);
                match (&self.now_playing, active) {
                    (Some(track), true) => {
                        ui.add(egui::Label::new(RichText::new(&track.title).size(15.5).color(pal.full)).truncate());
                        let mut line = track.artist_or_unknown().to_string();
                        if !track.album.is_empty() {
                            line += &format!(" · {}", track.album);
                        }
                        if let Some(year) = track.year {
                            line += &format!(" ({year})");
                        }
                        ui.add(egui::Label::new(RichText::new(line).size(13.0).color(pal.faded)).truncate());
                    }
                    _ => {
                        ui.add(egui::Label::new(RichText::new(tr("Nothing playing", "Çalan parça yok")).size(14.0).color(pal.faded)));
                    }
                }
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(20.0);
                let vis_color = if self.show_visualizer { accent } else { pal.faded };
                let vis_hint = if self.show_visualizer { tr("Hide the visualizer", "Görselleştiriciyi kapat") } else { tr("Show the visualizer", "Görselleştiriciyi aç") };
                if icon_button(ui, Icon::Bars, 18.0, vis_color).on_hover_text(vis_hint).clicked() {
                    self.show_visualizer = !self.show_visualizer;
                }
                ui.add_space(20.0);
                let order_hint = tr("Playback order (click to change)", "Çalma sırası (tıklayınca değişir)");
                if ui
                    .add(egui::Button::new(RichText::new(self.order.label()).size(12.5).color(pal.text)).frame(false))
                    .on_hover_text(order_hint)
                    .clicked()
                {
                    let all = PlaybackOrder::ALL;
                    let current = all.iter().position(|o| *o == self.order).unwrap_or(0);
                    self.order = all[(current + 1) % all.len()];
                }
                ui.add_space(20.0);
                ui.spacing_mut().slider_width = 90.0;
                if ui
                    .add(egui::Slider::new(&mut self.volume, 0.0..=1.0).show_value(false))
                    .on_hover_text(trf!("Volume: {:.0}%", "Ses: %{:.0}", self.volume * 100.0))
                    .changed()
                {
                    if let Some(engine) = self.engine.as_mut() {
                        engine.set_volume(self.volume);
                    }
                }
                ui.label(RichText::new("🔊").color(pal.faded));
                ui.add_space(26.0);
                let duration = if active { self.now_playing.as_ref().map_or(0.0, |t| t.duration_secs) } else { 0.0 };
                let shown = self.seek_preview.unwrap_or_else(|| self.position()).min(duration.max(0.0));
                ui.label(
                    RichText::new(format!("{} / {}", fmt_time(shown), fmt_time(duration)))
                        .monospace()
                        .size(13.0)
                        .color(pal.faded),
                );
            });
        });
    }

    // -------------------------------------------------------------- yan panel

    fn modern_side(&mut self, ui: &mut Ui, pal: &Palette, accent: Color32) {
        let active = self.now_playing.is_some() && self.state != PlayState::Stopped;
        let side = ui.available_width();
        ui.vertical_centered(|ui| match self.cover.as_ref().filter(|_| active) {
            Some(texture) => {
                let size = texture.size_vec2();
                let scale = side / size.x.max(size.y).max(1.0);
                ui.add(egui::Image::new((texture.id(), size * scale)).rounding(3.0));
            }
            None => {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
                ui.painter().rect_filled(rect, 3.0, mix(pal.panel, pal.text, 0.08));
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "♪",
                    FontId::proportional(side / 3.0),
                    alpha(pal.text, 40),
                );
            }
        });
        if let Some(track) = self.now_playing.as_ref().filter(|_| active) {
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Label::new(RichText::new(&track.title).size(16.0).color(pal.full)).truncate());
                let mut line = track.artist_or_unknown().to_string();
                if let Some(year) = track.year {
                    line += &format!(" · {year}");
                }
                ui.add(egui::Label::new(RichText::new(line).size(13.0).color(pal.faded)).truncate());
                if !track.album.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&track.album).size(13.0).color(pal.faded)).truncate());
                }
            });
        }
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(4.0);
        self.modern_lyrics(ui, pal, accent, 14.5);
    }

    /// Şarkı sözü; eşzamanlıysa çalan satır vurgulanır ve ortada tutulur.
    fn modern_lyrics(&mut self, ui: &mut Ui, pal: &Palette, accent: Color32, size: f32) {
        let active = self.now_playing.is_some() && self.state != PlayState::Stopped;
        if !active {
            ui.label(RichText::new(tr("Nothing playing.", "Çalan parça yok.")).color(pal.faded));
            return;
        }
        if self.lyrics.is_none() {
            let mut fetch = false;
            let searching = self.enricher.pending() > 0 || self.lyrics_loading;
            ui.horizontal_wrapped(|ui| {
                let note = if searching { tr("Searching for lyrics…", "Söz aranıyor…") } else { tr("No lyrics found for this track.", "Bu parça için söz bulunamadı.") };
                ui.label(RichText::new(note).color(pal.faded));
                if !searching && ui.small_button(tr("Search online", "Çevrimiçi ara")).clicked() {
                    fetch = true;
                }
            });
            if !self.lyrics_note.is_empty() {
                ui.label(RichText::new(&self.lyrics_note).small().color(pal.faded));
            }
            if fetch {
                self.fetch_lyrics_online();
            }
            return;
        }
        let lyrics = self.lyrics.as_ref().expect("söz var");
        let current = lyrics.current_index(self.position());
        let line_changed = current != self.lyrics_line;
        self.lyrics_line = current;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.add_space(6.0);
                for (index, line) in lyrics.lines.iter().enumerate() {
                    let text = if line.text.is_empty() { "♪" } else { line.text.as_str() };
                    let is_current = current == Some(index);
                    let rich = if is_current {
                        RichText::new(text).size(size + 2.0).color(accent)
                    } else if lyrics.synced {
                        RichText::new(text).size(size).color(pal.faded)
                    } else {
                        RichText::new(text).size(size).color(pal.text)
                    };
                    let response = ui.add(egui::Label::new(rich).wrap());
                    if is_current && line_changed {
                        response.scroll_to_me(Some(Align::Center));
                    }
                    ui.add_space(7.0);
                }
            });
        });
    }

    // -------------------------------------------------------------- kütüphane

    fn modern_artists(&mut self, ui: &mut Ui, pal: &Palette) {
        let row_h = 32.0;
        let total = self.lib_tree.len() + 1;
        let selected = self.modern.selected_artist.clone();
        let mut pick: Option<Option<String>> = None;
        let mut open: Option<String> = None;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, total, |ui, range| {
            for i in range {
                let (name, label, count) = if i == 0 {
                    (None, tr("All artists", "Tüm sanatçılar").to_string(), self.library.tracks.len())
                } else {
                    let node = &self.lib_tree[i - 1];
                    (Some(node.name.clone()), node.name.clone(), node.count)
                };
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                let is_selected = selected == name;
                if is_selected {
                    ui.painter().rect_filled(rect, 0.0, pal.selected);
                } else if response.hovered() {
                    ui.painter().rect_filled(rect, 0.0, alpha(pal.text, 14));
                }
                let color = if is_selected { pal.full } else { pal.text };
                text_at(
                    ui,
                    pos2(rect.left() + 16.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    &label,
                    14.0,
                    color,
                    rect.width() - 70.0,
                );
                ui.painter().text(
                    pos2(rect.right() - 12.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    count.to_string(),
                    FontId::proportional(12.0),
                    pal.faded,
                );
                if response.clicked() {
                    pick = Some(name.clone());
                }
                if response.double_clicked() {
                    open = name.clone();
                }
                response.on_hover_text(tr("Click: filter albums · Double-click: the artist's tracks tab", "Tıklama: albümleri süz · Çift tıklama: sanatçının şarkıları sekmesi"));
            }
        });

        if let Some(choice) = pick {
            self.modern.selected_artist = choice;
            self.modern.expanded = None;
        }
        if let Some(name) = open {
            self.open_artist_tab(name);
        }
    }

    fn modern_library(&mut self, ui: &mut Ui, pal: &Palette, accent: Color32) {
        if self.library.tracks.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() / 3.0);
                let text = if self.pending_scans > 0 {
                    tr("Scanning the library…", "Kütüphane taranıyor…")
                } else if self.server.syncing() {
                    tr("Loading the library…", "Kütüphane yükleniyor…")
                } else {
                    tr("The library is empty.", "Kütüphane boş.")
                };
                ui.label(RichText::new(text).size(18.0).color(pal.faded));
                if self.pending_scans == 0 && !self.server.syncing() {
                    ui.add_space(8.0);
                    if ui.button(tr("Add music folder…", "Müzik klasörü ekle…")).clicked() {
                        self.pick_library_folder();
                    }
                    if !self.server.connected()
                        && ui.button(tr("Connect to a Jellyfin server…", "Jellyfin sunucusuna bağlan…")).clicked()
                    {
                        self.settings_open = true;
                    }
                }
            });
            return;
        }

        let needle = fold(self.lib_filter.trim());
        let artist_filter = self.modern.selected_artist.clone();
        let visible: Vec<usize> = self
            .modern
            .albums
            .iter()
            .enumerate()
            .filter(|(_, a)| artist_filter.as_ref().map_or(true, |f| &a.artist == f))
            .filter(|(_, a)| needle.is_empty() || a.search.contains(&needle))
            .map(|(i, _)| i)
            .collect();
        if visible.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() / 3.0);
                ui.label(RichText::new(tr("No matching albums.", "Eşleşen albüm yok.")).size(16.0).color(pal.faded));
            });
            return;
        }

        let width = ui.available_width();
        let cols = grid_columns(width - 28.0, COVER, GAP);
        let rows = visible.len().div_ceil(cols);
        let expanded_row = self
            .modern
            .expanded
            .and_then(|album| visible.iter().position(|v| *v == album))
            .map(|pos| pos / cols);
        let mut action: Option<LibAction> = None;
        let mut toggle: Option<usize> = None;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(14.0);
            for row in 0..rows {
                let (row_rect, _) = ui.allocate_exact_size(vec2(width, COVER + CAPTION_H), Sense::hover());
                if ui.is_rect_visible(row_rect) {
                    for col in 0..cols {
                        let Some(&album_index) = visible.get(row * cols + col) else { break };
                        let album = &self.modern.albums[album_index];
                        let cell = Rect::from_min_size(
                            pos2(row_rect.left() + 14.0 + col as f32 * (COVER + GAP), row_rect.top()),
                            vec2(COVER, COVER + CAPTION_H),
                        );
                        let response = ui.interact(cell, ui.id().with(("album", album_index)), Sense::click());
                        let cover_rect = Rect::from_min_size(cell.min, Vec2::splat(COVER));
                        let painter = ui.painter().clone();
                        draw_cover(&painter, &mut self.covers, &album.rep, cover_rect, pal);
                        let is_open = self.modern.expanded == Some(album_index);
                        if is_open {
                            painter.rect_stroke(cover_rect.expand(1.0), 0.0, Stroke::new(2.0_f32, accent));
                        }
                        if response.hovered() {
                            painter.rect_filled(cover_rect, 0.0, Color32::from_black_alpha(70));
                            paint_icon(
                                &painter,
                                Rect::from_center_size(cover_rect.center(), Vec2::splat(44.0)),
                                Icon::Play,
                                Color32::WHITE,
                            );
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        text_at(
                            ui,
                            pos2(cell.left(), cell.top() + COVER + 9.0),
                            Align2::LEFT_TOP,
                            &album.album,
                            13.5,
                            pal.text,
                            COVER,
                        );
                        text_at(
                            ui,
                            pos2(cell.left(), cell.top() + COVER + 29.0),
                            Align2::LEFT_TOP,
                            &album.artist,
                            12.0,
                            pal.faded,
                            COVER,
                        );
                        if response.double_clicked() {
                            action = Some(LibAction::Add { indices: album.indices.clone(), play: true });
                        } else if response.clicked() {
                            toggle = Some(album_index);
                        }
                        response.context_menu(|ui| {
                            if ui.button(tr("Play album", "Albümü çal")).clicked() {
                                action = Some(LibAction::Add { indices: album.indices.clone(), play: true });
                                ui.close_menu();
                            }
                            let on_server = album.indices.iter().any(|i| self.library.tracks[*i].remote.is_some());
                            if let Some(playlist) = super::server::playlist_menu(ui, &self.playlists, on_server) {
                                action = Some(LibAction::AddTo { indices: album.indices.clone(), playlist });
                            }
                            if ui.button(tr("Open the artist's tracks in a tab", "Sanatçının şarkılarını sekmede aç")).clicked() {
                                action = Some(LibAction::OpenArtist(album.artist.clone()));
                                ui.close_menu();
                            }
                        });
                    }
                }
                if expanded_row == Some(row) {
                    if let Some(album_index) = self.modern.expanded {
                        self.modern_album_panel(ui, pal, album_index, width, &mut action);
                    }
                }
            }
            ui.add_space(16.0);
        });

        if let Some(album_index) = toggle {
            self.modern.expanded = if self.modern.expanded == Some(album_index) { None } else { Some(album_index) };
        }
        if action.is_some() {
            self.apply_lib_action(action);
        }
    }

    /// Açık albümün, kapağından türeyen renkli parça listesi paneli.
    fn modern_album_panel(
        &mut self,
        ui: &mut Ui,
        _pal: &Palette,
        album_index: usize,
        width: f32,
        action: &mut Option<LibAction>,
    ) {
        let Some(album) = self.modern.albums.get(album_index) else { return };
        let per_col = album.indices.len().div_ceil(2);
        let height = 72.0 + per_col as f32 * 28.0 + 18.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, height + 12.0), Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let panel = Rect::from_min_max(pos2(rect.left() + 8.0, rect.top() + 2.0), pos2(rect.right() - 8.0, rect.bottom() - 8.0));
        let accent = self.covers.get(&album.rep).and_then(|c| c.accent).unwrap_or(DEFAULT_ACCENT);
        let base = theme::text_panel_color(accent);
        let painter = ui.painter().clone();
        paint_gradient(&painter, panel, mix(base, Color32::WHITE, 0.06), mix(base, Color32::BLACK, 0.25));

        let mut sub = trf!("{} · {} tracks · {}", "{} · {} parça · {}", album.artist, album.indices.len(), fmt_time(album.duration));
        if let Some(year) = album.year {
            sub = format!("{year} · {sub}");
        }
        text_at(ui, pos2(panel.left() + 18.0, panel.top() + 14.0), Align2::LEFT_TOP, &album.album, 18.0, Color32::WHITE, panel.width() - 36.0);
        text_at(ui, pos2(panel.left() + 18.0, panel.top() + 42.0), Align2::LEFT_TOP, &sub, 12.5, Color32::from_white_alpha(180), panel.width() - 36.0);

        let col_w = (panel.width() - 54.0) / 2.0;
        for (n, &track_index) in album.indices.iter().enumerate() {
            let Some(track) = self.library.tracks.get(track_index) else { continue };
            let (col, row) = (n / per_col, n % per_col);
            let row_rect = Rect::from_min_size(
                pos2(panel.left() + 18.0 + col as f32 * (col_w + 18.0), panel.top() + 72.0 + row as f32 * 28.0),
                vec2(col_w, 28.0),
            );
            let response = ui.interact(row_rect, ui.id().with(("album_track", album_index, n)), Sense::click());
            if response.hovered() {
                painter.rect_filled(row_rect, 2.0, Color32::from_white_alpha(28));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let number = track.track_no.map_or((n + 1).to_string(), |t| t.to_string());
            painter.text(
                pos2(row_rect.left() + 26.0, row_rect.center().y),
                Align2::RIGHT_CENTER,
                number,
                FontId::proportional(12.5),
                Color32::from_white_alpha(150),
            );
            text_at(
                ui,
                pos2(row_rect.left() + 36.0, row_rect.center().y),
                Align2::LEFT_CENTER,
                &track.title,
                13.5,
                Color32::WHITE,
                col_w - 100.0,
            );
            painter.text(
                pos2(row_rect.right() - 6.0, row_rect.center().y),
                Align2::RIGHT_CENTER,
                fmt_time(track.duration_secs),
                FontId::proportional(12.5),
                Color32::from_white_alpha(150),
            );
            if response.double_clicked() {
                *action = Some(LibAction::Open { index: track_index, play: true });
            }
            response.context_menu(|ui| {
                if ui.button(tr("Play", "Çal")).clicked() {
                    *action = Some(LibAction::Open { index: track_index, play: true });
                    ui.close_menu();
                }
                if let Some(playlist) = super::server::playlist_menu(ui, &self.playlists, track.remote.is_some()) {
                    *action = Some(LibAction::AddTo { indices: vec![track_index], playlist });
                }
            });
            response.on_hover_text(tr("Double-click: play", "Çift tıklama: çal"));
        }
    }

    // -------------------------------------------------------------- çalma listesi

    fn modern_playlist(&mut self, ui: &mut Ui, pal: &Palette, accent: Color32) {
        egui::Frame::none().inner_margin(Margin::symmetric(14.0, 0.0)).show(ui, |ui| {
            self.ui_playlist_tabs(ui);
        });
        ui.add_space(2.0);

        let scroll_to = self.scroll_to.take();
        let dynamic = self.playlists[self.active].kind != PlaylistKind::Normal;
        let tracks = &self.playlists[self.active].tracks;
        if tracks.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() / 3.0);
                let text = if dynamic {
                    tr("No tracks in this view.\nAdd a music folder from the Library tab.", "Bu görünümde şarkı yok.\nKütüphane sekmesinden bir müzik klasörü ekleyin.")
                } else {
                    tr("The playlist is empty.\nDrag files or folders here\nor add them from the File menu.", "Liste boş.\nDosya ya da klasörleri buraya sürükleyin\nya da Dosya menüsünden ekleyin.")
                };
                ui.label(RichText::new(text).size(15.0).color(pal.faded));
            });
            return;
        }

        let (rows, total) = build_rows(tracks);
        let playing_path = self
            .now_playing
            .as_ref()
            .filter(|_| self.state != PlayState::Stopped)
            .map(|t| t.path.clone());
        let selected = self.selected;
        let mut action: Option<RowAction> = None;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show_viewport(ui, |ui, viewport| {
            let width = ui.available_width();
            let origin = ui.cursor().min;
            ui.allocate_space(vec2(width, total + 20.0));
            let painter = ui.painter().clone();

            if let Some((track_index, align)) = scroll_to {
                if let Some(row) = rows.iter().find(|r| r.kind == RowKind::Track(track_index)) {
                    let target = Rect::from_min_size(origin + vec2(0.0, row.y), vec2(width, row.h));
                    ui.scroll_to_rect(target, align);
                }
            }

            let first = rows.partition_point(|r| r.y + r.h < viewport.min.y);
            for row in rows[first..].iter().take_while(|r| r.y <= viewport.max.y) {
                let rect = Rect::from_min_size(origin + vec2(0.0, row.y), vec2(width, row.h));
                match &row.kind {
                    RowKind::Header { first, end } => {
                        let group = &tracks[*first..*end];
                        let response = ui.interact(rect, ui.id().with(("header", first)), Sense::click());
                        painter.line_segment(
                            [pos2(rect.left() + 14.0, rect.top() + 4.0), pos2(rect.right() - 14.0, rect.top() + 4.0)],
                            Stroke::new(1.0_f32, pal.line),
                        );
                        let cover_rect = Rect::from_min_size(pos2(rect.left() + 14.0, rect.top() + 14.0), Vec2::splat(62.0));
                        draw_cover(&painter, &mut self.covers, &group[0].path, cover_rect, pal);

                        let artists_differ = group.iter().any(|t| t.artist != group[0].artist);
                        let artist = if artists_differ { tr("Various artists", "Çeşitli sanatçılar") } else { group[0].artist_or_unknown() };
                        let mut album_line = group[0].album.clone();
                        if let Some(year) = group[0].year {
                            album_line += &format!(" ({year})");
                        }
                        let text_x = cover_rect.right() + 14.0;
                        text_at(ui, pos2(text_x, rect.top() + 22.0), Align2::LEFT_TOP, artist, 16.0, pal.full, width - 280.0);
                        text_at(ui, pos2(text_x, rect.top() + 50.0), Align2::LEFT_TOP, &album_line, 13.5, pal.faded, width - 280.0);
                        let total_secs: f64 = group.iter().map(|t| t.duration_secs).sum();
                        painter.text(
                            pos2(rect.right() - 16.0, rect.top() + 30.0),
                            Align2::RIGHT_TOP,
                            trf!("{} tracks · {}", "{} parça · {}", group.len(), fmt_time(total_secs)),
                            FontId::proportional(12.5),
                            pal.faded,
                        );
                        if response.double_clicked() {
                            action = Some(RowAction::Play(*first));
                        } else if response.clicked() {
                            action = Some(RowAction::Select(*first));
                        }
                    }
                    RowKind::Track(index) => {
                        let track = &tracks[*index];
                        let response = ui.interact(rect, ui.id().with(("track", index)), Sense::click());
                        let is_playing = playing_path.as_ref() == Some(&track.path);
                        if selected == Some(*index) {
                            painter.rect_filled(rect, 0.0, pal.selected);
                        } else if response.hovered() {
                            painter.rect_filled(rect, 0.0, alpha(pal.text, 14));
                        } else if is_playing {
                            painter.rect_filled(rect, 0.0, alpha(accent, 34));
                        }
                        // Seçili satırın zemini canlı mavi olduğundan vurgu rengi orada okunmaz.
                        let is_selected = selected == Some(*index);
                        let color = if is_selected {
                            pal.full
                        } else if is_playing {
                            accent
                        } else {
                            pal.text
                        };
                        let faded = if is_selected {
                            alpha(pal.full, 200)
                        } else if is_playing {
                            accent
                        } else {
                            pal.faded
                        };
                        let marker = if is_playing {
                            "▶".to_string()
                        } else {
                            track.track_no.map_or((index + 1).to_string(), |n| n.to_string())
                        };
                        painter.text(
                            pos2(rect.left() + 66.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            marker,
                            FontId::proportional(13.0),
                            faded,
                        );
                        let show_artist = track.album.is_empty() || dynamic;
                        let title_w = if show_artist { width * 0.45 } else { width - 170.0 };
                        text_at(ui, pos2(rect.left() + 82.0, rect.center().y), Align2::LEFT_CENTER, &track.title, 14.0, color, title_w);
                        if show_artist {
                            text_at(
                                ui,
                                pos2(rect.left() + 82.0 + title_w + 12.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                track.artist_or_unknown(),
                                13.0,
                                faded,
                                width * 0.3,
                            );
                        }
                        painter.text(
                            pos2(rect.right() - 18.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            fmt_time(track.duration_secs),
                            FontId::proportional(13.0),
                            faded,
                        );
                        if response.double_clicked() {
                            action = Some(RowAction::Play(*index));
                        } else if response.clicked() {
                            action = Some(RowAction::Select(*index));
                        }
                        response.context_menu(|ui| {
                            if ui.button(tr("Play", "Çal")).clicked() {
                                action = Some(RowAction::Play(*index));
                                ui.close_menu();
                            }
                            if ui.button(tr("Look up info online", "Bilgileri çevrimiçi ara")).clicked() {
                                action = Some(RowAction::LookUp(*index));
                                ui.close_menu();
                            }
                            if let Some(playlist) = super::server::playlist_menu(ui, &self.playlists, track.remote.is_some()) {
                                action = Some(RowAction::AddTo(*index, playlist));
                            }
                            if !dynamic && ui.button(tr("Remove from playlist", "Listeden kaldır")).clicked() {
                                action = Some(RowAction::Remove(*index));
                                ui.close_menu();
                            }
                        });
                    }
                }
            }
        });
        self.apply_row_action(action);
    }

    // -------------------------------------------------------------- çalan parça

    /// Çalan parçanın sanatçısı için biyografiyi (önbellekten ya da çevrimiçi) hazırlar.
    pub(super) fn ensure_bio(&mut self) {
        if self.modern.tab != ModernTab::NowPlaying || self.state == PlayState::Stopped {
            return;
        }
        let Some(track) = &self.now_playing else { return };
        let artist = track.artist.trim().to_string();
        if artist.is_empty() || self.modern.bio.artist == artist {
            return;
        }
        self.modern.bio = BioState { artist: artist.clone(), ..Default::default() };
        if let Some((source, text)) = enrich::load_bio(&self.data_dir, &artist) {
            if text.trim().is_empty() {
                self.modern.bio.note = tr("No biography found for this artist.", "Bu sanatçı için biyografi bulunamadı.").into();
            } else {
                self.modern.bio.text = Some(text);
                self.modern.bio.source = source;
            }
        } else if self.auto_online {
            self.modern.bio.loading = true;
            let (tx, ctx, data_dir) = (self.tx.clone(), self.ctx.clone(), self.data_dir.clone());
            let lang = self.lang;
            std::thread::spawn(move || {
                let result = oxitune_plugins::biography::lookup(&artist, lang);
                match &result {
                    Ok(Some(bio)) => enrich::save_bio(&data_dir, &artist, &bio.source, &bio.text),
                    Ok(None) => enrich::save_bio(&data_dir, &artist, "", ""),
                    Err(_) => {}
                }
                let _ = tx.send(BgMsg::Bio { artist, result });
                ctx.request_repaint();
            });
        } else {
            self.modern.bio.note = tr("Online fetching must be enabled for the biography (Plugins menu).", "Biyografi için çevrimiçi getirme açık olmalı (Eklentiler menüsü).").into();
        }
    }

    fn modern_now_playing(&mut self, ui: &mut Ui, pal: &Palette, accent: Color32) {
        let rect = ui.max_rect();
        let active = self.now_playing.is_some() && self.state != PlayState::Stopped;
        let tint = if active { theme::text_panel_color(accent) } else { pal.bg };
        let (top, bottom) = if pal.dark {
            (mix(pal.bg, tint, 0.85), pal.bg)
        } else {
            (mix(pal.bg, tint, 0.55), pal.bg)
        };
        paint_gradient(ui.painter(), rect, top, bottom);

        let Some(track) = self.now_playing.clone().filter(|_| active) else {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() / 3.0);
                ui.label(RichText::new(tr("Nothing playing", "Çalan parça yok")).size(20.0).color(pal.faded));
            });
            return;
        };
        // Zemin renkli olduğundan yazılar açık temada da beyazdır.
        let (head, body, soft) = if pal.dark {
            (Color32::WHITE, Color32::from_white_alpha(225), Color32::from_white_alpha(150))
        } else {
            (Color32::from_gray(20), Color32::from_gray(40), Color32::from_gray(90))
        };

        let total = ui.available_size();
        let left_w = 300.0_f32.min(total.x * 0.3);
        let right_w = if total.x > 1000.0 { 320.0 } else { 0.0 };
        let mid_w = (total.x - left_w - right_w - 16.0 * if right_w > 0.0 { 4.0 } else { 3.0 }).max(220.0);
        ui.add_space(18.0);
        ui.horizontal_top(|ui| {
            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.set_width(left_w);
                match &self.cover {
                    Some(texture) => {
                        let size = texture.size_vec2();
                        let scale = left_w / size.x.max(size.y).max(1.0);
                        ui.add(egui::Image::new((texture.id(), size * scale)).rounding(3.0));
                    }
                    None => {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(left_w), Sense::hover());
                        ui.painter().rect_filled(rect, 3.0, Color32::from_black_alpha(60));
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            "♪",
                            FontId::proportional(left_w / 3.0),
                            Color32::from_white_alpha(60),
                        );
                    }
                }
            });
            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.set_width(mid_w);
                ui.add(egui::Label::new(RichText::new(track.artist_or_unknown()).size(28.0).italics().color(head)).truncate());
                let mut line = track.title.clone();
                if !track.album.is_empty() {
                    line += &format!("  ·  {}", track.album);
                }
                if let Some(year) = track.year {
                    line += &format!(" ({year})");
                }
                ui.add(egui::Label::new(RichText::new(line).size(15.0).color(soft)).truncate());
                ui.add_space(12.0);

                let bio = &self.modern.bio;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if bio.loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new(tr("Looking up the biography…", "Biyografi aranıyor…")).color(soft));
                        });
                    } else if let Some(text) = &bio.text {
                        for paragraph in text.split('\n').filter(|p| !p.trim().is_empty()) {
                            ui.add(egui::Label::new(RichText::new(paragraph).size(15.0).color(body)).wrap());
                            ui.add_space(8.0);
                        }
                        ui.label(RichText::new(trf!("Source: {}", "Kaynak: {}", bio.source)).small().color(soft));
                    } else if !bio.note.is_empty() {
                        ui.label(RichText::new(&bio.note).color(soft));
                    }
                });
            });
            if right_w > 0.0 {
                ui.add_space(18.0);
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    ui.label(RichText::new(tr("Lyrics", "Şarkı sözü")).size(14.0).color(soft));
                    ui.add_space(6.0);
                    self.modern_lyrics(ui, pal, accent_for_lyrics(pal, accent), 15.0);
                });
            }
        });
    }
}

/// Renkli zeminde şarkı sözü vurgusu: koyu temada kapak rengi, açık temada koyu ton.
fn accent_for_lyrics(pal: &Palette, accent: Color32) -> Color32 {
    if pal.dark {
        mix(accent, Color32::WHITE, 0.35)
    } else {
        mix(accent, Color32::BLACK, 0.35)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(path: &str, artist: &str, album: &str, title: &str) -> Track {
        Track { path: path.into(), artist: artist.into(), album: album.into(), title: title.into(), ..Default::default() }
    }

    #[test]
    fn library_tracks_are_grouped_into_albums() {
        let tracks = [
            Track { year: Some(2001), duration_secs: 100.0, ..track("a/1.mp3", "Ajda", "Alb", "Bir") },
            Track { duration_secs: 50.0, ..track("a/2.mp3", "Ajda", "Alb", "İki") },
            track("b/1.mp3", "Ajda", "Başka", "Tek"),
            track("c/1.mp3", "", "", "Adsız"),
        ];
        let albums = group_albums(&tracks);
        assert_eq!(albums.len(), 3);
        assert_eq!(albums[0].indices, [0, 1]);
        assert_eq!((albums[0].year, albums[0].duration), (Some(2001), 150.0));
        assert_eq!(albums[0].rep, PathBuf::from("a/1.mp3"));
        assert!(albums[0].search.contains("ajda") && albums[0].search.contains("iki"));
        assert_eq!((albums[2].artist.as_str(), albums[2].album.as_str()), ("Unknown artist", "Unknown album"));
        assert!(group_albums(&[]).is_empty());
    }

    #[test]
    fn grid_fits_as_many_covers_as_possible() {
        assert_eq!(grid_columns(100.0, 150.0, 18.0), 1);
        assert_eq!(grid_columns(150.0, 150.0, 18.0), 1);
        assert_eq!(grid_columns(318.0, 150.0, 18.0), 2);
        assert_eq!(grid_columns(1000.0, 150.0, 18.0), 6);
    }

    #[test]
    fn playlist_rows_have_headers_per_album() {
        let tracks = [
            track("1", "A", "Alb", "1"),
            track("2", "A", "Alb", "2"),
            track("3", "B", "", "3"),
            track("4", "C", "Öbür", "4"),
        ];
        let (rows, total) = build_rows(&tracks);
        let kinds: Vec<_> = rows.iter().map(|r| r.kind.clone()).collect();
        assert_eq!(
            kinds,
            [
                RowKind::Header { first: 0, end: 2 },
                RowKind::Track(0),
                RowKind::Track(1),
                RowKind::Track(2),
                RowKind::Header { first: 3, end: 4 },
                RowKind::Track(3),
            ]
        );
        assert_eq!(total, 2.0 * HEADER_H + 4.0 * ROW_H);
        // Satırlar kesintisiz dizilir.
        for pair in rows.windows(2) {
            assert_eq!(pair[0].y + pair[0].h, pair[1].y);
        }
        assert!(build_rows(&[]).0.is_empty());
    }
}
