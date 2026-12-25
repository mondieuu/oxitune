//! Şarkıyı ya da seçilen sözleri kart görseli olarak paylaşma. Kart ekranda
//! çizilir, ekran görüntüsünden kesilip panoya kopyalanır ya da kaydedilir.
//! Sunucu adresi karta girmez.

use std::sync::Arc;

use eframe::egui::{self, pos2, vec2, Align2, ColorImage, Id, Rect, ScrollArea, Sense, Ui};
use oxitune_core::{tr, trf, Track};

use super::draw::*;
use super::{Sheet, ShareCard};
use crate::app::App;

const MAX_LINES: usize = 6;
const INNER: f32 = 280.0;
const PAD: f32 = 28.0;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ShareTo {
    Clipboard,
    File,
}

/// Karttan dosya adı: Windows'un kabul etmediği karakterler atılır.
fn file_name(track: &Track) -> String {
    let name = if track.artist.is_empty() { track.title.clone() } else { format!("{} - {}", track.artist, track.title) };
    let name: String = name.chars().filter(|c| !r#"\/:*?"<>|"#.contains(*c) && !c.is_control()).collect();
    format!("{}.png", name.trim().trim_end_matches('.'))
}

/// Ekran görüntüsünden kartın olduğu yeri keser.
fn crop(shot: &ColorImage, rect: Rect, ppp: f32) -> Option<image::RgbImage> {
    let [w, h] = shot.size;
    let edge = |v: f32, max: usize| ((v * ppp).round().max(0.0) as usize).min(max);
    let (x0, x1, y0, y1) = (edge(rect.left(), w), edge(rect.right(), w), edge(rect.top(), h), edge(rect.bottom(), h));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(image::RgbImage::from_fn((x1 - x0) as u32, (y1 - y0) as u32, |x, y| {
        let c = shot.pixels[(y0 + y as usize) * w + x0 + x as usize];
        image::Rgb([c.r(), c.g(), c.b()])
    }))
}

impl App {
    pub(super) fn share_song(&mut self, track: &Track) {
        self.open_sheet(Sheet::Share(Box::new(ShareCard { track: track.clone(), lines: Vec::new() })));
    }

    /// Kartı ve altındaki düğmeleri çizer.
    pub(super) fn share_sheet(&mut self, ui: &mut Ui, screen: Rect, t: f32, card: &ShareCard) {
        self.finish_share(ui, &card.track);
        let lyrics = !card.lines.is_empty();
        // Yazılar önce dizilir ki kartın yüksekliği bilinsin; sığmazsa kart küçülür.
        let paragraph = |s: f32, value: &str, size: f32, weight: Weight, color, width: f32, rows: usize| {
            let mut job = egui::text::LayoutJob::simple(value.to_string(), font(size * s, weight), color, width * s);
            job.wrap.max_rows = rows;
            ui.fonts(|f| f.layout_job(job))
        };
        let build = |s: f32| {
            let room = if lyrics { INNER - 64.0 } else { INNER };
            let title = paragraph(s, &card.track.title, if lyrics { 16.0 } else { 22.0 }, Weight::Bold, WHITE, room, 2);
            let artist = paragraph(s, &card.track.artist, if lyrics { 14.0 } else { 17.0 }, Weight::Regular, alpha(WHITE, 178), room, 1);
            let lines: Vec<Arc<egui::Galley>> =
                card.lines.iter().map(|l| paragraph(s, l, 22.0, Weight::Bold, WHITE, INNER, usize::MAX)).collect();
            let names = title.size().y + 2.0 * s + artist.size().y;
            let body = if lyrics {
                names.max(52.0 * s) + 18.0 * s + lines.iter().map(|l| l.size().y).sum::<f32>() + 8.0 * s * (lines.len() - 1) as f32
            } else {
                INNER * s + 18.0 * s + names
            };
            (title, artist, lines, names, body + (18.0 + 16.0 + 2.0 * PAD) * s)
        };
        let room = vec2(screen.width() - 40.0, screen.height() - 130.0);
        let natural = build(1.0).4;
        let s = (room.y / natural).min(room.x / (INNER + 2.0 * PAD)).clamp(0.3, 1.5);
        let (title, artist, lines, names, height) = build(s);
        let size = vec2((INNER + 2.0 * PAD) * s, height).round();
        let min = pos2((screen.center().x - size.x / 2.0).round(), ((screen.height() - size.y - 70.0) / 2.0 + (1.0 - t) * 40.0).round());
        let rect = Rect::from_min_size(min, size);
        ui.interact(rect.expand(8.0), Id::new("sheet-body"), Sense::click_and_drag());

        let hue = hue_of(&card.track.album);
        let (from, to) = (hsl(hue, 0.55, 0.34), hsl(hue + 40.0, 0.5, 0.16));
        let middle = crate::theme::mix(from, to, 0.5);
        let mut mesh = egui::Mesh::default();
        for (corner, color) in [(rect.left_top(), from), (rect.right_top(), middle), (rect.right_bottom(), to), (rect.left_bottom(), middle)] {
            mesh.colored_vertex(corner, color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(mesh);

        let at = rect.min + vec2(PAD, PAD) * s;
        let (side, corner) = if lyrics { (52.0 * s, 8.0 * s) } else { (INNER * s, 14.0 * s) };
        artwork(ui, &mut self.covers, Some(&card.track.path), &card.track.album, Rect::from_min_size(at, vec2(side, side)), corner);
        let mut text_at = if lyrics { at + vec2(side + 12.0 * s, ((side - names) / 2.0).max(0.0)) } else { at + vec2(0.0, side + 18.0 * s) };
        let title_h = title.size().y;
        ui.painter().galley(text_at, title, WHITE);
        text_at.y += title_h + 2.0 * s;
        ui.painter().galley(text_at, artist, WHITE);
        if lyrics {
            let mut y = at.y + names.max(side) + 18.0 * s;
            for line in lines {
                let h = line.size().y;
                ui.painter().galley(pos2(at.x, y), line, WHITE);
                y += h + 8.0 * s;
            }
        }
        let brand = pos2(at.x, rect.bottom() - PAD * s);
        text(ui, brand, Align2::LEFT_BOTTOM, "Oxitune", 12.0 * s, Weight::Semi, alpha(WHITE, 140), 200.0);

        let y = rect.bottom() + 20.0;
        let w = (rect.width().max(300.0) - 12.0) / 2.0;
        let cx = rect.center().x;
        let mut capture = |to| {
            self.phone.share = Some((rect, to));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot);
        };
        let left = Rect::from_min_size(pos2(cx - w - 6.0, y), vec2(w, 48.0));
        let right = Rect::from_min_size(pos2(cx + 6.0, y), vec2(w, 48.0));
        let ready = t >= 1.0;
        if solid_button(ui, Id::new("share-copy"), left, tr("Copy", "Kopyala")) && ready {
            capture(ShareTo::Clipboard);
        }
        if solid_button(ui, Id::new("share-save"), right, tr("Save picture", "Görseli kaydet")) && ready {
            capture(ShareTo::File);
        }
    }

    /// İstenen ekran görüntüsü geldiyse kartı kesip yerine ulaştırır.
    fn finish_share(&mut self, ui: &Ui, track: &Track) {
        let Some((rect, to)) = self.phone.share else { return };
        let shot = ui.input(|i| {
            i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
        });
        let Some(shot) = shot else {
            ui.ctx().request_repaint();
            return;
        };
        self.phone.share = None;
        let Some(picture) = crop(&shot, rect, ui.ctx().pixels_per_point()) else { return };
        match to {
            ShareTo::Clipboard => {
                let copied = crate::clipboard::copy_image(&picture);
                self.notify(if copied { tr("Picture copied", "Görsel kopyalandı") } else { tr("The picture could not be copied", "Görsel kopyalanamadı") });
            }
            ShareTo::File => {
                let dialog = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(file_name(track));
                let Some(file) = dialog.save_file() else { return };
                match picture.save_with_format(&file, image::ImageFormat::Png) {
                    Ok(()) => self.notify(trf!("Saved: {}", "Kaydedildi: {}", file.display())),
                    Err(e) => self.notify(trf!("The picture could not be saved: {e}", "Görsel kaydedilemedi: {e}")),
                }
            }
        }
    }

    /// Paylaşılacak söz satırlarını seçme.
    pub(super) fn lines_sheet(&mut self, ui: &mut Ui, screen: Rect, t: f32, card: &ShareCard, mut chosen: Vec<usize>) {
        const H: f32 = 44.0;
        let rows: Vec<(usize, &String)> = card.lines.iter().enumerate().filter(|(_, l)| !l.trim().is_empty()).collect();
        let width = screen.width().min(560.0);
        let height = (96.0 + rows.len() as f32 * H + 20.0).min(screen.height() * 0.82);
        let min = pos2((screen.center().x - width / 2.0).round(), (screen.bottom() - height * t).round());
        let rect = Rect::from_min_size(min, vec2(width, height));
        ui.interact(rect, Id::new("sheet-body"), Sense::click_and_drag());
        ui.painter().rect_filled(rect, egui::Rounding { nw: 24.0, ne: 24.0, sw: 0.0, se: 0.0 }, ELEVATED);
        let (x0, x1, y) = (rect.left() + 20.0, rect.right() - 20.0, rect.top() + 32.0);
        text(ui, pos2(rect.center().x, y), Align2::CENTER_CENTER, tr("Share lyrics", "Sözleri paylaş"), 17.0, Weight::Semi, WHITE, width - 200.0);
        let cancel = link(ui, Id::new("lines-cancel"), pos2(x0, y), Align2::LEFT_CENTER, tr("Cancel", "Vazgeç"), 17.0, Weight::Regular, accent());
        let ready = !chosen.is_empty();
        let color = if ready { accent() } else { alpha(accent(), 89) };
        let share = link(ui, Id::new("lines-share"), pos2(x1, y), Align2::RIGHT_CENTER, tr("Share", "Paylaş"), 17.0, Weight::Semi, color);
        let hint = tr("Choose lines to share (up to 6)", "Paylaşılacak satırları seç (en çok 6)");
        text(ui, pos2(x0, y + 26.0), Align2::LEFT_TOP, hint, 13.0, Weight::Regular, secondary(), width - 40.0);

        let body = Rect::from_min_max(pos2(rect.left(), rect.top() + 88.0), rect.max);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("lines-list").max_rect(body));
        child.set_clip_rect(body.intersect(screen));
        ScrollArea::vertical().id_salt("lines-sheet").auto_shrink([false, false]).show(&mut child, |ui| {
            let area = ui.available_rect_before_wrap();
            for (row, (i, line)) in rows.iter().enumerate() {
                let cell = Rect::from_min_size(pos2(rect.left(), area.top() + row as f32 * H), vec2(width, H));
                let response = tap(ui, Id::new(("share-line", i)), cell);
                if response.hovered() {
                    ui.painter().rect_filled(cell, 0.0, alpha(WHITE, 12));
                }
                text(ui, pos2(x0, cell.center().y), Align2::LEFT_CENTER, line, 17.0, Weight::Regular, WHITE, width - 80.0);
                let on = chosen.contains(i);
                if on {
                    icon(ui, Icon::Check, pos2(x1 - 11.0, cell.center().y), 22.0, accent());
                }
                if response.clicked() {
                    if on {
                        chosen.retain(|c| c != i);
                    } else if chosen.len() < MAX_LINES {
                        chosen.push(*i);
                    }
                }
            }
            let bottom = area.top() + rows.len() as f32 * H + 20.0;
            ui.allocate_rect(Rect::from_min_max(area.min, pos2(area.right(), bottom)), Sense::hover());
        });
        if cancel {
            self.phone.sheet = None;
        } else if share && ready {
            chosen.sort_unstable();
            let lines = chosen.iter().map(|i| card.lines[*i].clone()).collect();
            self.open_sheet(Sheet::Share(Box::new(ShareCard { track: card.track.clone(), lines })));
        } else if self.phone.sheet.is_some() {
            self.phone.sheet = Some(Sheet::ShareLines { card: Box::new(card.clone()), chosen });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    #[test]
    fn file_names_are_safe() {
        let track = Track { title: "Ne/Var: \"Ne\" Yok?".into(), artist: "AC\\DC".into(), ..Default::default() };
        assert_eq!(file_name(&track), "ACDC - NeVar Ne Yok.png");
        assert_eq!(file_name(&Track { title: "Son...".into(), ..Default::default() }), "Son.png");
    }

    #[test]
    fn the_card_is_cut_out_of_the_screen() {
        let mut shot = ColorImage::new([10, 8], Color32::BLACK);
        shot.pixels[2 * 10 + 4] = Color32::from_rgb(1, 2, 3);
        // Yakınlaştırma 2: ekrandaki 1 nokta 2 pikseldir.
        let picture = crop(&shot, Rect::from_min_max(pos2(2.0, 1.0), pos2(4.0, 3.0)), 2.0).unwrap();
        assert_eq!(picture.dimensions(), (4, 4));
        assert_eq!(picture.get_pixel(0, 0).0, [1, 2, 3]);
        assert!(crop(&shot, Rect::from_min_max(pos2(50.0, 0.0), pos2(60.0, 9.0)), 1.0).is_none());
    }
}
