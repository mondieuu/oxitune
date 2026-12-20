#[allow(unused_imports)]
use crate::{tr, trf};
use std::path::{Path, PathBuf};

use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::items::Timestamp;
use lofty::tag::{Tag, TagType};
use serde::{Deserialize, Serialize};

/// Müzik sunucusundaki karşılık: parça sunucudan geliyorsa doludur.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RemoteRef {
    /// Parçanın sunucudaki kimliği.
    pub id: String,
    /// Kapağı gösterilecek öğe (parçanın kendisi ya da albümü).
    #[serde(default)]
    pub image_id: Option<String>,
    /// Çalma listesindeki satırın kimliği; satırı çıkarmak için gerekir.
    #[serde(default)]
    pub entry: String,
    /// Çözücünün tanımadığı biçim: sunucu mp3'e çevirir.
    #[serde(default)]
    pub transcode: bool,
    /// Albümün sunucudaki kimliği ve albüm sanatçısı (boş olabilir).
    #[serde(default)]
    pub album_id: String,
    #[serde(default)]
    pub album_artist: String,
    /// Sunucudaki favori işareti, çalma sayısı ve son çalınma zamanı (Unix saniyesi).
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub plays: u32,
    #[serde(default)]
    pub last_played: u64,
}

/// Tek bir ses dosyası ve etiketlerinden okunan bilgiler.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub path: PathBuf,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub track_no: Option<u32>,
    /// Çok diskli albümlerde disk numarası.
    #[serde(default)]
    pub disc_no: Option<u32>,
    /// Albümün sanatçısı (derlemelerde parça sanatçısından farklıdır); yoksa boş.
    #[serde(default)]
    pub album_artist: String,
    /// Kitaplığa eklenme zamanı (Unix saniyesi); bilinmiyorsa 0.
    #[serde(default)]
    pub added: u64,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub duration_secs: f64,
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    #[serde(default)]
    pub sample_rate: Option<u32>,
    /// Eksik bilgiler, kapak ve söz için çevrimiçi arama yapıldı mı?
    #[serde(default)]
    pub online_checked: bool,
    /// Çevrimiçi bulunan bilgiler dosyanın etiketlerine yazıldı mı?
    #[serde(default)]
    pub tags_synced: bool,
    /// Sunucudan gelen parçalarda dolu. `path` bu bilgisayardaki dosyayı ya da
    /// (henüz inmemiş olabilecek) önbellek dosyasını gösterir.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteRef>,
}

impl Track {
    /// Dosyayı açıp etiketleri okur. Etiket okunamazsa dosya adından
    /// türetilmiş asgari bir kayıt döner; parça yine de çalınabilir.
    pub fn from_path(path: &Path) -> Track {
        // Dosyanın oluşturulma zamanı: yeniden taramada değişmez.
        let added = std::fs::metadata(path)
            .and_then(|meta| meta.created().or_else(|_| meta.modified()))
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_secs());
        let mut track = Track { path: path.to_path_buf(), added, ..Default::default() };

        if let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) {
            let props = tagged.properties();
            track.duration_secs = props.duration().as_secs_f64();
            track.bitrate_kbps = props.audio_bitrate();
            track.sample_rate = props.sample_rate();

            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                let clean = |s: std::borrow::Cow<str>| s.trim().to_string();
                track.title = tag.title().map(clean).unwrap_or_default();
                track.artist = tag.artist().map(clean).unwrap_or_default();
                track.album = tag.album().map(clean).unwrap_or_default();
                track.genre = tag.genre().map(clean).unwrap_or_default();
                track.track_no = tag.track();
                track.disc_no = tag.disk();
                track.album_artist = tag.get_string(ItemKey::AlbumArtist).map(|s| s.trim().to_string()).unwrap_or_default();
                track.year = tag.date().map(|date| date.year as u32);
            }
        }

        if track.title.is_empty() {
            track.title = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        track
    }

    /// Başlık etiketten değil, dosya adından mı türetildi?
    pub fn title_is_file_name(&self) -> bool {
        self.title.is_empty()
            || self.path.file_stem().is_some_and(|stem| stem.to_string_lossy() == self.title.as_str())
    }

    /// Etiketsiz sanatçı (ve sekme adı) hangi dilde yazılmış olursa olsun.
    pub fn artist_or_unknown(&self) -> &str {
        if self.artist.is_empty() {
            tr("Unknown artist", "Bilinmeyen sanatçı")
        } else {
            &self.artist
        }
    }

    /// Albümlerin gruplandığı sanatçı: albüm sanatçısı, yoksa parçanın sanatçısı.
    pub fn album_artist_or_artist(&self) -> &str {
        let remote = self.remote.as_ref().map(|r| r.album_artist.as_str()).unwrap_or_default();
        [self.album_artist.as_str(), remote, self.artist.as_str()].into_iter().find(|name| !name.is_empty()).unwrap_or_default()
    }

    pub fn album_or_unknown(&self) -> &str {
        if self.album.is_empty() {
            tr("Unknown album", "Bilinmeyen albüm")
        } else {
            &self.album
        }
    }

    /// `needle` başlık, sanatçı veya albümde geçiyor mu? (Büyük/küçük harf ve
    /// Türkçe İ/ı farkı gözetilmez.)
    pub fn matches(&self, needle: &str) -> bool {
        let needle = fold(needle);
        needle.is_empty()
            || fold(&self.title).contains(&needle)
            || fold(&self.artist).contains(&needle)
            || fold(&self.album).contains(&needle)
    }
}

/// "Bilinmeyen sanatçı" etiketinin tüm dillerdeki yazılışı. Sanatçı sekmesinin
/// adı o gün seçili dilde kaydedilir; dil değişince de eşleşmesi için gerekir.
pub fn is_unknown_artist_label(label: &str) -> bool {
    label == "Unknown artist" || label == "Bilinmeyen sanatçı"
}

/// Arama için metni küçük harfe çevirir ve Türkçe harfleri ASCII karşılığına
/// indirir (ı→i, ş→s, ç→c, ğ→g, ü→u, ö→o; Rust'ın `İ` için verdiği birleşik
/// noktalı "i̇" da düzelir). Aranan metin ve aranan alan aynı işlemden
/// geçirilince "baris manco", "Barış Manço" ve "BARIŞ MANÇO" birbirini bulur.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| *c != '\u{307}')
        .map(|c| match c {
            'ı' => 'i',
            'ş' => 's',
            'ç' => 'c',
            'ğ' => 'g',
            'ü' => 'u',
            'ö' => 'o',
            other => other,
        })
        .collect()
}

/// Dosyanın etiketine gömülü şarkı sözünü (varsa) döndürür.
pub fn read_embedded_lyrics(path: &Path) -> Option<String> {
    let tagged = Probe::open(path).ok()?.read().ok()?;
    tagged
        .tags()
        .iter()
        .find_map(|tag| tag.get_string(ItemKey::Lyrics))
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty())
}

/// Dosyanın ReplayGain etiketindeki parça kazancı (dB), ör. "-6.50 dB".
pub fn read_replay_gain(path: &Path) -> Option<f32> {
    let tagged = Probe::open(path).ok()?.read().ok()?;
    tagged.tags().iter().find_map(|tag| tag.get_string(ItemKey::ReplayGainTrackGain)).and_then(parse_gain)
}

fn parse_gain(text: &str) -> Option<f32> {
    let number = text.trim().trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == ' ');
    number.replace(',', ".").parse().ok().filter(|db: &f32| db.is_finite())
}

/// Dosyaya gömülü kapak resminin ham baytları (ön kapak tercih edilir).
pub fn read_embedded_cover(path: &Path) -> Option<Vec<u8>> {
    use lofty::picture::PictureType;
    let tagged = Probe::open(path).ok()?.read().ok()?;
    let pictures: Vec<_> = tagged.tags().iter().flat_map(|tag| tag.pictures()).collect();
    pictures
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures.first())
        .map(|p| p.data().to_vec())
        .filter(|data| !data.is_empty())
}

/// Parçanın klasöründeki `cover.jpg`, `folder.jpg` gibi kapak dosyası.
pub fn find_folder_cover(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    ["cover", "folder", "front", "album"]
        .iter()
        .flat_map(|name| ["jpg", "jpeg", "png"].iter().map(move |ext| dir.join(format!("{name}.{ext}"))))
        .find(|candidate| candidate.is_file())
}

/// Dosyanın etiketlerine yazılacak bilgiler. Yalnızca dosyada boş olan
/// alanlar doldurulur.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TagUpdate {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub year: Option<u32>,
    pub track_no: Option<u32>,
    /// JPEG ya da PNG kapak resmi.
    pub cover: Option<Vec<u8>>,
    pub lyrics: Option<String>,
}

/// Eksik etiketleri, kapağı ve sözü dosyaya yazar; dosyada zaten dolu olan
/// alanlara dokunmaz. Dosya değiştiyse `true` döner.
///
/// Güvenlik için özgün dosya yerinde değiştirilmez: bir kopyası etiketlenir
/// ve kopya üç açıdan doğrulanır — süre aynı mı, yazılan etiketler geri
/// okunabiliyor mu, çözülen ses özgün dosyayla birebir aynı mı. Ancak hepsi
/// tutarsa kopya özgün dosyanın yerine geçirilir; aksi hâlde özgün dosya
/// olduğu gibi kalır.
pub fn write_missing_tags(path: &Path, update: &TagUpdate) -> Result<bool, String> {
    let mut tagged = Probe::open(path)
        .and_then(|p| p.read())
        .map_err(|e| trf!("Could not read the tags: {e}", "Etiketler okunamadı: {e}"))?;
    let original_duration = tagged.properties().duration().as_secs_f64();

    let has_picture = tagged.tags().iter().any(|t| !t.pictures().is_empty());
    let has_lyrics = tagged
        .tags()
        .iter()
        .any(|t| t.get_string(ItemKey::Lyrics).is_some_and(|s| !s.trim().is_empty()));

    let tag_type = tagged.primary_tag_type();
    if tagged.tag(tag_type).is_none() {
        tagged.insert_tag(Tag::new(tag_type));
    }
    let tag = tagged.tag_mut(tag_type).ok_or(tr("Could not create a tag", "Etiket oluşturulamadı"))?;
    // WAV'ın RIFF INFO etiketi resim ve söz taşıyamaz.
    let rich = tag_type != TagType::RiffInfo;
    let mut changed = false;
    let (mut wrote_cover, mut wrote_lyrics) = (false, false);

    let missing = |current: Option<std::borrow::Cow<str>>| current.map_or(true, |s| s.trim().is_empty());
    if !update.title.is_empty() && missing(tag.title()) {
        tag.set_title(update.title.clone());
        changed = true;
    }
    if !update.artist.is_empty() && missing(tag.artist()) {
        tag.set_artist(update.artist.clone());
        changed = true;
    }
    if !update.album.is_empty() && missing(tag.album()) {
        tag.set_album(update.album.clone());
        changed = true;
    }
    if !update.genre.is_empty() && missing(tag.genre()) {
        tag.set_genre(update.genre.clone());
        changed = true;
    }
    if let (Some(year), None) = (update.year, tag.date()) {
        tag.set_date(Timestamp { year: year as u16, ..Default::default() });
        changed = true;
    }
    if let (Some(number), None) = (update.track_no, tag.track()) {
        tag.set_track(number);
        changed = true;
    }
    if let Some(cover) = update.cover.as_ref().filter(|c| rich && !has_picture && !c.is_empty()) {
        let mime = match cover.as_slice() {
            [0xFF, 0xD8, ..] => Some(MimeType::Jpeg),
            [0x89, b'P', b'N', b'G', ..] => Some(MimeType::Png),
            _ => None,
        };
        // Tanınmayan biçimi dosyaya gömme.
        if let Some(mime) = mime {
            tag.push_picture(
                Picture::unchecked(cover.clone()).pic_type(PictureType::CoverFront).mime_type(mime).build(),
            );
            changed = true;
            wrote_cover = true;
        }
    }
    if let Some(lyrics) = update.lyrics.as_ref().filter(|l| rich && !has_lyrics && !l.trim().is_empty()) {
        tag.insert_text(ItemKey::Lyrics, lyrics.clone());
        changed = true;
        wrote_lyrics = true;
    }
    if !changed {
        return Ok(false);
    }

    // Uzantı korunur ki kopyanın biçimi tanınabilsin.
    let file_name = path.file_name().ok_or(tr("Invalid file path", "Geçersiz dosya yolu"))?.to_string_lossy();
    let temp = path.with_file_name(format!(".oxitune-tmp-{file_name}"));
    let outcome = (|| {
        std::fs::copy(path, &temp).map_err(|e| trf!("Could not create a temporary copy: {e}", "Geçici kopya oluşturulamadı: {e}"))?;
        tagged
            .save_to_path(&temp, WriteOptions::default())
            .map_err(|e| trf!("Could not write the tags: {e}", "Etiketler yazılamadı: {e}"))?;
        let check = Probe::open(&temp)
            .and_then(|p| p.read())
            .map_err(|e| trf!("Could not verify the written file: {e}", "Yazılan dosya doğrulanamadı: {e}"))?;
        let new_duration = check.properties().duration().as_secs_f64();
        if (new_duration - original_duration).abs() > 1.0 {
            return Err(trf!("Duration changed ({original_duration:.1} → {new_duration:.1} s); write cancelled", "Süre değişti ({original_duration:.1} → {new_duration:.1} sn); yazma iptal edildi"));
        }

        // Yazılanlar geri okunabiliyor mu? (Kitaplık "başarılı" dese bile
        // bazı dosya yapılarında etiket okunamaz biçimde eklenebiliyor.)
        let written = check.tag(tag_type).ok_or(tr("The written tag could not be read back; write cancelled", "Yazılan etiket geri okunamadı; yazma iptal edildi"))?;
        let filled = |value: Option<std::borrow::Cow<str>>| value.is_some_and(|s| !s.trim().is_empty());
        let text_ok = (update.title.is_empty() || filled(written.title()))
            && (update.artist.is_empty() || filled(written.artist()))
            && (update.album.is_empty() || filled(written.album()))
            && (update.genre.is_empty() || filled(written.genre()));
        let numbers_ok = (update.year.is_none() || written.date().is_some())
            && (update.track_no.is_none() || written.track().is_some());
        let cover_ok = !wrote_cover || check.tags().iter().any(|t| !t.pictures().is_empty());
        let lyrics_ok = !wrote_lyrics || filled(written.get_string(ItemKey::Lyrics).map(Into::into));
        if !(text_ok && numbers_ok && cover_ok && lyrics_ok) {
            return Err(tr("The written tags could not be read back; write cancelled", "Yazılan etiketler geri okunamadı; yazma iptal edildi").into());
        }

        // Ses verisi bit bit aynı kalmalı.
        if let Some(original_audio) = crate::engine::audio_fingerprint(path) {
            let new_audio = crate::engine::audio_fingerprint(&temp);
            if new_audio != Some(original_audio) {
                return Err(tr("The audio data changed; write cancelled", "Ses verisi değişti; yazma iptal edildi").into());
            }
        }
        std::fs::rename(&temp, path).map_err(|e| trf!("Could not replace the file: {e}", "Dosya değiştirilemedi: {e}"))
    })();
    if outcome.is_err() {
        std::fs::remove_file(&temp).ok();
    }
    outcome.map(|()| true)
}

/// Elle düzenlenen etiketler. Bütün alanlar dosyaya olduğu gibi yazılır;
/// boş bırakılan alan dosyadan silinir.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TagEdit {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<u32>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
}

impl TagEdit {
    pub fn of(track: &Track) -> Self {
        TagEdit {
            // Dosya adından türetilmiş başlık etiket sayılmaz.
            title: if track.title_is_file_name() { String::new() } else { track.title.clone() },
            artist: track.artist.clone(),
            album: track.album.clone(),
            album_artist: track.album_artist.clone(),
            genre: track.genre.clone(),
            year: track.year,
            track_no: track.track_no,
            disc_no: track.disc_no,
        }
    }
}

/// Kullanıcının düzenlediği etiketleri dosyaya yazar. `write_missing_tags`
/// gibi önce bir kopyaya yazılır; etiketler geri okunabiliyor ve ses verisi
/// değişmemişse kopya özgün dosyanın yerine geçer.
pub fn write_tags(path: &Path, edit: &TagEdit) -> Result<(), String> {
    let mut tagged = Probe::open(path)
        .and_then(|p| p.read())
        .map_err(|e| trf!("Could not read the tags: {e}", "Etiketler okunamadı: {e}"))?;
    let tag_type = tagged.primary_tag_type();
    if tagged.tag(tag_type).is_none() {
        tagged.insert_tag(Tag::new(tag_type));
    }
    let tag = tagged.tag_mut(tag_type).ok_or(tr("Could not create a tag", "Etiket oluşturulamadı"))?;
    let (title, artist, album) = (edit.title.trim(), edit.artist.trim(), edit.album.trim());
    match title.is_empty() {
        true => tag.remove_title(),
        false => tag.set_title(title.to_string()),
    }
    match artist.is_empty() {
        true => tag.remove_artist(),
        false => tag.set_artist(artist.to_string()),
    }
    match album.is_empty() {
        true => tag.remove_album(),
        false => tag.set_album(album.to_string()),
    }
    match edit.genre.trim() {
        "" => tag.remove_genre(),
        genre => tag.set_genre(genre.to_string()),
    }
    // RIFF INFO (WAV) bu alanı taşıyamaz; kitaplık öyle etiketlerde yok sayar.
    match edit.album_artist.trim() {
        "" => tag.remove_key(ItemKey::AlbumArtist),
        name => {
            tag.insert_text(ItemKey::AlbumArtist, name.to_string());
        }
    }
    match edit.year {
        Some(year) => tag.set_date(Timestamp { year: year.min(9999) as u16, ..Default::default() }),
        None => tag.remove_date(),
    }
    match edit.track_no {
        Some(number) => tag.set_track(number),
        None => tag.remove_track(),
    }
    match edit.disc_no {
        Some(number) => tag.set_disk(number),
        None => tag.remove_disk(),
    }

    let file_name = path.file_name().ok_or(tr("Invalid file path", "Geçersiz dosya yolu"))?.to_string_lossy();
    let temp = path.with_file_name(format!(".oxitune-tmp-{file_name}"));
    let outcome = (|| {
        std::fs::copy(path, &temp).map_err(|e| trf!("Could not create a temporary copy: {e}", "Geçici kopya oluşturulamadı: {e}"))?;
        tagged
            .save_to_path(&temp, WriteOptions::default())
            .map_err(|e| trf!("Could not write the tags: {e}", "Etiketler yazılamadı: {e}"))?;
        let check = Probe::open(&temp)
            .and_then(|p| p.read())
            .map_err(|e| trf!("Could not verify the written file: {e}", "Yazılan dosya doğrulanamadı: {e}"))?;
        let written = check.tag(tag_type);
        let same = |value: Option<std::borrow::Cow<str>>, wanted: &str| value.map(|s| s.trim().to_string()).unwrap_or_default() == wanted;
        let ok = match written {
            Some(tag) => same(tag.title(), title) && same(tag.artist(), artist) && same(tag.album(), album),
            // Bütün alanlar silindiyse etiketin kendisi de kalkmış olabilir.
            None => title.is_empty() && artist.is_empty() && album.is_empty(),
        };
        if !ok {
            return Err(tr("The written tags could not be read back; write cancelled", "Yazılan etiketler geri okunamadı; yazma iptal edildi").to_string());
        }
        if let Some(original_audio) = crate::engine::audio_fingerprint(path) {
            if crate::engine::audio_fingerprint(&temp) != Some(original_audio) {
                return Err(tr("The audio data changed; write cancelled", "Ses verisi değişti; yazma iptal edildi").to_string());
            }
        }
        std::fs::rename(&temp, path).map_err(|e| trf!("Could not replace the file: {e}", "Dosya değiştirilemedi: {e}"))
    })();
    if outcome.is_err() {
        std::fs::remove_file(&temp).ok();
    }
    outcome
}

/// Saniyeyi `d:ss` ya da `s:dd:ss` biçiminde yazar.
pub fn fmt_time(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".into();
    }
    let total = secs as u64;
    let (h, m, s) = (total / 3600, (total / 60) % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_gain_values_are_parsed() {
        assert_eq!(parse_gain("-6.50 dB"), Some(-6.5));
        assert_eq!(parse_gain("+2,1dB"), Some(2.1));
        assert_eq!(parse_gain("0"), Some(0.0));
        assert_eq!(parse_gain("yok"), None);
    }

    #[test]
    fn formats_time() {
        assert_eq!(fmt_time(0.0), "0:00");
        assert_eq!(fmt_time(65.9), "1:05");
        assert_eq!(fmt_time(3725.0), "1:02:05");
        assert_eq!(fmt_time(f64::NAN), "0:00");
    }

    #[test]
    fn missing_file_falls_back_to_file_name() {
        let t = Track::from_path(Path::new("yok/Bir Şarkı.mp3"));
        assert_eq!(t.title, "Bir Şarkı");
        assert_eq!(t.artist_or_unknown(), "Unknown artist");
        assert!(is_unknown_artist_label("Unknown artist") && is_unknown_artist_label("Bilinmeyen sanatçı"));
        assert!(!is_unknown_artist_label("Ajda"));
        assert!(t.title_is_file_name());
        assert!(!Track { title: "Başka".into(), ..t.clone() }.title_is_file_name());
        assert!(read_embedded_cover(&t.path).is_none());
    }

    #[test]
    fn finds_cover_file_next_to_track() {
        let dir = std::env::temp_dir().join(format!("oxitune-cover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let before = find_folder_cover(&dir.join("a.mp3"));
        std::fs::write(dir.join("folder.png"), b"x").unwrap();
        let after = find_folder_cover(&dir.join("a.mp3"));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(before, None);
        assert_eq!(after, Some(dir.join("folder.png")));
    }

    #[test]
    fn fold_handles_turkish_letters() {
        assert_eq!(fold("İki ISIK Işık"), "iki isik isik");
        assert_eq!(fold("Barış MANÇO Göğüs Ürün Öğe"), "baris manco gogus urun oge");
        let t = Track { title: "İki Şarkı".into(), artist: "Barış Manço".into(), ..Default::default() };
        assert!(t.matches("iki") && t.matches("İKİ") && t.matches("ŞARKI") && t.matches("sarki"));
        assert!(t.matches("baris manco") && !t.matches("üç"));
    }

    #[test]
    fn matches_is_case_insensitive() {
        let t = Track {
            title: "Gülpembe".into(),
            artist: "Barış Manço".into(),
            ..Default::default()
        };
        assert!(t.matches("manço"));
        assert!(t.matches(""));
        assert!(!t.matches("tarkan"));
    }
}
