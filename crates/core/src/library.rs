use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::track::Track;

/// Çözülebilen dosya uzantıları (symphonia).
pub const SUPPORTED_EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "wav", "m4a", "aac"];

pub fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Verilen dosya ve klasörleri (alt klasörlerle birlikte) tarar,
/// desteklenen ses dosyalarını etiketleriyle birlikte döndürür.
pub fn scan_paths(paths: &[PathBuf]) -> Vec<Track> {
    list_files(paths).iter().map(|p| Track::from_path(p)).collect()
}

/// Verilen dosya ve klasörlerdeki desteklenen ses dosyalarının yolları
/// (etiketler okunmaz; klasör izleme için hızlı bir döküm).
pub fn list_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    for path in paths {
        if path.is_dir() {
            files.extend(
                WalkDir::new(path)
                    .follow_links(false)
                    .sort_by_file_name()
                    .into_iter()
                    .filter_map(Result::ok)
                    .filter(|e| e.file_type().is_file() && is_supported(e.path()))
                    .map(|e| e.into_path()),
            );
        } else if is_supported(path) {
            files.push(path.clone());
        }
    }
    files
}

/// Klasörlerin şimdiki içeriğini kitaplıkla karşılaştırır: (yeni dosyalar,
/// artık bulunmayan dosyalar). Kendisi bulunamayan klasör (çıkarılmış disk,
/// kopmuş ağ sürücüsü) hiç değişmemiş sayılır ki parçaları kitaplıktan silinmesin.
pub fn folder_changes(folders: &[PathBuf], known: &HashSet<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let present: Vec<PathBuf> = folders.iter().filter(|f| f.is_dir()).cloned().collect();
    let found: HashSet<PathBuf> = list_files(&present).into_iter().collect();
    let mut added: Vec<PathBuf> = found.iter().filter(|p| !known.contains(*p)).cloned().collect();
    let mut gone: Vec<PathBuf> =
        known.iter().filter(|p| !found.contains(*p) && present.iter().any(|f| p.starts_with(f))).cloned().collect();
    added.sort();
    gone.sort();
    (added, gone)
}

/// Müzik kütüphanesi: izlenen klasörler ve içlerinde bulunan parçalar.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Library {
    #[serde(default)]
    pub folders: Vec<PathBuf>,
    #[serde(default)]
    pub tracks: Vec<Track>,
}

impl Library {
    /// Klasörü listeye ekler; zaten varsa `false` döner.
    pub fn add_folder(&mut self, folder: PathBuf) -> bool {
        if self.folders.contains(&folder) {
            return false;
        }
        self.folders.push(folder);
        true
    }

    pub fn remove_folder(&mut self, folder: &Path) {
        self.folders.retain(|f| f != folder);
        // Sunucudan gelen parçalar, dosyası bu klasörde olsa da kalır.
        self.tracks.retain(|t| t.remote.is_some() || !t.path.starts_with(folder));
    }

    /// Taranan parçaları ekler; aynı yol ikinci kez eklenmez.
    pub fn merge(&mut self, tracks: Vec<Track>) {
        let mut known: HashSet<PathBuf> = self.tracks.iter().map(|t| t.path.clone()).collect();
        for track in tracks {
            if known.insert(track.path.clone()) {
                self.tracks.push(track);
            }
        }
        // Sıralama dilden bağımsızdır: etiketsiz sanatçı/albümler sona gider.
        self.tracks.sort_by_cached_key(|t| {
            (
                t.artist.is_empty(),
                crate::track::fold(&t.artist),
                t.album.is_empty(),
                crate::track::fold(&t.album),
                t.disc_no,
                t.track_no,
                t.path.clone(),
            )
        });
    }

    /// Filtreye uyan parçaların `tracks` içindeki indeksleri.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let needle = crate::track::fold(query.trim());
        self.tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.matches(&needle))
            .map(|(i, _)| i)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(path: &str, artist: &str, album: &str, title: &str, no: u32) -> Track {
        Track {
            path: path.into(),
            artist: artist.into(),
            album: album.into(),
            title: title.into(),
            track_no: Some(no),
            ..Default::default()
        }
    }

    #[test]
    fn supported_extensions() {
        assert!(is_supported(Path::new("a/b.MP3")));
        assert!(is_supported(Path::new("x.flac")));
        assert!(!is_supported(Path::new("x.txt")));
        assert!(!is_supported(Path::new("noext")));
    }

    #[test]
    fn merge_dedupes_and_sorts() {
        let mut lib = Library::default();
        lib.merge(vec![
            track("b/2.mp3", "Zeki", "Alb", "İki", 2),
            track("b/1.mp3", "Zeki", "Alb", "Bir", 1),
            track("a/1.mp3", "Ajda", "Alb", "Tek", 1),
        ]);
        lib.merge(vec![track("a/1.mp3", "Ajda", "Alb", "Tek", 1)]);
        let titles: Vec<_> = lib.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Tek", "Bir", "İki"]);
    }

    #[test]
    fn search_and_remove_folder() {
        let mut lib = Library::default();
        lib.add_folder("b".into());
        assert!(!lib.add_folder("b".into()));
        lib.merge(vec![
            track("b/1.mp3", "Zeki", "Alb", "Bir", 1),
            track("a/1.mp3", "Ajda", "Alb", "Tek", 1),
        ]);
        assert_eq!(lib.search("zek").len(), 1);
        assert_eq!(lib.search("  ").len(), 2);
        lib.remove_folder(Path::new("b"));
        assert_eq!(lib.tracks.len(), 1);
        assert!(lib.folders.is_empty());
    }

    #[test]
    fn folder_changes_are_found_without_losing_missing_folders() {
        let dir = std::env::temp_dir().join(format!("oxitune-watch-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(dir.join("a/eski.mp3"), b"x").unwrap();
        std::fs::write(dir.join("a/yeni.flac"), b"x").unwrap();
        let unplugged = dir.join("takili-degil");
        let known = HashSet::from([dir.join("a/eski.mp3"), dir.join("a/silinen.mp3"), unplugged.join("kalan.mp3")]);
        let (added, gone) = folder_changes(&[dir.join("a"), unplugged], &known);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(added, [dir.join("a/yeni.flac")]);
        // Bulunamayan klasörün parçası "silinmiş" sayılmaz.
        assert_eq!(gone, [dir.join("a/silinen.mp3")]);
    }

    #[test]
    fn scan_skips_unsupported_files() {
        let dir = std::env::temp_dir().join(format!("oxitune-scan-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/a.mp3"), b"x").unwrap();
        std::fs::write(dir.join("not.txt"), b"x").unwrap();
        let found = scan_paths(&[dir.clone()]);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "a");
    }
}
