//! Oturumlar arasında saklanan durum. Taşınabilir kurulum: veriler
//! çalıştırılabilir dosyanın yanındaki `oxitune-data` klasöründe tutulur.

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use std::collections::HashSet;
use std::path::PathBuf;

use oxitune_core::{Lang, Library, PlaybackOrder, Playlist, PlaylistKind};
use oxitune_plugins::jellyfin::Connection;
use oxitune_plugins::EqSettings;

use crate::theme::ThemeKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VisMode {
    #[default]
    Spectrum,
    Waveform,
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
            write_tags: true,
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
        }
    }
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

/// Kurulum için rastgele kimlik (32 onaltılık basamak).
fn random_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part())
}

fn state_file() -> PathBuf {
    data_dir().join("state.json")
}

impl SavedState {
    /// Kayıt yoksa ya da okunamıyorsa varsayılan durumla başlar.
    pub fn load() -> SavedState {
        let mut state: SavedState = std::fs::read_to_string(state_file())
            .ok()
            // Not Defteri gibi düzenleyiciler dosyanın başına BOM ekleyebilir.
            .and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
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
        if state.device_id.is_empty() {
            state.device_id = random_id();
        }
        state
    }

    /// Yarım yazılmış dosya bırakmamak için önce geçici dosyaya yazar.
    pub fn save(mut self) -> Result<(), String> {
        self.server = self.server.take().and_then(|c| crate::secret::seal(&c.token).map(|token| Connection { token, ..c }));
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
}
