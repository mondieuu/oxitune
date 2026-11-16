//! Kurulum / kaldırma sihirbazı (egui). Tek pencere: solda marka paneli,
//! sağda sayfa içeriği.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use eframe::egui::{self, Align, Color32, Layout, RichText, Vec2};

use crate::install::{self, Options};
use crate::{logo, t, Cli};

const ACCENT: Color32 = Color32::from_rgb(15, 177, 255);
const BG: Color32 = Color32::from_rgb(30, 30, 30);
const SIDE: Color32 = Color32::from_rgb(22, 22, 24);
const FAINT: Color32 = Color32::from_gray(135);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Install,
    Uninstall,
}

enum Page {
    Options,
    Working,
    Done,
    Failed(String),
}

enum Msg {
    Progress(f32, String),
    Finished(Result<(), String>),
}

struct Wizard {
    mode: Mode,
    page: Page,
    existing: Option<PathBuf>,
    dir: String,
    start_menu: bool,
    desktop: bool,
    launch: bool,
    delete_data: bool,
    progress: f32,
    step: String,
    rx: Option<Receiver<Msg>>,
    logo: egui::TextureHandle,
}

pub fn run(cli: Cli) -> eframe::Result<()> {
    let mode = if cli.uninstall || super::is_uninstaller_exe() { Mode::Uninstall } else { Mode::Install };
    let title = match mode {
        Mode::Install => t("Oxitune Setup", "Oxitune Kurulumu"),
        Mode::Uninstall => t("Uninstall Oxitune", "Oxitune'u Kaldır"),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([680.0, 440.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba: logo::render_rgba(128),
                width: 128,
                height: 128,
            })),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(title, options, Box::new(move |cc| Ok(Box::new(Wizard::new(cc, &cli, mode)))))
}

fn install_fonts(ctx: &egui::Context) {
    let fonts_dir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join("Fonts");
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(fonts_dir.join("segoeui.ttf")) {
        fonts.font_data.insert("segoeui".into(), egui::FontData::from_owned(bytes));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoeui".into());
    }
    ctx.set_fonts(fonts);
}

impl Wizard {
    fn new(cc: &eframe::CreationContext<'_>, cli: &Cli, mode: Mode) -> Self {
        install_fonts(&cc.egui_ctx);
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        visuals.widgets.inactive.rounding = 4.0_f32.into();
        visuals.widgets.hovered.rounding = 4.0_f32.into();
        visuals.widgets.active.rounding = 4.0_f32.into();
        cc.egui_ctx.set_visuals(visuals);
        cc.egui_ctx.style_mut(|s| {
            s.spacing.item_spacing = Vec2::new(10.0, 10.0);
            s.spacing.button_padding = Vec2::new(12.0, 6.0);
        });

        let image = egui::ColorImage::from_rgba_unmultiplied([160, 160], &logo::render_rgba(160));
        let existing = install::existing_dir();
        let dir = cli
            .dir
            .clone()
            .or_else(|| existing.clone())
            .unwrap_or_else(install::default_dir)
            .display()
            .to_string();
        Wizard {
            mode,
            page: Page::Options,
            existing,
            dir,
            start_menu: !cli.no_shortcuts,
            desktop: !cli.no_shortcuts,
            launch: !cli.no_launch,
            delete_data: cli.delete_data,
            progress: 0.0,
            step: String::new(),
            rx: None,
            logo: cc.egui_ctx.load_texture("logo", image, egui::TextureOptions::LINEAR),
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.page = Page::Working;
        self.progress = 0.0;
        let ctx = ctx.clone();
        let dir = PathBuf::from(self.dir.trim());
        let (mode, delete_data) = (self.mode, self.delete_data);
        let opts = Options {
            dir: dir.clone(),
            desktop_shortcut: self.desktop,
            start_menu_shortcut: self.start_menu,
            register: true,
            wait_for_unlock: Duration::from_secs(5),
        };
        std::thread::spawn(move || {
            let mut report = |p: f32, text: &str| {
                let _ = tx.send(Msg::Progress(p, text.to_string()));
                ctx.request_repaint();
                // Adımlar gözle görülebilsin (çok kısa sürüyor).
                std::thread::sleep(Duration::from_millis(260));
            };
            let result = match mode {
                Mode::Install => install::install(&opts, &mut report),
                Mode::Uninstall => install::uninstall(&dir, delete_data, true, &mut report),
            };
            let _ = tx.send(Msg::Finished(result));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        while let Ok(msg) = rx.try_recv() {
            match msg {
                Msg::Progress(p, text) => {
                    self.progress = p;
                    self.step = text;
                }
                Msg::Finished(Ok(())) => {
                    self.progress = 1.0;
                    self.page = Page::Done;
                }
                Msg::Finished(Err(e)) => self.page = Page::Failed(e),
            }
        }
    }

    fn brand_panel(&self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(46.0);
            ui.add(egui::Image::new((self.logo.id(), Vec2::splat(112.0))));
            ui.add_space(14.0);
            ui.label(RichText::new("Oxitune").size(26.0).color(Color32::WHITE));
            ui.add_space(2.0);
            egui::Frame::none().inner_margin(egui::Margin::symmetric(26.0, 0.0)).show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(t(
                            "A fast, simple music player written in Rust.",
                            "Rust ile yazılmış hızlı, sade bir müzik çalar.",
                        ))
                        .size(13.0)
                        .color(FAINT),
                    )
                    .wrap(),
                );
            });
        });
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(18.0);
            ui.hyperlink_to("github.com/mondieuu/oxitune", install::REPO_URL);
            ui.label(RichText::new(format!("v{}", install::VERSION)).size(12.0).color(FAINT));
        });
    }

    fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
        ui.add(
            egui::Button::new(RichText::new(text).size(15.0).color(Color32::WHITE))
                .fill(ACCENT.gamma_multiply(0.85))
                .min_size(Vec2::new(130.0, 36.0)),
        )
    }

    fn secondary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
        ui.add(egui::Button::new(RichText::new(text).size(15.0)).min_size(Vec2::new(110.0, 36.0)))
    }

    fn content(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let footer_height = 48.0;
        match &self.page {
            Page::Options => {
                self.options_page(ui);
                // Alt düğmeler.
                let space = (ui.available_height() - footer_height).max(0.0);
                ui.add_space(space);
                let mut go = false;
                let mut cancel = false;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = match (self.mode, self.existing.is_some()) {
                        (Mode::Install, false) => t("Install", "Kur"),
                        (Mode::Install, true) => t("Update", "Güncelle"),
                        (Mode::Uninstall, _) => t("Uninstall", "Kaldır"),
                    };
                    go = Self::primary_button(ui, label).clicked();
                    cancel = Self::secondary_button(ui, t("Cancel", "İptal")).clicked();
                });
                if go {
                    self.start(ctx);
                }
                if cancel {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Page::Working => {
                ui.add_space(70.0);
                let title = match self.mode {
                    Mode::Install => t("Installing Oxitune…", "Oxitune kuruluyor…"),
                    Mode::Uninstall => t("Removing Oxitune…", "Oxitune kaldırılıyor…"),
                };
                ui.label(RichText::new(title).size(24.0).color(Color32::WHITE));
                ui.add_space(14.0);
                ui.add(egui::ProgressBar::new(self.progress).desired_height(8.0).fill(ACCENT).animate(true));
                ui.label(RichText::new(&self.step).color(FAINT));
            }
            Page::Done => {
                ui.add_space(46.0);
                ui.label(RichText::new("✔").size(46.0).color(ACCENT));
                let (title, text) = match self.mode {
                    Mode::Install => (
                        t("Oxitune is ready", "Oxitune hazır"),
                        t("You can find it in the Start menu.", "Başlat menüsünde bulabilirsiniz."),
                    ),
                    Mode::Uninstall => (
                        t("Oxitune was removed", "Oxitune kaldırıldı"),
                        t("Thanks for trying it out.", "Denediğiniz için teşekkürler."),
                    ),
                };
                ui.label(RichText::new(title).size(24.0).color(Color32::WHITE));
                ui.label(RichText::new(text).color(FAINT));
                if self.mode == Mode::Install {
                    ui.add_space(8.0);
                    ui.checkbox(&mut self.launch, t("Launch Oxitune", "Oxitune'u başlat"));
                }
                let space = (ui.available_height() - footer_height).max(0.0);
                ui.add_space(space);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if Self::primary_button(ui, t("Finish", "Bitir")).clicked() {
                        if self.mode == Mode::Install && self.launch {
                            install::launch(&PathBuf::from(self.dir.trim()));
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            }
            Page::Failed(error) => {
                ui.add_space(50.0);
                ui.label(RichText::new("✖").size(40.0).color(Color32::from_rgb(255, 90, 90)));
                ui.label(RichText::new(t("Something went wrong", "Bir şeyler ters gitti")).size(24.0).color(Color32::WHITE));
                ui.add(egui::Label::new(RichText::new(error).color(FAINT)).wrap());
                let space = (ui.available_height() - footer_height).max(0.0);
                ui.add_space(space);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if Self::primary_button(ui, t("Close", "Kapat")).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            }
        }
    }

    fn options_page(&mut self, ui: &mut egui::Ui) {
        match self.mode {
            Mode::Install => {
                let title = if self.existing.is_some() {
                    t("Update Oxitune", "Oxitune'u güncelle")
                } else {
                    t("Install Oxitune", "Oxitune'u kur")
                };
                ui.label(RichText::new(title).size(26.0).color(Color32::WHITE));
                ui.label(
                    RichText::new(t(
                        "Pick a folder and a few options. No administrator rights needed.",
                        "Bir klasör ve birkaç seçenek belirleyin. Yönetici yetkisi gerekmez.",
                    ))
                    .color(FAINT),
                );
                ui.add_space(8.0);
                ui.label(t("Install location", "Kurulum konumu"));
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 120.0;
                    ui.add(egui::TextEdit::singleline(&mut self.dir).desired_width(width));
                    if ui.button(t("Browse…", "Gözat…")).clicked() {
                        if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                            // Seçilen klasörün içine "Oxitune" alt klasörü açılır.
                            let leaf_is_app = picked.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Oxitune"));
                            self.dir = if leaf_is_app { picked } else { picked.join("Oxitune") }.display().to_string();
                        }
                    }
                });
                ui.add_space(4.0);
                ui.checkbox(&mut self.start_menu, t("Add to the Start menu", "Başlat menüsüne ekle"));
                ui.checkbox(&mut self.desktop, t("Create a desktop shortcut", "Masaüstü kısayolu oluştur"));
                ui.add_space(6.0);
                let mb = (install::payload_size() * 2) as f32 / (1024.0 * 1024.0);
                ui.label(RichText::new(trf_size(mb)).size(12.5).color(FAINT));
            }
            Mode::Uninstall => {
                ui.label(RichText::new(t("Remove Oxitune?", "Oxitune kaldırılsın mı?")).size(26.0).color(Color32::WHITE));
                ui.label(
                    RichText::new(t(
                        "The app and its shortcuts will be removed from this computer.",
                        "Uygulama ve kısayolları bu bilgisayardan kaldırılacak.",
                    ))
                    .color(FAINT),
                );
                ui.add_space(8.0);
                ui.checkbox(
                    &mut self.delete_data,
                    t("Also delete my settings, library and caches", "Ayarlarımı, kütüphanemi ve önbellekleri de sil"),
                );
                ui.label(
                    RichText::new(t(
                        "Your music files are never touched.",
                        "Müzik dosyalarınıza hiçbir zaman dokunulmaz.",
                    ))
                    .size(12.5)
                    .color(FAINT),
                );
            }
        }
    }
}

fn trf_size(mb: f32) -> String {
    if crate::is_turkish() {
        format!("Yaklaşık {mb:.0} MB disk alanı kullanır.")
    } else {
        format!("Uses about {mb:.0} MB of disk space.")
    }
}

impl eframe::App for Wizard {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        egui::SidePanel::left("brand")
            .exact_width(230.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(SIDE))
            .show(ctx, |ui| self.brand_panel(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(32.0)))
            .show(ctx, |ui| self.content(ui, ctx));
    }
}
