//! Jellyfin eklentisi: kullanıcının kendi müzik sunucusundaki kitaplığı ve
//! çalma listelerini getirir, listelerde yapılan değişiklikleri sunucuya yazar.
//!
//! Sunucu bu bilgisayardaysa parçalar doğrudan diskteki dosyadan çalınır;
//! değilse dosya önce veri klasöründeki önbelleğe indirilir.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use oxitune_core::{is_supported, tr, trf, RemoteRef, Track};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::net;

/// İndirilen parçaların tutulduğu klasör (veri klasörünün içinde).
pub const CACHE_DIR: &str = "server-audio";
const API_TIMEOUT: Duration = Duration::from_secs(30);
const AUDIO_TIMEOUT: Duration = Duration::from_secs(600);
/// Özgün kalite seçiliyken çevrilmesi gereken (çözücünün tanımadığı) biçimler için bit hızı.
const TRANSCODE_KBPS: u32 = 320;

/// Açık bir sunucu oturumu.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    /// Sondaki `/` atılmış adres, ör. `http://localhost:8096`.
    pub url: String,
    pub user_id: String,
    pub user_name: String,
    /// Oturum belirteci (parola saklanmaz).
    pub token: String,
    pub device_id: String,
    /// İndirme kalitesi (kbps); 0 özgün dosya demektir.
    #[serde(default)]
    pub quality: u32,
}

/// Sunucudaki bir çalma listesi; parçalar yalnızca kimlikleriyle tutulur.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerList {
    pub id: String,
    pub name: String,
    pub entries: Vec<ListEntry>,
    /// Liste kapağının sürüm etiketi; kapağı yoksa boş.
    pub image_tag: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListEntry {
    pub item: String,
    /// Listedeki satırın kimliği; satırı çıkarmak için gerekir.
    pub entry: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ListOp {
    Create { name: String, items: Vec<String> },
    Rename { id: String, name: String },
    Add { id: String, items: Vec<String> },
    Remove { id: String, entry: String },
    /// Satırı listede `index` sırasına taşır.
    Move { id: String, entry: String, index: usize },
    Delete { id: String },
    /// Listenin kapağını değiştirir (JPEG) ya da kaldırır.
    SetCover { id: String, jpeg: Vec<u8> },
    RemoveCover { id: String },
}

/// Sunucuya ulaşılamazsa bekletilip bağlanınca gönderilen değişiklik.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Pending {
    /// Parça, albüm ya da sanatçı favorisi.
    Favorite { item: String, on: bool },
    /// Çevrimdışıyken biten dinleme; `at` Unix saniyesidir.
    Played { item: String, at: u64 },
}

/// Bekleyen bir değişikliği göndermenin sonucu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Done,
    /// Sunucu kalıcı olarak reddetti (ör. parça silinmiş); bir daha denenmez.
    Dropped,
    /// Sunucuda geçici hata; sonraki değişiklikler yine denenir.
    Later,
    /// Sunucuya ulaşılamıyor ya da oturum kapanmış; kalanlar da bekler.
    Offline,
}

/// Yanıt kodunun anlamı; 0 sunucuya hiç ulaşılamadığını gösterir.
fn delivery(code: u16) -> Delivery {
    match code {
        200..=299 => Delivery::Done,
        0 | 401 => Delivery::Offline,
        408 | 429 | 500.. => Delivery::Later,
        _ => Delivery::Dropped,
    }
}

/// Sunucudaki albüm ve sanatçı favorileri.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loved {
    pub albums: Vec<String>,
    /// Bütün sanatçılar; favorilemek için kimlikleri gerekir.
    pub artists: Vec<ServerArtist>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ServerArtist {
    pub id: String,
    pub name: String,
    pub favorite: bool,
}

/// Sunucuya bildirilen çalma olayı; konumlar saniyedir.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayReport {
    Start { item: String },
    Progress { item: String, position: f64, paused: bool },
    Stop { item: String, position: f64 },
}

/// "2024-05-01T12:34:56.1234567Z" → Unix saniyesi (UTC sayılır).
pub fn parse_iso_time(text: &str) -> Option<u64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13).unwrap_or(0), number(14..16).unwrap_or(0), number(17..19).unwrap_or(0));
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Miladi takvimden gün sayısı (Howard Hinnant'ın algoritması).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()
}

/// Unix saniyesi → "2024-05-01T12:34:56Z".
pub fn iso_time(secs: u64) -> String {
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

fn base64(bytes: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            out.push(if i <= chunk.len() { SET[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Kullanıcının yazdığı adresi düzeltir: şema yoksa `http://` eklenir.
pub fn normalize_url(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches('/');
    if text.is_empty() || text.ends_with(':') || text.contains(char::is_whitespace) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let url = if lower.starts_with("http://") || lower.starts_with("https://") {
        text.to_string()
    } else if text.contains("://") {
        return None;
    } else {
        format!("http://{text}")
    };
    let host = url.split("://").nth(1)?;
    (!host.is_empty() && !host.starts_with('/')).then_some(url)
}

pub(crate) fn auth_header(device_id: &str, token: &str) -> String {
    let token = if token.is_empty() { String::new() } else { format!(", Token=\"{token}\"") };
    format!(
        "MediaBrowser Client=\"Oxitune\", Device=\"Windows\", DeviceId=\"{device_id}\", Version=\"{}\"{token}",
        env!("CARGO_PKG_VERSION")
    )
}

fn describe(error: ureq::Error) -> String {
    match error {
        ureq::Error::Status(401, _) => tr("The session has expired; sign in again", "Oturum sona ermiş; yeniden giriş yapın").into(),
        ureq::Error::Status(403, _) => tr("Your account is not allowed to do this", "Hesabınızın buna izni yok").into(),
        ureq::Error::Status(404, _) => tr("Not found on the server", "Sunucuda bulunamadı").into(),
        ureq::Error::Status(code, _) => trf!("Server error ({})", "Sunucu hatası ({})", code),
        ureq::Error::Transport(_) => tr("Could not reach the server", "Sunucuya ulaşılamadı").into(),
    }
}

fn bad_response() -> String {
    tr("Unexpected response from the server", "Sunucudan beklenmeyen yanıt").into()
}

/// Kullanıcı adı ve parolayla oturum açar. Parola yalnızca bu istekte kullanılır.
pub fn sign_in(url: &str, user: &str, password: &str, device_id: &str) -> Result<Connection, String> {
    let url = normalize_url(url).ok_or(tr("The server address is not valid", "Sunucu adresi geçersiz"))?;
    let body = json!({ "Username": user.trim(), "Pw": password }).to_string();
    let response = net::shared_agent()?
        .post(&format!("{url}/Users/AuthenticateByName"))
        .timeout(API_TIMEOUT)
        .set("Authorization", &auth_header(device_id, ""))
        .set("Content-Type", "application/json")
        .send_string(&body)
        .map_err(|e| match e {
            ureq::Error::Status(401, _) => tr("Wrong user name or password", "Kullanıcı adı ya da parola yanlış").to_string(),
            other => describe(other),
        })?;
    let text = response.into_string().map_err(|_| bad_response())?;
    let value: Value = serde_json::from_str(&text).map_err(|_| bad_response())?;
    let field = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    Ok(Connection {
        url,
        user_id: field(&value["User"]["Id"]).ok_or_else(bad_response)?,
        user_name: field(&value["User"]["Name"]).unwrap_or_else(|| user.trim().to_string()),
        token: field(&value["AccessToken"]).ok_or_else(bad_response)?,
        device_id: device_id.to_string(),
        quality: 0,
    })
}

impl Connection {
    fn request(&self, method: &str, path: &str, timeout: Duration) -> Result<ureq::Request, String> {
        Ok(net::shared_agent()?
            .request(method, &format!("{}{path}", self.url))
            .timeout(timeout)
            .set("Authorization", &auth_header(&self.device_id, &self.token)))
    }

    fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        let mut request = self.request("GET", path, API_TIMEOUT)?;
        for (key, value) in query {
            request = request.query(key, value);
        }
        let response = request.call().map_err(describe)?;
        // `into_string` 10 MB ile sınırlıdır; büyük kitaplıkların yanıtı bunu aşabilir.
        // Sonuna kadar okunmalı ki bağlantı yeniden kullanılabilsin.
        let mut body = Vec::new();
        response.into_reader().read_to_end(&mut body).map_err(|_| bad_response())?;
        serde_json::from_slice(&body).map_err(|_| bad_response())
    }

    fn post(&self, path: &str, query: &[(&str, &str)], body: &Value) -> Result<String, String> {
        let mut request = self.request("POST", path, API_TIMEOUT)?.set("Content-Type", "application/json");
        for (key, value) in query {
            request = request.query(key, value);
        }
        request.send_string(&body.to_string()).map_err(describe)?.into_string().map_err(|_| bad_response())
    }

    /// Sunucudaki oturumu kapatır (belirteç geçersiz olur).
    pub fn sign_out(&self) -> Result<(), String> {
        self.post("/Sessions/Logout", &[], &json!({})).map(|_| ())
    }

    /// Kitaplıktaki bütün parçalar. `data_dir`: indirilen dosyaların yeri.
    pub fn tracks(&self, data_dir: &Path) -> Result<Vec<Track>, String> {
        let value = self.get(
            "/Items",
            &[
                ("userId", self.user_id.as_str()),
                ("includeItemTypes", "Audio"),
                ("recursive", "true"),
                ("fields", "Genres,Path,MediaSources,DateCreated"),
            ],
        )?;
        let items = value["Items"].as_array().ok_or_else(bad_response)?;
        let cache = data_dir.join(CACHE_DIR);
        Ok(items.iter().filter_map(|item| parse_track(item, &cache, self.quality)).collect())
    }

    /// Kullanıcının müzik listeleri, ada göre sıralı.
    pub fn playlists(&self) -> Result<Vec<ServerList>, String> {
        let user = ("userId", self.user_id.as_str());
        let value = self.get(
            "/Items",
            &[user, ("includeItemTypes", "Playlist"), ("mediaTypes", "Audio"), ("recursive", "true")],
        )?;
        let mut lists = Vec::new();
        for item in value["Items"].as_array().ok_or_else(bad_response)? {
            let Some(id) = item["Id"].as_str() else { continue };
            let content = self.get(&format!("/Playlists/{id}/Items"), &[user])?;
            lists.push(ServerList {
                id: id.to_string(),
                name: item["Name"].as_str().unwrap_or_default().to_string(),
                entries: parse_entries(&content),
                image_tag: item["ImageTags"]["Primary"]
                    .as_str()
                    .filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric()))
                    .map(str::to_string),
            });
        }
        lists.sort_by_key(|l| oxitune_core::fold(&l.name));
        Ok(lists)
    }

    /// Listede bir değişiklik yapar; yeni liste oluşturulduysa kimliğini döndürür.
    pub fn apply(&self, op: &ListOp) -> Result<Option<String>, String> {
        match op {
            ListOp::Create { name, items } => {
                // Jellyfin listeyi adıyla bir klasörde tutar ve noktayla başlayanları
                // taramada siler; böyle adlarda liste sonradan adlandırılır.
                let hidden = name.starts_with('.');
                let safe = if hidden { format!("Playlist {name}") } else { name.clone() };
                let body = json!({ "Name": safe, "UserId": self.user_id, "MediaType": "Audio", "Ids": items });
                let text = self.post("/Playlists", &[], &body)?;
                let value: Value = serde_json::from_str(&text).map_err(|_| bad_response())?;
                let id = value["Id"].as_str().ok_or_else(bad_response)?.to_string();
                if hidden {
                    self.post(&format!("/Playlists/{id}"), &[], &json!({ "Name": name }))?;
                }
                Ok(Some(id))
            }
            ListOp::Rename { id, name } => {
                self.post(&format!("/Playlists/{id}"), &[], &json!({ "Name": name })).map(|_| None)
            }
            ListOp::Add { id, items } => {
                // Adres satırı çok uzamasın diye parçalar kümeler hâlinde eklenir.
                for chunk in items.chunks(100) {
                    let ids = chunk.join(",");
                    self.post(
                        &format!("/Playlists/{id}/Items"),
                        &[("ids", ids.as_str()), ("userId", self.user_id.as_str())],
                        &json!({}),
                    )?;
                }
                Ok(None)
            }
            ListOp::Remove { id, entry } => self
                .request("DELETE", &format!("/Playlists/{id}/Items"), API_TIMEOUT)?
                .query("entryIds", entry)
                .call()
                .map(|_| None)
                .map_err(describe),
            ListOp::Move { id, entry, index } => self
                .request("POST", &format!("/Playlists/{id}/Items/{entry}/Move/{index}"), API_TIMEOUT)?
                .call()
                .map(|_| None)
                .map_err(describe),
            ListOp::Delete { id } => self
                .request("DELETE", &format!("/Items/{id}"), API_TIMEOUT)?
                .call()
                .map(|_| None)
                .map_err(describe),
            // Jellyfin görseli base64 metni olarak bekler.
            ListOp::SetCover { id, jpeg } => self
                .request("POST", &format!("/Items/{id}/Images/Primary"), API_TIMEOUT)?
                .set("Content-Type", "image/jpeg")
                .send_string(&base64(jpeg))
                .map(|_| None)
                .map_err(describe),
            ListOp::RemoveCover { id } => self
                .request("DELETE", &format!("/Items/{id}/Images/Primary"), API_TIMEOUT)?
                .call()
                .map(|_| None)
                .map_err(describe),
        }
    }

    /// Parçanın dosyasını önbelleğe indirir. Yarım kalan dosya bırakmaz.
    pub fn download(&self, track: &Track) -> Result<(), String> {
        let remote = track.remote.as_ref().ok_or_else(bad_response)?;
        let dir = track.path.parent().ok_or_else(bad_response)?;
        std::fs::create_dir_all(dir)
            .map_err(|e| trf!("Could not create the data folder: {e}", "Veri klasörü oluşturulamadı: {e}"))?;
        let request = if remote.transcode {
            let kbps = cached_kbps(&track.path);
            self.request("GET", &format!("/Audio/{}/stream.mp3", remote.id), AUDIO_TIMEOUT)?
                .query("static", "false")
                .query("audioCodec", "mp3")
                .query("audioBitRate", &(kbps * 1000).to_string())
                .query("deviceId", &self.device_id)
        } else {
            self.request("GET", &format!("/Audio/{}/stream", remote.id), AUDIO_TIMEOUT)?.query("static", "true")
        };
        let response = request.call().map_err(describe)?;
        let expected: Option<u64> = response.header("Content-Length").and_then(|v| v.parse().ok());

        let part = track.path.with_extension("part");
        let interrupted = |e: std::io::Error| trf!("The download was interrupted: {e}", "İndirme yarıda kesildi: {e}");
        let result = (|| {
            let mut file = std::fs::File::create(&part).map_err(interrupted)?;
            let written = std::io::copy(&mut response.into_reader(), &mut file).map_err(interrupted)?;
            drop(file);
            if written == 0 || expected.is_some_and(|len| len != written) {
                return Err(tr("The download is incomplete", "İndirme eksik kaldı").to_string());
            }
            std::fs::rename(&part, &track.path).map_err(interrupted)
        })();
        if result.is_err() {
            std::fs::remove_file(&part).ok();
        }
        result
    }

    /// İsteği gönderip yalnızca yanıt kodunu döndürür; ulaşılamadıysa 0.
    fn status(&self, method: &str, path: &str, query: &[(&str, &str)]) -> u16 {
        let Ok(mut request) = self.request(method, path, API_TIMEOUT) else { return 0 };
        for (key, value) in query {
            request = request.query(key, value);
        }
        match request.call() {
            Ok(response) => response.status(),
            Err(ureq::Error::Status(code, _)) => code,
            Err(ureq::Error::Transport(_)) => 0,
        }
    }

    /// Bekleyen değişikliği sunucuya yazar: favori ya da çevrimdışı dinleme.
    pub fn deliver(&self, pending: &Pending) -> Delivery {
        let user = &self.user_id;
        // 10.9 ve sonrası; eski sunucular kullanıcı kimliğini yolda bekler.
        let code = match pending {
            Pending::Favorite { item, on } => {
                let method = if *on { "POST" } else { "DELETE" };
                match self.status(method, &format!("/UserFavoriteItems/{item}"), &[("userId", user)]) {
                    404 | 405 => self.status(method, &format!("/Users/{user}/FavoriteItems/{item}"), &[]),
                    code => code,
                }
            }
            Pending::Played { item, at } => {
                let at = iso_time(*at);
                match self.status("POST", &format!("/UserPlayedItems/{item}"), &[("userId", user), ("datePlayed", &at)]) {
                    404 | 405 => self.status("POST", &format!("/Users/{user}/PlayedItems/{item}"), &[("datePlayed", &at)]),
                    code => code,
                }
            }
        };
        delivery(code)
    }

    /// Favori albümler ve sanatçı kayıtları.
    pub fn loved(&self) -> Result<Loved, String> {
        let user = ("userId", self.user_id.as_str());
        let albums = self.get("/Items", &[user, ("includeItemTypes", "MusicAlbum"), ("recursive", "true"), ("filters", "IsFavorite")])?;
        Ok(parse_loved(&albums, &self.get("/Artists", &[user])?))
    }

    /// Parçanın sunucudaki sözleri, LRC metni olarak; yoksa `Ok(None)`.
    pub fn lyrics(&self, item: &str) -> Result<Option<String>, String> {
        let response = match self.request("GET", &format!("/Audio/{item}/Lyrics"), API_TIMEOUT)?.call() {
            Ok(response) => response,
            Err(ureq::Error::Status(404, _)) => return Ok(None),
            Err(e) => return Err(describe(e)),
        };
        let text = response.into_string().map_err(|_| bad_response())?;
        Ok(lyrics_text(&serde_json::from_str(&text).map_err(|_| bad_response())?))
    }

    /// Dinlemeyi sunucuya bildirir: çalma sayısı ve "son çalınan" bilgisi
    /// sunucuda da güncellenir, öteki cihazlar ne çaldığını görür.
    pub fn report(&self, report: &PlayReport) -> Result<(), String> {
        let (path, item, position, paused) = match report {
            PlayReport::Start { item } => ("/Sessions/Playing", item, 0.0, false),
            PlayReport::Progress { item, position, paused } => ("/Sessions/Playing/Progress", item, *position, *paused),
            PlayReport::Stop { item, position } => ("/Sessions/Playing/Stopped", item, *position, false),
        };
        let body = json!({
            "ItemId": item,
            "PositionTicks": (position.max(0.0) * 10_000_000.0) as u64,
            "IsPaused": paused,
            "CanSeek": true,
            "PlayMethod": "DirectPlay",
        });
        self.post(path, &[], &body).map(|_| ())
    }

    /// Kapak resmini indirir; öğenin kapağı yoksa `Ok(None)`.
    pub fn cover(&self, image_id: &str) -> Result<Option<Vec<u8>>, String> {
        let request = self
            .request("GET", &format!("/Items/{image_id}/Images/Primary"), API_TIMEOUT)?
            .query("maxHeight", "600")
            .query("quality", "90")
            .query("format", "Jpg");
        match request.call() {
            Ok(response) => {
                let mut data = Vec::new();
                response.into_reader().take(20 * 1024 * 1024).read_to_end(&mut data).map_err(|_| bad_response())?;
                Ok((!data.is_empty()).then_some(data))
            }
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(describe(e)),
        }
    }
}

fn parse_loved(albums: &Value, artists: &Value) -> Loved {
    let items = |value: &Value| value["Items"].as_array().cloned().unwrap_or_default();
    let favorite = |item: &Value| item["UserData"]["IsFavorite"].as_bool().unwrap_or(false);
    let id = |item: &Value| item["Id"].as_str().map(str::to_string);
    Loved {
        albums: items(albums).iter().filter(|a| favorite(a)).filter_map(id).collect(),
        artists: items(artists)
            .iter()
            .filter_map(|a| Some(ServerArtist { id: id(a)?, name: a["Name"].as_str()?.to_string(), favorite: favorite(a) }))
            .collect(),
    }
}

/// Sunucunun söz yanıtını LRC'ye çevirir; zamanı olmayan satırlar düz yazılır.
fn lyrics_text(value: &Value) -> Option<String> {
    let mut out = String::new();
    for line in value["Lyrics"].as_array()? {
        if let Some(ticks) = line["Start"].as_u64() {
            let cs = ticks / 100_000;
            out += &format!("[{:02}:{:02}.{:02}]", cs / 6000, cs / 100 % 60, cs % 100);
        }
        out += line["Text"].as_str().unwrap_or_default().trim();
        out.push('\n');
    }
    // Yalnızca zaman damgası ya da boşluk varsa söz yok sayılır.
    out.chars().any(char::is_alphabetic).then_some(out)
}

fn parse_entries(value: &Value) -> Vec<ListEntry> {
    let Some(items) = value["Items"].as_array() else { return Vec::new() };
    items
        .iter()
        .filter(|item| item["Type"].as_str() == Some("Audio"))
        .filter_map(|item| {
            Some(ListEntry {
                item: item["Id"].as_str()?.to_string(),
                entry: item["PlaylistItemId"].as_str().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

/// Sunucunun bildirdiği dosya bu bilgisayarda mı? Başka bir bilgisayarda aynı
/// yolda duran farklı bir dosyayla karışmasın diye boyut da karşılaştırılır.
fn local_file(item: &Value, source: &Value) -> Option<PathBuf> {
    let path = PathBuf::from(item["Path"].as_str()?);
    let size = source["Size"].as_u64()?;
    let meta = std::fs::metadata(&path).ok()?;
    (meta.is_file() && meta.len() == size && is_supported(&path)).then_some(path)
}

/// Önbellek dosyasının kalitesi adından okunur (`kimlik-96.mp3`); böylece ayar o arada
/// değişse de dosyanın adı ile içeriği birbirini tutar.
fn cached_kbps(path: &Path) -> u32 {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    stem.rsplit_once('-').and_then(|(_, kbps)| kbps.parse().ok()).unwrap_or(TRANSCODE_KBPS)
}

fn parse_track(item: &Value, cache: &Path, quality: u32) -> Option<Track> {
    let text = |key: &str| item[key].as_str().unwrap_or_default().trim().to_string();
    let id = item["Id"].as_str().filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()))?.to_string();
    let source = &item["MediaSources"][0];

    let artists: Vec<&str> = item["Artists"]
        .as_array()
        .map(|list| list.iter().filter_map(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let artist = if artists.is_empty() { text("AlbumArtist") } else { artists.join(", ") };

    // Kapak: parçanın kendi resmi, yoksa albümünki.
    let own_image = item["ImageTags"]["Primary"].as_str().is_some_and(|t| !t.is_empty());
    let album_image = item["AlbumPrimaryImageTag"].as_str().is_some_and(|t| !t.is_empty());
    let image_id = if own_image {
        Some(id.clone())
    } else if album_image {
        item["AlbumId"].as_str().map(str::to_string)
    } else {
        None
    };

    let local = local_file(item, source);
    let extension = item["Path"]
        .as_str()
        .and_then(|p| p.rsplit(['/', '\\']).next())
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .or_else(|| item["Container"].as_str().map(str::to_ascii_lowercase))
        .unwrap_or_default();
    // Düşük kalite seçildiyse sunucu mp3'e çevirir; her kalitenin dosyası ayrıdır.
    let transcode = quality > 0 || !is_supported(Path::new(&format!("x.{extension}")));
    let cached = cache.join(match (transcode, quality) {
        (false, _) => format!("{id}.{extension}"),
        (true, 0) => format!("{id}.mp3"),
        (true, kbps) => format!("{id}-{kbps}.mp3"),
    });

    Some(Track {
        path: local.unwrap_or(cached),
        title: text("Name"),
        artist,
        album: text("Album"),
        genre: item["Genres"][0].as_str().unwrap_or_default().to_string(),
        track_no: item["IndexNumber"].as_u64().map(|n| n as u32),
        disc_no: item["ParentIndexNumber"].as_u64().map(|n| n as u32),
        added: item["DateCreated"].as_str().and_then(parse_iso_time).unwrap_or(0),
        year: item["ProductionYear"].as_u64().map(|n| n as u32),
        duration_secs: item["RunTimeTicks"].as_u64().unwrap_or(0) as f64 / 10_000_000.0,
        bitrate_kbps: source["Bitrate"].as_u64().map(|b| (b / 1000) as u32),
        // Sunucudaki dosyaların etiketlerine dokunulmaz.
        tags_synced: true,
        remote: Some(RemoteRef {
            id,
            image_id,
            entry: String::new(),
            transcode,
            album_id: text("AlbumId"),
            album_artist: text("AlbumArtist"),
            favorite: item["UserData"]["IsFavorite"].as_bool().unwrap_or(false),
            plays: item["UserData"]["PlayCount"].as_u64().unwrap_or(0) as u32,
            last_played: item["UserData"]["LastPlayedDate"].as_str().and_then(parse_iso_time).unwrap_or(0),
        }),
        ..Default::default()
    })
}

/// Önbellek `limit` baytı aşarsa en uzun süredir dokunulmayan parçaları siler.
/// `keep`: kullanıcının bilerek indirdiği, silinmeyecek dosyalar.
pub fn trim_cache(data_dir: &Path, limit: u64, keep: &HashSet<PathBuf>) {
    let Ok(dir) = std::fs::read_dir(data_dir.join(CACHE_DIR)) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = dir
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            (meta.is_file() && !keep.contains(&entry.path())).then(|| (meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, size, path) in files {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total -= size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_normalized() {
        assert_eq!(normalize_url(" localhost:8096/ ").as_deref(), Some("http://localhost:8096"));
        assert_eq!(normalize_url("https://music.example.com/jf/").as_deref(), Some("https://music.example.com/jf"));
        assert_eq!(normalize_url("ftp://example.com"), None);
        assert_eq!(normalize_url("http://"), None);
        assert_eq!(normalize_url("iki kelime"), None);
        assert_eq!(normalize_url(""), None);
    }

    #[test]
    fn tracks_are_parsed() {
        let item = json!({
            "Id": "a1", "Name": "Afterglow", "Artists": ["Aurora Vale", "Kestrel"], "Album": "Glass Horizons",
            "AlbumId": "al", "AlbumPrimaryImageTag": "t", "ImageTags": {}, "Genres": ["Pop"],
            "IndexNumber": 2, "ProductionYear": 2022, "RunTimeTicks": 450_000_000u64,
            "Path": "/srv/music/Aurora Vale/02 Afterglow.FLAC",
            "MediaSources": [{ "Size": 5, "Bitrate": 900_000 }]
        });
        let t = parse_track(&item, Path::new("cache"), 0).unwrap();
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str()), ("Afterglow", "Aurora Vale, Kestrel", "Glass Horizons"));
        assert_eq!((t.track_no, t.year, t.duration_secs, t.bitrate_kbps), (Some(2), Some(2022), 45.0, Some(900)));
        assert_eq!(t.path, Path::new("cache").join("a1.flac"));
        let remote = t.remote.unwrap();
        assert_eq!((remote.image_id.as_deref(), remote.transcode), (Some("al"), false));
        assert!(t.tags_synced);

        let low = parse_track(&item, Path::new("cache"), 128).unwrap();
        assert_eq!(low.path, Path::new("cache").join("a1-128.mp3"));
        assert!(low.remote.unwrap().transcode);
    }

    #[test]
    fn dates_and_user_data_are_read() {
        assert_eq!(parse_iso_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso_time("2024-02-29T12:34:56.1234567Z"), Some(1_709_210_096));
        assert_eq!(parse_iso_time("2000-03-01"), Some(951_868_800));
        assert_eq!(parse_iso_time("dün"), None);

        let item = json!({
            "Id": "d4", "Name": "x", "ParentIndexNumber": 2, "DateCreated": "2024-02-29T12:34:56.0000000Z",
            "UserData": { "IsFavorite": true, "PlayCount": 9, "LastPlayedDate": "1970-01-01T00:01:00Z" }
        });
        let track = parse_track(&item, Path::new("c"), 0).unwrap();
        let remote = track.remote.unwrap();
        assert_eq!((track.disc_no, track.added), (Some(2), 1_709_210_096));
        assert_eq!((remote.favorite, remote.plays, remote.last_played), (true, 9, 60));
    }

    #[test]
    fn times_are_written_as_they_are_read() {
        for secs in [0, 951_868_800, 1_709_210_096, 1_735_689_599] {
            assert_eq!(parse_iso_time(&iso_time(secs)), Some(secs));
        }
        assert_eq!(iso_time(1_709_210_096), "2024-02-29T12:34:56Z");
    }

    #[test]
    fn covers_are_encoded_as_base64() {
        assert_eq!(["", "M", "Ma", "Man", "Many"].map(|t| base64(t.as_bytes())), ["", "TQ==", "TWE=", "TWFu", "TWFueQ=="]);
    }

    #[test]
    fn rejected_changes_are_dropped_and_the_rest_wait() {
        let all = [200, 204, 0, 401, 503, 429, 404, 400].map(delivery);
        use Delivery::*;
        assert_eq!(all, [Done, Done, Offline, Offline, Later, Later, Dropped, Dropped]);
    }

    #[test]
    fn server_lyrics_become_lrc() {
        let timed = json!({ "Lyrics": [{ "Text": "Bir ses", "Start": 25_000_000u64 }, { "Text": "", "Start": 612_300_000u64 }] });
        assert_eq!(lyrics_text(&timed).as_deref(), Some("[00:02.50]Bir ses\n[01:01.23]\n"));
        assert_eq!(lyrics_text(&json!({ "Lyrics": [{ "Text": "Düz" }] })).as_deref(), Some("Düz\n"));
        assert_eq!(lyrics_text(&json!({ "Lyrics": [] })), None);
    }

    #[test]
    fn favourite_albums_and_artists_are_read() {
        let albums = json!({ "Items": [{ "Id": "a1", "UserData": { "IsFavorite": true } }, { "Id": "a2", "UserData": { "IsFavorite": false } }] });
        let artists = json!({ "Items": [{ "Id": "r1", "Name": "Ada Öz", "UserData": { "IsFavorite": true } }, { "Id": "r2", "Name": "Efe" }] });
        let loved = parse_loved(&albums, &artists);
        assert_eq!(loved.albums, ["a1"]);
        assert_eq!(loved.artists.iter().map(|a| (a.name.as_str(), a.favorite)).collect::<Vec<_>>(), [("Ada Öz", true), ("Efe", false)]);
    }

    #[test]
    fn unknown_formats_are_transcoded_and_bad_ids_rejected() {
        let t = parse_track(&json!({ "Id": "b2", "Name": "x", "Path": "/m/x.opus" }), Path::new("c"), 0).unwrap();
        assert!(t.remote.unwrap().transcode);
        assert_eq!(t.path, Path::new("c").join("b2.mp3"));
        // Kimlik dosya adında kullanılır; yol karakteri taşıyamaz.
        assert!(parse_track(&json!({ "Id": "../b2", "Name": "x" }), Path::new("c"), 0).is_none());
        assert!(parse_track(&json!({ "Name": "x" }), Path::new("c"), 0).is_none());
    }

    #[test]
    fn local_files_must_match_in_size() {
        let file = std::env::temp_dir().join(format!("oxitune-jf-{}.mp3", std::process::id()));
        std::fs::write(&file, b"12345").unwrap();
        let item = |size: u64| json!({ "Id": "c3", "Name": "x", "Path": file.to_string_lossy(), "MediaSources": [{ "Size": size }] });
        // Dosya bu bilgisayardaysa kalite ayarı onu etkilemez.
        let same = parse_track(&item(5), Path::new("c"), 96).unwrap();
        let other = parse_track(&item(6), Path::new("c"), 0).unwrap();
        std::fs::remove_file(&file).ok();
        assert_eq!(same.path, file);
        assert_eq!(other.path, Path::new("c").join("c3.mp3"));
    }

    #[test]
    fn list_entries_skip_videos() {
        let value = json!({ "Items": [
            { "Id": "a", "Type": "Audio", "PlaylistItemId": "e1" },
            { "Id": "v", "Type": "MusicVideo", "PlaylistItemId": "e2" }
        ]});
        assert_eq!(parse_entries(&value), [ListEntry { item: "a".into(), entry: "e1".into() }]);
        assert!(parse_entries(&json!({})).is_empty());
    }

    #[test]
    fn quality_is_read_from_the_cached_name() {
        assert_eq!(cached_kbps(Path::new("onbellek/ab12-96.mp3")), 96);
        assert_eq!(cached_kbps(Path::new("onbellek/ab12.mp3")), TRANSCODE_KBPS);
    }

    #[test]
    fn cache_is_trimmed_oldest_first() {
        let base = std::env::temp_dir().join(format!("oxitune-trim-{}", std::process::id()));
        let dir = base.join(CACHE_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, age) in [("eski.mp3", 100), ("yeni.mp3", 1), ("saklanan.mp3", 200)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            file.set_len(10).unwrap();
            file.set_modified(std::time::SystemTime::now() - Duration::from_secs(age)).unwrap();
        }
        trim_cache(&base, 15, &HashSet::from([dir.join("saklanan.mp3")]));
        let left = ["eski.mp3", "yeni.mp3", "saklanan.mp3"].map(|name| dir.join(name).exists());
        std::fs::remove_dir_all(&base).ok();
        assert_eq!(left, [false, true, true]);
    }
}
