//! Oxitune ile gelen eklentiler.
//!
//! * [`eq`] — 10 bantlı grafik ekolayzır (ses işleme eklentisi)
//! * [`spectrum`] — spektrum / dalga formu görselleştirici (dinleyici eklenti)
//! * [`lyrics`] — LRC ayrıştırıcı, yerel ve çevrimiçi şarkı sözü kaynağı
//! * [`metadata`] — eksik etiketleri ve albüm kapağını çevrimiçi arar
//! * [`jellyfin`] — kullanıcının Jellyfin sunucusundaki kitaplık ve çalma listeleri
//! * [`upload`] — bu bilgisayardaki bir şarkıyı sunucunun kitaplığına yükler
//! * [`scrobble`] — dinlemeleri ListenBrainz'e bildirir (isteğe bağlı)
//! * [`vinyra`] — şarkı listesini ya da çalma listesini YouTube'da bulup indirir (yt-dlp ile)
//! * [`update`] — GitHub sürümlerinden güncelleme denetimi ve doğrulamalı indirme

pub mod biography;
pub mod eq;
pub mod jellyfin;
pub mod lyrics;
pub mod metadata;
mod net;
pub mod scrobble;
pub mod spectrum;
pub mod update;
pub mod upload;
pub mod vinyra;

pub use biography::Biography;
pub use eq::{preset_label, Equalizer, EqSettings, BAND_FREQUENCIES, MAX_GAIN_DB, PRESETS};
pub use lyrics::{LyricLine, Lyrics};
pub use metadata::OnlineInfo;
pub use spectrum::SpectrumAnalyzer;
