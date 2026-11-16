//! Biyografi eklentisi: sanatçı hakkında Vikipedi özetini getirir (önce
//! arayüz dilindeki sürüm, bulunamazsa diğeri). Servise yalnızca sanatçı adı gönderilir.

use crate::net;

#[derive(Debug, Clone, PartialEq)]
pub struct Biography {
    pub text: String,
    /// Kaynağın adı, ör. "tr.wikipedia.org".
    pub source: String,
}

const MIN_CHARS: usize = 80;
const MAX_CHARS: usize = 2600;

fn normalize(s: &str) -> String {
    oxitune_core::fold(s).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Sonuçlar içinden başlığı sanatçıyla uyuşan en alakalı sayfanın özeti.
/// Başlık uyuşmuyorsa (ilgisiz bir sayfa) `None`.
pub fn pick_extract(json: &str, artist: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let wanted = normalize(artist);
    if wanted.chars().count() < 2 {
        return None;
    }
    let mut pages: Vec<&serde_json::Value> = value.get("query")?.get("pages")?.as_array()?.iter().collect();
    pages.sort_by_key(|p| p.get("index").and_then(|i| i.as_u64()).unwrap_or(u64::MAX));

    pages.into_iter().find_map(|page| {
        let title = normalize(page.get("title")?.as_str()?);
        let related = title.contains(&wanted) || (title.chars().count() >= 3 && wanted.contains(&title));
        let extract = page.get("extract")?.as_str()?.trim();
        (related && extract.chars().count() >= MIN_CHARS).then(|| shorten(extract))
    })
}

/// Metni en fazla `MAX_CHARS` karaktere, mümkünse bir cümle sonunda keser.
fn shorten(text: &str) -> String {
    if text.chars().count() <= MAX_CHARS {
        return text.to_string();
    }
    let cut: String = text.chars().take(MAX_CHARS).collect();
    match cut.rfind(". ") {
        Some(end) if end > MAX_CHARS / 2 => cut[..=end].to_string(),
        _ => format!("{cut}…"),
    }
}

fn search(lang: &str, artist: &str, keyword: &str) -> Result<Option<String>, String> {
    let url = format!("https://{lang}.wikipedia.org/w/api.php");
    let query = format!("{artist} {keyword}");
    let body = net::get_text(
        &url,
        &[
            ("action", "query"),
            ("generator", "search"),
            ("gsrsearch", query.as_str()),
            ("gsrlimit", "4"),
            ("prop", "extracts"),
            ("exintro", "1"),
            ("explaintext", "1"),
            ("exlimit", "4"),
            ("format", "json"),
            ("formatversion", "2"),
        ],
    )?;
    Ok(body.and_then(|b| pick_extract(&b, artist)))
}

/// Sanatçının biyografisini arar; `prefer` dilindeki Vikipedi önce denenir,
/// bulunamazsa diğeri. Bulunamazsa `Ok(None)`, ağ hatasında `Err`.
pub fn lookup(artist: &str, prefer: oxitune_core::Lang) -> Result<Option<Biography>, String> {
    let artist = artist.trim();
    if artist.is_empty() {
        return Ok(None);
    }
    let order = match prefer {
        oxitune_core::Lang::Tr => [("tr", "müzik"), ("en", "musician band")],
        oxitune_core::Lang::En => [("en", "musician band"), ("tr", "müzik")],
    };
    for (lang, keyword) in order {
        if let Some(text) = search(lang, artist, keyword)? {
            return Ok(Some(Biography { text, source: format!("{lang}.wikipedia.org") }));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(pages: &str) -> String {
        format!(r#"{{"batchcomplete":true,"query":{{"pages":[{pages}]}}}}"#)
    }

    const LONG: &str = "Tarkan Tevetoğlu ya da sahne adıyla Tarkan, Türk şarkıcı-şarkı yazarıdır. 1990'ların başından itibaren pop müziğinde başarılar elde etti.";

    #[test]
    fn picks_the_best_ranked_related_page() {
        let json = response(&format!(
            r#"{{"title":"Karma (albüm)","index":3,"extract":"{LONG}"}},
               {{"title":"Tarkan","index":2,"extract":"{LONG}"}},
               {{"title":"Tarkan (albüm)","index":1,"extract":"Albüm hakkında uzun bir açıklama metni burada yer alır ve yeterince uzundur ki geçerli sayılsın."}}"#
        ));
        // Sıra 1 (albüm) başlığı da "tarkan" içerir; sıralamada o öne geçer.
        assert!(pick_extract(&json, "Tarkan").unwrap().starts_with("Albüm"));
    }

    #[test]
    fn unrelated_or_short_pages_are_rejected() {
        let unrelated = response(&format!(r#"{{"title":"Kuzu","index":1,"extract":"{LONG}"}}"#));
        assert_eq!(pick_extract(&unrelated, "Tarkan"), None);
        let short = response(r#"{"title":"Tarkan","index":1,"extract":"Kısa."}"#);
        assert_eq!(pick_extract(&short, "Tarkan"), None);
        assert_eq!(pick_extract("bozuk", "Tarkan"), None);
        assert_eq!(pick_extract(r#"{"batchcomplete":true}"#, "Tarkan"), None);
        assert_eq!(pick_extract(&unrelated, ""), None);
    }

    #[test]
    fn matching_ignores_case_accents_in_punctuation_and_band_suffixes() {
        let json = response(&format!(r#"{{"title":"CKY (band)","index":1,"extract":"{LONG}"}}"#));
        assert!(pick_extract(&json, "cky").is_some());
        let json = response(&format!(r#"{{"title":"Barış Manço","index":1,"extract":"{LONG}"}}"#));
        assert!(pick_extract(&json, "BARIŞ  MANÇO").is_some());
    }

    #[test]
    fn long_extracts_are_cut_at_a_sentence() {
        let sentence = "Bu bir cümledir ve oldukça uzundur. ";
        let long = sentence.repeat(200);
        let short = shorten(&long);
        assert!(short.chars().count() <= MAX_CHARS);
        assert!(short.ends_with('.'), "{short}");
        assert_eq!(shorten("kısa metin"), "kısa metin");
    }
}
