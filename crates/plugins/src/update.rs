//! Güncelleme eklentisi: GitHub sürümlerinden (Releases) en yeni sürümü sorar,
//! kurulum programını indirir ve SHA-256 sağlama toplamıyla doğrular.
//!
//! GitHub'a yalnızca bir HTTPS isteği gider (`releases/latest`); kimlik, parça
//! ya da kütüphane bilgisi gönderilmez. İndirme yalnızca kullanıcı isteyince
//! yapılır ve yalnızca bu deponun sürüm dosyalarına izin verilir.

use std::path::{Path, PathBuf};

use oxitune_core::{tr, trf};
use sha2::{Digest, Sha256};

use crate::net;

/// Güncellemelerin çekildiği GitHub deposu (`sahip/depo`).
pub const REPO: &str = "mondieuu/oxitune";
/// İndirilen kurulum programı için üst sınır.
const MAX_INSTALLER_BYTES: u64 = 150 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    /// "0.2.0" (baştaki `v` atılmış).
    pub version: String,
    pub notes: String,
    pub page_url: String,
    pub installer: Option<Asset>,
    pub checksums: Option<Asset>,
}

impl Release {
    pub fn is_newer_than(&self, current: &str) -> bool {
        is_newer(&self.version, current)
    }
}

/// "v1.2.3", "1.2" ya da "1.2.3-beta.1" → `[1, 2, 3]`. Sürüm ön eki ve
/// sonekleri yok sayılır; eksik bileşenler 0 sayılır.
pub fn parse_version(text: &str) -> Option<[u64; 3]> {
    let core = text.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let mut parts = [0u64; 3];
    for (slot, piece) in parts.iter_mut().zip(core.split('.')) {
        *slot = piece.parse().ok()?;
    }
    (!core.is_empty()).then_some(parts)
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

/// GitHub'ın `releases/latest` yanıtını ayrıştırır.
pub fn parse_release(json: &str) -> Result<Release, String> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| trf!("Could not parse the response: {e}", "Yanıt anlaşılamadı: {e}"))?;
    let text = |key: &str| value.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let tag = text("tag_name");
    if parse_version(&tag).is_none() {
        return Err(tr("The latest release has no valid version tag", "Son sürümün geçerli bir sürüm etiketi yok").into());
    }

    let assets: Vec<Asset> = value
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|a| {
                    Some(Asset {
                        name: a.get("name")?.as_str()?.to_string(),
                        url: a.get("browser_download_url")?.as_str()?.to_string(),
                        size: a.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let find = |predicate: &dyn Fn(&str) -> bool| assets.iter().find(|a| predicate(&a.name.to_lowercase())).cloned();

    Ok(Release {
        version: tag.trim_start_matches(['v', 'V']).to_string(),
        notes: text("body").trim().to_string(),
        page_url: text("html_url"),
        installer: find(&|n| n.ends_with(".exe") && n.contains("setup")),
        checksums: find(&|n| n.contains("sha256") && n.ends_with(".txt")),
    })
}

/// En yeni yayınlanmış sürüm. Depoda henüz sürüm yoksa `Ok(None)`.
pub fn latest() -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    match net::get_text(&url, &[])? {
        Some(body) => parse_release(&body).map(Some),
        None => Ok(None),
    }
}

/// Yalnızca bu deponun sürüm dosyalarına (HTTPS) izin verilir.
pub fn trusted_url(url: &str) -> bool {
    url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// `sha256sum` biçimindeki ("<özet>  <dosya>") metinden dosyanın özetini alır.
pub fn parse_checksum(text: &str, file_name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let (hash, name) = (parts.next()?, parts.next()?.trim_start_matches('*'));
        (name.eq_ignore_ascii_case(file_name) && hash.len() == 64).then(|| hash.to_lowercase())
    })
}

/// Kurulum programını `dir` içine indirir ve sağlama toplamını doğrular.
/// Sağlama toplamı dosyası yoksa ya da uyuşmazsa hiçbir şey çalıştırılmaz.
pub fn download_installer(release: &Release, dir: &Path) -> Result<PathBuf, String> {
    let installer = release
        .installer
        .as_ref()
        .ok_or_else(|| tr("This release has no installer file", "Bu sürümde kurulum dosyası yok").to_string())?;
    let checksums = release.checksums.as_ref().ok_or_else(|| {
        tr(
            "This release has no checksum file; refusing to install it",
            "Bu sürümde sağlama toplamı dosyası yok; kurulum reddedildi",
        )
        .to_string()
    })?;
    if !trusted_url(&installer.url) || !trusted_url(&checksums.url) {
        return Err(tr("The download address is not trusted", "İndirme adresi güvenilir değil").into());
    }

    let sums = net::get_text(&checksums.url, &[])?
        .ok_or_else(|| tr("The checksum file could not be found", "Sağlama toplamı dosyası bulunamadı").to_string())?;
    let expected = parse_checksum(&sums, &installer.name).ok_or_else(|| {
        tr("The checksum file does not list the installer", "Sağlama toplamı dosyasında kurulum dosyası yok").to_string()
    })?;

    let bytes = net::get_bytes(&installer.url, MAX_INSTALLER_BYTES)?;
    if sha256_hex(&bytes) != expected {
        return Err(tr(
            "The downloaded file does not match its checksum; it was discarded",
            "İndirilen dosya sağlama toplamıyla uyuşmuyor; silindi",
        )
        .into());
    }
    std::fs::create_dir_all(dir).map_err(|e| trf!("Could not write the file: {e}", "Dosya yazılamadı: {e}"))?;
    let path = dir.join(&installer.name);
    std::fs::write(&path, bytes).map_err(|e| trf!("Could not write the file: {e}", "Dosya yazılamadı: {e}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = r#"{
        "tag_name": "v0.2.0",
        "html_url": "https://github.com/mondieuu/oxitune/releases/tag/v0.2.0",
        "body": "  - faster startup\n- new theme  ",
        "assets": [
            {"name": "Oxitune-Setup-0.2.0.exe", "browser_download_url": "https://github.com/mondieuu/oxitune/releases/download/v0.2.0/Oxitune-Setup-0.2.0.exe", "size": 1234},
            {"name": "SHA256SUMS.txt", "browser_download_url": "https://github.com/mondieuu/oxitune/releases/download/v0.2.0/SHA256SUMS.txt", "size": 100},
            {"name": "source.zip", "browser_download_url": "https://example.com/x", "size": 1}
        ]
    }"#;

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(parse_version("v1.2.3"), Some([1, 2, 3]));
        assert_eq!(parse_version("1.2"), Some([1, 2, 0]));
        assert_eq!(parse_version("2.0.0-beta.1"), Some([2, 0, 0]));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("sürüm"), None);
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("v1.0.0", "0.99.99"));
        assert!(is_newer("0.10.0", "0.9.0"), "sayısal karşılaştırma, metin değil");
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("bozuk", "0.1.0"));
    }

    #[test]
    fn release_json_is_parsed() {
        let release = parse_release(RELEASE).unwrap();
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.notes, "- faster startup\n- new theme");
        assert_eq!(release.installer.as_ref().unwrap().name, "Oxitune-Setup-0.2.0.exe");
        assert_eq!(release.checksums.as_ref().unwrap().name, "SHA256SUMS.txt");
        assert!(release.is_newer_than("0.1.0") && !release.is_newer_than("0.2.0"));

        assert!(parse_release("bozuk").is_err());
        assert!(parse_release(r#"{"tag_name":"nightly"}"#).is_err());
        let bare = parse_release(r#"{"tag_name":"v1.0.0"}"#).unwrap();
        assert!(bare.installer.is_none() && bare.checksums.is_none());
    }

    #[test]
    fn only_this_repos_release_files_are_trusted() {
        assert!(trusted_url("https://github.com/mondieuu/oxitune/releases/download/v1/x.exe"));
        assert!(!trusted_url("http://github.com/mondieuu/oxitune/releases/download/v1/x.exe"));
        assert!(!trusted_url("https://github.com/someone/else/releases/download/v1/x.exe"));
        assert!(!trusted_url("https://evil.example/mondieuu/oxitune/releases/download/v1/x.exe"));
    }

    #[test]
    fn checksums_are_computed_and_looked_up() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let sums = format!(
            "{}  Oxitune-Setup-0.2.0.exe\n{} *other.zip\n",
            "A".repeat(64),
            "b".repeat(64)
        );
        assert_eq!(parse_checksum(&sums, "Oxitune-Setup-0.2.0.exe"), Some("a".repeat(64)));
        assert_eq!(parse_checksum(&sums, "other.zip"), Some("b".repeat(64)));
        assert_eq!(parse_checksum(&sums, "yok.exe"), None);
        assert_eq!(parse_checksum("kısa  Oxitune-Setup-0.2.0.exe", "Oxitune-Setup-0.2.0.exe"), None);
    }

    #[test]
    fn installers_without_checksums_are_refused() {
        let mut release = parse_release(RELEASE).unwrap();
        release.checksums = None;
        let err = download_installer(&release, &std::env::temp_dir()).unwrap_err();
        assert!(err.contains("checksum"), "{err}");
        release.installer = None;
        assert!(download_installer(&release, &std::env::temp_dir()).is_err());
    }
}
