//! Arka planda çalışan "çevrimiçi tamamlama" kuyruğu: parçanın eksik
//! bilgilerini, albüm kapağını ve şarkı sözünü arar; kapak ve sözü
//! `oxitune-data` altında önbelleğe yazar. Müzik dosyalarına dokunmaz.

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

use oxitune_core::plugin::lock;
use oxitune_core::{find_folder_cover, read_embedded_cover, Playlist, Track};
use oxitune_plugins::jellyfin::Connection;
use oxitune_plugins::{metadata, Lyrics, OnlineInfo};

/// iTunes Search API dakikada ~20 istekle sınırlı; aramalar arasında bekle.
const SEARCH_INTERVAL: Duration = Duration::from_millis(3200);

/// Kapakları sunucudan getirmek için açık oturum ve dosya → kapak kimliği eşlemesi.
static SERVER: Mutex<Option<Connection>> = Mutex::new(None);
static SERVER_IMAGES: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Default::default);

pub fn set_server(connection: Option<Connection>) {
    *lock(&SERVER) = connection;
}

/// Sunucudaki parçaların ve listelerin kapak kimliklerini kaydeder.
pub fn register_server_images(tracks: &[Track], lists: &[Playlist]) {
    let songs = tracks.iter().filter_map(|t| Some((t.path.clone(), t.remote.as_ref()?.image_id.clone()?)));
    let lists = lists.iter().filter_map(|p| {
        let id = p.server_id.as_ref()?;
        Some((crate::app::list_cover(id, p.image_tag.as_ref()?), id.clone()))
    });
    *lock(&SERVER_IMAGES) = songs.chain(lists).collect();
}

pub struct EnrichResult {
    pub path: PathBuf,
    pub info: Option<OnlineInfo>,
    /// Bu çalıştırmada yeni kapak / söz önbelleğe yazıldı mı?
    pub cover_saved: bool,
    pub lyrics_saved: bool,
    /// Ağ hatası; doluysa parça "denendi" sayılmaz ve sonra yeniden denenir.
    pub error: Option<String>,
}

type Queue = Arc<(Mutex<VecDeque<Track>>, Condvar)>;

#[derive(Clone)]
pub struct Enricher {
    queue: Queue,
}

impl Enricher {
    /// İşçi iş parçacığını başlatır; her parça bittiğinde `on_done` çağrılır.
    pub fn start(data_dir: PathBuf, on_done: impl Fn(EnrichResult) + Send + 'static) -> Self {
        let queue: Queue = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
        let worker_queue = queue.clone();
        std::thread::spawn(move || {
            let mut last_search: Option<Instant> = None;
            loop {
                let track = {
                    let (jobs, wake) = &*worker_queue;
                    let mut jobs = lock(jobs);
                    loop {
                        match jobs.pop_front() {
                            Some(track) => break track,
                            None => jobs = wake.wait(jobs).unwrap_or_else(|e| e.into_inner()),
                        }
                    }
                };
                on_done(process(&data_dir, track, &mut last_search));
            }
        });
        Enricher { queue }
    }

    /// Parçayı kuyruğa ekler. `urgent` (şu an çalan parça) öne alınır.
    pub fn push(&self, track: Track, urgent: bool) {
        let (jobs, wake) = &*self.queue;
        let mut jobs = lock(jobs);
        let existing = jobs.iter().position(|t| t.path == track.path);
        match (existing, urgent) {
            (Some(_), false) => return,
            (Some(index), true) => {
                jobs.remove(index);
                jobs.push_front(track);
            }
            (None, true) => jobs.push_front(track),
            (None, false) => jobs.push_back(track),
        }
        wake.notify_one();
    }

    pub fn pending(&self) -> usize {
        lock(&self.queue.0).len()
    }
}

fn process(data_dir: &Path, mut track: Track, last_search: &mut Option<Instant>) -> EnrichResult {
    let mut result = EnrichResult {
        path: track.path.clone(),
        info: None,
        cover_saved: false,
        lyrics_saved: false,
        error: None,
    };

    let has_cover = load_or_fetch_cover(data_dir, &track.path).is_some();
    let needs_info = track.title_is_file_name() || track.artist.is_empty() || track.album.is_empty();
    if needs_info || !has_cover {
        if let Some(wait) = last_search.and_then(|at| SEARCH_INTERVAL.checked_sub(at.elapsed())) {
            std::thread::sleep(wait);
        }
        *last_search = Some(Instant::now());
        match metadata::lookup(&track) {
            Ok(Some(info)) => {
                // Söz aramasında tamamlanmış sanatçı/başlık kullanılsın.
                info.apply_to(&mut track);
                if !has_cover {
                    if let Some(url) = &info.artwork_url {
                        match metadata::download_artwork(url) {
                            Ok(bytes) => result.cover_saved = write_cache(&cover_cache_path(data_dir, &track.path), &bytes),
                            Err(e) => result.error = Some(e),
                        }
                    }
                }
                result.info = Some(info);
            }
            Ok(None) => {}
            Err(e) => result.error = Some(e),
        }
    }

    if load_lyrics(data_dir, &track.path).is_none() {
        match find_lyrics(&track) {
            Ok(Some(text)) => {
                result.lyrics_saved = write_cache(&lyrics_cache_path(data_dir, &track.path), text.as_bytes())
            }
            Ok(None) => {}
            Err(e) => result.error = Some(e),
        }
    }
    result
}

fn write_cache(file: &Path, bytes: &[u8]) -> bool {
    file.parent().is_some_and(|dir| std::fs::create_dir_all(dir).is_ok()) && std::fs::write(file, bytes).is_ok()
}

/// Dosya yolundan kararlı bir önbellek adı (FNV-1a).
fn cache_key(track_path: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in track_path.to_string_lossy().to_lowercase().bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn cover_cache_path(data_dir: &Path, track_path: &Path) -> PathBuf {
    data_dir.join("covers").join(format!("{}.jpg", cache_key(track_path)))
}

pub fn lyrics_cache_path(data_dir: &Path, track_path: &Path) -> PathBuf {
    data_dir.join("lyrics").join(format!("{}.lrc", cache_key(track_path)))
}

/// Kapak resmi: önce dosyaya gömülü, sonra klasördeki dosya, sonra önbellek.
pub fn load_cover_bytes(data_dir: &Path, track_path: &Path) -> Option<Vec<u8>> {
    read_embedded_cover(track_path)
        .or_else(|| find_folder_cover(track_path).and_then(|file| std::fs::read(file).ok()))
        .or_else(|| std::fs::read(cover_cache_path(data_dir, track_path)).ok())
        .filter(|bytes| !bytes.is_empty())
}

/// Kapak diskte yoksa müzik sunucusundan getirip önbelleğe yazar.
/// Ağ beklediğinden arayüz iş parçacığından çağrılmaz.
pub fn load_or_fetch_cover(data_dir: &Path, track_path: &Path) -> Option<Vec<u8>> {
    // Yüklenecek şarkı için internette bulunan kapak: anahtar doğrudan adrestir.
    if let Some(url) = track_path.to_str().filter(|p| p.starts_with("https://")) {
        return metadata::download_artwork(url).ok();
    }
    if let Some(bytes) = load_cover_bytes(data_dir, track_path) {
        return Some(bytes);
    }
    let image = lock(&SERVER_IMAGES).get(track_path).cloned()?;
    let connection = lock(&SERVER).clone()?;
    let bytes = connection.cover(&image).ok()??;
    write_cache(&cover_cache_path(data_dir, track_path), &bytes);
    Some(bytes)
}

/// Söz: önce parçanın yanındaki .lrc / etiket, sonra çevrimiçi önbellek.
pub fn load_lyrics(data_dir: &Path, track_path: &Path) -> Option<Lyrics> {
    Lyrics::find_local(track_path).or_else(|| {
        let text = std::fs::read_to_string(lyrics_cache_path(data_dir, track_path)).ok()?;
        let lyrics = Lyrics::parse(&text, tr("lrclib.net (cache)", "lrclib.net (önbellek)"));
        (!lyrics.is_empty()).then_some(lyrics)
    })
}

pub fn bio_cache_path(data_dir: &Path, artist: &str) -> PathBuf {
    // Biyografi dile göre farklı olduğundan anahtar dili de içerir.
    let key = format!("{}:{artist}", oxitune_core::lang().code());
    data_dir.join("bios").join(format!("{}.txt", cache_key(Path::new(&key))))
}

/// Önbellekteki biyografi: `(kaynak, metin)`. Metin boşsa sanatçı için
/// daha önce arandı ve bulunamadı.
pub fn load_bio(data_dir: &Path, artist: &str) -> Option<(String, String)> {
    let content = std::fs::read_to_string(bio_cache_path(data_dir, artist)).ok()?;
    let (source, text) = content.split_once('\n')?;
    Some((source.to_string(), text.to_string()))
}

pub fn save_bio(data_dir: &Path, artist: &str, source: &str, text: &str) {
    write_cache(&bio_cache_path(data_dir, artist), format!("{source}\n{text}").as_bytes());
}

/// Parçanın sözünü arar: önce kullanıcının kendi sunucusunda, sonra lrclib.net'te.
pub fn find_lyrics(track: &Track) -> Result<Option<String>, String> {
    if let Some(text) = server_lyrics(track) {
        return Ok(Some(text));
    }
    Lyrics::fetch_online_text(track)
}

fn server_lyrics(track: &Track) -> Option<String> {
    let remote = track.remote.as_ref()?;
    let connection = lock(&SERVER).clone()?;
    connection.lyrics(&remote.id).ok()?
}

/// İndirilen parçanın sözünü de saklar ki çevrimdışıyken görünsün.
/// `online`: sunucuda yoksa lrclib.net'te de aransın mı?
pub fn keep_lyrics(data_dir: &Path, track: &Track, online: bool) {
    if load_lyrics(data_dir, &track.path).is_some() {
        return;
    }
    let found = if online { find_lyrics(track).ok().flatten() } else { server_lyrics(track) };
    if let Some(text) = found {
        save_lyrics(data_dir, &track.path, &text);
    }
}

/// Çevrimiçi bulunan sözü önbelleğe yazar (elle arama için).
pub fn save_lyrics(data_dir: &Path, track_path: &Path, text: &str) {
    write_cache(&lyrics_cache_path(data_dir, track_path), text.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_is_stable_and_case_insensitive() {
        let a = cache_key(Path::new(r"C:\Müzik\Şarkı.mp3"));
        assert_eq!(a, cache_key(Path::new(r"c:\müzik\şarkı.MP3")));
        assert_ne!(a, cache_key(Path::new(r"C:\Müzik\Başka.mp3")));
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn cached_cover_and_lyrics_are_found() {
        let dir = std::env::temp_dir().join(format!("oxitune-enrich-{}", std::process::id()));
        let track = dir.join("music").join("parca.mp3");
        assert!(load_cover_bytes(&dir, &track).is_none());
        assert!(load_lyrics(&dir, &track).is_none());

        assert!(write_cache(&cover_cache_path(&dir, &track), b"jpeg"));
        save_lyrics(&dir, &track, "[00:01.00]Söz");
        let cover = load_cover_bytes(&dir, &track);
        let lyrics = load_lyrics(&dir, &track);
        std::fs::remove_dir_all(&dir).ok();

        assert_eq!(cover.as_deref(), Some(&b"jpeg"[..]));
        assert!(lyrics.unwrap().synced);
    }

    #[test]
    fn urgent_jobs_jump_the_queue_and_duplicates_are_dropped() {
        let enricher = Enricher { queue: Arc::new((Mutex::new(VecDeque::new()), Condvar::new())) };
        let track = |name: &str| Track { path: name.into(), ..Default::default() };
        enricher.push(track("a"), false);
        enricher.push(track("b"), false);
        enricher.push(track("a"), false);
        enricher.push(track("c"), true);
        enricher.push(track("b"), true);
        let order: Vec<_> = lock(&enricher.queue.0).iter().map(|t| t.path.display().to_string()).collect();
        assert_eq!(order, ["b", "c", "a"]);
        assert_eq!(enricher.pending(), 3);
    }
}
