//! Vinyra eklentisi: yazılan şarkı listesini ya da YouTube / Spotify çalma
//! listesini YouTube'da bulup ses dosyası olarak indirir.
//!
//! [Vinyra](https://github.com/mondieuu/vinyra) uygulamasının indirme
//! çekirdeğinden uyarlandı. İndirmeyi `yt-dlp`, dönüştürmeyi `ffmpeg` yapar;
//! ikisi de Oxitune ile gelmez, bilgisayarda bulunur ya da kullanıcı isteyince
//! winget ile kurulur. Vinyra'dan farkları: yalnızca Oxitune'un çalabildiği ses
//! biçimleri iner ve klasörde duran bir dosyanın üzerine hiçbir zaman yazılmaz.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use oxitune_core::{open_source, tr, trf, ProcessorChain, Track};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::net;

/// Aynı anda inen şarkı sayısı.
const PARALLEL: usize = 2;
/// Geçici hatalarda (403, zaman aşımı) toplam deneme sayısı.
const ATTEMPTS: u64 = 3;
/// Bundan kısa bir "şarkı" bozuk ya da yanlış sayılır (saniye).
const MIN_SECS: f64 = 5.0;
/// Spotify'ın açık sayfasının bir listede gösterdiği en fazla şarkı.
const SPOTIFY_LIMIT: usize = 100;

const PROGRESS: &str = "OXI-PROG ";
const SAVED: &str = "OXI-FILE ";
const YT_DLP_EXE: &str = "yt-dlp.exe";

// ------------------------------------------------------------------ liste

/// İndirilebilen biçimler; hepsini Oxitune çalabilir.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    #[default]
    Mp3,
    M4a,
    Flac,
    Wav,
}

impl Format {
    pub const ALL: [Format; 4] = [Format::Mp3, Format::M4a, Format::Flac, Format::Wav];

    pub fn ext(self) -> &'static str {
        match self {
            Format::Mp3 => "mp3",
            Format::M4a => "m4a",
            Format::Flac => "flac",
            Format::Wav => "wav",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Mp3 => "MP3",
            Format::M4a => "M4A",
            Format::Flac => "FLAC",
            Format::Wav => "WAV",
        }
    }
}

/// Satır sonundaki uzantı: `Some(None)` Vinyra'nın bildiği ama Oxitune'un
/// çalamadığı bir biçim demektir (seçili biçime çevrilir).
fn known_ext(text: &str) -> Option<Option<Format>> {
    let text = text.to_ascii_lowercase();
    if let Some(format) = Format::ALL.into_iter().find(|f| f.ext() == text) {
        return Some(Some(format));
    }
    ["opus", "mp4", "mkv", "webm"].contains(&text.as_str()).then_some(None)
}

/// İndirilecek tek bir şarkı (ya da henüz açılmamış bir çalma listesi).
#[derive(Debug, Clone, PartialEq)]
struct Song {
    /// YouTube'da aranacak metin ya da bağlantı.
    query: String,
    format: Format,
    /// Dosya adı (uzantısız); tek video bağlantılarında başlık öğrenilince belli olur.
    file_name: Option<String>,
    /// Ekranda görünen ad.
    title: String,
    /// YouTube listesinden gelen şarkının kendi videosu; daha iyi bir kayıt
    /// bulunamazsa bu iner.
    source: Option<String>,
}

impl Song {
    fn same_as(&self, other: &Song) -> bool {
        let name = |s: &Song| s.file_name.as_ref().map(|n| n.to_lowercase());
        self.format == other.format
            && match (name(self), name(other)) {
                (Some(a), Some(b)) => a == b,
                _ => self.query == other.query,
            }
    }
}

fn is_link(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}

/// Listeyi satırlara ayırır; boş satırlar ve `#` ile başlayanlar atlanır.
fn parse_list(text: &str, format: Format) -> Vec<Song> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| parse_line(line, format))
        .collect()
}

/// Listede indirilecek satır var mı (ve kaç tane)?
pub fn count_lines(text: &str) -> usize {
    parse_list(text, Format::Mp3).len()
}

/// "tarkan kuzu kuzu", "Tarkan - Kuzu Kuzu.mp3", "bağlantı flac" biçimlerini çözer.
fn parse_line(line: &str, default: Format) -> Option<Song> {
    // Bağlantının kendi uzantısı (…/a.wav) adresin parçasıdır; biçim yalnızca boşlukla ayrılır.
    let link = is_link(line);
    let (query, format) = match line.rsplit_once(|c: char| c.is_whitespace() || (c == '.' && !link)) {
        Some((head, tail)) if !head.trim().is_empty() => match known_ext(tail) {
            Some(format) => (head.trim_end_matches([' ', '\t', '.', '-']).trim(), format.unwrap_or(default)),
            None => (line, default),
        },
        _ => (line, default),
    };
    if query.is_empty() {
        return None;
    }
    let file_name = if is_link(query) { None } else { Some(title_case(&clean_name(query))).filter(|s| !s.is_empty()) };
    Some(Song { query: query.to_string(), format, title: query.to_string(), file_name, source: None })
}

/// Windows'ta yasak karakterleri ve sondaki noktaları atar.
fn clean_name(text: &str) -> String {
    let clean: String =
        text.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { ' ' } else { c }).collect();
    let name: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(150).collect();
    let name = name.trim_end_matches(['.', ' ']).to_string();
    // CON, NUL, COM1… Windows'ta aygıt adlarıdır; dosya adı olamaz.
    let upper = name.to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str())
        || (upper.len() == 4 && (upper.starts_with("COM") || upper.starts_with("LPT")) && upper.ends_with(|c: char| c.is_ascii_digit()));
    if device {
        format!("{name}_")
    } else {
        name
    }
}

/// "tarkan kuzu kuzu" → "Tarkan Kuzu Kuzu" (Türkçe i/ı doğru).
fn title_case(text: &str) -> String {
    let word = |word: &str| {
        let mut chars = word.chars();
        let first: String = match chars.next() {
            None => return String::new(),
            Some('i') => "İ".into(),
            Some('ı') => "I".into(),
            Some(c) => c.to_uppercase().collect(),
        };
        first + chars.as_str()
    };
    text.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// YouTube / Spotify çalma listesi mi? `RD…` ile başlayan otomatik karışıklar
/// sonsuz olabildiği için liste sayılmaz; o bağlantıdaki tek şarkı iner.
fn is_playlist(text: &str) -> bool {
    if parse_spotify(text).is_some() {
        return true;
    }
    if !is_link(text) {
        return false;
    }
    if text.contains("/playlist?") {
        return true;
    }
    text.split_once("list=").is_some_and(|(_, rest)| {
        let id = rest.split(['&', '#']).next().unwrap_or("");
        !id.is_empty() && !id.starts_with("RD")
    })
}

/// `open.spotify.com/(intl-tr/)playlist|album|track/ID` ve `spotify:playlist:ID`.
fn parse_spotify(text: &str) -> Option<(&'static str, String)> {
    let path = match text.strip_prefix("spotify:") {
        Some(rest) => rest.replacen(':', "/", 1),
        None => {
            let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://"))?;
            rest.strip_prefix("open.spotify.com/")?.to_string()
        }
    };
    let mut parts = path.split('/').filter(|p| !p.is_empty() && !p.starts_with("intl-"));
    let kind = match parts.next()? {
        "playlist" => "playlist",
        "album" => "album",
        "track" => "track",
        _ => return None,
    };
    let id = parts.next()?.split(['?', '#']).next()?.to_string();
    (id.len() >= 10 && id.chars().all(|c| c.is_ascii_alphanumeric())).then_some((kind, id))
}

// ------------------------------------------------------------------ araçlar

/// İndirme için gereken programlar.
#[derive(Debug, Clone, PartialEq)]
pub struct Tools {
    yt_dlp: PathBuf,
    /// yt-dlp'nin sürümü, ör. "2026.12.12".
    pub version: String,
    /// `None`: ffmpeg PATH'te, yt-dlp kendisi bulur.
    ffmpeg: Option<PathBuf>,
}

/// Pencere açmadan çalışan komut.
fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.stdin(Stdio::null());
    command
}

fn runs(program: &Path, arg: &str) -> bool {
    command(program).arg(arg).output().is_ok_and(|o| o.status.success())
}

/// yt-dlp'nin sürümü; program yoksa ya da çalışmıyorsa `None`.
fn yt_dlp_version(program: &Path) -> Option<String> {
    let output = command(program).args(["--ignore-config", "--version"]).output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string()).filter(|v| !v.is_empty())
}

/// Programın aranacağı klasörler: Oxitune'un yanı, kurulu Vinyra, winget.
fn tool_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    dirs.extend(std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf())));
    let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else { return dirs };
    dirs.push(local.join("Programs").join("Vinyra"));
    let winget = local.join("Microsoft").join("WinGet");
    dirs.push(winget.join("Links"));
    for package in std::fs::read_dir(winget.join("Packages")).into_iter().flatten().flatten() {
        let name = package.file_name().to_string_lossy().into_owned();
        if name.starts_with("yt-dlp.yt-dlp") {
            dirs.push(package.path());
        } else if name.starts_with("Gyan.FFmpeg") {
            // Packages\Gyan.FFmpeg_…\ffmpeg-9.1-full_build\bin\ffmpeg.exe
            dirs.extend(std::fs::read_dir(package.path()).into_iter().flatten().flatten().map(|d| d.path().join("bin")));
        }
    }
    dirs
}

/// yt-dlp ve ffmpeg'i bulur; biri eksikse `None`. `own_dir`: Oxitune'un kendi
/// güncellediği yt-dlp kopyasının klasörü; varsa o kullanılır. Programları
/// çalıştırıp denediğinden arayüz iş parçacığından çağrılmaz.
pub fn find_tools(own_dir: &Path) -> Option<Tools> {
    let dirs = tool_dirs();
    // Çalışmayan (yarım kalmış, silinmiş) bir kopya ötekileri gölgelemesin.
    let copies = [own_dir.to_path_buf()].into_iter().chain(dirs.iter().cloned()).map(|dir| dir.join(YT_DLP_EXE));
    let (yt_dlp, version) = copies
        .filter(|path| path.is_file())
        .chain([PathBuf::from("yt-dlp")])
        .find_map(|path| yt_dlp_version(&path).map(|version| (path, version)))?;
    // yt-dlp, ffprobe'u ffmpeg'in yanında arar; ikisi bir arada olmalı.
    let ffmpeg = dirs.iter().find(|d| d.join("ffmpeg.exe").is_file() && d.join("ffprobe.exe").is_file());
    let ffmpeg = ffmpeg.map(|dir| dir.join("ffmpeg.exe"));
    if ffmpeg.is_none() && !(runs(Path::new("ffmpeg"), "-version") && runs(Path::new("ffprobe"), "-version")) {
        return None;
    }
    Some(Tools { yt_dlp, version, ffmpeg })
}

/// Kendi başına çalışan yt-dlp.exe; pip ya da scoop'un küçük başlatıcısıysa `None`.
fn standalone(program: &Path) -> Option<PathBuf> {
    /// Başlatıcılar birkaç yüz KB'tır, asıl program 10 MB'tan büyüktür.
    const MIN_BYTES: u64 = 5 * 1024 * 1024;
    let big = |path: &PathBuf| std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() >= MIN_BYTES);
    if program.components().count() > 1 {
        return Some(program.to_path_buf()).filter(big);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join(YT_DLP_EXE)).find(|p| p.is_file()).filter(big)
}

/// yt-dlp'yi son sürüme getirir ve kullanılacak araçları döndürür; zaten
/// güncelse `tools` olduğu gibi döner.
///
/// Vinyra'nın ya da winget'in dosyasına dokunulmaz: program `own_dir` içine
/// kopyalanır, kopya yt-dlp'nin kendi güncelleyicisiyle yenilenir (indirileni
/// sağlama toplamıyla o doğrular) ve ancak çalıştığı görülürse eskisinin yerine geçer.
pub fn update_yt_dlp(tools: &Tools, own_dir: &Path) -> Result<Tools, String> {
    let body = net::get_text("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest", &[])?.unwrap_or_default();
    let latest = serde_json::from_str::<Value>(&body).ok().and_then(|v| v["tag_name"].as_str().map(str::to_string));
    let latest = latest.ok_or(tr("The latest yt-dlp version could not be read", "yt-dlp'nin son sürümü öğrenilemedi"))?;
    if !crate::update::is_newer(&latest, &tools.version) {
        return Ok(tools.clone());
    }
    refresh_copy(tools, own_dir)
}

fn refresh_copy(tools: &Tools, own_dir: &Path) -> Result<Tools, String> {
    let source = standalone(&tools.yt_dlp).ok_or(tr(
        "This yt-dlp was installed by another package manager; update it there.",
        "Bu yt-dlp başka bir paket yöneticisiyle kurulmuş; oradan güncelle.",
    ))?;
    let write_error = |e: std::io::Error| trf!("Could not write the file: {e}", "Dosya yazılamadı: {e}");
    std::fs::create_dir_all(own_dir).map_err(write_error)?;
    let fresh = own_dir.join("yt-dlp.new.exe");
    let result = (|| {
        std::fs::copy(&source, &fresh).map_err(write_error)?;
        let output = command(&fresh).args(["--ignore-config", "--update"]).output().map_err(write_error)?;
        if !output.status.success() {
            return Err(error_line(&String::from_utf8_lossy(&output.stderr)));
        }
        let broken = tr("The updated yt-dlp does not run", "Güncellenen yt-dlp çalışmıyor");
        let version = yt_dlp_version(&fresh).ok_or(broken)?;
        let own = own_dir.join(YT_DLP_EXE);
        replace(&fresh, &own).map_err(write_error)?;
        Ok(Tools { yt_dlp: own, version, ffmpeg: tools.ffmpeg.clone() })
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&fresh);
    }
    result
}

/// Dosyayı yerine koyar; antivirüs yeni programı kısa süre kilitleyebildiğinden birkaç kez dener.
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(_) if tries < 10 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(300));
            }
            result => return result,
        }
    }
}

/// Eksik araçları Windows'un paket yöneticisi winget ile kurar. Yalnızca
/// kullanıcı isteyince çağrılır; `report` ilerleme yazılarını alır.
pub fn install_tools(own_dir: &Path, report: &dyn Fn(String)) -> Result<Tools, String> {
    if !runs(Path::new("winget"), "--version") {
        return Err(tr(
            "Windows' package manager (winget) was not found. Install “App Installer” from the Microsoft Store and try again.",
            "Windows'un paket yükleyicisi (winget) bulunamadı. Microsoft Store'dan “Uygulama Yükleyicisi”ni kurup yeniden dene.",
        )
        .into());
    }
    let packages = [("yt-dlp.yt-dlp", "yt-dlp"), ("Gyan.FFmpeg", "FFmpeg")];
    for (i, (id, name)) in packages.iter().enumerate() {
        let (step, count) = (i + 1, packages.len());
        report(trf!(
            "Installing {name} ({step}/{count})… This can take a few minutes.",
            "{name} kuruluyor ({step}/{count})… Birkaç dakika sürebilir."
        ));
        // Zaten kuruluysa winget hata kodu döndürür; sonuç araçlar aranarak anlaşılır.
        command("winget")
            .args(["install", "--id", id, "--exact", "--source", "winget"])
            .args(["--accept-source-agreements", "--accept-package-agreements", "--disable-interactivity"])
            .output()
            .map_err(|e| trf!("winget could not be started: {e}", "winget çalıştırılamadı: {e}"))?;
    }
    find_tools(own_dir).ok_or_else(|| {
        tr(
            "yt-dlp or FFmpeg could not be installed. Try again, or install the Vinyra app.",
            "yt-dlp ya da FFmpeg kurulamadı. Yeniden dene ya da Vinyra uygulamasını kur.",
        )
        .into()
    })
}

fn yt_dlp(tools: &Tools) -> Command {
    let mut command = command(&tools.yt_dlp);
    command
        .args(["--ignore-config", "--no-warnings", "--encoding", "utf-8"])
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1");
    command
}

/// yt-dlp'nin hata çıktısından kullanıcıya gösterilecek satır.
fn error_line(stderr: &str) -> String {
    let line = stderr.lines().rev().find(|l| l.contains("ERROR")).or_else(|| stderr.lines().last());
    match line.map(|l| l.trim().trim_start_matches("ERROR:").trim()).filter(|l| !l.is_empty()) {
        Some(line) => line.chars().take(220).collect(),
        None => tr("Unknown error", "Bilinmeyen hata").into(),
    }
}

// ------------------------------------------------------------------ çalma listeleri

/// Açılan çalma listesi: şarkılar ve varsa kullanıcıya gösterilecek not.
struct Opened {
    songs: Vec<Song>,
    note: Option<String>,
}

fn open_playlist(tools: &Tools, song: &Song) -> Result<Opened, String> {
    if let Some((kind, id)) = parse_spotify(&song.query) {
        return open_spotify(song.format, kind, &id);
    }
    let output = yt_dlp(tools)
        .args(["--flat-playlist", "--yes-playlist", "--print", "%(id)s|%(channel,uploader|)s|%(title)s", "--"])
        .arg(&song.query)
        .output()
        .map_err(|e| trf!("yt-dlp could not be started: {e}", "yt-dlp çalıştırılamadı: {e}"))?;
    let songs = parse_youtube_list(&String::from_utf8_lossy(&output.stdout), song.format);
    if songs.is_empty() {
        return Err(error_line(&String::from_utf8_lossy(&output.stderr)));
    }
    Ok(Opened { songs, note: None })
}

fn parse_youtube_list(text: &str, format: Format) -> Vec<Song> {
    let mut songs: Vec<Song> = Vec::new();
    for line in text.lines() {
        let mut parts = line.trim().splitn(3, '|');
        let (Some(id), Some(channel), Some(title)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let hidden = ["[Private video]", "[Deleted video]", "[Unavailable video]"].iter().any(|h| title.starts_with(h));
        if id.len() != 11 || hidden {
            continue;
        }
        let plain = strip_extras(title);
        let name = [clean_name(&plain), clean_name(title)].into_iter().find(|s| !s.is_empty());
        let song = Song {
            query: song_query(channel, title),
            format,
            file_name: name,
            title: title.to_string(),
            source: Some(format!("https://www.youtube.com/watch?v={id}")),
        };
        if !songs.iter().any(|s| s.source == song.source || s.same_as(&song)) {
            songs.push(song);
        }
    }
    songs
}

/// Şarkı adları Spotify'ın herkese açık gömülü oynatıcı sayfasından okunur
/// (hesap gerekmez); şarkıların kendisi YouTube'da aranır.
fn open_spotify(format: Format, kind: &str, id: &str) -> Result<Opened, String> {
    let page = net::get_page(&format!("https://open.spotify.com/embed/{kind}/{id}"))?;
    let unreadable = || {
        tr(
            "The Spotify list could not be read. It may be private, or the link may be wrong.",
            "Spotify listesi okunamadı. Liste gizli ya da bağlantı hatalı olabilir.",
        )
        .to_string()
    };
    let names = spotify_names(&spotify_entity(&page).ok_or_else(unreadable)?, kind);
    let full = kind == "playlist" && names.len() >= SPOTIFY_LIMIT;
    let mut songs: Vec<Song> = Vec::new();
    for (artists, title) in names {
        let first = artists.split(',').next().unwrap_or("").trim();
        let shown = if artists.is_empty() { title.clone() } else { format!("{artists} - {title}") };
        let song = Song {
            query: format!("{first} {title}").trim().to_string(),
            format,
            file_name: Some(clean_name(&shown)).filter(|s| !s.is_empty()),
            title: shown,
            source: None,
        };
        if !songs.iter().any(|s| s.same_as(&song)) {
            songs.push(song);
        }
    }
    if songs.is_empty() {
        return Err(unreadable());
    }
    let note = full.then(|| {
        tr(
            "Spotify only shows the first 100 songs of a playlist, so only those are downloaded.",
            "Spotify bir listenin yalnızca ilk 100 şarkısını gösteriyor; yalnızca onlar iner.",
        )
        .to_string()
    });
    Ok(Opened { songs, note })
}

fn spotify_entity(page: &str) -> Option<Value> {
    let start = r#"<script id="__NEXT_DATA__" type="application/json">"#;
    let from = page.find(start)? + start.len();
    let len = page[from..].find("</script>")?;
    let value: Value = serde_json::from_str(&page[from..from + len]).ok()?;
    let entity = value["props"]["pageProps"]["state"]["data"]["entity"].clone();
    entity.is_object().then_some(entity)
}

/// (sanatçılar, şarkı adı) çiftleri.
fn spotify_names(entity: &Value, kind: &str) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or_default().replace('\u{a0}', " ").trim().to_string();
    if kind == "track" {
        let title = [text(&entity["name"]), text(&entity["title"])].into_iter().find(|t| !t.is_empty());
        let artists: Vec<String> = entity["artists"].as_array().into_iter().flatten().map(|a| text(&a["name"])).collect();
        return title.map(|title| (artists.join(", "), title)).into_iter().collect();
    }
    let tracks = entity["trackList"].as_array().into_iter().flatten();
    tracks.map(|t| (text(&t["subtitle"]), text(&t["title"]))).filter(|(_, title)| !title.is_empty()).collect()
}

/// Video başlığından "(Official Video)" gibi ekleri atar.
fn strip_extras(title: &str) -> String {
    let mut plain = String::new();
    let mut depth = 0usize;
    for c in title.chars() {
        match c {
            '(' | '[' | '【' => depth += 1,
            ')' | ']' | '】' => depth = depth.saturating_sub(1),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain.split(['|', '｜']).next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Liste videosu için arama metni: "Sanatçı Şarkı".
fn song_query(channel: &str, title: &str) -> String {
    let plain = Some(strip_extras(title)).filter(|s| !s.is_empty()).unwrap_or_else(|| title.to_string());
    for dash in [" - ", " – "] {
        if plain.contains(dash) {
            return plain.replacen(dash, " ", 1);
        }
    }
    let channel = channel.trim_end_matches(" - Topic").trim_end_matches("VEVO").trim_end_matches("Official").trim();
    format!("{channel} {plain}").trim().to_string()
}

/// YouTube Music'te bulunan kayıt, listedeki videoyla aynı şarkı mı?
fn same_title(found: &str, video: &str) -> bool {
    let key = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let plain = strip_extras(video);
    let title = plain.split_once(" - ").or_else(|| plain.split_once(" – ")).map_or(plain.as_str(), |(_, t)| t);
    let (found, wanted) = (key(&strip_extras(found)), key(title));
    found.chars().count() >= 2 && !wanted.is_empty() && (wanted.starts_with(&found) || found.starts_with(&wanted))
}

// ------------------------------------------------------------------ doğru kaydı seçme

#[derive(Debug, Clone, PartialEq)]
struct Candidate {
    id: String,
    title: String,
    /// "E" (explicit) işaretli mi?
    explicit: bool,
}

/// İndirilecek videonun adresi. Şarkı önce YouTube Music'te aranır (klip yerine
/// albüm kaydı iner, etiketler daha doğru olur), bulunamazsa YouTube'da.
fn resolve(tools: &Tools, song: &Song, uncensored: bool, temp: &Path) -> String {
    let music = |id: &str| format!("https://music.youtube.com/watch?v={id}");
    if let Some(source) = &song.source {
        let better = uncensored.then(|| search_music(tools, &song.query, temp)).flatten();
        return match better.filter(|c| same_title(&c.title, &song.title)) {
            Some(found) => music(&found.id),
            None => source.clone(),
        };
    }
    if is_link(&song.query) {
        return song.query.clone();
    }
    let first = format!("ytsearch1:{}", song.query);
    if !uncensored {
        return first;
    }
    if let Some(found) = search_music(tools, &song.query, temp) {
        return music(&found.id);
    }
    match search_youtube(tools, &song.query) {
        Some(id) => format!("https://www.youtube.com/watch?v={id}"),
        None => first,
    }
}

/// YouTube Music "şarkılar" araması. "E" işareti yalnızca ham yanıtta
/// olduğundan yt-dlp'nin klasöre yazdığı yanıt okunur.
fn search_music(tools: &Tools, query: &str, temp: &Path) -> Option<Candidate> {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let dir = temp.join(format!("search-{}", COUNTER.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).ok()?;
    let url = format!("https://music.youtube.com/search?q={}#songs", percent_encode(query));
    let _ = yt_dlp(tools)
        .current_dir(&dir)
        .args(["--flat-playlist", "--playlist-end", "5", "--write-pages", "--print", "id", "--"])
        .arg(url)
        .output();
    let mut found = Vec::new();
    for file in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if !file.file_name().to_string_lossy().contains("youtubei") {
            continue;
        }
        if let Some(value) = std::fs::read(file.path()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            collect_candidates(&value, &mut found);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    pick_music(&found)
}

fn collect_candidates(value: &Value, out: &mut Vec<Candidate>) {
    match value {
        Value::Object(map) => {
            let Some(row) = map.get("musicResponsiveListItemRenderer") else {
                return map.values().for_each(|v| collect_candidates(v, out));
            };
            let id = row["playlistItemData"]["videoId"].as_str().map(String::from).or_else(|| first_video_id(row));
            let title = row["flexColumns"][0]["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"][0]["text"].as_str();
            if let Some(id) = id.filter(|id| !out.iter().any(|c| c.id == *id)) {
                let explicit = row.to_string().contains("MUSIC_EXPLICIT_BADGE");
                out.push(Candidate { id, title: title.unwrap_or_default().to_string(), explicit });
            }
        }
        Value::Array(list) => list.iter().for_each(|v| collect_candidates(v, out)),
        _ => {}
    }
}

fn first_video_id(value: &Value) -> Option<String> {
    match value {
        Value::Object(map) => {
            map.get("videoId").and_then(Value::as_str).map(String::from).or_else(|| map.values().find_map(first_video_id))
        }
        Value::Array(list) => list.iter().find_map(first_video_id),
        _ => None,
    }
}

/// İlk sonuç en alakalı olandır; aynı adlı "E" işaretli bir sürüm varsa o seçilir.
fn pick_music(found: &[Candidate]) -> Option<Candidate> {
    let first = found.first()?;
    let plain = |s: &str| s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
    let same = found.iter().take(5).filter(|c| plain(&c.title) == plain(&first.title));
    same.into_iter().find(|c| c.explicit).or(Some(first)).cloned()
}

fn search_youtube(tools: &Tools, query: &str) -> Option<String> {
    let output = yt_dlp(tools)
        .args(["--flat-playlist", "--print", "%(id)s|%(title)s", "--"])
        .arg(format!("ytsearch6:{query}"))
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let found: Vec<(&str, &str)> = text.lines().filter_map(|l| l.trim().split_once('|')).filter(|(id, _)| !id.is_empty()).collect();
    pick_youtube(&found).map(str::to_string)
}

fn pick_youtube<'a>(found: &[(&'a str, &str)]) -> Option<&'a str> {
    let best = found.iter().enumerate().max_by_key(|(i, (_, title))| (title_score(title, *i), std::cmp::Reverse(*i)));
    best.map(|(_, (id, _))| *id)
}

/// Sansürlü işaretli başlıklar çok düşer, sansürsüz işaretliler öne çıkar.
fn title_score(title: &str, rank: usize) -> i32 {
    const OPEN: [&str; 6] = ["explicit", "dirty", "uncensored", "sansürsüz", "sansursuz", "unedited"];
    // "Clean Bandit" gibi adlar elenmesin diye "clean" yalnızca etiket olarak aranır.
    const CENSORED: [&str; 14] = [
        "sansürlü", "sansurlu", "censored", "(clean", "[clean", "clean version", "clean edit", "- clean", "radio edit",
        "radio version", "(edited", "[edited", "edited version", "kidz bop",
    ];
    let title = title.to_lowercase();
    let mut score = -(rank as i32) * 2;
    if OPEN.iter().any(|w| title.contains(w)) {
        score += 5;
    } else if CENSORED.iter().any(|w| title.contains(w)) {
        score -= 40;
    }
    // Söz videosu kanalları çoğunlukla sansürlü yükler.
    if title.contains("lyric") || title.contains("sözleri") {
        score -= 3;
    }
    if title.contains("official audio") || title.contains("(audio)") {
        score += 1;
    }
    score
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

// ------------------------------------------------------------------ indirme

#[derive(Debug, Clone)]
pub struct Options {
    /// Şarkıların kaydedileceği klasör.
    pub folder: PathBuf,
    /// Yarım dosyaların durduğu klasör; her çalıştırmanın başında boşaltılır.
    pub temp: PathBuf,
    pub format: Format,
    /// Sansürsüz (explicit) sürümü ara; kapalıysa ilk YouTube sonucu iner.
    pub uncensored: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Waiting,
    Searching,
    /// İnen oran, 0–1.
    Downloading(f32),
    Converting,
    Done(Box<Track>),
    /// Dosya klasörde zaten vardı; dokunulmadı.
    Exists,
    Failed(String),
    Cancelled,
}

impl Status {
    /// Bu şarkının işi bitti mi (iyi ya da kötü)?
    pub fn settled(&self) -> bool {
        matches!(self, Status::Done(_) | Status::Exists | Status::Failed(_) | Status::Cancelled)
    }
}

/// Listedeki bir şarkı; `line` yeniden denemek için listeye geri yazılabilir.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub title: String,
    pub line: String,
    pub status: Status,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Bir çalma listesinin şarkıları öğreniliyor.
    Opening(String),
    /// Bütün şarkılar belli oldu.
    Songs { rows: Vec<Row>, notes: Vec<String> },
    Status(usize, Status),
}

/// Listeyi baştan sona indirir ve bitince döner. `stop` açılırsa inmekte olan
/// şarkılar tamamlanır, yenisine başlanmaz.
pub fn run(tools: &Tools, options: &Options, text: &str, stop: &AtomicBool, report: &(dyn Fn(Event) + Sync)) -> Result<(), String> {
    let folder_error = |e: std::io::Error| trf!("Could not create the folder: {e}", "Klasör oluşturulamadı: {e}");
    std::fs::create_dir_all(&options.folder).map_err(folder_error)?;
    let _ = std::fs::remove_dir_all(&options.temp);
    std::fs::create_dir_all(&options.temp).map_err(folder_error)?;

    let (songs, notes) = open_all(tools, parse_list(text, options.format), stop, report);
    let rows = songs.iter().map(|(song, error)| Row {
        title: song.title.clone(),
        line: format!("{} {}", song.source.as_ref().unwrap_or(&song.query), song.format.ext()),
        status: error.clone().map_or(Status::Waiting, Status::Failed),
    });
    report(Event::Songs { rows: rows.collect(), notes });

    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..PARALLEL.min(songs.len()) {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::SeqCst);
                let Some((song, error)) = songs.get(index) else { break };
                if error.is_some() {
                    continue;
                }
                let status = if stop.load(Ordering::SeqCst) {
                    Status::Cancelled
                } else {
                    download(tools, options, song, &|status| report(Event::Status(index, status)))
                };
                report(Event::Status(index, status));
            });
        }
    });
    let _ = std::fs::remove_dir_all(&options.temp);
    Ok(())
}

/// Çalma listesi satırlarını şarkılarına açar. Açılamayan satır, hatasıyla
/// birlikte listede kalır.
fn open_all(
    tools: &Tools,
    lines: Vec<Song>,
    stop: &AtomicBool,
    report: &(dyn Fn(Event) + Sync),
) -> (Vec<(Song, Option<String>)>, Vec<String>) {
    let mut songs: Vec<(Song, Option<String>)> = Vec::new();
    let mut notes = Vec::new();
    let add = |songs: &mut Vec<(Song, Option<String>)>, song: Song| {
        if !songs.iter().any(|(s, _)| s.same_as(&song)) {
            songs.push((song, None));
        }
    };
    for line in lines {
        if !is_playlist(&line.query) || stop.load(Ordering::SeqCst) {
            add(&mut songs, line);
            continue;
        }
        report(Event::Opening(line.query.clone()));
        match open_playlist(tools, &line) {
            Ok(opened) => {
                notes.extend(opened.note);
                opened.songs.into_iter().for_each(|song| add(&mut songs, song));
            }
            Err(e) => songs.push((line, Some(e))),
        }
    }
    (songs, notes)
}

fn download(tools: &Tools, options: &Options, song: &Song, report: &(dyn Fn(Status) + Sync)) -> Status {
    report(Status::Searching);
    // Tek video bağlantısında dosya adı videonun başlığından gelir.
    let name = match &song.file_name {
        Some(name) => name.clone(),
        None => match video_title(tools, &song.query) {
            Ok(title) => title,
            Err(e) => return Status::Failed(e),
        },
    };
    let target = options.folder.join(format!("{name}.{}", song.format.ext()));
    if target.exists() {
        return Status::Exists;
    }
    let url = resolve(tools, song, options.uncensored, &options.temp);
    let mut attempt = 1;
    let saved = loop {
        match fetch(tools, options, song.format, &name, &url, report) {
            Ok(path) => break path,
            Err(e) if attempt < ATTEMPTS && is_temporary(&e) => {
                std::thread::sleep(Duration::from_secs(3 * attempt));
                attempt += 1;
            }
            Err(e) => return Status::Failed(e),
        }
    };
    let track = Track::from_path(&saved);
    let playable = track.duration_secs >= MIN_SECS && open_source(&saved, ProcessorChain::new()).is_ok();
    if !playable {
        // Dosya az önce burada oluştu; kullanıcının bir dosyası değildir.
        let _ = std::fs::remove_file(&saved);
        return Status::Failed(tr("The downloaded file is broken or too short.", "İnen dosya bozuk ya da çok kısa.").into());
    }
    Status::Done(Box::new(track))
}

fn is_temporary(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    ["http error 403", "http error 5", "timed out", "connection", "incomplete", "temporarily"].iter().any(|k| error.contains(k))
}

fn video_title(tools: &Tools, url: &str) -> Result<String, String> {
    let output = yt_dlp(tools)
        .args(["--no-playlist", "--print", "%(title)s", "--"])
        .arg(url)
        .output()
        .map_err(|e| trf!("yt-dlp could not be started: {e}", "yt-dlp çalıştırılamadı: {e}"))?;
    let title = clean_name(String::from_utf8_lossy(&output.stdout).lines().last().unwrap_or_default());
    if title.is_empty() {
        return Err(error_line(&String::from_utf8_lossy(&output.stderr)));
    }
    Ok(title)
}

/// Tek bir indirme denemesi; oluşan dosyanın yolunu döndürür.
fn fetch(tools: &Tools, options: &Options, format: Format, name: &str, url: &str, report: &(dyn Fn(Status) + Sync)) -> Result<PathBuf, String> {
    let mut child = yt_dlp(tools)
        .args(download_args(tools, options, format, name))
        .arg("--")
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| trf!("yt-dlp could not be started: {e}", "yt-dlp çalıştırılamadı: {e}"))?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    // İki akış aynı anda okunur; biri dolup ötekini kilitlemesin.
    let (lines, errors) = std::thread::scope(|scope| {
        let errors = scope.spawn(|| stderr.map(|s| read_lines(s, &|_| {})).unwrap_or_default());
        let lines = stdout.map(|s| {
            read_lines(s, &|percent| {
                report(if percent >= 100.0 { Status::Converting } else { Status::Downloading(percent / 100.0) })
            })
        });
        (lines.unwrap_or_default(), errors.join().unwrap_or_default())
    });
    let _ = child.wait();
    // Kapak gibi bir son işlem hata verse de ses dosyası yerindeyse indirme başarılıdır.
    let printed = lines.iter().rev().find_map(|l| l.strip_prefix(SAVED)).map(PathBuf::from);
    let expected = options.folder.join(format!("{name}.{}", format.ext()));
    printed.into_iter().chain([expected]).find(|path| path.is_file()).ok_or_else(|| error_line(&errors.join("\n")))
}

/// İlerleme satırlarını bildirir, ötekileri (boş olmayanları) döndürür.
fn read_lines(stream: impl Read, progress: &dyn Fn(f32)) -> Vec<String> {
    let mut lines = Vec::new();
    let mut reader = BufReader::new(stream);
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        if !matches!(reader.read_until(b'\n', &mut buffer), Ok(n) if n > 0) {
            return lines;
        }
        for part in String::from_utf8_lossy(&buffer).split('\r').map(str::trim).filter(|p| !p.is_empty()) {
            match part.strip_prefix(PROGRESS) {
                Some(value) => {
                    if let Ok(percent) = value.trim().trim_end_matches('%').trim().parse::<f32>() {
                        progress(percent.clamp(0.0, 100.0));
                    }
                }
                None => lines.push(part.to_string()),
            }
        }
    }
}

fn download_args(tools: &Tools, options: &Options, format: Format, name: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let mut add = |list: &[&str]| args.extend(list.iter().map(|s| s.to_string()));
    add(&["--no-playlist", "--retries", "5", "--no-simulate", "--ignore-errors", "--no-overwrites", "--no-post-overwrites"]);
    // Yarım dosyalar geçici klasörde durur; kitaplık klasörüne yalnızca biten şarkı girer.
    add(&["-P", &format!("home:{}", options.folder.display()), "-P", &format!("temp:{}", options.temp.display())]);
    // yt-dlp şablonunda % özel karakterdir.
    add(&["-o", &format!("{}.%(ext)s", name.replace('%', "%%"))]);
    add(&["--print", &format!("after_move:{SAVED}%(filepath)s")]);
    add(&["--newline", "--progress", "--progress-template", &format!("download:{PROGRESS}%(progress._percent_str)s")]);
    if let Some(ffmpeg) = &tools.ffmpeg {
        add(&["--ffmpeg-location", &ffmpeg.to_string_lossy()]);
    }
    add(&["-f", "bestaudio/best", "-x", "--audio-format", format.ext(), "--audio-quality", "0"]);
    if format != Format::Wav {
        // Kare albüm kapağı: video resmi ortadan kırpılır. PNG'ye çevrilir, çünkü
        // resim zaten JPG ise yt-dlp dönüştürmeyi (ve kırpmayı) atlar.
        add(&["--embed-thumbnail", "--convert-thumbnails", "png"]);
        add(&["--ppa", r#"ThumbnailsConvertor+ffmpeg_o:-vf crop="'min(iw,ih)':'min(iw,ih)'""#]);
    }
    add(&["--embed-metadata"]);
    // Sıra önemli: sonraki kural eşleşirse öncekini ezer, eşleşmezse dokunmaz.
    for rule in [
        // Varsayılan: şarkı adı = video başlığı, sanatçı = kanal adı.
        "%(title)s:%(meta_title)s",
        "%(uploader|)s:^(?P<meta_artist>.+)$",
        // Başlık "Sanatçı - Şarkı" biçimindeyse ikiye bölünür.
        r"%(title)s:^(?P<meta_artist>.+?)\s+[-–—|]\s+(?P<meta_title>.+)$",
        // YouTube Music bilgisi varsa en doğrusu odur.
        "%(artist|)s:^(?P<meta_artist>.+)$",
        "%(track|)s:^(?P<meta_title>.+)$",
        "%(album|)s:^(?P<meta_album>.+)$",
    ] {
        add(&["--parse-metadata", rule]);
    }
    // "(Official Video)", "[Lyrics]", "VEVO", "- Topic" gibi ekler atılır.
    let extras = r"(?i)\s*[\(\[][^\)\]]*(official|video|audio|lyric|klip|clip|hd|4k|remaster|visualizer|music)[^\)\]]*[\)\]]";
    add(&["--replace-in-metadata", "meta_title", extras, ""]);
    add(&["--replace-in-metadata", "meta_artist", r"(?i)(\s*-\s*topic|vevo|\s+official)$", ""]);
    // Uzun video açıklaması yerine kaynağın adresi yazılır.
    add(&["--parse-metadata", "%(webpage_url)s:%(meta_comment)s", "--parse-metadata", "%(webpage_url)s:%(meta_description)s"]);
    // YouTube'un kategorisi ("Music") müzik türü değildir; tür boş kalır ki gerçeği bulunabilsin.
    add(&["--parse-metadata", ":(?P<meta_genre>)"]);
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Song {
        parse_line(text, Format::Mp3).unwrap()
    }

    #[test]
    fn lines_are_parsed_like_vinyra() {
        let song = line("tarkan kuzu kuzu flac");
        assert_eq!((song.query.as_str(), song.format), ("tarkan kuzu kuzu", Format::Flac));
        assert_eq!(song.file_name.as_deref(), Some("Tarkan Kuzu Kuzu"));
        let song = line("Tarkan - Kuzu Kuzu.MP3");
        assert_eq!((song.query.as_str(), song.format), ("Tarkan - Kuzu Kuzu", Format::Mp3));
        assert_eq!(line("ibrahim tatlıses ayağında kundura").file_name.as_deref(), Some("İbrahim Tatlıses Ayağında Kundura"));
        // Oxitune'un çalamadığı biçimler seçili biçime çevrilir.
        let song = line("barış manço dağlar dağlar mp4");
        assert_eq!((song.query.as_str(), song.format), ("barış manço dağlar dağlar", Format::Mp3));
        let song = line("https://www.youtube.com/watch?v=abc m4a");
        assert_eq!((song.query.as_str(), song.format, song.file_name), ("https://www.youtube.com/watch?v=abc", Format::M4a, None));
        let song = line("https://example.com/a.wav");
        assert_eq!((song.query.as_str(), song.format), ("https://example.com/a.wav", Format::Mp3));
        assert_eq!(line("mp3").query, "mp3");
        assert_eq!(count_lines("\u{feff}# not\n\n  bir şarkı \nöteki mp3\n"), 2);
    }

    #[test]
    fn file_names_are_safe_on_windows() {
        assert_eq!(clean_name("AC/DC - T.N.T."), "AC DC - T.N.T");
        assert_eq!(clean_name("..\\..\\gizli?"), ".. .. gizli");
        assert_eq!(clean_name("..."), "");
        assert_eq!((clean_name("nul").as_str(), clean_name("COM1").as_str(), clean_name("Comet").as_str()), ("nul_", "COM1_", "Comet"));
        assert_eq!(clean_name(&"a".repeat(400)).len(), 150);
    }

    #[test]
    fn playlists_are_recognised() {
        for link in [
            "https://www.youtube.com/playlist?list=PL123",
            "https://www.youtube.com/watch?v=abcdefghijk&list=PL123&index=2",
            "https://open.spotify.com/intl-tr/album/2cWBwpqMsDJC1ZUwz813lo?si=x",
            "spotify:track:7lQ8MOhq6IN2w8EYcFNSUk",
        ] {
            assert!(is_playlist(link), "{link}");
        }
        for link in [
            // Otomatik karışık liste sayılmaz.
            "https://www.youtube.com/watch?v=abcdefghijk&list=RDabcdefghijk",
            "https://www.youtube.com/watch?v=abcdefghijk",
            "https://open.spotify.com/artist/7lQ8MOhq6IN2w8EYcFNSUk",
            "tarkan list= kuzu",
        ] {
            assert!(!is_playlist(link), "{link}");
        }
    }

    #[test]
    fn youtube_lists_become_songs() {
        let text = "aaaaaaaaaaa|EminemVEVO|Eminem - Without Me (Official Music Video)\n\
                    bbbbbbbbbbb|x|[Private video]\n\
                    ccccccccccc|Barış Manço - Topic|Dönence\n\
                    aaaaaaaaaaa|EminemVEVO|Eminem - Without Me (Official Music Video)\nbozuk satır\n";
        let songs = parse_youtube_list(text, Format::Mp3);
        assert_eq!(songs.len(), 2);
        assert_eq!((songs[0].query.as_str(), songs[0].file_name.as_deref()), ("Eminem Without Me", Some("Eminem - Without Me")));
        assert_eq!(songs[0].source.as_deref(), Some("https://www.youtube.com/watch?v=aaaaaaaaaaa"));
        assert_eq!(songs[1].query, "Barış Manço Dönence");
        assert!(same_title("Without Me", "Eminem - Without Me (Official Music Video)"));
        assert!(!same_title("Kuzu Kuzu", "Tarkan - Şımarık"));
    }

    #[test]
    fn spotify_pages_are_read() {
        let page = r#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"data":{"entity":
            {"name":"Liste","trackList":[{"title":"Afterglow","subtitle":"Aurora Vale,\u00a0Kestrel"},{"title":""}]}}}}}}</script>"#;
        let entity = spotify_entity(page).unwrap();
        assert_eq!(spotify_names(&entity, "playlist"), [("Aurora Vale, Kestrel".to_string(), "Afterglow".to_string())]);
        let track = serde_json::json!({ "name": "Afterglow", "artists": [{ "name": "Aurora Vale" }, { "name": "Kestrel" }] });
        assert_eq!(spotify_names(&track, "track"), [("Aurora Vale, Kestrel".to_string(), "Afterglow".to_string())]);
        assert!(spotify_entity("<html></html>").is_none());
    }

    #[test]
    fn the_uncensored_version_is_preferred() {
        let c = |id: &str, title: &str, explicit| Candidate { id: id.into(), title: title.into(), explicit };
        let found = [c("temiz", "WAP", false), c("acik", "WAP", true), c("x", "Wop", true)];
        assert_eq!(pick_music(&found).unwrap().id, "acik");
        // İşaretli sürüm başka bir şarkıysa ilk sonuç korunur.
        assert_eq!(pick_music(&[c("ilk", "Geceler", false), c("baska", "Kedi", true)]).unwrap().id, "ilk");
        assert!(pick_music(&[]).is_none());

        assert_eq!(pick_youtube(&[("klip", "Geceler (Sansürlü)"), ("asil", "Ezhel - Geceler")]), Some("asil"));
        assert_eq!(pick_youtube(&[("cb", "Clean Bandit - Rather Be"), ("l", "Clean Bandit - Rather Be (Lyrics)")]), Some("cb"));
        assert_eq!(percent_encode("ezhel geçe"), "ezhel%20ge%C3%A7e");
    }

    #[test]
    fn progress_lines_are_separated_from_the_rest() {
        let seen = std::cell::RefCell::new(Vec::new());
        let text = "OXI-PROG   12.5%\r\nOXI-PROG 100.0%\nOXI-FILE C:\\Müzik\\a.mp3\n\n";
        let lines = read_lines(text.as_bytes(), &|p| seen.borrow_mut().push(p));
        assert_eq!(seen.into_inner(), [12.5, 100.0]);
        assert_eq!(lines, ["OXI-FILE C:\\Müzik\\a.mp3"]);
        assert_eq!(error_line("x\nERROR: [youtube] Video unavailable\n"), "[youtube] Video unavailable");
    }

    /// Yerel bir sunucudan gerçek yt-dlp ve ffmpeg ile indirir (internet gerekmez).
    #[test]
    #[ignore = "yt-dlp ve ffmpeg gerekir"]
    fn downloads_and_converts_with_the_real_tools() {
        use std::io::Write;
        let tools = find_tools(Path::new("yok")).expect("yt-dlp ve ffmpeg bulunamadı");
        // 8 saniyelik 8 kHz mono 16 bit sessiz olmayan WAV.
        let samples: Vec<u8> = (0..64_000).flat_map(|i| (((i as f32 * 0.3).sin() * 8000.0) as i16).to_le_bytes()).collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + samples.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(8000u32.to_le_bytes());
        wav.extend(16_000u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend((samples.len() as u32).to_le_bytes());
        wav.extend(samples);
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/Aurora%20Vale%20-%20Afterglow.wav", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut stream in server.incoming().flatten() {
                let mut request = [0u8; 4096];
                let read = stream.read(&mut request).unwrap_or(0);
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: audio/x-wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", wav.len());
                let _ = stream.write_all(head.as_bytes());
                if !request[..read].starts_with(b"HEAD") {
                    let _ = stream.write_all(&wav);
                }
            }
        });

        let dir = std::env::temp_dir().join(format!("oxitune-vinyra-gerçek-{}", std::process::id()));
        for format in Format::ALL {
            let options = Options { folder: dir.join("Müzik"), temp: dir.join("tmp"), format, uncensored: true };
            let events = std::sync::Mutex::new(Vec::new());
            run(&tools, &options, &url, &AtomicBool::new(false), &|e| events.lock().unwrap().push(e)).unwrap();
            let events = events.into_inner().unwrap();
            let Some(Event::Status(0, Status::Done(track))) = events.last() else { panic!("{format:?}: {events:?}") };
            assert_eq!(track.path, options.folder.join(format!("Aurora Vale - Afterglow.{}", format.ext())));
            assert!((track.duration_secs - 8.0).abs() < 0.3, "{format:?}: {}", track.duration_secs);
            assert_eq!((track.artist.as_str(), track.title.as_str()), ("Aurora Vale", "Afterglow"), "{format:?}");
            assert_eq!(track.genre, "", "{format:?}");
            assert!(!options.temp.exists(), "geçici klasör silinmeli");
        }
        let files = std::fs::read_dir(dir.join("Müzik")).unwrap().count();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(files, Format::ALL.len(), "klasörde yalnızca biten şarkılar olmalı");
    }

    /// YouTube Music'te arar ve Spotify sayfasını okur; hiçbir şey indirmez.
    #[test]
    #[ignore = "internet ve yt-dlp gerekir"]
    fn finds_songs_online() {
        let tools = find_tools(Path::new("yok")).expect("yt-dlp ve ffmpeg bulunamadı");
        let temp = std::env::temp_dir().join(format!("oxitune-vinyra-arama-{}", std::process::id()));
        let found = resolve(&tools, &line("kevin macleod carefree"), true, &temp);
        std::fs::remove_dir_all(&temp).ok();
        assert!(found.starts_with("https://music.youtube.com/watch?v="), "{found}");
        assert!(video_title(&tools, &found).unwrap().contains("Carefree"));
        let opened = open_playlist(&tools, &line("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M")).unwrap();
        assert!(opened.songs.len() > 10 && opened.songs.iter().all(|s| !s.query.is_empty() && s.file_name.is_some()));
    }

    #[test]
    fn launchers_of_other_package_managers_are_not_copied() {
        let dir = std::env::temp_dir().join(format!("oxitune-ytdlp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (small, big) = (dir.join("kucuk.exe"), dir.join("buyuk.exe"));
        std::fs::write(&small, b"MZ").unwrap();
        std::fs::File::create(&big).unwrap().set_len(6 * 1024 * 1024).unwrap();
        assert_eq!((standalone(&small), standalone(&big)), (None, Some(big.clone())));
        // Çalışmayan bir kopya ne kullanılır ne de geride dosya bırakır.
        assert_eq!(yt_dlp_version(&big), None);
        let own = dir.join("tools");
        let tools = |yt_dlp: &PathBuf| Tools { yt_dlp: yt_dlp.clone(), version: "2020.01.01".into(), ffmpeg: None };
        assert!(refresh_copy(&tools(&small), &own).is_err());
        assert!(refresh_copy(&tools(&big), &own).is_err());
        let left = std::fs::read_dir(&own).unwrap().count();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(left, 0);
    }

    /// Eski bir yt-dlp kopyasını gerçekten günceller (GitHub'dan ~50 MB indirir).
    #[test]
    #[ignore = "internet ve yt-dlp gerekir"]
    fn an_old_yt_dlp_is_updated_without_touching_the_original() {
        let dir = std::env::temp_dir().join(format!("oxitune-ytdlp-eski-{}", std::process::id()));
        let own = dir.join("tools");
        std::fs::create_dir_all(&dir).unwrap();
        let found = find_tools(&own).expect("yt-dlp ve ffmpeg bulunamadı");
        // Zaten güncel olan sürüm kopyalanmaz.
        assert_eq!(update_yt_dlp(&Tools { version: "9999.01.01".into(), ..found.clone() }, &own).unwrap().yt_dlp, found.yt_dlp);
        assert!(!own.exists());

        let body = net::get_text("https://api.github.com/repos/yt-dlp/yt-dlp/releases", &[("per_page", "2")]).unwrap().unwrap();
        let previous = serde_json::from_str::<Value>(&body).unwrap()[1]["tag_name"].as_str().unwrap().to_string();
        let old = dir.join("eski.exe");
        std::fs::copy(&found.yt_dlp, &old).unwrap();
        assert!(command(&old).args(["--ignore-config", "--update-to", &format!("stable@{previous}")]).output().unwrap().status.success());
        let old_tools = Tools { yt_dlp: old.clone(), version: yt_dlp_version(&old).unwrap(), ffmpeg: found.ffmpeg.clone() };
        assert_eq!(old_tools.version, previous);

        let updated = update_yt_dlp(&old_tools, &own).unwrap();
        assert!(crate::update::is_newer(&updated.version, &previous), "{} → {}", previous, updated.version);
        assert_eq!(updated.yt_dlp, own.join(YT_DLP_EXE));
        assert_eq!(yt_dlp_version(&old).as_deref(), Some(previous.as_str()), "özgün dosya değişmemeli");
        // Bundan sonra Oxitune'un kendi kopyası bulunur ve o da güncellenebilir.
        assert_eq!(find_tools(&own), Some(updated.clone()));
        assert_eq!(update_yt_dlp(&updated, &own), Ok(updated));
        assert!(!own.join("yt-dlp.new.exe").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_youtube_category_is_not_written_as_a_genre() {
        let tools = Tools { yt_dlp: "yok".into(), version: String::new(), ffmpeg: None };
        let options = Options { folder: "a".into(), temp: "b".into(), format: Format::Mp3, uncensored: true };
        let args = download_args(&tools, &options, Format::Mp3, "x");
        assert!(args.windows(2).any(|a| a[0] == "--parse-metadata" && a[1] == ":(?P<meta_genre>)"));
    }

    #[test]
    fn existing_files_are_never_downloaded_again() {
        let dir = std::env::temp_dir().join(format!("oxitune-vinyra-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Benim Şarkım.mp3"), b"kullanicinin dosyasi").unwrap();
        // Araç yolu geçersiz: dosya varsa hiçbir program çalıştırılmamalı.
        let tools = Tools { yt_dlp: dir.join("yok.exe"), version: String::new(), ffmpeg: None };
        let options = Options { folder: dir.clone(), temp: dir.join("tmp"), format: Format::Mp3, uncensored: true };
        let events = std::sync::Mutex::new(Vec::new());
        let result = run(&tools, &options, "benim şarkım\nbenim şarkım mp3", &AtomicBool::new(false), &|e| events.lock().unwrap().push(e));
        let content = std::fs::read(dir.join("Benim Şarkım.mp3")).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(result, Ok(()));
        assert_eq!(content, b"kullanicinin dosyasi");
        let events = events.into_inner().unwrap();
        assert!(matches!(&events[0], Event::Songs { rows, .. } if rows.len() == 1 && rows[0].line == "benim şarkım mp3"));
        assert_eq!(events.last(), Some(&Event::Status(0, Status::Exists)));
    }
}
