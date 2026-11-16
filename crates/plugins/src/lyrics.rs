//! Şarkı sözü eklentisi: LRC ayrıştırma, yerel dosya / gömülü etiket okuma ve
//! isteğe bağlı çevrimiçi arama (lrclib.net).

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use std::path::Path;

use oxitune_core::{read_embedded_lyrics, Track};

use crate::net;

#[derive(Debug, Clone, PartialEq)]
pub struct LyricLine {
    /// Satırın başladığı an (saniye); zaman damgasız sözlerde `None`.
    pub time: Option<f64>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    /// Satırlar zaman damgalı mı (parçayla eşzamanlı kaydırılabilir mi)?
    pub synced: bool,
    /// Sözün nereden geldiği; arayüzde gösterilir.
    pub source: String,
}

impl Lyrics {
    /// LRC ya da düz metni ayrıştırır. En az bir zaman damgası varsa sonuç
    /// eşzamanlıdır ve yalnızca damgalı satırlar tutulur.
    pub fn parse(text: &str, source: impl Into<String>) -> Lyrics {
        let mut timed: Vec<LyricLine> = Vec::new();
        let mut plain: Vec<LyricLine> = Vec::new();
        let mut offset_ms = 0.0;

        for raw in text.trim_start_matches('\u{feff}').lines() {
            let mut rest = raw.trim();
            let mut times = Vec::new();
            let mut metadata = false;

            while let Some(inner) = rest.strip_prefix('[') {
                let Some(end) = inner.find(']') else { break };
                let tag = &inner[..end];
                if let Some(t) = parse_timestamp(tag) {
                    times.push(t);
                } else if let Some(value) = tag.strip_prefix("offset:") {
                    offset_ms = value.trim().parse().unwrap_or(0.0);
                    metadata = true;
                } else if is_metadata_tag(tag) {
                    metadata = true;
                } else {
                    break; // "[Nakarat]" gibi sözün parçası olan köşeli parantez
                }
                rest = inner[end + 1..].trim_start();
            }

            let text = strip_word_timestamps(rest);
            if times.is_empty() {
                if !metadata {
                    plain.push(LyricLine { time: None, text });
                }
            } else {
                timed.extend(times.into_iter().map(|t| LyricLine { time: Some(t), text: text.clone() }));
            }
        }

        if timed.is_empty() {
            // Baştaki ve sondaki boş satırları at.
            let start = plain.iter().position(|l| !l.text.is_empty()).unwrap_or(plain.len());
            let end = plain.iter().rposition(|l| !l.text.is_empty()).map_or(start, |i| i + 1);
            return Lyrics { lines: plain[start..end].to_vec(), synced: false, source: source.into() };
        }

        // Pozitif offset sözleri öne çeker.
        for line in &mut timed {
            line.time = line.time.map(|t| (t - offset_ms / 1000.0).max(0.0));
        }
        timed.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
        Lyrics { lines: timed, synced: true, source: source.into() }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|l| l.text.is_empty())
    }

    /// `position` anında söylenen satırın indeksi (eşzamanlı sözlerde).
    pub fn current_index(&self, position: f64) -> Option<usize> {
        if !self.synced {
            return None;
        }
        self.lines
            .partition_point(|l| l.time.unwrap_or(0.0) <= position)
            .checked_sub(1)
    }

    /// Parçanın yanındaki `.lrc` dosyasını, yoksa etikete gömülü sözü okur.
    pub fn find_local(track_path: &Path) -> Option<Lyrics> {
        let lrc = track_path.with_extension("lrc");
        if let Ok(bytes) = std::fs::read(&lrc) {
            let lyrics = Lyrics::parse(&decode_text(&bytes), tr("Local .lrc file", "Yerel .lrc dosyası"));
            if !lyrics.is_empty() {
                return Some(lyrics);
            }
        }
        let embedded = read_embedded_lyrics(track_path)?;
        let lyrics = Lyrics::parse(&embedded, tr("File tag", "Dosya etiketi"));
        (!lyrics.is_empty()).then_some(lyrics)
    }

    /// lrclib.net'te arar ve ham söz metnini (tercihen LRC) döndürür.
    /// Söz yoksa `Ok(None)`, ağ hatasında `Err`. Servise sanatçı, parça ve
    /// albüm adı gönderilir.
    pub fn fetch_online_text(track: &Track) -> Result<Option<String>, String> {
        let duration = format!("{}", track.duration_secs.round() as u64);

        // Etiketler tamsa önce birebir eşleşme dene.
        if !track.title_is_file_name() && !track.artist.is_empty() {
            let mut query = vec![("artist_name", track.artist.as_str()), ("track_name", track.title.as_str())];
            if !track.album.is_empty() {
                query.push(("album_name", track.album.as_str()));
            }
            if track.duration_secs > 0.0 {
                query.push(("duration", duration.as_str()));
            }
            if let Some(body) = net::get_text("https://lrclib.net/api/get", &query)? {
                if let Some(text) = lyrics_from_json(&serde_json::from_str(&body).unwrap_or_default()) {
                    return Ok(Some(text));
                }
            }
        }

        // Olmadıysa serbest arama: süresi uyan ilk sonuç.
        let free_text;
        let query: Vec<(&str, &str)> = if !track.title_is_file_name() && !track.artist.is_empty() {
            vec![("artist_name", track.artist.as_str()), ("track_name", track.title.as_str())]
        } else {
            match crate::metadata::search_query(track) {
                Some(q) => {
                    free_text = q;
                    vec![("q", free_text.as_str())]
                }
                None => return Ok(None),
            }
        };
        let Some(body) = net::get_text("https://lrclib.net/api/search", &query)? else { return Ok(None) };
        Ok(pick_search_result(&body, track.duration_secs))
    }

    /// Çevrimiçi arar ve ayrıştırılmış sözü döndürür.
    pub fn fetch_online(track: &Track) -> Result<Lyrics, String> {
        match Self::fetch_online_text(track)? {
            Some(text) => Ok(Lyrics::parse(&text, "lrclib.net")),
            None => Err(tr("No lyrics found for this track", "Bu parça için söz bulunamadı").into()),
        }
    }
}

/// Tek bir lrclib kaydından sözü alır; eşzamanlı olan tercih edilir.
fn lyrics_from_json(item: &serde_json::Value) -> Option<String> {
    let field = |name: &str| item.get(name).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
    field("syncedLyrics").or_else(|| field("plainLyrics")).map(str::to_string)
}

/// Arama sonuçlarından süresi parçayla uyuşan (±5 sn) ilk sözü seçer;
/// eşzamanlı sözü olan kayıtlar önceliklidir.
fn pick_search_result(body: &str, duration_secs: f64) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let fits = |item: &&serde_json::Value| {
        let found = item.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0);
        duration_secs <= 0.0 || found <= 0.0 || (found - duration_secs).abs() <= 5.0
    };
    let candidates: Vec<&serde_json::Value> = value.as_array()?.iter().filter(fits).collect();
    candidates
        .iter()
        .find(|item| item.get("syncedLyrics").and_then(|v| v.as_str()).is_some_and(|s| !s.trim().is_empty()))
        .and_then(|item| lyrics_from_json(item))
        .or_else(|| candidates.iter().find_map(|item| lyrics_from_json(item)))
}

/// `mm:ss`, `mm:ss.xx` ya da `mm:ss:xx` biçimindeki damgayı saniyeye çevirir.
fn parse_timestamp(tag: &str) -> Option<f64> {
    let (minutes, seconds) = tag.trim().split_once(':')?;
    if minutes.is_empty() || !minutes.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds = seconds.replace(':', ".");
    if !seconds.bytes().next()?.is_ascii_digit() {
        return None;
    }
    let seconds: f64 = seconds.parse().ok()?;
    Some(minutes.parse::<f64>().ok()? * 60.0 + seconds)
}

/// `ar:`, `ti:`, `length:` gibi LRC kimlik etiketleri.
fn is_metadata_tag(tag: &str) -> bool {
    match tag.split_once(':') {
        Some((key, _)) => !key.is_empty() && key.len() <= 8 && key.bytes().all(|b| b.is_ascii_alphabetic()),
        None => false,
    }
}

/// Gelişmiş LRC'deki kelime damgalarını (`<00:12.34>`) temizler.
fn strip_word_timestamps(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let Some(len) = rest[start..].find('>') else { break };
        out.push_str(&rest[..start]);
        if parse_timestamp(&rest[start + 1..start + len]).is_none() {
            out.push_str(&rest[start..=start + len]);
        }
        rest = &rest[start + len + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// UTF-8 (BOM'lu/BOM'suz) ve UTF-16 LE/BE dosyaları çözer.
fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |data: &[u8], le: bool| {
        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc() {
        let lrc = "\u{feff}[ar:Sanatçı]\n[ti:Şarkı]\n[00:12.50]İlk satır\n[00:05.00]Giriş\n[01:02]Son\n\n";
        let l = Lyrics::parse(lrc, "test");
        assert!(l.synced);
        let got: Vec<_> = l.lines.iter().map(|x| (x.time.unwrap(), x.text.as_str())).collect();
        assert_eq!(got, [(5.0, "Giriş"), (12.5, "İlk satır"), (62.0, "Son")]);
    }

    #[test]
    fn repeated_timestamps_offset_and_word_tags() {
        let lrc = "[offset:500]\n[00:10.00][00:30.00]Nakarat\n[00:20:50]<00:20.50>Kelime <00:21.00>kelime";
        let l = Lyrics::parse(lrc, "test");
        let got: Vec<_> = l.lines.iter().map(|x| (x.time.unwrap(), x.text.as_str())).collect();
        assert_eq!(got, [(9.5, "Nakarat"), (20.0, "Kelime kelime"), (29.5, "Nakarat")]);
    }

    #[test]
    fn plain_text_is_unsynced_and_keeps_brackets() {
        let l = Lyrics::parse("\n\n[Nakarat]\nBirinci\n\nİkinci <3\n\n", "test");
        assert!(!l.synced);
        let texts: Vec<_> = l.lines.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(texts, ["[Nakarat]", "Birinci", "", "İkinci <3"]);
        assert_eq!(l.current_index(100.0), None);
        assert!(Lyrics::parse("[ar:x]\n\n", "test").is_empty());
    }

    #[test]
    fn current_index_tracks_position() {
        let l = Lyrics::parse("[00:05.00]a\n[00:10.00]b\n[00:15.00]c", "test");
        assert_eq!(l.current_index(0.0), None);
        assert_eq!(l.current_index(5.0), Some(0));
        assert_eq!(l.current_index(12.3), Some(1));
        assert_eq!(l.current_index(999.0), Some(2));
    }

    #[test]
    fn timestamp_formats() {
        assert_eq!(parse_timestamp("01:02.5"), Some(62.5));
        assert_eq!(parse_timestamp("00:07"), Some(7.0));
        assert_eq!(parse_timestamp("ar:Someone"), None);
        assert_eq!(parse_timestamp("Nakarat"), None);
        assert_eq!(parse_timestamp("1:-5"), None);
    }

    #[test]
    fn decodes_utf16_and_reads_sidecar_file() {
        let dir = std::env::temp_dir().join(format!("oxitune-lyrics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "[00:01.00]Şarkı".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        std::fs::write(dir.join("parca.lrc"), bytes).unwrap();

        let found = Lyrics::find_local(&dir.join("parca.mp3"));
        let missing = Lyrics::find_local(&dir.join("baska.mp3"));
        std::fs::remove_dir_all(&dir).ok();

        let found = found.expect("yan dosya bulunmalı");
        assert_eq!(found.lines, [LyricLine { time: Some(1.0), text: "Şarkı".into() }]);
        assert!(missing.is_none());
    }

    #[test]
    fn lrclib_response_handling() {
        let json = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        let synced = json(r#"{"plainLyrics":"a\nb","syncedLyrics":"[00:01.00]a\n[00:02.00]b"}"#);
        assert!(Lyrics::parse(&lyrics_from_json(&synced).unwrap(), "t").synced);
        let plain = json(r#"{"plainLyrics":"a\nb","syncedLyrics":null}"#);
        assert_eq!(Lyrics::parse(&lyrics_from_json(&plain).unwrap(), "t").lines.len(), 2);
        let instrumental = json(r#"{"instrumental":true,"plainLyrics":null,"syncedLyrics":""}"#);
        assert_eq!(lyrics_from_json(&instrumental), None);
    }

    #[test]
    fn search_prefers_synced_lyrics_with_matching_duration() {
        let body = r#"[
            {"duration":300.0,"syncedLyrics":"[00:01.00]yanlış sürüm","plainLyrics":"x"},
            {"duration":201.0,"syncedLyrics":null,"plainLyrics":"düz"},
            {"duration":199.0,"syncedLyrics":"[00:01.00]doğru","plainLyrics":"y"}
        ]"#;
        assert_eq!(pick_search_result(body, 200.0).as_deref(), Some("[00:01.00]doğru"));
        assert_eq!(pick_search_result(body, 0.0).as_deref(), Some("[00:01.00]yanlış sürüm"));
        assert_eq!(pick_search_result(body, 60.0), None);
        assert_eq!(pick_search_result("[]", 200.0), None);
        assert_eq!(pick_search_result("bozuk", 200.0), None);
    }
}
