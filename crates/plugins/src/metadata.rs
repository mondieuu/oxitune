//! Çevrimiçi bilgi eklentisi: etiketleri eksik parçalar için iTunes Search
//! API'sinde arama yapar; başlık, sanatçı, albüm, tür, yıl ve kapak adresini
//! döndürür. Servise yalnızca arama metni (sanatçı + başlık ya da
//! temizlenmiş dosya adı) gönderilir.

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use oxitune_core::Track;

use crate::net;

const SEARCH_URL: &str = "https://itunes.apple.com/search";
/// Aynı kaydın farklı baskıları arasında kabul edilen süre farkı.
const DURATION_TOLERANCE_SECS: f64 = 10.0;
const MAX_ARTWORK_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OnlineInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub year: Option<u32>,
    pub track_no: Option<u32>,
    pub duration_secs: f64,
    pub artwork_url: Option<String>,
}

impl OnlineInfo {
    /// Parçanın yalnızca boş alanlarını doldurur; dosyadaki etiketlere
    /// dokunmaz. Bir şey değiştiyse `true` döner.
    pub fn apply_to(&self, track: &mut Track) -> bool {
        let mut changed = false;
        if track.title_is_file_name() && !self.title.is_empty() && track.title != self.title {
            track.title = self.title.clone();
            changed = true;
        }
        for (field, value) in [
            (&mut track.artist, &self.artist),
            (&mut track.album, &self.album),
            (&mut track.genre, &self.genre),
        ] {
            if field.is_empty() && !value.is_empty() {
                *field = value.clone();
                changed = true;
            }
        }
        if track.year.is_none() && self.year.is_some() {
            track.year = self.year;
            changed = true;
        }
        if track.track_no.is_none() && self.track_no.is_some() {
            track.track_no = self.track_no;
            changed = true;
        }
        changed
    }
}

/// Dosya adından arama metni üretir: parça numarası, alt çizgi ve
/// "(Official Video)" gibi parantez içi ekler atılır.
pub fn clean_file_name(stem: &str) -> String {
    let mut text = String::with_capacity(stem.len());
    let mut depth = 0usize;
    for c in stem.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            '_' if depth == 0 => text.push(' '),
            c if depth == 0 => text.push(c),
            _ => {}
        }
    }

    // Baştaki parça numarası: "01 - ", "3. ", "07 " (ama "50 Cent" değil).
    let trimmed = text.trim_start();
    let digits = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=3).contains(&digits) {
        let rest = &trimmed[digits..];
        let after = rest.trim_start();
        let separated = after.starts_with(['.', '-', ')']);
        let zero_padded = trimmed.starts_with('0') && rest.starts_with(' ');
        if !after.is_empty() && (separated || zero_padded) {
            text = after.trim_start_matches(['.', '-', ')']).to_string();
        }
    }

    text.replace(" - ", " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Parça için gönderilecek arama metni; aranacak bir şey yoksa `None`.
pub fn search_query(track: &Track) -> Option<String> {
    let query = if !track.title_is_file_name() && !track.artist.is_empty() {
        format!("{} {}", track.artist, track.title)
    } else if !track.title_is_file_name() {
        track.title.clone()
    } else {
        clean_file_name(&track.path.file_stem()?.to_string_lossy())
    };
    let query = query.trim().to_string();
    (query.chars().count() >= 3).then_some(query)
}

/// iTunes yanıtından, süresi parçayla uyuşan ilk şarkıyı seçer. Süre
/// bilinmiyorsa en alakalı (ilk) sonuç alınır.
pub fn pick_match(json: &str, duration_secs: f64) -> Result<Option<OnlineInfo>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| trf!("Could not parse the response: {e}", "Yanıt anlaşılamadı: {e}"))?;
    let results = value.get("results").and_then(|r| r.as_array()).cloned().unwrap_or_default();

    for item in &results {
        let text = |key: &str| item.get(key).and_then(|v| v.as_str()).unwrap_or_default().trim().to_string();
        if item.get("kind").and_then(|v| v.as_str()) != Some("song") {
            continue;
        }
        let found_secs = item.get("trackTimeMillis").and_then(|v| v.as_f64()).unwrap_or(0.0) / 1000.0;
        if duration_secs > 0.0 && found_secs > 0.0 && (found_secs - duration_secs).abs() > DURATION_TOLERANCE_SECS {
            continue;
        }
        let title = text("trackName");
        if title.is_empty() {
            continue;
        }
        return Ok(Some(OnlineInfo {
            title,
            artist: text("artistName"),
            album: text("collectionName"),
            genre: text("primaryGenreName"),
            year: text("releaseDate").get(..4).and_then(|y| y.parse().ok()),
            track_no: item.get("trackNumber").and_then(|v| v.as_u64()).map(|n| n as u32),
            duration_secs: found_secs,
            // Küçük resim adresindeki boyutu büyüt.
            artwork_url: Some(text("artworkUrl100"))
                .filter(|url| url.starts_with("https://"))
                .map(|url| url.replace("100x100bb", "600x600bb")),
        }));
    }
    Ok(None)
}

/// Parçayı çevrimiçi arar. Eşleşme yoksa `Ok(None)`, ağ hatasında `Err`.
pub fn lookup(track: &Track) -> Result<Option<OnlineInfo>, String> {
    let Some(query) = search_query(track) else { return Ok(None) };
    // Önce genel katalog, bulunamazsa Türkiye kataloğu.
    for country in ["US", "TR"] {
        let body = net::get_text(
            SEARCH_URL,
            &[("term", query.as_str()), ("media", "music"), ("entity", "song"), ("limit", "10"), ("country", country)],
        )?;
        if let Some(info) = body.as_deref().map(|b| pick_match(b, track.duration_secs)).transpose()?.flatten() {
            return Ok(Some(info));
        }
    }
    Ok(None)
}

pub fn download_artwork(url: &str) -> Result<Vec<u8>, String> {
    net::get_bytes(url, MAX_ARTWORK_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESPONSE: &str = r#"{"resultCount":3,"results":[
        {"wrapperType":"track","kind":"music-video","trackName":"Şarkı (Klip)","trackTimeMillis":200000},
        {"wrapperType":"track","kind":"song","artistName":"Sanatçı","collectionName":"Remixler","trackName":"Şarkı","trackTimeMillis":400000,"artworkUrl100":"https://x/a/100x100bb.jpg"},
        {"wrapperType":"track","kind":"song","artistName":"Sanatçı","collectionName":"Albüm","trackName":"Şarkı","trackTimeMillis":203500,"trackNumber":3,"releaseDate":"2001-01-25T12:00:00Z","primaryGenreName":"Pop","artworkUrl100":"https://x/b/100x100bb.jpg"}
    ]}"#;

    #[test]
    fn picks_the_song_with_matching_duration() {
        let info = pick_match(RESPONSE, 200.0).unwrap().unwrap();
        assert_eq!(info.album, "Albüm");
        assert_eq!(info.year, Some(2001));
        assert_eq!(info.track_no, Some(3));
        assert_eq!(info.genre, "Pop");
        assert_eq!(info.artwork_url.as_deref(), Some("https://x/b/600x600bb.jpg"));

        // Süre bilinmiyorsa ilk şarkı (klip değil).
        assert_eq!(pick_match(RESPONSE, 0.0).unwrap().unwrap().album, "Remixler");
        // Hiçbiri uymuyorsa yanlış bilgi doldurma.
        assert_eq!(pick_match(RESPONSE, 60.0).unwrap(), None);
        assert_eq!(pick_match(r#"{"resultCount":0,"results":[]}"#, 0.0).unwrap(), None);
        assert!(pick_match("bozuk", 0.0).is_err());
    }

    #[test]
    fn cleans_file_names() {
        assert_eq!(clean_file_name("01 - Tarkan - Kuzu Kuzu (Official Video) [HD]"), "Tarkan Kuzu Kuzu");
        assert_eq!(clean_file_name("03. Bir_Şarkı"), "Bir Şarkı");
        assert_eq!(clean_file_name("07 Gece"), "Gece");
        assert_eq!(clean_file_name("50 Cent - In da Club"), "50 Cent In da Club");
        assert_eq!(clean_file_name("1979"), "1979");
        assert_eq!(clean_file_name("99 Luftballons"), "99 Luftballons");
    }

    #[test]
    fn builds_query_from_tags_or_file_name() {
        let untagged = Track { path: "m/02 - Sezen Aksu - Firuze.mp3".into(), title: "02 - Sezen Aksu - Firuze".into(), ..Default::default() };
        assert_eq!(search_query(&untagged).as_deref(), Some("Sezen Aksu Firuze"));

        let tagged = Track { path: "m/x.mp3".into(), title: "Firuze".into(), artist: "Sezen Aksu".into(), ..Default::default() };
        assert_eq!(search_query(&tagged).as_deref(), Some("Sezen Aksu Firuze"));

        let hopeless = Track { path: "m/01.mp3".into(), title: "01".into(), ..Default::default() };
        assert_eq!(search_query(&hopeless), None);
    }

    #[test]
    fn fills_only_missing_fields() {
        let info = OnlineInfo {
            title: "Firuze".into(),
            artist: "Sezen Aksu".into(),
            album: "Firuze".into(),
            genre: "Pop".into(),
            year: Some(1982),
            track_no: Some(1),
            ..Default::default()
        };
        let mut untagged = Track { path: "m/firuze_final.mp3".into(), title: "firuze_final".into(), ..Default::default() };
        assert!(info.apply_to(&mut untagged));
        assert_eq!((untagged.title.as_str(), untagged.artist.as_str(), untagged.year), ("Firuze", "Sezen Aksu", Some(1982)));
        assert!(!info.apply_to(&mut untagged), "ikinci uygulama bir şey değiştirmemeli");

        let mut tagged = Track {
            path: "m/x.mp3".into(),
            title: "Firuze (Canlı)".into(),
            artist: "Başkası".into(),
            year: Some(1999),
            ..Default::default()
        };
        info.apply_to(&mut tagged);
        assert_eq!(tagged.title, "Firuze (Canlı)");
        assert_eq!(tagged.artist, "Başkası");
        assert_eq!(tagged.year, Some(1999));
        assert_eq!(tagged.album, "Firuze");
    }
}
