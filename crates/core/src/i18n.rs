//! Arayüz dili. İngilizce varsayılandır; Türkçe seçilebilir.
//!
//! Kullanıcıya gösterilen her metin `tr("English", "Türkçe")` ya da
//! biçimli metinler için `trf!("English {}", "Türkçe {}", değer)` ile yazılır.
//! Dil, süreç genelinde tek bir değerdir (`set_lang`) ve her çizimde okunur,
//! bu yüzden dil değişince arayüz hemen yenilenir.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    En,
    Tr,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Tr];

    /// Dilin kendi dilindeki adı (menüde her zaman böyle görünür).
    pub fn label(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Tr => "Türkçe",
        }
    }

    /// Wikipedia alt alanı gibi yerlerde kullanılan iki harfli kod.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Tr => "tr",
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == Lang::Tr as u8 {
        Lang::Tr
    } else {
        Lang::En
    }
}

/// Verilen dil için doğru metni seçer (genel durumdan bağımsız).
pub fn pick<'a>(lang: Lang, en: &'a str, tr: &'a str) -> &'a str {
    match lang {
        Lang::En => en,
        Lang::Tr => tr,
    }
}

/// Geçerli dile göre metin.
pub fn tr(en: &'static str, tr: &'static str) -> &'static str {
    pick(lang(), en, tr)
}

/// Geçerli dile göre biçimli metin: `trf!("Added {}", "{} eklendi", n)`.
#[macro_export]
macro_rules! trf {
    ($en:literal, $tr:literal $(, $arg:expr)* $(,)?) => {
        match $crate::i18n::lang() {
            $crate::i18n::Lang::Tr => format!($tr $(, $arg)*),
            $crate::i18n::Lang::En => format!($en $(, $arg)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_is_the_default() {
        assert_eq!(Lang::default(), Lang::En);
        assert_eq!(Lang::ALL, [Lang::En, Lang::Tr]);
    }

    #[test]
    fn picks_by_language() {
        assert_eq!(pick(Lang::En, "Play", "Çal"), "Play");
        assert_eq!(pick(Lang::Tr, "Play", "Çal"), "Çal");
        assert_eq!((Lang::En.code(), Lang::Tr.code()), ("en", "tr"));
        assert_eq!((Lang::En.label(), Lang::Tr.label()), ("English", "Türkçe"));
    }

    #[test]
    fn serde_round_trip() {
        let json = serde_json::to_string(&Lang::Tr).unwrap();
        assert_eq!(serde_json::from_str::<Lang>(&json).unwrap(), Lang::Tr);
    }
}
