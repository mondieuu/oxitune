//! Çevrimiçi eklentilerin paylaştığı küçük HTTP yardımcıları.

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

fn agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| trf!("Could not initialise TLS: {e}", "TLS başlatılamadı: {e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("oxitune/", env!("CARGO_PKG_VERSION")))
        .build())
}

/// GET isteği atar. 404 "bulunamadı" demektir ve `Ok(None)` döner; diğer
/// hatalar (ağ yok, sunucu hatası) `Err` olur.
pub fn get_text(url: &str, query: &[(&str, &str)]) -> Result<Option<String>, String> {
    let mut request = agent()?.get(url);
    for (key, value) in query {
        request = request.query(key, value);
    }
    match request.call() {
        Ok(response) => response
            .into_string()
            .map(Some)
            .map_err(|e| trf!("Could not read the response: {e}", "Yanıt okunamadı: {e}")),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(trf!("Request failed: {e}", "İstek başarısız: {e}")),
    }
}

/// En fazla `max_bytes` büyüklüğünde ikili içerik indirir.
pub fn get_bytes(url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    let response = agent()?.get(url).call().map_err(|e| trf!("Download failed: {e}", "İndirme başarısız: {e}"))?;
    let mut data = Vec::new();
    response
        .into_reader()
        .take(max_bytes + 1)
        .read_to_end(&mut data)
        .map_err(|e| trf!("The download was interrupted: {e}", "İndirme yarıda kesildi: {e}"))?;
    if data.len() as u64 > max_bytes {
        return Err(tr("The file is larger than expected", "Dosya beklenenden büyük").into());
    }
    Ok(data)
}
