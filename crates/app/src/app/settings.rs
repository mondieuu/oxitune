//! Ayarlar penceresi ve GitHub'dan güncelleme denetimi.

use std::path::PathBuf;

use eframe::egui::{self, RichText};
use oxitune_core::{tr, trf, Lang};
use oxitune_plugins::update::{self, Release};

use super::{App, BgMsg};
use crate::theme::ThemeKind;

/// Çalışan sürüm (Cargo.toml'daki sürümle aynıdır).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
pub struct UpdateState {
    pub checking: bool,
    pub downloading: bool,
    /// Daha yeni bir sürüm varsa onun bilgileri.
    pub release: Option<Release>,
    /// Pencerede gösterilen son durum iletisi.
    pub message: String,
}

impl App {
    /// GitHub'dan en yeni sürümü sorar (arka planda). `manual`: kullanıcı
    /// "Denetle"ye bastı; sonuç iletisi her durumda gösterilir.
    pub(super) fn check_for_updates(&mut self, manual: bool) {
        if self.update.checking || self.update.downloading {
            return;
        }
        self.update.checking = true;
        if manual {
            self.update.message = tr("Checking…", "Denetleniyor…").to_string();
        }
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let result = update::latest();
            let _ = tx.send(BgMsg::Update { manual, result });
            ctx.request_repaint();
        });
    }

    pub(super) fn on_update_checked(&mut self, manual: bool, result: Result<Option<Release>, String>) {
        self.update.checking = false;
        match result {
            Ok(Some(release)) if release.is_newer_than(VERSION) => {
                self.status = trf!("Update available: version {}", "Güncelleme var: sürüm {}", release.version);
                self.update.message = trf!("Version {} is available", "{} sürümü çıktı", release.version);
                self.update.release = Some(release);
            }
            Ok(_) => {
                self.update.release = None;
                self.update.message = trf!("Oxitune is up to date (version {})", "Oxitune güncel (sürüm {})", VERSION);
            }
            // Otomatik denetim sessizce başarısız olabilir (ağ yok); elle yapılan bildirilir.
            Err(e) if manual => {
                self.update.message = trf!("Could not check for updates: {}", "Güncellemeler denetlenemedi: {}", e);
            }
            Err(_) => {}
        }
    }

    /// Kurulum programını indirir (sağlama toplamı doğrulanır) ve çalıştırır.
    pub(super) fn install_update(&mut self) {
        let Some(release) = self.update.release.clone() else { return };
        if self.update.downloading {
            return;
        }
        self.update.downloading = true;
        self.update.message = tr("Downloading the update…", "Güncelleme indiriliyor…").to_string();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let dir = std::env::temp_dir().join("oxitune-update");
            let result = update::download_installer(&release, &dir);
            let _ = tx.send(BgMsg::UpdateDownloaded(result));
            ctx.request_repaint();
        });
    }

    pub(super) fn on_update_downloaded(&mut self, result: Result<PathBuf, String>) {
        self.update.downloading = false;
        match result {
            Ok(installer) => match std::process::Command::new(&installer).arg("--update").spawn() {
                Ok(_) => {
                    self.update.message =
                        tr("Installing… Oxitune will restart", "Kuruluyor… Oxitune yeniden başlayacak").to_string();
                    // Kurulum programı, uygulama kapanınca dosyaları değiştirir ve yeniden başlatır.
                    self.quit();
                }
                Err(e) => {
                    self.update.message =
                        trf!("Could not start the installer: {}", "Kurulum programı başlatılamadı: {}", e);
                }
            },
            Err(e) => self.update.message = trf!("Update failed: {}", "Güncelleme başarısız: {}", e),
        }
    }

    pub(super) fn ui_settings(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(460.0);
        let heading = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(6.0);
            ui.label(RichText::new(text).strong().size(15.0));
            ui.separator();
        };

        heading(ui, tr("General", "Genel"));
        egui::Grid::new("settings-general").num_columns(2).spacing([20.0, 10.0]).show(ui, |ui| {
            ui.label(tr("Language", "Dil"));
            egui::ComboBox::from_id_salt("settings-language")
                .selected_text(self.lang.label())
                .show_ui(ui, |ui| {
                    for lang in Lang::ALL {
                        if ui.selectable_label(self.lang == lang, lang.label()).clicked() {
                            self.lang_auto = false;
                            self.set_language(lang);
                        }
                    }
                });
            ui.end_row();

            ui.label(tr("Theme", "Tema"));
            egui::ComboBox::from_id_salt("settings-theme")
                .selected_text(self.theme.label())
                .show_ui(ui, |ui| {
                    for kind in ThemeKind::ALL {
                        if ui.selectable_label(self.theme == kind, kind.label()).clicked() {
                            self.set_theme(ui.ctx(), kind);
                        }
                    }
                });
            ui.end_row();
        });

        heading(ui, tr("Playback", "Çalma"));
        let devices = self.output_devices();
        egui::Grid::new("settings-playback").num_columns(2).spacing([20.0, 10.0]).show(ui, |ui| {
            ui.label(tr("Crossfade between songs", "Şarkılar arası geçiş"));
            egui::ComboBox::from_id_salt("settings-crossfade").selected_text(self.crossfade_text()).show_ui(ui, |ui| {
                for secs in super::CROSSFADE_CHOICES {
                    let label = if secs > 0.0 { trf!("{secs} s", "{secs} sn") } else { tr("Off (gapless)", "Kapalı (boşluksuz)").to_string() };
                    if ui.selectable_label(self.crossfade_secs == secs, label).clicked() {
                        self.set_crossfade(secs);
                    }
                }
            });
            ui.end_row();

            ui.label(tr("Output device", "Çıkış aygıtı"));
            let default = tr("Windows default", "Windows varsayılanı");
            let current = self.output_device.clone().unwrap_or_else(|| default.to_string());
            egui::ComboBox::from_id_salt("settings-device").selected_text(current).width(260.0).show_ui(ui, |ui| {
                if ui.selectable_label(self.output_device.is_none(), default).clicked() {
                    self.set_output_device(None);
                }
                for name in &devices {
                    if ui.selectable_label(self.output_device.as_ref() == Some(name), name).clicked() {
                        self.set_output_device(Some(name.clone()));
                    }
                }
            });
            ui.end_row();

            ui.label(tr("Sleep timer", "Uyku zamanlayıcısı"));
            egui::ComboBox::from_id_salt("settings-sleep").selected_text(self.sleep_text()).show_ui(ui, |ui| {
                if ui.selectable_label(self.sleep.is_none(), tr("Off", "Kapalı")).clicked() {
                    self.set_sleep(None);
                }
                for minutes in super::SLEEP_CHOICES_MIN {
                    if ui.selectable_label(false, trf!("{minutes} minutes", "{minutes} dakika")).clicked() {
                        let at = std::time::Instant::now() + std::time::Duration::from_secs(minutes * 60);
                        self.set_sleep(Some(super::Sleep::At(at)));
                    }
                }
                let end = self.sleep == Some(super::Sleep::EndOfTrack);
                if ui.selectable_label(end, tr("End of this song", "Bu şarkının sonunda")).clicked() {
                    self.set_sleep(Some(super::Sleep::EndOfTrack));
                }
            });
            ui.end_row();
        });
        let mut normalize = self.normalize;
        if ui
            .checkbox(&mut normalize, tr("Even out the volume (ReplayGain)", "Ses düzeyini dengele (ReplayGain)"))
            .on_hover_text(tr(
                "Uses the ReplayGain tag in the file; files without one play unchanged.",
                "Dosyadaki ReplayGain etiketini kullanır; etiketi olmayan dosyalar olduğu gibi çalar.",
            ))
            .changed()
        {
            self.set_normalize(normalize);
        }

        heading(ui, tr("Music server (Jellyfin)", "Müzik sunucusu (Jellyfin)"));
        self.ui_server_settings(ui);

        heading(ui, tr("Online", "Çevrimiçi"));
        ui.checkbox(
            &mut self.auto_online,
            tr("Fetch info, cover art and lyrics online automatically", "Bilgi, kapak ve sözleri çevrimiçi otomatik getir"),
        );
        if ui
            .checkbox(&mut self.write_tags, tr("Write found info to the file tags", "Bulunan bilgileri dosya etiketlerine yaz"))
            .changed()
        {
            self.queue_tag_writes();
        }

        ui.horizontal(|ui| {
            ui.label("ListenBrainz");
            ui.add(
                egui::TextEdit::singleline(&mut self.listenbrainz)
                    .password(true)
                    .hint_text(tr("User token (optional)", "Kullanıcı belirteci (isteğe bağlı)"))
                    .desired_width(260.0),
            )
            .on_hover_text(tr(
                "Paste your token from listenbrainz.org/settings to send what you listen to there.",
                "Dinlediklerini oraya göndermek için listenbrainz.org/settings sayfasındaki belirteci yapıştır.",
            ));
        });

        heading(ui, tr("Window", "Pencere"));
        let mut tray = self.close_to_tray;
        if ui
            .checkbox(&mut tray, tr("Keep playing in the tray when the window is closed", "Pencere kapatılınca bildirim alanında çalmayı sürdür"))
            .on_hover_text(tr(
                "Click the tray icon to bring the window back; right-click it for the menu and Exit.",
                "Pencereyi geri getirmek için bildirim alanındaki simgeye tıkla; menü ve Çıkış için sağ tıkla.",
            ))
            .changed()
        {
            self.set_close_to_tray(tray);
        }
        if ui.button(tr("Mini player (Ctrl+M)", "Mini oynatıcı (Ctrl+M)")).clicked() {
            self.set_mini(true);
        }

        heading(ui, tr("Keyboard", "Klavye"));
        if ui
            .checkbox(
                &mut self.global_media_keys,
                tr("Capture media keys globally", "Medya tuşlarını genel olarak yakala"),
            )
            .changed()
        {
            let enabled = self.global_media_keys;
            if let Some(taskbar) = self.taskbar.as_mut() {
                taskbar.set_media_keys(enabled);
            }
        }
        ui.label(
            RichText::new(tr(
                "Normally not needed: Windows already sends the media keys to the player.",
                "Normalde gerekmez: Windows medya tuşlarını zaten çalara iletir.",
            ))
            .small()
            .weak(),
        );

        heading(ui, tr("Updates", "Güncellemeler"));
        ui.label(RichText::new(format!("Oxitune {VERSION}")).strong());
        ui.checkbox(
            &mut self.auto_update_check,
            tr("Check for updates automatically", "Güncellemeleri otomatik denetle"),
        )
        .on_hover_text(tr(
            "Asks GitHub for the latest version once at startup. Nothing about you or your music is sent.",
            "Açılışta GitHub'dan en yeni sürümü bir kez sorar. Sizinle ya da müziğinizle ilgili hiçbir şey gönderilmez.",
        ));

        let busy = self.update.checking || self.update.downloading;
        let mut check = false;
        let mut install = false;
        let release = self.update.release.clone();
        ui.horizontal(|ui| {
            check = ui
                .add_enabled(!busy, egui::Button::new(tr("Check for updates", "Güncellemeleri denetle")))
                .clicked();
            if let Some(release) = &release {
                let ready = release.installer.is_some();
                install = ui
                    .add_enabled(!busy && ready, egui::Button::new(tr("Download and install", "İndir ve kur")))
                    .on_disabled_hover_text(tr(
                        "This release has no installer file.",
                        "Bu sürümde kurulum dosyası yok.",
                    ))
                    .clicked();
            }
            if busy {
                ui.spinner();
            }
        });
        if !self.update.message.is_empty() {
            ui.label(&self.update.message);
        }
        if let Some(release) = &release {
            if !release.notes.is_empty() {
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(130.0).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&release.notes).small()).wrap());
                });
            }
            if !release.page_url.is_empty() {
                ui.hyperlink_to(tr("View the release on GitHub", "Sürümü GitHub'da görüntüle"), &release.page_url);
            }
        }
        if check {
            self.check_for_updates(true);
        }
        if install {
            self.install_update();
        }

        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("GitHub").weak());
            ui.hyperlink_to(update::REPO, format!("https://github.com/{}", update::REPO));
        });
    }
}
