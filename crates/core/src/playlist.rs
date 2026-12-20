#[allow(unused_imports)]
use crate::{tr, trf};
use serde::{Deserialize, Serialize};

use crate::stats::SmartKind;
use crate::track::{is_unknown_artist_label, Track};

/// Sekmenin türü. Dinamik sekmelerin içeriği kütüphaneden türetilir; elle
/// parça eklenip çıkarılamaz.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaylistKind {
    /// Kullanıcının kendi çalma listesi.
    #[default]
    Normal,
    /// Kütüphanedeki tüm şarkılar.
    AllSongs,
    /// Kütüphanedeki tek bir sanatçının şarkıları.
    Artist(String),
    /// Dinleme istatistiklerinden türeyen liste (favoriler, en çok dinlenenler…).
    /// İçeriğini uygulama doldurur; `includes` bunlar için `false` döner.
    Smart(SmartKind),
}

impl PlaylistKind {
    pub fn is_dynamic(&self) -> bool {
        *self != PlaylistKind::Normal
    }

    /// Kütüphane parçası bu dinamik sekmede yer alır mı?
    pub fn includes(&self, track: &Track) -> bool {
        match self {
            PlaylistKind::Normal | PlaylistKind::Smart(_) => false,
            PlaylistKind::AllSongs => true,
            // Etiketsiz sanatçının sekme adı hangi dilde kaydedilmiş olursa olsun eşleşir.
            PlaylistKind::Artist(name) => {
                if track.artist.is_empty() {
                    is_unknown_artist_label(name)
                } else {
                    track.artist == *name
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Playlist {
    pub name: String,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub kind: PlaylistKind,
    /// Müzik sunucusundaki listenin kimliği; yalnızca yerel listelerde boş.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_id: Option<String>,
    /// Sunucudaki liste kapağının sürüm etiketi; kapağı yoksa boş.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_tag: Option<String>,
}

impl Playlist {
    pub fn new(name: impl Into<String>) -> Self {
        Playlist {
            name: name.into(),
            tracks: Vec::new(),
            kind: PlaylistKind::Normal,
            server_id: None, image_tag: None,
        }
    }

    pub fn all_songs() -> Self {
        Playlist {
            name: tr("All songs", "Tüm şarkılar").into(),
            tracks: Vec::new(),
            kind: PlaylistKind::AllSongs,
            server_id: None, image_tag: None,
        }
    }

    pub fn smart(kind: SmartKind) -> Self {
        Playlist { kind: PlaylistKind::Smart(kind), ..Playlist::new(kind.label()) }
    }

    pub fn artist(name: impl Into<String>) -> Self {
        let name = name.into();
        Playlist {
            name: name.clone(),
            tracks: Vec::new(),
            kind: PlaylistKind::Artist(name),
            server_id: None, image_tag: None,
        }
    }

    /// Sekmede gösterilecek ad. Dinamik sekmelerin adı geçerli dilde üretilir
    /// (kayıtlı ad başka dilde olabilir).
    pub fn display_name(&self) -> String {
        match &self.kind {
            PlaylistKind::AllSongs => tr("All songs", "Tüm şarkılar").to_string(),
            PlaylistKind::Smart(kind) => kind.label().to_string(),
            PlaylistKind::Artist(name) if is_unknown_artist_label(name) => {
                tr("Unknown artist", "Bilinmeyen sanatçı").to_string()
            }
            _ => self.name.clone(),
        }
    }

    pub fn total_duration(&self) -> f64 {
        self.tracks.iter().map(|t| t.duration_secs).sum()
    }
}

/// Parça bittiğinde ya da İleri/Geri'ye basıldığında sıradaki parçanın seçimi.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaybackOrder {
    #[default]
    Default,
    RepeatPlaylist,
    RepeatTrack,
    Shuffle,
}

impl PlaybackOrder {
    pub const ALL: [PlaybackOrder; 4] = [
        PlaybackOrder::Default,
        PlaybackOrder::RepeatPlaylist,
        PlaybackOrder::RepeatTrack,
        PlaybackOrder::Shuffle,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PlaybackOrder::Default => tr("In order", "Sırayla"),
            PlaybackOrder::RepeatPlaylist => tr("Repeat playlist", "Listeyi tekrarla"),
            PlaybackOrder::RepeatTrack => tr("Repeat track", "Parçayı tekrarla"),
            PlaybackOrder::Shuffle => tr("Shuffle", "Karışık"),
        }
    }

    /// `current` konumundan sonra çalınacak indeks.
    ///
    /// `auto`: parça kendiliğinden bittiyse `true`, kullanıcı İleri'ye bastıysa
    /// `false` (bu durumda "parçayı tekrarla" bir sonrakine geçer).
    /// `random`: karışık çalma için herhangi bir rastgele sayı.
    pub fn next(self, current: Option<usize>, len: usize, auto: bool, random: u64) -> Option<usize> {
        if len == 0 {
            return None;
        }
        let Some(cur) = current else {
            return Some(match self {
                PlaybackOrder::Shuffle => (random % len as u64) as usize,
                _ => 0,
            });
        };
        match self {
            PlaybackOrder::Default => (cur + 1 < len).then_some(cur + 1),
            PlaybackOrder::RepeatPlaylist => Some((cur + 1) % len),
            PlaybackOrder::RepeatTrack if auto => Some(cur.min(len - 1)),
            PlaybackOrder::RepeatTrack => Some((cur + 1) % len),
            PlaybackOrder::Shuffle => {
                if len == 1 {
                    return Some(0);
                }
                // Aynı parçayı arka arkaya seçme.
                let pick = (random % (len as u64 - 1)) as usize;
                Some(if pick >= cur { pick + 1 } else { pick })
            }
        }
    }

    pub fn previous(self, current: Option<usize>, len: usize, random: u64) -> Option<usize> {
        if len == 0 {
            return None;
        }
        let Some(cur) = current else { return Some(0) };
        match self {
            PlaybackOrder::Shuffle => self.next(current, len, false, random),
            PlaybackOrder::Default => Some(cur.saturating_sub(1)),
            _ => Some((cur + len - 1) % len),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_kinds_select_tracks_from_the_library() {
        let track = |artist: &str| Track { artist: artist.into(), ..Default::default() };
        let (a, b, unknown) = (track("Ajda"), track("Barış"), track(""));

        assert!(!PlaylistKind::Normal.includes(&a));
        assert!(PlaylistKind::AllSongs.includes(&unknown));
        assert!(PlaylistKind::Artist("Ajda".into()).includes(&a));
        assert!(!PlaylistKind::Artist("Ajda".into()).includes(&b));
        // Etiketsiz sanatçı sekmesi hangi dilde kaydedilmiş olursa olsun eşleşir.
        assert!(PlaylistKind::Artist("Bilinmeyen sanatçı".into()).includes(&unknown));
        assert!(PlaylistKind::Artist("Unknown artist".into()).includes(&unknown));
        assert!(!PlaylistKind::Artist("Unknown artist".into()).includes(&a));
        assert!(PlaylistKind::AllSongs.is_dynamic() && !PlaylistKind::Normal.is_dynamic());
    }

    #[test]
    fn dynamic_tabs_are_named_in_the_current_language() {
        // Varsayılan dil İngilizce; testler genel dili değiştirmez.
        assert_eq!(Playlist::all_songs().display_name(), "All songs");
        assert_eq!(Playlist::artist("Bilinmeyen sanatçı").display_name(), "Unknown artist");
        assert_eq!(Playlist::artist("Ajda").display_name(), "Ajda");
        assert_eq!(Playlist::new("Benim listem").display_name(), "Benim listem");
    }

    #[test]
    fn old_saved_playlists_load_as_normal() {
        let old: Playlist = serde_json::from_str(r#"{"name":"Eski","tracks":[]}"#).unwrap();
        assert_eq!(old.kind, PlaylistKind::Normal);
        let saved = serde_json::to_string(&Playlist::artist("Ajda")).unwrap();
        let back: Playlist = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.kind, PlaylistKind::Artist("Ajda".into()));
    }

    #[test]
    fn default_order_stops_at_end() {
        let o = PlaybackOrder::Default;
        assert_eq!(o.next(Some(0), 3, true, 0), Some(1));
        assert_eq!(o.next(Some(2), 3, true, 0), None);
        assert_eq!(o.next(None, 3, true, 0), Some(0));
        assert_eq!(o.next(None, 0, true, 0), None);
        assert_eq!(o.previous(Some(0), 3, 0), Some(0));
    }

    #[test]
    fn repeat_modes() {
        assert_eq!(PlaybackOrder::RepeatPlaylist.next(Some(2), 3, true, 0), Some(0));
        assert_eq!(PlaybackOrder::RepeatPlaylist.previous(Some(0), 3, 0), Some(2));
        assert_eq!(PlaybackOrder::RepeatTrack.next(Some(1), 3, true, 0), Some(1));
        assert_eq!(PlaybackOrder::RepeatTrack.next(Some(1), 3, false, 0), Some(2));
    }

    #[test]
    fn shuffle_never_repeats_current() {
        for r in 0..50u64 {
            let n = PlaybackOrder::Shuffle.next(Some(2), 5, true, r).unwrap();
            assert!(n < 5 && n != 2);
        }
        assert_eq!(PlaybackOrder::Shuffle.next(Some(0), 1, true, 7), Some(0));
    }
}
