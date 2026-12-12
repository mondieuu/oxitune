//! Şarkı yükleme: bu bilgisayardaki bir ses dosyasını müzik sunucusunun
//! yanındaki yükleme hizmetine gönderir. Bilgileri ve kapağı hizmet internetten
//! bulur, dosyayı etiketleyip kitaplığa koyar ve istenen listeye ekler.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use oxitune_core::{tr, trf};
use serde_json::{json, Value};

use crate::jellyfin::{auth_header, Connection};
use crate::net;

/// Ev ağında hizmetin kendi kapısı; dışarıda aynı alan adının `/oxitune` yolu.
const PORT: u16 = 4041;
const TIMEOUT: Duration = Duration::from_secs(120);
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(900);

/// İnternette bulunan bir eşleşme.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SongMatch {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    /// Kapağın adresi; yoksa boş.
    pub cover: String,
}

/// Hizmete ulaşan dosya: dosyadan tahmin edilen bilgiler ve eşleşmeler.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Received {
    pub id: String,
    pub guess: SongMatch,
    pub matches: Vec<SongMatch>,
    /// İlk eşleşmenin doğru şarkı olduğundan eminse `true`.
    pub sure: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UploadError {
    /// Bağlantı anlık koptu; sürmekte olan iş için yeniden denenebilir.
    Network(String),
    Other(String),
}

impl UploadError {
    pub fn message(self) -> String {
        match self {
            UploadError::Network(text) | UploadError::Other(text) => text,
        }
    }
}

/// Sunucu adresinden yükleme hizmetinin adresi.
fn service_url(server: &str, path: &str) -> String {
    let (scheme, rest) = server.split_once("://").unwrap_or(("http", server));
    let host = rest.split('/').next().unwrap_or(rest);
    if scheme.eq_ignore_ascii_case("https") {
        return format!("https://{host}/oxitune/{path}");
    }
    // Kapı numarası, köşeli ayraçlı IPv6 adresinin dışındaki son `:` ile başlar.
    let name = match host.rfind(':') {
        Some(at) if !host[at..].contains(']') => &host[..at],
        _ => host,
    };
    format!("http://{name}:{PORT}/oxitune/{path}")
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_string()
}

fn parse_match(value: &Value) -> SongMatch {
    SongMatch {
        title: text(value, "title"),
        artist: text(value, "artist"),
        album: text(value, "album"),
        genre: text(value, "genre"),
        cover: text(value, "cover"),
    }
}

fn parse_matches(value: &Value) -> Vec<SongMatch> {
    value["matches"].as_array().map(|list| list.iter().map(parse_match).collect()).unwrap_or_default()
}

/// Okunan bayt sayısını bildiren okuyucu (yükleme ilerlemesi).
struct Progress<R, F> {
    inner: R,
    sent: u64,
    total: u64,
    on_change: F,
}

impl<R: Read, F: FnMut(f32)> Read for Progress<R, F> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.inner.read(buffer)?;
        self.sent += count as u64;
        (self.on_change)((self.sent as f32 / self.total.max(1) as f32).min(1.0));
        Ok(count)
    }
}

impl Connection {
    fn upload_request(&self, method: &str, path: &str, timeout: Duration) -> Result<ureq::Request, UploadError> {
        Ok(net::shared_agent()
            .map_err(UploadError::Other)?
            .request(method, &service_url(&self.url, path))
            .timeout(timeout)
            .set("Authorization", &auth_header(&self.device_id, &self.token)))
    }

    fn upload_answer(&self, result: Result<ureq::Response, ureq::Error>) -> Result<Value, UploadError> {
        let unreachable = || {
            UploadError::Network(if self.url.starts_with("https") {
                tr("Uploading only works on your home network for now.", "Şarkı yükleme şimdilik yalnızca ev ağında çalışıyor.").into()
            } else {
                tr(
                    "Could not reach the upload service. Make sure it is running on the server PC.",
                    "Yükleme hizmetine ulaşılamadı. Sunucu bilgisayarda çalıştığından emin ol.",
                )
                .into()
            })
        };
        match result {
            Ok(response) => {
                let body = response.into_string().map_err(|_| unreachable())?;
                serde_json::from_str(&body).map_err(|_| unreachable())
            }
            Err(ureq::Error::Status(code, response)) => {
                // Yanıt bizim hizmetten gelmiyorsa (araya başka bir sunucu girmişse) hizmet yok demektir.
                let body = response.into_string().unwrap_or_default();
                let ours = serde_json::from_str::<Value>(&body).is_ok_and(|v| v.get("error").is_some());
                Err(UploadError::Other(match code {
                    401 => tr("Your session has expired. Sign in again.", "Oturum geçersiz. Yeniden giriş yap.").into(),
                    413 => tr("The file is too large.", "Dosya çok büyük.").into(),
                    415 => tr("This is not an audio file.", "Bu dosya bir ses dosyası değil.").into(),
                    404 if ours => tr("The upload expired. Choose the file again.", "Yükleme zaman aşımına uğradı. Dosyayı yeniden seç.").into(),
                    _ if !ours => unreachable().message(),
                    _ => trf!("Server error ({})", "Sunucu hatası ({})", code),
                }))
            }
            Err(ureq::Error::Transport(_)) => Err(unreachable()),
        }
    }

    /// Dosyayı gönderir; hizmet bilgilerini internette arayıp döndürür.
    pub fn upload_song(&self, file: &Path, on_progress: impl FnMut(f32)) -> Result<Received, UploadError> {
        let unreadable = |_| UploadError::Other(tr("The file could not be opened.", "Dosya açılamadı.").into());
        let source = std::fs::File::open(file).map_err(unreadable)?;
        let total = source.metadata().map_err(unreadable)?.len();
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let result = self
            .upload_request("POST", "upload", UPLOAD_TIMEOUT)?
            .query("name", &name)
            .set("Content-Type", "application/octet-stream")
            .set("Content-Length", &total.to_string())
            .send(Progress { inner: source, sent: 0, total, on_change: on_progress });
        let value = self.upload_answer(result)?;
        Ok(Received {
            id: text(&value, "id"),
            guess: parse_match(&value["guess"]),
            matches: parse_matches(&value),
            sure: value["sure"].as_bool().unwrap_or(false),
        })
    }

    /// Elle düzeltilen ad ve sanatçıyla yeniden arar.
    pub fn upload_search(&self, id: &str, query: &str) -> Result<Vec<SongMatch>, UploadError> {
        let request = self.upload_request("GET", "search", TIMEOUT)?.query("id", id).query("q", query);
        self.upload_answer(request.call()).map(|v| parse_matches(&v))
    }

    /// Yüklenen dosyayı kitaplığa koyar. Dönen: iş kimliği ve şarkının zaten
    /// kitaplıkta olup olmadığı. `playlist` boşsa hiçbir listeye eklenmez.
    pub fn upload_save(&self, id: &str, song: &SongMatch, playlist: &str) -> Result<(String, bool), UploadError> {
        let body = json!({
            "id": id, "title": song.title.trim(), "artist": song.artist.trim(), "album": song.album.trim(),
            "genre": song.genre, "cover": song.cover, "playlistId": playlist,
        });
        let request = self.upload_request("POST", "save", TIMEOUT)?.set("Content-Type", "application/json");
        let value = self.upload_answer(request.send_string(&body.to_string()))?;
        Ok((text(&value, "job"), value["existed"].as_bool().unwrap_or(false)))
    }

    /// Süren kaydın durumu: `done`, `failed` ya da başka bir şey (sürüyor).
    pub fn upload_job(&self, job: &str) -> Result<String, UploadError> {
        let request = self.upload_request("GET", "job", TIMEOUT)?.query("id", job);
        self.upload_answer(request.call()).map(|v| text(&v, "state"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_address_follows_the_server() {
        assert_eq!(service_url("http://localhost:8096", "job"), "http://localhost:4041/oxitune/job");
        assert_eq!(service_url("http://192.168.1.5", "job"), "http://192.168.1.5:4041/oxitune/job");
        assert_eq!(service_url("http://[::1]:8096/jf", "job"), "http://[::1]:4041/oxitune/job");
        assert_eq!(service_url("http://[::1]", "job"), "http://[::1]:4041/oxitune/job");
        assert_eq!(service_url("https://music.example.com", "save"), "https://music.example.com/oxitune/save");
    }

    #[test]
    fn matches_are_parsed() {
        let value = json!({ "matches": [{ "title": "Afterglow", "artist": "Aurora Vale", "album": null, "score": 0.9 }] });
        let matches = parse_matches(&value);
        assert_eq!(matches.len(), 1);
        assert_eq!((matches[0].title.as_str(), matches[0].album.as_str()), ("Afterglow", ""));
        assert!(parse_matches(&json!({})).is_empty());
    }

    #[test]
    fn progress_reaches_the_end() {
        let mut seen = Vec::new();
        let mut reader = Progress { inner: &b"12345678"[..], sent: 0, total: 8, on_change: |p| seen.push(p) };
        std::io::copy(&mut reader, &mut std::io::sink()).unwrap();
        assert_eq!(seen.last(), Some(&1.0));
    }
}
