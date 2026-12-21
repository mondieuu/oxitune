//! Çevrimiçi eklentilerin paylaştığı küçük HTTP yardımcıları.

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use std::io::Read;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

fn agent(timeout: Duration) -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| trf!("Could not initialise TLS: {e}", "TLS başlatılamadı: {e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout(timeout)
        .user_agent(concat!("oxitune/", env!("CARGO_PKG_VERSION")))
        .build())
}

/// Dosya indirmeleri için istemci. `timeout` bütün isteği sınırlar; büyük bir
/// dosya (kurulum programı) yavaş bağlantıda o sürede inemez. Bu yüzden
/// yalnızca bağlanma ve veri gelmeden geçen süre sınırlanır: indirme ilerledikçe
/// sürer, takılırsa `STALL_TIMEOUT` sonra kesilir.
fn download_agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| trf!("Could not initialise TLS: {e}", "TLS başlatılamadı: {e}"))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(TIMEOUT)
        .timeout_read(STALL_TIMEOUT)
        .timeout_write(STALL_TIMEOUT)
        .user_agent(concat!("oxitune/", env!("CARGO_PKG_VERSION")))
        .build())
}

/// Müzik sunucusuna yapılan isteklerin paylaştığı istemci. Bağlantı açık tutulup
/// yeniden kullanılır; yoksa Windows'ta `localhost` her istekte önce IPv6'yı
/// deneyip saniyeler kaybettirebilir. Süre sınırı istek başına verilir.
pub(crate) fn shared_agent() -> Result<ureq::Agent, String> {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    match AGENT.get() {
        Some(agent) => Ok(agent.clone()),
        None => {
            let agent = agent(TIMEOUT)?;
            Ok(AGENT.get_or_init(|| agent).clone())
        }
    }
}

const TIMEOUT: Duration = Duration::from_secs(15);
/// İndirme sırasında hiç veri gelmeden beklenebilecek en uzun süre.
const STALL_TIMEOUT: Duration = Duration::from_secs(30);

/// GET isteği atar. 404 "bulunamadı" demektir ve `Ok(None)` döner; diğer
/// hatalar (ağ yok, sunucu hatası) `Err` olur.
pub fn get_text(url: &str, query: &[(&str, &str)]) -> Result<Option<String>, String> {
    let mut request = agent(TIMEOUT)?.get(url);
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

/// Tarayıcılar için hazırlanmış bir sayfayı indirir; bazı siteler tanımadığı
/// istemcilere farklı sayfa gönderir.
pub(crate) fn get_page(url: &str) -> Result<String, String> {
    let request = agent(TIMEOUT)?.get(url).set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
    let response = request.call().map_err(|e| trf!("Request failed: {e}", "İstek başarısız: {e}"))?;
    response.into_string().map_err(|e| trf!("Could not read the response: {e}", "Yanıt okunamadı: {e}"))
}

/// En fazla `max_bytes` büyüklüğünde ikili içerik indirir.
pub fn get_bytes(url: &str, max_bytes: u64) -> Result<Vec<u8>, String> {
    let response =
        download_agent()?.get(url).call().map_err(|e| trf!("Download failed: {e}", "İndirme başarısız: {e}"))?;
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
