//! M3U / M3U8 çalma listesi dosyaları: başka çalarlarla liste alışverişi.

use std::path::{Path, PathBuf};

use crate::track::Track;

/// Parçaları genişletilmiş M3U (UTF-8) olarak yazar.
pub fn write_m3u(tracks: &[Track]) -> String {
    let mut out = String::from("#EXTM3U\n");
    for track in tracks {
        let name = if track.artist.is_empty() { track.title.clone() } else { format!("{} - {}", track.artist, track.title) };
        // Satır sonu, ad satırını bölmesin.
        let name = name.replace(['\r', '\n'], " ");
        out.push_str(&format!("#EXTINF:{},{name}\n{}\n", track.duration_secs.round() as i64, track.path.display()));
    }
    out
}

/// M3U metnindeki dosya yollarını okur. Göreli yollar listenin bulunduğu
/// klasöre (`base`) göre çözülür; internet adresleri atlanır.
pub fn read_m3u(text: &str, base: &Path) -> Vec<PathBuf> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("http://") || lower.starts_with("https://") {
                return None;
            }
            // "file:///C:/Müzik/a.mp3" biçimi.
            let plain = match lower.strip_prefix("file://") {
                Some(_) => line[7..].trim_start_matches('/').replace("%20", " "),
                None => line.to_string(),
            };
            let path = PathBuf::from(plain);
            Some(if path.is_absolute() { path } else { base.join(path) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_round_trip() {
        let track = |path: &str, artist: &str, title: &str| Track {
            path: path.into(),
            artist: artist.into(),
            title: title.into(),
            duration_secs: 200.4,
            ..Default::default()
        };
        let base = std::env::temp_dir();
        let absolute = base.join("müzik").join("Şarkı.mp3");
        let text = write_m3u(&[track(&absolute.to_string_lossy(), "Sanatçı", "Şarkı"), track("göreli/b.flac", "", "B")]);
        assert!(text.starts_with("#EXTM3U\n#EXTINF:200,Sanatçı - Şarkı\n"));
        assert!(text.contains("#EXTINF:200,B\n"));
        assert_eq!(read_m3u(&text, &base), [absolute, base.join("göreli/b.flac")]);
    }

    #[test]
    fn comments_urls_and_file_uris_are_handled() {
        let base = Path::new("liste");
        let text = "\u{feff}#EXTM3U\r\n\r\n# not\r\nhttps://radyo.example/yayin\r\nalt\\a.mp3\r\n";
        assert_eq!(read_m3u(text, base), [base.join("alt\\a.mp3")]);
        if cfg!(windows) {
            assert_eq!(read_m3u("file:///C:/M%20x/a.mp3", base), [PathBuf::from("C:/M x/a.mp3")]);
        }
    }
}
