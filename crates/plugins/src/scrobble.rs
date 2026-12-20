//! ListenBrainz'e dinleme bildirimi (scrobble). Yalnızca kullanıcı kendi
//! belirtecini (token) ayarlara yazdıysa çalışır; servise sanatçı, parça ve
//! albüm adı ile dinleme zamanı gönderilir.

use std::time::Duration;

use oxitune_core::{tr, trf, Track};
use serde_json::{json, Value};

use crate::net;

const SUBMIT_URL: &str = "https://api.listenbrainz.org/1/submit-listens";
const TIMEOUT: Duration = Duration::from_secs(20);

/// Gönderilecek gövde. `listened_at`: dinlemenin başladığı an (Unix saniyesi);
/// `None` ise "şu an çalıyor" bildirimi olur. Sanatçısı ya da adı bilinmeyen
/// parça gönderilmez.
pub fn listen_body(track: &Track, listened_at: Option<u64>) -> Option<Value> {
    if track.artist.is_empty() || track.title_is_file_name() {
        return None;
    }
    let mut metadata = json!({ "artist_name": track.artist, "track_name": track.title });
    if !track.album.is_empty() {
        metadata["release_name"] = json!(track.album);
    }
    let mut info = json!({ "media_player": "Oxitune", "media_player_version": env!("CARGO_PKG_VERSION") });
    if track.duration_secs > 0.0 {
        info["duration_ms"] = json!((track.duration_secs * 1000.0) as u64);
    }
    metadata["additional_info"] = info;
    let mut payload = json!({ "track_metadata": metadata });
    if let Some(at) = listened_at {
        payload["listened_at"] = json!(at);
    }
    Some(json!({
        "listen_type": if listened_at.is_some() { "single" } else { "playing_now" },
        "payload": [payload],
    }))
}

/// Dinlemeyi gönderir. Gönderilecek bir şey yoksa `Ok(false)`.
pub fn submit(token: &str, track: &Track, listened_at: Option<u64>) -> Result<bool, String> {
    let token = token.trim();
    let Some(body) = listen_body(track, listened_at).filter(|_| !token.is_empty()) else { return Ok(false) };
    let result = net::shared_agent()?
        .post(SUBMIT_URL)
        .timeout(TIMEOUT)
        .set("Authorization", &format!("Token {token}"))
        .set("Content-Type", "application/json")
        .send_string(&body.to_string());
    match result {
        Ok(_) => Ok(true),
        Err(ureq::Error::Status(401, _)) => Err(tr("ListenBrainz did not accept the token", "ListenBrainz belirteci kabul etmedi").into()),
        Err(ureq::Error::Status(code, _)) => Err(trf!("ListenBrainz error ({})", "ListenBrainz hatası ({})", code)),
        Err(ureq::Error::Transport(_)) => Err(tr("Could not reach ListenBrainz", "ListenBrainz'e ulaşılamadı").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listens_carry_the_names_and_the_time() {
        let track = Track {
            path: "m/x.mp3".into(),
            title: "Afterglow".into(),
            artist: "Aurora Vale".into(),
            album: "Glass Horizons".into(),
            duration_secs: 200.5,
            ..Default::default()
        };
        let body = listen_body(&track, Some(1_700_000_000)).unwrap();
        assert_eq!(body["listen_type"], "single");
        let payload = &body["payload"][0];
        assert_eq!(payload["listened_at"], 1_700_000_000u64);
        assert_eq!(payload["track_metadata"]["artist_name"], "Aurora Vale");
        assert_eq!(payload["track_metadata"]["release_name"], "Glass Horizons");
        assert_eq!(payload["track_metadata"]["additional_info"]["duration_ms"], 200_500);

        let now = listen_body(&track, None).unwrap();
        assert_eq!(now["listen_type"], "playing_now");
        assert!(now["payload"][0].get("listened_at").is_none());

        // Adı dosya adından gelen ya da sanatçısı bilinmeyen parça gönderilmez.
        let untagged = Track { path: "m/kayit.mp3".into(), title: "kayit".into(), artist: "x".into(), ..Default::default() };
        assert!(listen_body(&untagged, None).is_none());
        assert!(listen_body(&Track { artist: String::new(), ..track }, None).is_none());
        assert_eq!(submit("  ", &untagged, None), Ok(false));
    }
}
