//! Oturumlar arasında saklanan durum. Taşınabilir kurulum: veriler
//! çalıştırılabilir dosyanın yanındaki `oxitune-data` klasöründe tutulur.

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use oxitune_core::{Lang, Library, PlaybackOrder, Playlist, PlaylistKind, Queue, Stats, Track};
use oxitune_plugins::jellyfin::Connection;
use oxitune_plugins::EqSettings;

use crate::app::{GlassSettings, Kept, Outbox};
use crate::theme::ThemeKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VisMode {
    #[default]
    Spectrum,
    Waveform,
}

/// Şarkı indirme ekranının hatırlanan seçimleri.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VinyraSettings {
    /// Kayıt klasörü; seçilmediyse Müzik\Vinyra.
    pub folder: Option<PathBuf>,
    pub format: oxitune_plugins::vinyra::Format,
    /// Sansürsüz (explicit) sürümü tercih et.
    pub uncensored: bool,
    /// yt-dlp'nin güncelliğine en son bakıldığı an (Unix saniyesi).
    pub tools_checked: u64,
}

impl Default for VinyraSettings {
    fn default() -> Self {
        VinyraSettings { folder: None, format: Default::default(), uncensored: true, tools_checked: 0 }
    }
}

/// Kapanırken çalan parça; açılışta kaldığı yerden sürdürmek için.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Resume {
    /// Çalma sırasından çalınıyorsa sıranın kendisi; yoksa `playlist` geçerlidir.
    pub queue: Option<Queue>,
    pub playlist: usize,
    pub index: usize,
    pub track: Track,
    pub position: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedState {
    pub playlists: Vec<Playlist>,
    pub active_playlist: usize,
    pub library: Library,
    pub volume: f32,
    pub order: PlaybackOrder,
    pub eq: EqSettings,
    pub show_library: bool,
    pub show_lyrics: bool,
    pub show_visualizer: bool,
    pub vis_mode: VisMode,
    /// Eksik bilgi, kapak ve sözleri çevrimiçi otomatik ara.
    pub auto_online: bool,
    /// Çevrimiçi bulunan bilgileri müzik dosyalarının etiketlerine yaz.
    pub write_tags: bool,
    /// Açılışta GitHub'dan yeni sürüm olup olmadığını sor.
    pub auto_update_check: bool,
    /// Arayüz teması. Eski kayıtlardaki `theme` bilerek okunmaz: telefonun
    /// tasarımına geçen sürüm, güncelleyen herkeste o tasarımla açılır.
    #[serde(rename = "look")]
    pub theme: ThemeKind,
    /// Arayüz dili; `lang_auto` açıkken Windows'un dilini izler.
    pub lang: Lang,
    pub lang_auto: bool,
    /// Sunucuya giriş yapmadan kullanım.
    pub local_only: bool,
    /// Sunucudan inen parçaların kalitesi (kbps); 0 özgün dosya.
    pub quality: u32,
    /// İndirilen listeler ve dosyaları (önbellek temizlenirken korunur).
    pub downloads: Vec<String>,
    pub download_files: HashSet<PathBuf>,
    /// Medya tuşlarını genel kısayol olarak yakala. Normalde gerekmez: Windows
    /// tuşları medya kartı üzerinden çalara iletir ve kartı açar. Yakalama
    /// açıkken tuş Windows'a ulaşmadığı için kart açılmaz.
    pub global_media_keys: bool,
    /// Açık Jellyfin oturumu. Belirteç diske şifreli yazılır.
    pub server: Option<Connection>,
    /// Sunucunun bu kurulumu tanıması için rastgele kimlik.
    pub device_id: String,
    /// Parçalar arası karıştırma süresi (sn); 0 yalnızca boşluksuz geçiş.
    pub crossfade_secs: f32,
    /// Ses düzeyini ReplayGain etiketlerine göre dengele.
    pub normalize: bool,
    /// Seçilen ses çıkış aygıtı; yoksa Windows'un varsayılanı.
    pub output_device: Option<String>,
    pub resume: Option<Resume>,
    /// Favoriler, çalma sayıları ve son çalınma zamanları.
    pub stats: Stats,
    /// ListenBrainz kullanıcı belirteci (diske şifreli yazılır); boşsa bildirim yapılmaz.
    pub listenbrainz: String,
    /// Pencere kapatılınca bildirim alanında çalışmayı sürdür.
    pub close_to_tray: bool,
    /// Cam görünümünün ayarları.
    pub glass: GlassSettings,
    /// Şarkı indirme (Vinyra) ayarları.
    pub vinyra: VinyraSettings,
    /// Akıllı listeler, klasörler, son aramalar, favori albüm ve sanatçılar.
    pub kept: Kept,
    /// Sunucuya ulaşılınca gönderilecek dinlemeler ve favoriler.
    pub outbox: Outbox,
}

impl Default for SavedState {
    fn default() -> Self {
        SavedState {
            playlists: vec![Playlist::new(tr("Default", "Varsayılan"))],
            active_playlist: 0,
            library: Library::default(),
            volume: 0.8,
            order: PlaybackOrder::Default,
            eq: EqSettings::default(),
            show_library: true,
            show_lyrics: true,
            show_visualizer: true,
            vis_mode: VisMode::Spectrum,
            auto_online: true,
            // Müzik dosyalarını değiştirdiği için kullanıcı açmadıkça kapalıdır.
            write_tags: false,
            auto_update_check: true,
            theme: ThemeKind::default(),
            // Telefondaki gibi: ayarlardan değiştirilene dek Türkçe.
            lang: Lang::Tr,
            lang_auto: false,
            local_only: false,
            quality: 0,
            downloads: Vec::new(),
            download_files: HashSet::new(),
            global_media_keys: false,
            server: None,
            device_id: String::new(),
            crossfade_secs: 0.0,
            normalize: true,
            output_device: None,
            resume: None,
            stats: Stats::default(),
            listenbrainz: String::new(),
            close_to_tray: false,
            glass: GlassSettings::default(),
            vinyra: VinyraSettings::default(),
            kept: Kept::default(),
            outbox: Outbox::default(),
        }
    }
}

/// Windows'un Müzik klasörü (başka diske ya da OneDrive'a taşınmış olabilir).
pub fn music_dir() -> PathBuf {
    #[cfg(windows)]
    {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{FOLDERID_Music, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
        // SAFETY: dönen yazıyı Windows ayırır; kopyalandıktan sonra serbest bırakılır.
        unsafe {
            if let Ok(path) = SHGetKnownFolderPath(&FOLDERID_Music, KF_FLAG_DEFAULT, None) {
                let text = path.to_string();
                CoTaskMemFree(Some(path.0 as *const _));
                if let Some(text) = text.ok().filter(|t| !t.is_empty()) {
                    return PathBuf::from(text);
                }
            }
        }
    }
    std::env::var_os("USERPROFILE").map_or_else(|| PathBuf::from("."), PathBuf::from).join("Music")
}

/// Windows Türkçeyse Türkçe, değilse İngilizce.
pub fn system_lang() -> Lang {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        const TURKISH: u16 = 0x1F;
        // SAFETY: bağımsız değişkeni olmayan, yalnızca sayı döndüren bir işlev.
        if unsafe { GetUserDefaultUILanguage() } & 0x3FF == TURKISH {
            return Lang::Tr;
        }
    }
    Lang::En
}

/// Durum dosyası ile kapak/söz önbelleğinin tutulduğu klasör.
///
/// Kısa süre `notia-data` adı kullanıldı; o klasör varsa `oxitune-data` olarak
/// geri taşınır (listeler, kütüphane ve önbellekler korunur). Taşıma başarısız
/// olursa o klasör kullanılmaya devam eder.
pub fn data_dir() -> PathBuf {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    resolve_data_dir(&dir)
}

fn resolve_data_dir(base: &std::path::Path) -> PathBuf {
    let current = base.join("oxitune-data");
    let legacy = base.join("notia-data");
    if !current.exists() && legacy.is_dir() && std::fs::rename(&legacy, &current).is_err() {
        return legacy;
    }
    current
}

/// Rastgele kimlik (32 onaltılık basamak).
pub fn random_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part())
}

fn state_file() -> PathBuf {
    data_dir().join("state.json")
}

/// Aynı anda iki kayıt (arka plandaki ve kapanıştaki) geçici dosyada çakışmasın.
static SAVE_LOCK: Mutex<()> = Mutex::new(());

/// Durum dosyasını okur. Dosya var ama anlaşılamıyorsa (yarım yazılmış, elle
/// bozulmuş) `None` döner ve dosyanın bir kopyası `state.broken.json` olarak
/// saklanır: sonraki kayıt listeleri ve kitaplığı geri getirilemez biçimde
/// ezmesin.
fn read_state(file: &Path) -> Option<SavedState> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            eprintln!("Durum okunamadı: {e}");
            return None;
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    // Not Defteri gibi düzenleyiciler dosyanın başına BOM ekleyebilir.
    match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(state) => Some(state),
        Err(e) => {
            eprintln!("Durum dosyası bozuk: {e}");
            let _ = std::fs::copy(file, file.with_file_name("state.broken.json"));
            None
        }
    }
}

impl SavedState {
    /// Kayıt yoksa ya da okunamıyorsa varsayılan durumla başlar.
    pub fn load() -> SavedState {
        let mut state: SavedState = read_state(&state_file()).unwrap_or_default();
        if state.playlists.is_empty() {
            state.playlists.push(Playlist::new(tr("Default", "Varsayılan")));
        }
        // "Tüm şarkılar" sekmesi her zaman en başta durur. Normal liste sayısı
        // sıfır olabilir; gerektiğinde yenisi oluşturulur.
        if !state.playlists.iter().any(|p| p.kind == PlaylistKind::AllSongs) {
            state.playlists.insert(0, Playlist::all_songs());
            state.active_playlist += 1;
        }
        state.active_playlist = state.active_playlist.min(state.playlists.len() - 1);
        state.volume = state.volume.clamp(0.0, 1.0);
        if state.lang_auto {
            state.lang = system_lang();
        }
        // Belirteç açılamıyorsa (klasör başka bir bilgisayardan kopyalanmış) oturum kapalı sayılır.
        state.server = state.server.take().and_then(|c| crate::secret::open(&c.token).map(|token| Connection { token, ..c }));
        state.listenbrainz = crate::secret::open(&state.listenbrainz).unwrap_or_default();
        if state.device_id.is_empty() {
            state.device_id = random_id();
        }
        state
    }

    /// Yarım yazılmış dosya bırakmamak için önce geçici dosyaya yazar.
    pub fn save(self) -> Result<(), String> {
        let _guard = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        self.write()
    }

    /// Durum son kayıttan beri değiştiyse kaydeder (aralıklı kayıt için).
    /// `last`: en son yazılan durumun özeti. Yazıldıysa `true` döner.
    pub fn save_if_changed(self, last: &Mutex<Option<u64>>) -> Result<bool, String> {
        use std::hash::{Hash, Hasher};
        let _guard = SAVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // Şifreli belirteç her seferinde farklı çıktığından özet, şifrelemeden önce alınır.
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&self).map_err(|e| e.to_string())?.hash(&mut hasher);
        let digest = hasher.finish();
        let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
        if *last == Some(digest) {
            return Ok(false);
        }
        self.write()?;
        *last = Some(digest);
        Ok(true)
    }

    fn write(mut self) -> Result<(), String> {
        self.server = self.server.take().and_then(|c| crate::secret::seal(&c.token).map(|token| Connection { token, ..c }));
        self.listenbrainz = if self.listenbrainz.is_empty() { String::new() } else { crate::secret::seal(&self.listenbrainz).unwrap_or_default() };
        let file = state_file();
        let dir = file.parent().ok_or(tr("Could not determine the data folder", "Veri klasörü belirlenemedi"))?;
        std::fs::create_dir_all(dir).map_err(|e| trf!("Could not create the data folder: {e}", "Veri klasörü oluşturulamadı: {e}"))?;
        let json = serde_json::to_string(&self).map_err(|e| e.to_string())?;
        let tmp = file.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| trf!("Could not write the state: {e}", "Durum yazılamadı: {e}"))?;
        std::fs::rename(&tmp, &file).map_err(|e| trf!("Could not save the state: {e}", "Durum kaydedilemedi: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_the_legacy_data_folder() {
        let base = std::env::temp_dir().join(format!("oxitune-state-{}", std::process::id()));
        std::fs::create_dir_all(base.join("notia-data")).unwrap();
        std::fs::write(base.join("notia-data").join("state.json"), "{}").unwrap();

        let dir = resolve_data_dir(&base);
        assert_eq!(dir, base.join("oxitune-data"));
        assert!(dir.join("state.json").is_file(), "içerik taşınmalı");
        assert!(!base.join("notia-data").exists());
        // Taşıma bir kez olur; ikinci çağrı aynı klasörü verir.
        assert_eq!(resolve_data_dir(&base), dir);

        // Taze kurulum: eski klasör yoksa doğrudan yeni ad.
        let fresh = base.join("fresh");
        std::fs::create_dir_all(&fresh).unwrap();
        assert_eq!(resolve_data_dir(&fresh), fresh.join("oxitune-data"));
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn a_broken_state_file_is_kept_as_a_backup() {
        let dir = std::env::temp_dir().join(format!("oxitune-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("state.json");
        // Dosya yoksa yedek de oluşmaz.
        assert!(read_state(&file).is_none());
        assert!(!dir.join("state.broken.json").exists());

        std::fs::write(&file, "\u{feff}{\"volume\":0.5}").unwrap();
        assert_eq!(read_state(&file).map(|s| s.volume), Some(0.5));
        assert!(!dir.join("state.broken.json").exists());

        std::fs::write(&file, "{\"playlists\":[{\"name\":\"Yarım").unwrap();
        assert!(read_state(&file).is_none());
        let backup = std::fs::read_to_string(dir.join("state.broken.json")).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert!(backup.contains("Yarım"));
    }

    #[test]
    fn tags_are_not_written_unless_the_user_asks() {
        assert!(!SavedState::default().write_tags);
    }

    #[test]
    fn unknown_look_falls_back_to_default_without_losing_state() {
        let state: SavedState = serde_json::from_str(r#"{"look":"FutureLook","volume":0.42}"#).unwrap();
        assert_eq!(state.theme, ThemeKind::default());
        assert!((state.volume - 0.42).abs() < 1e-6);
    }
}
