//! Ayarlar ekranı: üstte hesap kartı, altında renkli simgeli gruplar. Seçenekler
//! alttan açılan pencerede durur, seçili olan satırın sağında yazar.

use eframe::egui::{self, pos2, vec2, Align2, Color32, Id, Rect, Ui};
use oxitune_core::plugin::lock;
use oxitune_core::{tr, trf, Lang};

use super::draw::*;
use super::screens::{column, nav_back};
use super::{quality_text, size_text, Confirm, NameFor, Pick, Sheet};
use crate::app::settings::VERSION;
use crate::app::{install_fonts, App, LibAction};
use crate::theme::{self, ThemeKind};

const WIDTH: f32 = 640.0;
const ROW: f32 = 50.0;
/// Ayırıcı çizgi simgenin sağından, yazının hizasından başlar.
const INSET: f32 = 59.0;

/// Satırın sağında ne durduğu.
#[derive(Clone, Copy)]
enum End<'a> {
    Value(&'a str),
    /// Başka bir ekran ya da pencere açar.
    Open(&'a str),
    /// Seçenek listesi açar.
    Pick(&'a str),
    Toggle(bool),
}

struct Entry<'a> {
    icon: Icon,
    color: Color32,
    title: &'a str,
    end: End<'a>,
    accent: bool,
}

fn entry<'a>(icon: Icon, color: Color32, title: &'a str, end: End<'a>) -> Entry<'a> {
    Entry { icon, color, title, end, accent: false }
}

/// Grupları yukarıdan aşağıya dizer.
struct Panel<'a> {
    ui: &'a Ui,
    x0: f32,
    x1: f32,
    y: f32,
}

impl Panel<'_> {
    /// Bir grup çizer; tıklanan satırın sırasını döndürür.
    fn group(&mut self, title: &str, items: &[Entry]) -> Option<usize> {
        let ui = self.ui;
        let at = pos2(self.x0 + 16.0, self.y + 26.0);
        self.y = text(ui, at, Align2::LEFT_TOP, title, 13.0, Weight::Regular, secondary(), 500.0).bottom() + 8.0;
        let rect = Rect::from_min_max(pos2(self.x0, self.y), pos2(self.x1, self.y + ROW * items.len() as f32));
        ui.painter().rect_filled(rect, 12.0, elevated());
        let mut clicked = None;
        for (i, item) in items.iter().enumerate() {
            let row = Rect::from_min_size(pos2(self.x0, self.y + ROW * i as f32), vec2(rect.width(), ROW));
            if !matches!(item.end, End::Value(_)) {
                let response = tap(ui, Id::new(("setting", title, i)), row);
                if response.hovered() {
                    let r = |on: bool| if on { 12.0 } else { 0.0 };
                    let (first, last) = (r(i == 0), r(i + 1 == items.len()));
                    ui.painter().rect_filled(row, egui::Rounding { nw: first, ne: first, sw: last, se: last }, alpha(WHITE, 10));
                }
                if response.clicked() {
                    clicked = Some(i);
                }
            }
            if i > 0 {
                hairline(ui, self.x0 + INSET, self.x1, row.top());
            }
            let cy = row.center().y;
            let square = Rect::from_center_size(pos2(self.x0 + 30.5, cy), vec2(29.0, 29.0));
            ui.painter().rect_filled(square, 7.0, item.color);
            icon(ui, item.icon, square.center(), 18.0, WHITE);
            let mut right = self.x1 - 16.0;
            let value = match item.end {
                End::Toggle(on) => {
                    switch(ui, Id::new(("switch", title, i)), pos2(right - 25.5, cy), on);
                    right -= 63.0;
                    ""
                }
                End::Open(value) => {
                    icon(ui, Icon::Right, pos2(right - 5.0, cy), 20.0, tertiary());
                    right -= 20.0;
                    value
                }
                End::Pick(value) => {
                    icon(ui, Icon::UpDown, pos2(right - 5.0, cy), 18.0, tertiary());
                    right -= 20.0;
                    value
                }
                End::Value(value) => value,
            };
            let left = self.x0 + INSET;
            let color = if item.accent { accent() } else { WHITE };
            // Uzun değer (aygıt adı, klasör) adı sıkıştırmasın.
            let wanted = line(ui, value, 15.0, Weight::Regular, secondary(), rect.width() * 0.45).size().x;
            let room = right - left - if value.is_empty() { 0.0 } else { wanted + 14.0 };
            let name = text(ui, pos2(left, cy), Align2::LEFT_CENTER, item.title, 17.0, Weight::Regular, color, room);
            text(ui, pos2(right, cy), Align2::RIGHT_CENTER, value, 15.0, Weight::Regular, secondary(), right - name.right() - 14.0);
        }
        self.y = rect.bottom();
        clicked
    }

    fn note(&mut self, message: &str) {
        let ui = self.ui;
        let galley = ui.fonts(|f| f.layout(message.to_string(), font(12.5, Weight::Regular), secondary(), self.x1 - self.x0 - 32.0));
        self.y += 8.0;
        let height = galley.size().y;
        ui.painter().galley(pos2(self.x0 + 16.0, self.y), galley, secondary());
        self.y += height;
    }
}

/// iOS'taki yeşil anahtar.
fn switch(ui: &Ui, id: Id, center: egui::Pos2, on: bool) {
    let t = ui.ctx().animate_bool_with_time(id, on, 0.18);
    let rect = Rect::from_center_size(center, vec2(51.0, 31.0));
    ui.painter().rect_filled(rect, 15.5, theme::mix(if glass() { Color32::from_rgb(0x58, 0x58, 0x5E) } else { Color32::from_rgb(0x39, 0x39, 0x3D) }, GREEN, t));
    ui.painter().circle_filled(pos2(rect.left() + 15.5 + 20.0 * t, center.y), 13.5, WHITE);
}

impl App {
    pub(super) fn settings_screen(&mut self, ui: &mut Ui) {
        column(ui, ("settings", self.phone.visit), WIDTH, |ui, x0, x1, top| {
            let ctx = ui.ctx().clone();
            if nav_back(ui, Id::new("settings-back"), x0, top + 28.0, tr("My Music", "Müziğim")) {
                self.phone.settings.set(false, &ctx);
            }
            let title_y = if glass() { 10.0 } else { 56.0 };
            let title = text(ui, pos2(x0, top + title_y), Align2::LEFT_TOP, tr("Settings", "Ayarlar"), 34.0, Weight::Bold, WHITE, x1 - x0);
            let y = self.account_card(ui, x0, x1, title.bottom() + 14.0);
            let mut p = Panel { ui, x0, x1, y };
            let pick = |app: &mut Self, what: Pick| app.open_sheet(Sheet::Pick(what));

            let language = if self.lang_auto { tr("Windows language", "Bilgisayarın dili") } else { self.lang.label() };
            let looks = [
                entry(Icon::Contrast, INDIGO, tr("Theme", "Tema"), End::Pick(self.theme.label())),
                entry(Icon::Globe, BLUE, tr("Language", "Dil"), End::Pick(language)),
            ];
            match p.group(tr("Appearance", "Görünüm"), &looks) {
                Some(0) => pick(self, Pick::Theme),
                Some(_) => pick(self, Pick::Language),
                None => {}
            }

            if glass() {
                let tint = super::pages::GLASS_TINTS.iter().find(|(value, ..)| *value == self.glass.tint);
                let tint = tint.map_or("", |(_, en, turkish)| tr(en, turkish));
                let items = [
                    entry(Icon::Sparkle, TEAL, tr("Glass surfaces", "Cam yüzeyler"), End::Toggle(self.glass.clear)),
                    entry(Icon::Contrast, GREY, tr("Glass tint", "Cam koyuluğu"), End::Pick(tint)),
                    entry(Icon::Down, BLUE, tr("Player bar at the bottom", "Oynatıcı çubuğu altta"), End::Toggle(self.glass.bar_below)),
                    entry(Icon::Heart, accent(), tr("Accent colour from the cover", "Vurgu rengini kapaktan al"), End::Toggle(self.glass.cover_accent)),
                    entry(Icon::Moon, INDIGO, tr("Reduce motion", "Hareketi azalt"), End::Toggle(self.glass.still)),
                ];
                match p.group(tr("Glass look", "Cam görünümü"), &items) {
                    Some(0) => self.glass.clear = !self.glass.clear,
                    Some(1) => pick(self, Pick::Tint),
                    Some(2) => self.glass.bar_below = !self.glass.bar_below,
                    Some(3) => self.glass.cover_accent = !self.glass.cover_accent,
                    Some(_) => self.glass.still = !self.glass.still,
                    None => {}
                }
            }

            let (crossfade, sleep) = (self.crossfade_text(), self.sleep_text());
            let device = self.output_device.clone().unwrap_or_else(|| tr("Windows default", "Windows varsayılanı").to_string());
            let eq = if lock(&self.eq).settings().enabled { tr("On", "Açık") } else { tr("Off", "Kapalı") };
            let playback = [
                entry(Icon::Shuffle, ORANGE, tr("Crossfade between songs", "Şarkılar arası geçiş"), End::Pick(&crossfade)),
                entry(Icon::Volume, GREEN, tr("Even out the volume (ReplayGain)", "Ses düzeyini dengele (ReplayGain)"), End::Toggle(self.normalize)),
                entry(Icon::Moon, INDIGO, tr("Sleep timer", "Uyku zamanlayıcısı"), End::Pick(&sleep)),
                entry(Icon::Speaker, BLUE, tr("Output device", "Çıkış aygıtı"), End::Pick(&device)),
                entry(Icon::Equalizer, PURPLE, tr("Equalizer", "Ekolayzır"), End::Open(eq)),
                entry(Icon::Play, GREY, tr("Capture media keys globally", "Medya tuşlarını genel olarak yakala"), End::Toggle(self.global_media_keys)),
            ];
            match p.group(tr("Playback", "Çalma"), &playback) {
                Some(0) => pick(self, Pick::Crossfade),
                Some(1) => self.set_normalize(!self.normalize),
                Some(2) => pick(self, Pick::Sleep),
                Some(3) => pick(self, Pick::Output),
                Some(4) => self.show_eq = !self.show_eq,
                Some(_) => {
                    self.global_media_keys = !self.global_media_keys;
                    let enabled = self.global_media_keys;
                    if let Some(taskbar) = self.taskbar.as_mut() {
                        taskbar.set_media_keys(enabled);
                    }
                }
                None => {}
            }
            p.note(tr(
                "Songs always follow each other without a gap. Volume is evened out only for files that carry a ReplayGain tag. ← and → skip 5 seconds.",
                "Şarkılar her zaman boşluksuz art arda çalar. Ses düzeyi yalnızca ReplayGain etiketi olan dosyalarda dengelenir. ← ve → tuşları 5 saniye sarar.",
            ));

            if self.server.connected() {
                let (quality, used) = (quality_text(self.server.quality), size_text(self.server.cache_bytes));
                let mut items = vec![
                    entry(Icon::Downloaded, accent(), tr("Download quality", "İndirme kalitesi"), End::Pick(&quality)),
                    entry(Icon::Drive, GREY, tr("Space used", "Kullanılan alan"), End::Value(&used)),
                ];
                if self.server.cache_bytes > 0 {
                    let title = tr("Remove all downloads", "Bütün indirmeleri kaldır");
                    items.push(Entry { accent: true, ..entry(Icon::Trash, RED, title, End::Open("")) });
                }
                match p.group(tr("Downloads", "İndirmeler"), &items) {
                    Some(0) => pick(self, Pick::Quality),
                    Some(_) => self.open_sheet(Sheet::Confirm(Confirm::RemoveAllDownloads)),
                    None => {}
                }
                p.note(tr(
                    "For songs that come from the server. Files that are already on this PC always play as they are.",
                    "Sunucudan gelen şarkılar içindir. Bu bilgisayardaki dosyalar her zaman olduğu gibi çalınır.",
                ));
            }

            // İndirme bölümü kendi ekranında durur.
            let get = [entry(Icon::Download, accent(), tr("Download songs", "Şarkı indir"), End::Open(""))];
            if p.group("Vinyra", &get).is_some() {
                self.open_vinyra();
            }

            let listens = if self.listenbrainz.is_empty() { tr("Off", "Kapalı") } else { tr("On", "Açık") };
            let mut library = vec![
                entry(Icon::Upload, PURPLE, tr("Upload a song", "Şarkı yükle"), End::Open("")),
                entry(Icon::FolderPlus, BLUE, tr("Show a folder from this PC", "Bu bilgisayardan klasör göster"), End::Open("")),
                entry(Icon::Queue, GREEN, tr("Import a playlist (M3U)", "Çalma listesi içe aktar (M3U)"), End::Open("")),
                entry(Icon::Globe, TEAL, tr("Find missing covers and lyrics online", "Eksik kapak ve sözleri internetten bul"), End::Toggle(self.auto_online)),
                entry(Icon::Edit, ORANGE, tr("Write found info to the file tags", "Bulunan bilgileri dosya etiketlerine yaz"), End::Toggle(self.write_tags)),
                entry(Icon::Chart, INDIGO, tr("Send listens to ListenBrainz", "Dinlediklerimi ListenBrainz'e gönder"), End::Open(listens)),
            ];
            if !self.phone.kept.searches.is_empty() {
                library.push(entry(Icon::Search, GREY, tr("Clear recent searches", "Son aramaları temizle"), End::Open("")));
            }
            match p.group(tr("Library", "Kitaplık"), &library) {
                Some(0) if self.server.connected() => self.open_upload(),
                Some(0) => self.notify(tr("Sign in to the server first", "Önce sunucuya giriş yap")),
                Some(1) => self.pick_library_folder(),
                Some(2) => self.import_m3u(),
                Some(3) => self.auto_online = !self.auto_online,
                Some(4) => {
                    self.write_tags = !self.write_tags;
                    self.queue_tag_writes();
                }
                Some(5) => self.open_sheet(Sheet::Name { purpose: NameFor::Token, text: self.listenbrainz.clone() }),
                Some(_) => self.phone.kept.searches.clear(),
                None => {}
            }
            let folders = self.library.folders.clone();
            if !folders.is_empty() {
                let names: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
                let items: Vec<Entry> = names.iter().map(|name| entry(Icon::Folder, BLUE, name, End::Open(tr("Remove", "Kaldır")))).collect();
                if let Some(i) = p.group(tr("Folders on this PC", "Bu bilgisayardaki klasörler"), &items) {
                    self.apply_lib_action(Some(LibAction::RemoveFolder(folders[i].clone())));
                }
                p.note(tr(
                    "Removing a folder only hides it here; the files stay where they are.",
                    "Klasörü kaldırmak onu yalnızca buradan gizler; dosyalar yerinde kalır.",
                ));
            }

            let window = [
                entry(Icon::Down, TEAL, tr("Keep playing in the tray when closed", "Kapatılınca bildirim alanında çalmayı sürdür"), End::Toggle(self.close_to_tray)),
                entry(Icon::Mini, BLUE, tr("Mini player", "Mini oynatıcı"), End::Open("Ctrl+M")),
            ];
            match p.group(tr("This PC", "Bu bilgisayar"), &window) {
                Some(0) => self.set_close_to_tray(!self.close_to_tray),
                Some(_) => {
                    self.phone.settings.set(false, &ctx);
                    self.set_mini(true);
                }
                None => {}
            }

            let busy = self.update.checking || self.update.downloading;
            let newer = self.update.release.as_ref().filter(|r| r.installer.is_some()).map(|r| r.version.to_string());
            let update = match &newer {
                Some(version) => trf!("Install version {version}", "{version} sürümünü kur"),
                None => tr("Check for updates", "Güncellemeleri denetle").to_string(),
            };
            let about = [
                entry(Icon::Info, GREY, tr("Version", "Sürüm"), End::Value(VERSION)),
                entry(Icon::Clock, BLUE, tr("Check for updates automatically", "Güncellemeleri otomatik denetle"), End::Toggle(self.auto_update_check)),
                Entry { accent: newer.is_some(), ..entry(Icon::Refresh, GREEN, &update, End::Open(if busy { "…" } else { "" })) },
            ];
            match p.group(tr("About", "Hakkında"), &about) {
                Some(1) => self.auto_update_check = !self.auto_update_check,
                Some(2) if !busy && newer.is_some() => self.install_update(),
                Some(2) if !busy => self.check_for_updates(true),
                _ => {}
            }
            if !self.update.message.is_empty() {
                let message = self.update.message.clone();
                p.note(&message);
            }

            let mut y = p.y + 30.0;
            if self.server.connected() {
                let button = Rect::from_min_max(pos2(x0, y), pos2(x1, y + ROW));
                let response = tap(ui, Id::new("sign-out"), button);
                let shape = scaled(button, bounce(ui, &response, 0.98));
                ui.painter().rect_filled(shape, 12.0, if response.hovered() { elevated_hot() } else { elevated() });
                text(ui, button.center(), Align2::CENTER_CENTER, tr("Sign Out", "Çıkış Yap"), 17.0, Weight::Regular, accent(), 400.0);
                if response.clicked() {
                    self.open_sheet(Sheet::Confirm(Confirm::SignOut));
                }
                y += ROW;
            }
            y + 20.0 + self.bottom_pad()
        });
    }

    /// Kim, hangi sunucuda: en üstteki kart. Giriş yapılmadıysa girişe götürür.
    fn account_card(&mut self, ui: &Ui, x0: f32, x1: f32, y: f32) -> f32 {
        let card = Rect::from_min_max(pos2(x0, y), pos2(x1, y + 80.0));
        let account = self.server.connection.as_ref().map(|c| (c.user_name.clone(), c.url.clone()));
        let mut color = elevated();
        if account.is_none() {
            let response = tap(ui, Id::new("sign-in"), card);
            if response.hovered() {
                color = elevated_hot();
            }
            if response.clicked() {
                self.phone.settings.set(false, ui.ctx());
                self.phone.local_only = false;
            }
        }
        ui.painter().rect_filled(card, 16.0, color);
        let circle = Rect::from_center_size(pos2(x0 + 40.0, card.center().y), vec2(52.0, 52.0));
        shaded_rect(ui, circle, 26.0, accent());
        let (left, room) = (circle.right() + 14.0, card.width() - 120.0);
        let (name, detail, dot) = match &account {
            Some((name, url)) if self.server.offline => {
                text(ui, circle.center(), Align2::CENTER_CENTER, &initial(name), 22.0, Weight::Bold, WHITE, 50.0);
                let _ = url;
                (name.as_str(), tr("Offline", "Çevrimdışı"), GREY)
            }
            Some((name, url)) => {
                text(ui, circle.center(), Align2::CENTER_CENTER, &initial(name), 22.0, Weight::Bold, WHITE, 50.0);
                (name.as_str(), url.as_str(), GREEN)
            }
            None => {
                icon(ui, Icon::Person, circle.center(), 30.0, WHITE);
                icon(ui, Icon::Right, pos2(x1 - 20.0, card.center().y), 20.0, tertiary());
                (tr("Sign in to your server", "Sunucuna giriş yap"), tr("Only the music on this PC is shown", "Yalnızca bu bilgisayardaki müzik görünüyor"), GREY)
            }
        };
        text(ui, pos2(left, card.center().y), Align2::LEFT_BOTTOM, name, 19.0, Weight::Semi, WHITE, room);
        ui.painter().circle_filled(pos2(left + 3.5, card.center().y + 12.0), 3.5, dot);
        text(ui, pos2(left + 12.0, card.center().y + 3.0), Align2::LEFT_TOP, detail, 13.0, Weight::Regular, secondary(), room - 12.0);
        card.bottom()
    }

    pub(super) fn choose_language(&mut self, choice: Option<Lang>) {
        self.lang_auto = choice.is_none();
        self.set_language(choice.unwrap_or_else(crate::state::system_lang));
        self.phone.rev += 1;
    }

    pub(in crate::app) fn set_theme(&mut self, ctx: &egui::Context, kind: ThemeKind) {
        self.theme = kind;
        theme::apply(ctx, kind);
        install_fonts(ctx, kind);
        if kind.is_phone() {
            self.settings_open = false;
            self.enter_phone();
        }
    }
}

/// Hesap dairesindeki harf; Türkçe "i" doğru büyür.
fn initial(name: &str) -> String {
    match name.chars().next() {
        Some('i') => "İ".into(),
        Some(c) => c.to_uppercase().collect(),
        None => "?".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::initial;

    #[test]
    fn the_account_letter_is_upper_case() {
        assert_eq!(["ilgaz", "şule", "Ada", ""].map(initial), ["İ", "Ş", "A", "?"]);
    }
}
