//! Telefon görünümünün şarkı indirme (Vinyra) ekranı.

use eframe::egui::{self, pos2, vec2, Align2, Id, Rect, ScrollArea, Ui};
use oxitune_core::tr;
use oxitune_plugins::vinyra::{Format, Status};

use super::draw::*;
use super::pages::{Item, Settings};
use super::screens::{column, visible, SIDE};
use crate::app::vinyra::{example_text, help_text, status_text, tools_text, updating_text, ToolState};
use crate::app::App;

const WIDTH: f32 = 640.0;
const BOX_H: f32 = 168.0;
const ROW_H: f32 = 56.0;

impl App {
    pub(super) fn vinyra_screen(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let width = (full.width() - 2.0 * SIDE).min(WIDTH);
        let (x0, x1) = ((full.center().x - width / 2.0).round(), (full.center().x + width / 2.0).round());
        let y = full.top() + 28.0;
        text(ui, pos2(x0, y), Align2::LEFT_CENTER, tr("Download songs", "Şarkı indir"), 20.0, Weight::Bold, WHITE, width - 90.0);
        if link(ui, Id::new("vinyra-close"), pos2(x1, y), Align2::RIGHT_CENTER, tr("Close", "Kapat"), 17.0, Weight::Regular, accent()) {
            self.close_vinyra();
        }
        let body = Rect::from_min_max(pos2(full.left(), full.top() + 56.0), full.max);
        let mut body = ui.new_child(egui::UiBuilder::new().id_salt("vinyra-body").max_rect(body));
        column(&mut body, "vinyra", WIDTH, |ui, x0, x1, top| {
            let (cx, width) = ((x0 + x1) / 2.0, x1 - x0);
            let centered = |y: f32, message: &str, color| paragraph(ui, pos2(cx, y), message, 15.0, Weight::Regular, color, width);
            let mut y = match self.vinyra.tools.clone() {
                ToolState::Ready(_) => return self.vinyra_ready_screen(ui, x0, x1, top) + 40.0,
                ToolState::Missing => {
                    let mut y = top + 40.0;
                    y += centered(y, tools_text(), secondary()) + 24.0;
                    let button = Rect::from_min_size(pos2(x0, y), vec2(width, 48.0));
                    let label = tr("Install yt-dlp and FFmpeg", "yt-dlp ve FFmpeg'i kur");
                    if tinted_button(ui, Id::new("vinyra-install"), button, Icon::Download, label, true) {
                        self.install_vinyra_tools();
                    }
                    y + 66.0
                }
                state => {
                    spinner(ui, pos2(cx, top + 108.0), 36.0, 3.0, accent());
                    let message = match &state {
                        ToolState::Installing(text) => text.as_str(),
                        _ => tr("Getting ready…", "Hazırlanıyor…"),
                    };
                    top + 144.0 + centered(top + 144.0, message, secondary())
                }
            };
            if !self.vinyra.error.is_empty() {
                y += paragraph(ui, pos2(cx, y), &self.vinyra.error, 15.0, Weight::Regular, accent(), width);
            }
            y + 40.0
        });
    }

    /// Araçlar hazırken: liste kutusu, seçenekler, düğmeler ve şarkıların durumu.
    fn vinyra_ready_screen(&mut self, ui: &mut Ui, x0: f32, x1: f32, top: f32) -> f32 {
        let (cx, width) = ((x0 + x1) / 2.0, x1 - x0);
        let running = self.vinyra.running;
        let mut y = top + 8.0;
        if !running {
            y += paragraph(ui, pos2(cx, y), help_text(), 13.0, Weight::Regular, secondary(), width) + 12.0;
            y = self.vinyra_box(ui, Rect::from_min_size(pos2(x0, y), vec2(width, BOX_H))) + 14.0;
        }

        let half = (width - 14.0) / 2.0;
        let left = Rect::from_min_size(pos2(x0, y), vec2(half, 48.0));
        let right = Rect::from_min_size(pos2(x1 - half, y), vec2(half, 48.0));
        let whole = Rect::from_min_size(pos2(x0, y), vec2(width, 48.0));
        if running {
            let label = tr("Stop", "Durdur");
            if tinted_button(ui, Id::new("vinyra-stop"), whole, Icon::Close, label, !self.vinyra.stopping()) {
                self.stop_vinyra();
            }
        } else {
            if tinted_button(ui, Id::new("vinyra-file"), left, Icon::Plus, tr("Choose TXT file", "TXT dosyası seç"), true) {
                self.pick_vinyra_list();
            }
            if tinted_button(ui, Id::new("vinyra-start"), right, Icon::Download, tr("Download", "İndir"), self.vinyra_ready()) {
                self.start_vinyra();
            }
        }
        y += 48.0;
        if self.vinyra.updating {
            y += 14.0;
            y += paragraph(ui, pos2(cx, y), updating_text(), 13.0, Weight::Regular, secondary(), width);
        }
        if !self.vinyra.error.is_empty() {
            y += 14.0;
            y += paragraph(ui, pos2(cx, y), &self.vinyra.error, 15.0, Weight::Regular, accent(), width);
        }
        if running || !self.vinyra.rows.is_empty() {
            y = self.vinyra_rows(ui, x0, x1, y + 22.0);
        }
        if !running {
            y = self.vinyra_options(ui, x0, x1, y);
        }
        y
    }

    fn vinyra_box(&mut self, ui: &mut Ui, rect: Rect) -> f32 {
        ui.painter().rect_filled(rect, 12.0, fill());
        let inner = rect.shrink2(vec2(14.0, 12.0));
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("vinyra-box").max_rect(inner));
        child.set_clip_rect(inner.intersect(ui.clip_rect()));
        ScrollArea::vertical().id_salt("vinyra-box-scroll").auto_shrink([false, false]).show(&mut child, |ui| {
            let edit = egui::TextEdit::multiline(&mut self.vinyra.text)
                .id(Id::new("vinyra-text"))
                .frame(false)
                .font(font(16.0, Weight::Regular))
                .text_color(WHITE)
                .hint_text(egui::RichText::new(example_text()).font(font(16.0, Weight::Regular)).color(tertiary()))
                .margin(egui::Margin::ZERO)
                .min_size(inner.size())
                .desired_width(inner.width());
            ui.add(edit);
        });
        rect.bottom()
    }

    fn vinyra_options(&mut self, ui: &Ui, x0: f32, x1: f32, y: f32) -> f32 {
        let mut s = Settings { ui, x0, x1, y };
        let formats = Format::ALL.map(|f| Item::check(f.label(), self.vinyra.settings.format == f));
        if let Some(i) = s.group(tr("Format", "Biçim"), &formats) {
            self.vinyra.settings.format = Format::ALL[i];
        }
        let folder = self.vinyra.folder().display().to_string();
        let yt_dlp = self.vinyra.yt_dlp_text();
        let items = [
            Item::check(tr("Prefer the uncensored version", "Sansürsüz sürümü tercih et"), self.vinyra.settings.uncensored),
            Item { title: tr("Folder", "Klasör"), value: &folder, tappable: true, ..Default::default() },
            Item { title: tr("Update yt-dlp", "yt-dlp'yi güncelle"), value: &yt_dlp, tappable: !self.vinyra.updating, ..Default::default() },
        ];
        match s.group(tr("Options", "Seçenekler"), &items) {
            Some(0) => self.vinyra.settings.uncensored = !self.vinyra.settings.uncensored,
            Some(1) => self.pick_vinyra_folder(),
            Some(_) => self.update_yt_dlp(true),
            None => {}
        }
        s.note(tr(
            "Songs show up in your library as they finish. Files that are already in the folder are never overwritten. A line can end with its own format, for example “flac”.",
            "Şarkılar indikçe kitaplığında görünür. Klasörde zaten olan dosyaların üzerine yazılmaz. Satırın sonuna o şarkının biçimi yazılabilir, örneğin “flac”.",
        ));
        s.y
    }

    fn vinyra_rows(&mut self, ui: &Ui, x0: f32, x1: f32, top: f32) -> f32 {
        let width = x1 - x0;
        let mut y = text(ui, pos2(x0, top), Align2::LEFT_TOP, &self.vinyra.summary(), 15.0, Weight::Semi, WHITE, width - 130.0).bottom();
        if !self.vinyra.running && !self.vinyra.updating && self.vinyra.rows.iter().any(|r| matches!(r.status, Status::Failed(_) | Status::Cancelled)) {
            let label = tr("Try again", "Yeniden dene");
            if link(ui, Id::new("vinyra-retry"), pos2(x1, top), Align2::RIGHT_TOP, label, 15.0, Weight::Regular, accent()) {
                self.retry_vinyra();
            }
        }
        y += 10.0;
        let bar = Rect::from_min_size(pos2(x0, y), vec2(width, 4.0));
        ui.painter().rect_filled(bar, 2.0, alpha(WHITE, 40));
        let done = Rect::from_min_size(bar.min, vec2(width * self.vinyra.progress(), 4.0));
        ui.painter().rect_filled(done, 2.0, accent());
        y += 14.0;
        for note in &self.vinyra.notes {
            y += paragraph(ui, pos2((x0 + x1) / 2.0, y), note, 13.0, Weight::Regular, secondary(), width) + 8.0;
        }
        for i in visible(ui, y, ROW_H, self.vinyra.rows.len()) {
            let row = &self.vinyra.rows[i];
            let at = y + i as f32 * ROW_H;
            let cy = at + ROW_H / 2.0;
            if i > 0 {
                hairline(ui, x0, x1, at);
            }
            let mark = pos2(x1 - 12.0, cy);
            match &row.status {
                Status::Done(_) | Status::Exists => icon(ui, Icon::Check, mark, 22.0, accent()),
                Status::Failed(_) | Status::Cancelled => icon(ui, Icon::Close, mark, 20.0, secondary()),
                Status::Waiting => {}
                _ => spinner(ui, mark, 18.0, 2.0, secondary()),
            }
            let room = width - 40.0;
            text(ui, pos2(x0, cy - 1.0), Align2::LEFT_BOTTOM, &row.title, 16.0, Weight::Regular, WHITE, room);
            let detail = match &row.status {
                Status::Failed(error) => error.clone(),
                Status::Done(track) if !track.artist.is_empty() => format!("{} · {}", track.artist, track.title),
                status => status_text(status),
            };
            text(ui, pos2(x0, cy + 2.0), Align2::LEFT_TOP, &detail, 13.0, Weight::Regular, secondary(), room);
        }
        y + self.vinyra.rows.len() as f32 * ROW_H
    }
}
