//! Şarkı indirme (Vinyra): liste yazılır ya da TXT dosyası seçilir, şarkılar
//! arka planda iner ve bittikçe kitaplığa girer. Telefon görünümünün ekranı
//! `phone/vinyra.rs` dosyasındadır; öteki görünümler buradaki pencereyi kullanır.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui::{self, RichText};
use oxitune_core::{tr, trf};
use oxitune_plugins::vinyra::{self, Event, Format, Options, Row, Status, Tools};

use super::phone::draw::Slide;
use super::{unix_now, App, BgMsg};
use crate::state::{music_dir, VinyraSettings};

/// yt-dlp'nin güncelliğine bu aralıkla bakılır: YouTube sık değişir, eski
/// sürüm bir süre sonra indiremez hâle gelir.
const TOOLS_CHECK_SECS: u64 = 24 * 60 * 60;

/// yt-dlp ve FFmpeg'in durumu.
#[derive(Clone, PartialEq, Default)]
pub enum ToolState {
    #[default]
    Unknown,
    Checking,
    Ready(Tools),
    Missing,
    /// Kuruluyor; içindeki yazı ekranda gösterilir.
    Installing(String),
}

#[derive(Default)]
pub struct VinyraState {
    pub slide: Slide,
    /// Modern ve Klasik görünümdeki pencere.
    window: bool,
    pub settings: VinyraSettings,
    pub tools: ToolState,
    /// yt-dlp güncelleniyor; bitene kadar indirme başlamaz.
    pub updating: bool,
    /// Yazılan şarkı listesi.
    pub text: String,
    pub running: bool,
    /// Açılmakta olan çalma listesi.
    pub opening: Option<String>,
    pub rows: Vec<Row>,
    pub notes: Vec<String>,
    pub error: String,
    stop: Arc<AtomicBool>,
}

pub enum VinyraMsg {
    Tools(Option<Tools>),
    Installing(String),
    Installed(Result<Tools, String>),
    /// yt-dlp güncellemesinin sonucu. `manual`: kullanıcı istedi, sonuç her durumda gösterilir.
    Updated { manual: bool, result: Result<Tools, String> },
    Event(Event),
    Finished(Result<(), String>),
}

/// İndirmenin özeti: (biten, zaten olan, başarısız, toplam).
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Counts {
    pub done: usize,
    pub existing: usize,
    pub failed: usize,
    pub total: usize,
}

impl VinyraState {
    pub fn new(settings: VinyraSettings) -> Self {
        VinyraState { settings, ..Default::default() }
    }

    pub fn folder(&self) -> PathBuf {
        self.settings.folder.clone().unwrap_or_else(|| music_dir().join("Vinyra"))
    }

    /// Kullanılan yt-dlp'nin sürümü ya da "güncelleniyor" yazısı.
    pub fn yt_dlp_text(&self) -> String {
        match &self.tools {
            _ if self.updating => tr("Updating…", "Güncelleniyor…").into(),
            ToolState::Ready(tools) => tools.version.clone(),
            _ => String::new(),
        }
    }

    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    pub fn counts(&self) -> Counts {
        let count = |pick: &dyn Fn(&Status) -> bool| self.rows.iter().filter(|r| pick(&r.status)).count();
        Counts {
            done: count(&|s| matches!(s, Status::Done(_))),
            existing: count(&|s| *s == Status::Exists),
            failed: count(&|s| matches!(s, Status::Failed(_))),
            total: self.rows.len(),
        }
    }

    /// Bütün listenin ilerlemesi (0–1); inmekte olan şarkıların payı da sayılır.
    pub fn progress(&self) -> f32 {
        let part = |status: &Status| match status {
            Status::Downloading(part) => part * 0.9,
            Status::Converting => 0.95,
            status if status.settled() => 1.0,
            _ => 0.0,
        };
        self.rows.iter().map(|r| part(&r.status)).sum::<f32>() / self.rows.len().max(1) as f32
    }

    /// Biten (ya da süren) indirmenin tek satırlık özeti.
    pub fn summary(&self) -> String {
        if let Some(link) = &self.opening {
            return trf!("Reading the playlist… {link}", "Çalma listesi okunuyor… {link}");
        }
        let Counts { done, existing, failed, total } = self.counts();
        if self.running {
            let settled = self.rows.iter().filter(|r| r.status.settled()).count();
            return if self.stopping() {
                tr("Stopping… The current songs are being finished.", "Durduruluyor… İnmekte olan şarkılar tamamlanıyor.").into()
            } else {
                trf!("Downloading · {settled} / {total}", "İndiriliyor · {settled} / {total}")
            };
        }
        let mut parts = vec![trf!("{done} downloaded", "{done} indi")];
        if existing > 0 {
            parts.push(trf!("{existing} already there", "{existing} zaten vardı"));
        }
        if failed > 0 {
            parts.push(trf!("{failed} failed", "{failed} inemedi"));
        }
        parts.join(" · ")
    }
}

/// Satırın sağında gösterilen kısa durum yazısı.
pub fn status_text(status: &Status) -> String {
    match status {
        Status::Waiting => tr("Waiting", "Bekliyor").into(),
        Status::Searching => tr("Searching…", "Aranıyor…").into(),
        Status::Downloading(part) => {
            let percent = (part * 100.0) as u32;
            trf!("{percent}%", "%{percent}")
        }
        Status::Converting => tr("Converting…", "Dönüştürülüyor…").into(),
        Status::Done(_) => tr("Downloaded", "İndi").into(),
        Status::Exists => tr("Already there", "Zaten var").into(),
        Status::Failed(_) => tr("Failed", "İnemedi").into(),
        Status::Cancelled => tr("Cancelled", "İptal").into(),
    }
}

impl App {
    pub(super) fn vinyra_open(&self) -> bool {
        self.vinyra.window || self.vinyra.slide.is_open()
    }

    pub(super) fn open_vinyra(&mut self) {
        if self.is_phone() {
            self.vinyra.slide.set(true, &self.ctx);
        } else {
            self.vinyra.window = true;
        }
        match self.vinyra.tools {
            ToolState::Unknown | ToolState::Missing => self.check_vinyra_tools(),
            _ => self.auto_update_yt_dlp(),
        }
    }

    /// Ekranı kapatır; süren indirme arkada devam eder.
    pub(super) fn close_vinyra(&mut self) {
        self.vinyra.slide.set(false, &self.ctx);
        self.vinyra.window = false;
    }

    fn vinyra_job(&self, work: impl FnOnce(&(dyn Fn(VinyraMsg) + Sync)) + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            work(&|msg| {
                let _ = tx.send(BgMsg::Vinyra(msg));
                ctx.request_repaint();
            })
        });
    }

    fn check_vinyra_tools(&mut self) {
        self.vinyra.tools = ToolState::Checking;
        let own = self.own_tools_dir();
        self.vinyra_job(move |report| report(VinyraMsg::Tools(vinyra::find_tools(&own))));
    }

    /// Oxitune'un kendi güncellediği yt-dlp kopyasının klasörü.
    fn own_tools_dir(&self) -> PathBuf {
        self.data_dir.join("tools")
    }

    /// Günde en çok bir kez, indirme ekranı açılınca çağrılır. Ayarlardan
    /// "Güncellemeleri otomatik denetle" kapatıldıysa yalnızca elle güncellenir.
    fn auto_update_yt_dlp(&mut self) {
        let age = unix_now().saturating_sub(self.vinyra.settings.tools_checked);
        if self.auto_update_check && age >= TOOLS_CHECK_SECS {
            self.update_yt_dlp(false);
        }
    }

    pub(super) fn update_yt_dlp(&mut self, manual: bool) {
        let ToolState::Ready(tools) = self.vinyra.tools.clone() else { return };
        // Çalışan programın dosyası değiştirilemez; indirme bitince denenir.
        if self.vinyra.updating || self.vinyra.running {
            return;
        }
        self.vinyra.updating = true;
        let own = self.own_tools_dir();
        self.vinyra_job(move |report| {
            report(VinyraMsg::Updated { manual, result: vinyra::update_yt_dlp(&tools, &own) });
        });
    }

    fn yt_dlp_updated(&mut self, manual: bool, result: Result<Tools, String>) {
        self.vinyra.updating = false;
        match result {
            Ok(tools) => {
                let changed = matches!(&self.vinyra.tools, ToolState::Ready(old) if old.version != tools.version);
                let version = tools.version.clone();
                self.vinyra.tools = ToolState::Ready(tools);
                self.vinyra.settings.tools_checked = unix_now();
                self.touched = true;
                if changed {
                    self.notify(trf!("yt-dlp updated: {version}", "yt-dlp güncellendi: {version}"));
                } else if manual {
                    self.notify(tr("yt-dlp is up to date", "yt-dlp güncel"));
                }
            }
            // Kendiliğinden denetim sessizce başarısız olabilir (ağ yok); bir sonraki açılışta yine denenir.
            Err(e) if manual => self.notify(trf!("yt-dlp could not be updated: {e}", "yt-dlp güncellenemedi: {e}")),
            Err(_) => {}
        }
    }

    /// Eksik araçları winget ile kurar; yalnızca düğmeye basılınca çağrılır.
    pub(super) fn install_vinyra_tools(&mut self) {
        self.vinyra.error.clear();
        self.vinyra.tools = ToolState::Installing(tr("Starting…", "Başlıyor…").into());
        let own = self.own_tools_dir();
        self.vinyra_job(move |report| {
            let result = vinyra::install_tools(&own, &|text| report(VinyraMsg::Installing(text)));
            report(VinyraMsg::Installed(result));
        });
    }

    pub(super) fn pick_vinyra_list(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter(tr("Text files", "Metin dosyaları"), &["txt"]);
        if let Some(file) = dialog.pick_file() {
            self.load_vinyra_list(&file);
        }
    }

    pub(super) fn load_vinyra_list(&mut self, file: &Path) {
        match std::fs::read(file) {
            Ok(bytes) => {
                self.vinyra.text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string();
                self.vinyra.error.clear();
            }
            Err(e) => self.vinyra.error = trf!("The file could not be read: {e}", "Dosya okunamadı: {e}"),
        }
    }

    pub(super) fn pick_vinyra_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            self.vinyra.settings.folder = Some(folder);
            self.touched = true;
        }
    }

    /// İndirmeyi başlatabilir miyiz?
    pub(super) fn vinyra_ready(&self) -> bool {
        !self.vinyra.running && !self.vinyra.updating && matches!(self.vinyra.tools, ToolState::Ready(_)) && vinyra::count_lines(&self.vinyra.text) > 0
    }

    pub(super) fn start_vinyra(&mut self) {
        if !self.vinyra_ready() {
            return;
        }
        let text = self.vinyra.text.clone();
        self.run_vinyra(text);
    }

    /// Başarısız olan şarkıları yeniden dener.
    pub(super) fn retry_vinyra(&mut self) {
        let failed = self.vinyra.rows.iter().filter(|r| matches!(r.status, Status::Failed(_) | Status::Cancelled));
        let text = failed.map(|r| r.line.as_str()).collect::<Vec<_>>().join("\n");
        self.run_vinyra(text);
    }

    fn run_vinyra(&mut self, text: String) {
        let ToolState::Ready(tools) = self.vinyra.tools.clone() else { return };
        if self.vinyra.running || self.vinyra.updating || text.is_empty() {
            return;
        }
        let options = Options {
            folder: self.vinyra.folder(),
            temp: self.data_dir.join("vinyra-tmp"),
            format: self.vinyra.settings.format,
            uncensored: self.vinyra.settings.uncensored,
        };
        self.vinyra.stop = Arc::new(AtomicBool::new(false));
        self.vinyra.running = true;
        self.vinyra.rows.clear();
        self.vinyra.notes.clear();
        self.vinyra.error.clear();
        let stop = self.vinyra.stop.clone();
        self.vinyra_job(move |report| {
            let result = vinyra::run(&tools, &options, &text, &stop, &|event| report(VinyraMsg::Event(event)));
            report(VinyraMsg::Finished(result));
        });
    }

    pub(super) fn stop_vinyra(&mut self) {
        self.vinyra.stop.store(true, Ordering::SeqCst);
    }

    pub(super) fn on_vinyra(&mut self, msg: VinyraMsg) {
        match msg {
            VinyraMsg::Tools(Some(tools)) => {
                self.vinyra.tools = ToolState::Ready(tools);
                self.auto_update_yt_dlp();
            }
            VinyraMsg::Updated { manual, result } => self.yt_dlp_updated(manual, result),
            VinyraMsg::Tools(None) => self.vinyra.tools = ToolState::Missing,
            VinyraMsg::Installing(text) => self.vinyra.tools = ToolState::Installing(text),
            VinyraMsg::Installed(Ok(tools)) => self.vinyra.tools = ToolState::Ready(tools),
            VinyraMsg::Installed(Err(e)) => {
                self.vinyra.tools = ToolState::Missing;
                self.vinyra.error = e;
            }
            VinyraMsg::Event(Event::Opening(link)) => self.vinyra.opening = Some(link),
            VinyraMsg::Event(Event::Songs { rows, notes }) => {
                self.vinyra.opening = None;
                self.vinyra.rows = rows;
                self.vinyra.notes = notes;
            }
            VinyraMsg::Event(Event::Status(index, status)) => {
                if let Status::Done(track) = &status {
                    self.library.merge(vec![(**track).clone()]);
                    self.lib_tree_stale = true;
                }
                if let Some(row) = self.vinyra.rows.get_mut(index) {
                    row.status = status;
                }
            }
            VinyraMsg::Finished(result) => self.vinyra_finished(result),
        }
    }

    fn vinyra_finished(&mut self, result: Result<(), String>) {
        self.vinyra.running = false;
        self.vinyra.opening = None;
        if let Err(e) = result {
            self.vinyra.error = e;
            return;
        }
        let counts = self.vinyra.counts();
        if counts.done + counts.existing > 0 {
            // Klasör kitaplığa girsin ki şarkılar yeniden taramada kaybolmasın.
            let folder = self.vinyra.folder();
            if !self.library.folders.iter().any(|known| folder.starts_with(known)) {
                self.library.add_folder(folder);
            }
            self.watch_at = None;
        }
        if counts.failed > 0 && counts.done == 0 {
            // Hiçbiri inemediyse neden çoğunlukla eskimiş yt-dlp'dir; bekleme süresi dolmadan bakılır.
            self.vinyra.settings.tools_checked = 0;
            self.auto_update_yt_dlp();
        }
        if !self.vinyra_open() {
            let summary = self.vinyra.summary();
            self.notify(summary);
        }
    }

    // ---------------------------------------------------------------- Modern ve Klasik

    pub(super) fn ui_vinyra_window(&mut self, ctx: &egui::Context) {
        if !self.vinyra.window {
            return;
        }
        let mut open = true;
        egui::Window::new(tr("Download songs (Vinyra)", "Şarkı indir (Vinyra)"))
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .show(ctx, |ui| match self.vinyra.tools.clone() {
                ToolState::Ready(_) => self.vinyra_form(ui),
                ToolState::Missing => {
                    ui.label(tools_text());
                    if ui.button(tr("Install yt-dlp and FFmpeg", "yt-dlp ve FFmpeg'i kur")).clicked() {
                        self.install_vinyra_tools();
                    }
                    ui.label(&self.vinyra.error);
                }
                ToolState::Installing(text) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(text);
                    });
                }
                ToolState::Unknown | ToolState::Checking => {
                    ui.spinner();
                }
            });
        self.vinyra.window = open;
    }

    fn vinyra_form(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(help_text()).small().weak());
        let running = self.vinyra.running;
        ui.add_enabled_ui(!running, |ui| {
            egui::ScrollArea::vertical().id_salt("vinyra-text").max_height(150.0).show(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut self.vinyra.text).hint_text(example_text()).desired_rows(6).desired_width(f32::INFINITY));
            });
            ui.horizontal(|ui| {
                if ui.button(tr("Open a TXT file…", "TXT dosyası aç…")).clicked() {
                    self.pick_vinyra_list();
                }
                for format in Format::ALL {
                    ui.selectable_value(&mut self.vinyra.settings.format, format, format.label());
                }
                ui.checkbox(&mut self.vinyra.settings.uncensored, tr("Prefer uncensored", "Sansürsüzü tercih et"));
            });
            ui.horizontal(|ui| {
                if ui.button(tr("Folder…", "Klasör…")).clicked() {
                    self.pick_vinyra_folder();
                }
                ui.label(RichText::new(self.vinyra.folder().display().to_string()).weak());
            });
            ui.horizontal(|ui| {
                let update = egui::Button::new(tr("Update yt-dlp", "yt-dlp'yi güncelle"));
                if ui.add_enabled(!self.vinyra.updating, update).clicked() {
                    self.update_yt_dlp(true);
                }
                ui.label(RichText::new(self.vinyra.yt_dlp_text()).weak());
            });
        });
        ui.horizontal(|ui| {
            if running {
                let stop = ui.add_enabled(!self.vinyra.stopping(), egui::Button::new(tr("Stop", "Durdur")));
                if stop.clicked() {
                    self.stop_vinyra();
                }
                ui.spinner();
            } else {
                let start = ui.add_enabled(self.vinyra_ready(), egui::Button::new(tr("Download", "İndir")));
                if start.clicked() {
                    self.start_vinyra();
                }
                if self.vinyra.updating {
                    ui.spinner();
                    ui.label(updating_text());
                } else if self.vinyra.counts().failed > 0 && ui.button(tr("Try the failed ones again", "İnemeyenleri yeniden dene")).clicked() {
                    self.retry_vinyra();
                }
            }
        });
        if !self.vinyra.error.is_empty() {
            ui.label(&self.vinyra.error);
        }
        if self.vinyra.rows.is_empty() && !running {
            return;
        }
        ui.add(egui::ProgressBar::new(self.vinyra.progress()).text(self.vinyra.summary()));
        for note in &self.vinyra.notes {
            ui.label(RichText::new(note).small());
        }
        egui::ScrollArea::vertical().id_salt("vinyra-rows").max_height(220.0).show_rows(ui, 18.0, self.vinyra.rows.len(), |ui, range| {
            for row in &self.vinyra.rows[range] {
                ui.horizontal(|ui| {
                    let label = ui.add_sized([110.0, 18.0], egui::Label::new(RichText::new(status_text(&row.status)).weak()));
                    if let Status::Failed(e) = &row.status {
                        label.on_hover_text(e);
                    }
                    ui.add(egui::Label::new(&row.title).truncate());
                });
            }
        });
    }
}

pub fn help_text() -> &'static str {
    tr(
        "One song per line: artist and title. YouTube and Spotify playlist links work too. Only download what you have the right to.",
        "Her satıra bir şarkı: sanatçı ve şarkı adı. YouTube ve Spotify liste bağlantıları da olur. Yalnızca indirme hakkın olanları indir.",
    )
}

pub fn example_text() -> &'static str {
    tr(
        "barış manço dönence\nsezen aksu gidiyorum flac\nhttps://www.youtube.com/playlist?list=…\nhttps://open.spotify.com/playlist/…",
        "barış manço dönence\nsezen aksu gidiyorum flac\nhttps://www.youtube.com/playlist?list=…\nhttps://open.spotify.com/playlist/…",
    )
}

pub fn updating_text() -> &'static str {
    tr("Updating yt-dlp; you can download in a moment.", "yt-dlp güncelleniyor; birazdan indirebilirsin.")
}

pub fn tools_text() -> &'static str {
    tr(
        "Downloading needs two free programs that do not come with Oxitune: yt-dlp and FFmpeg. They can be installed now with Windows' own package manager.",
        "İndirmek için Oxitune ile gelmeyen iki ücretsiz program gerekir: yt-dlp ve FFmpeg. Windows'un kendi paket yükleyicisiyle şimdi kurulabilir.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(statuses: &[Status]) -> VinyraState {
        let row = |status: &Status| Row { title: "x".into(), line: "x mp3".into(), status: status.clone() };
        VinyraState { rows: statuses.iter().map(row).collect(), ..Default::default() }
    }

    #[test]
    fn the_yt_dlp_row_shows_the_state() {
        let mut s = state(&[]);
        assert_eq!(s.yt_dlp_text(), "");
        s.updating = true;
        assert_eq!(s.yt_dlp_text(), "Updating…");
    }

    #[test]
    fn progress_and_summary_follow_the_rows() {
        let failed = Status::Failed("hata".into());
        let mut s = state(&[Status::Done(Default::default()), Status::Exists, failed, Status::Downloading(0.5), Status::Waiting]);
        s.running = true;
        assert_eq!(s.counts(), Counts { done: 1, existing: 1, failed: 1, total: 5 });
        assert!((s.progress() - 3.45 / 5.0).abs() < 0.001);
        assert_eq!(s.summary(), "Downloading · 3 / 5");
        s.running = false;
        assert_eq!(s.summary(), "1 downloaded · 1 already there · 1 failed");
        assert_eq!(state(&[]).progress(), 0.0);
    }
}
