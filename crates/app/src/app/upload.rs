//! Şarkı yükleme akışı: dosya seç → bulunan bilgileri gör/düzelt → liste seç.
//! Ağ işleri arka planda yapılır; sonuçlar `BgMsg::Upload` ile döner.

use std::path::{Path, PathBuf};
use std::time::Duration;

use oxitune_core::{tr, trf, SUPPORTED_EXTENSIONS};
use oxitune_plugins::jellyfin::{Connection, ListOp};
use oxitune_plugins::upload::{Received, SongMatch, UploadError};

use super::phone::draw::Slide;
use super::{App, BgMsg};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Stage {
    #[default]
    Pick,
    Sending,
    Edit,
    Saving,
    Done,
}

#[derive(Default)]
pub struct UploadState {
    pub slide: Slide,
    pub stage: Stage,
    pub progress: f32,
    pub error: String,
    /// Kaydedilecek bilgiler (elle düzeltilebilir).
    pub song: SongMatch,
    pub matches: Vec<SongMatch>,
    pub chosen: Option<usize>,
    pub sure: bool,
    pub searching: bool,
    pub done_text: String,
    id: String,
    /// Vazgeçilen bir yüklemenin geç gelen yanıtını ayırt eder.
    run: u64,
}

pub enum UploadMsg {
    Progress(f32),
    Received(Result<Received, UploadError>),
    Found(Result<Vec<SongMatch>, UploadError>),
    /// Biten kaydın ekranda gösterilecek sonucu.
    Saved(Result<String, String>),
}

/// Kaydedilen şarkının gideceği liste.
pub enum Target {
    LibraryOnly,
    List { id: String, name: String },
    NewList(String),
}

const JOB_INTERVAL: Duration = Duration::from_millis(2500);
/// Hizmet, kitaplığın dosyayı görmesini en çok 5 dakika bekler.
const JOB_TRIES: u32 = 160;

fn save(connection: &Connection, id: &str, song: &SongMatch, target: Target) -> Result<String, String> {
    let (list, list_name) = match target {
        Target::LibraryOnly => (String::new(), String::new()),
        Target::List { id, name } => (id, name),
        Target::NewList(name) => {
            let created = connection.apply(&ListOp::Create { name: name.clone(), items: Vec::new() })?;
            (created.unwrap_or_default(), name)
        }
    };
    let (job, existed) = connection.upload_save(id, song, &list).map_err(UploadError::message)?;
    for _ in 0..JOB_TRIES {
        std::thread::sleep(JOB_INTERVAL);
        match connection.upload_job(&job) {
            Ok(state) if state == "done" => return Ok(done_text(song.title.trim(), &list_name, existed)),
            Ok(state) if state == "failed" => break,
            Ok(_) => {}
            // Bağlantı anlık koptu; iş sunucuda sürüyor.
            Err(UploadError::Network(_)) => {}
            Err(e) => return Err(e.message()),
        }
    }
    Err(tr(
        "The song was saved, but could not be added to the playlist. Add it by hand once it shows up.",
        "Şarkı bilgisayara kaydedildi ama listeye eklenemedi. Kitaplıkta görününce elle ekleyebilirsin.",
    )
    .into())
}

fn done_text(title: &str, list: &str, existed: bool) -> String {
    match (existed, list.is_empty()) {
        (true, true) => trf!("“{title}” is already in your library.", "“{title}” zaten kitaplığında."),
        (true, false) => trf!(
            "“{title}” was already in your library. It is now in “{list}”.",
            "“{title}” zaten kitaplığındaydı, “{list}” listesine eklendi."
        ),
        (false, true) => trf!("“{title}” was added to your library.", "“{title}” kitaplığına eklendi."),
        (false, false) => trf!(
            "“{title}” was added to your library and to “{list}”.",
            "“{title}” kitaplığına ve “{list}” listesine eklendi."
        ),
    }
}

impl App {
    pub(super) fn open_upload(&mut self) {
        if !self.server.connected() {
            return self.notify(tr("Sign in to your server first.", "Önce sunucuna giriş yap."));
        }
        // Süren kayıt varsa ekran onun durumuyla açılsın.
        if self.upload.stage != Stage::Saving {
            self.reset_upload();
        }
        self.upload.slide.set(true, &self.ctx);
    }

    /// Kaydetme başladıysa arkada sürer; yalnızca gönderme bırakılır.
    pub(super) fn close_upload(&mut self) {
        self.upload.slide.set(false, &self.ctx);
        if self.upload.stage != Stage::Saving {
            self.upload.run += 1;
        }
    }

    pub(super) fn reset_upload(&mut self) {
        let (slide, run) = (self.upload.slide, self.upload.run + 1);
        self.upload = UploadState { slide, run, ..Default::default() };
    }

    pub(super) fn pick_upload(&mut self) {
        let file = rfd::FileDialog::new()
            .add_filter(tr("Audio files", "Ses dosyaları"), SUPPORTED_EXTENSIONS)
            .add_filter(tr("All files", "Bütün dosyalar"), &["*"])
            .pick_file();
        if let Some(file) = file {
            self.send_upload(file);
        }
    }

    fn upload_job(&mut self, work: impl FnOnce(Connection, &dyn Fn(UploadMsg)) + Send + 'static) {
        let Some(connection) = self.server.connection.clone() else { return };
        let (tx, ctx, run) = (self.tx.clone(), self.ctx.clone(), self.upload.run);
        std::thread::spawn(move || {
            work(connection, &|msg| {
                let _ = tx.send(BgMsg::Upload(run, msg));
                ctx.request_repaint();
            });
        });
    }

    pub(super) fn send_upload(&mut self, file: PathBuf) {
        self.reset_upload();
        self.upload.stage = Stage::Sending;
        self.upload_job(move |connection, report| {
            let mut last = 0.0;
            let result = connection.upload_song(Path::new(&file), |progress| {
                if progress - last >= 0.01 || progress >= 1.0 {
                    last = progress;
                    report(UploadMsg::Progress(progress));
                }
            });
            report(UploadMsg::Received(result));
        });
    }

    pub(super) fn choose_match(&mut self, index: usize) {
        if let Some(found) = self.upload.matches.get(index) {
            self.upload.song = found.clone();
            self.upload.chosen = Some(index);
        }
    }

    pub(super) fn search_upload(&mut self) {
        if self.upload.searching {
            return;
        }
        self.upload.searching = true;
        self.upload.error.clear();
        let id = self.upload.id.clone();
        let query = format!("{} {}", self.upload.song.artist, self.upload.song.title);
        self.upload_job(move |connection, report| report(UploadMsg::Found(connection.upload_search(&id, query.trim()))));
    }

    pub(super) fn save_upload(&mut self, target: Target) {
        if self.upload.stage != Stage::Edit {
            return;
        }
        self.upload.stage = Stage::Saving;
        self.upload.searching = false;
        self.upload.error.clear();
        let (id, song) = (self.upload.id.clone(), self.upload.song.clone());
        self.upload_job(move |connection, report| report(UploadMsg::Saved(save(&connection, &id, &song, target))));
    }

    pub(super) fn on_upload(&mut self, run: u64, msg: UploadMsg) {
        if run != self.upload.run {
            return;
        }
        match msg {
            UploadMsg::Progress(progress) => self.upload.progress = progress,
            UploadMsg::Received(Ok(received)) => {
                self.upload.id = received.id;
                self.upload.song = received.guess;
                self.upload.matches = received.matches;
                self.upload.sure = received.sure;
                self.upload.stage = Stage::Edit;
                if self.upload.sure {
                    self.choose_match(0);
                }
            }
            UploadMsg::Received(Err(e)) => {
                self.upload.stage = Stage::Pick;
                self.upload.error = e.message();
            }
            UploadMsg::Found(result) => {
                self.upload.searching = false;
                match result {
                    Ok(matches) => {
                        self.upload.matches = matches;
                        self.upload.chosen = None;
                    }
                    Err(e) => self.upload.error = e.message(),
                }
            }
            UploadMsg::Saved(result) => {
                // Ekran kapatıldıysa sonuç kısa bildirimle söylenir.
                let hidden = !self.upload.slide.is_open();
                match result {
                    Ok(text) => {
                        self.upload.stage = Stage::Done;
                        self.upload.done_text = text.clone();
                        if hidden {
                            self.notify(text);
                        }
                    }
                    Err(e) => {
                        self.upload.stage = Stage::Edit;
                        self.upload.error = e.clone();
                        if hidden {
                            self.notify(e);
                        }
                    }
                }
                self.sync_server();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_names_the_playlist() {
        assert_eq!(done_text("A", "", false), "“A” was added to your library.");
        assert!(done_text("A", "Yol", true).contains("“Yol”"));
    }
}
