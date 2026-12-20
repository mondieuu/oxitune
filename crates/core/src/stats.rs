//! Dinleme istatistikleri: favoriler, çalma sayısı ve son çalınma zamanı.
//! Parçalar listelere kopyalandığı için bu bilgiler parçanın üzerinde değil,
//! parçayı tanıtan bir anahtarla ayrı tutulur.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::i18n::tr;
use crate::track::Track;

/// İstatistiklerden türetilen, kendiliğinden dolan listeler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SmartKind {
    Favorites,
    MostPlayed,
    RecentlyPlayed,
    RecentlyAdded,
}

/// Favoriler dışındaki akıllı listelerin en fazla parça sayısı.
const SMART_LIMIT: usize = 100;

impl SmartKind {
    pub const ALL: [SmartKind; 4] =
        [SmartKind::Favorites, SmartKind::MostPlayed, SmartKind::RecentlyPlayed, SmartKind::RecentlyAdded];

    pub fn label(self) -> &'static str {
        match self {
            SmartKind::Favorites => tr("Favorites", "Favoriler"),
            SmartKind::MostPlayed => tr("Most played", "En çok dinlenenler"),
            SmartKind::RecentlyPlayed => tr("Recently played", "Son çalınanlar"),
            SmartKind::RecentlyAdded => tr("Recently added", "Son eklenenler"),
        }
    }

    /// Kayıtlarda kullanılan kararlı ad.
    pub fn key(self) -> &'static str {
        match self {
            SmartKind::Favorites => "favorites",
            SmartKind::MostPlayed => "most-played",
            SmartKind::RecentlyPlayed => "recently-played",
            SmartKind::RecentlyAdded => "recently-added",
        }
    }

    pub fn from_key(key: &str) -> Option<SmartKind> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stat {
    pub plays: u32,
    /// Son çalınma zamanı (Unix saniyesi); hiç çalınmadıysa 0.
    pub last_played: u64,
    pub favorite: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    tracks: BTreeMap<String, Stat>,
}

impl Stats {
    /// Sunucudaki parçalar kimlikleriyle, yerel dosyalar yollarıyla tanınır.
    pub fn key(track: &Track) -> String {
        match &track.remote {
            Some(remote) => format!("jf:{}", remote.id),
            None => track.path.to_string_lossy().into_owned(),
        }
    }

    pub fn get(&self, track: &Track) -> Stat {
        self.tracks.get(&Self::key(track)).copied().unwrap_or_default()
    }

    pub fn is_favorite(&self, track: &Track) -> bool {
        self.get(track).favorite
    }

    fn update(&mut self, track: &Track, change: impl FnOnce(&mut Stat)) {
        let key = Self::key(track);
        let mut stat = self.tracks.get(&key).copied().unwrap_or_default();
        change(&mut stat);
        // Boş kayıt tutulmaz.
        if stat == Stat::default() {
            self.tracks.remove(&key);
        } else {
            self.tracks.insert(key, stat);
        }
    }

    pub fn set_favorite(&mut self, track: &Track, on: bool) {
        self.update(track, |stat| stat.favorite = on);
    }

    pub fn record_play(&mut self, track: &Track, now: u64) {
        self.update(track, |stat| {
            stat.plays += 1;
            stat.last_played = now;
        });
    }

    /// Sunucunun bildirdiği favori ve çalma bilgilerini işler. Favoride sunucu
    /// esas alınır (başka cihazda değişmiş olabilir); `keep_favorite`, bu
    /// bilgisayarda az önce değiştirilip sunucuya henüz ulaşmamış olanları korur.
    pub fn absorb_server(&mut self, tracks: &[Track], keep_favorite: impl Fn(&str) -> bool) {
        for track in tracks {
            let Some(remote) = &track.remote else { continue };
            self.update(track, |stat| {
                if !keep_favorite(&remote.id) {
                    stat.favorite = remote.favorite;
                }
                stat.plays = stat.plays.max(remote.plays);
                stat.last_played = stat.last_played.max(remote.last_played);
            });
        }
    }

    /// Kitaplıktan akıllı listenin parçalarını seçer.
    pub fn smart(&self, kind: SmartKind, library: &[Track]) -> Vec<Track> {
        let mut rows: Vec<(Stat, &Track)> = library.iter().map(|t| (self.get(t), t)).collect();
        match kind {
            SmartKind::Favorites => rows.retain(|(stat, _)| stat.favorite),
            SmartKind::MostPlayed => {
                rows.retain(|(stat, _)| stat.plays > 0);
                rows.sort_by_key(|(stat, _)| (std::cmp::Reverse(stat.plays), std::cmp::Reverse(stat.last_played)));
            }
            SmartKind::RecentlyPlayed => {
                rows.retain(|(stat, _)| stat.last_played > 0);
                rows.sort_by_key(|(stat, _)| std::cmp::Reverse(stat.last_played));
            }
            SmartKind::RecentlyAdded => {
                rows.retain(|(_, track)| track.added > 0);
                rows.sort_by_key(|(_, track)| std::cmp::Reverse(track.added));
            }
        }
        if kind != SmartKind::Favorites {
            rows.truncate(SMART_LIMIT);
        }
        rows.into_iter().map(|(_, track)| track.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::RemoteRef;

    fn local(path: &str, added: u64) -> Track {
        Track { path: path.into(), title: path.into(), added, ..Default::default() }
    }

    fn titles(tracks: Vec<Track>) -> Vec<String> {
        tracks.into_iter().map(|t| t.title).collect()
    }

    #[test]
    fn smart_lists_follow_the_statistics() {
        let library = vec![local("a", 30), local("b", 10), local("c", 20), local("d", 0)];
        let mut stats = Stats::default();
        stats.set_favorite(&library[2], true);
        stats.record_play(&library[0], 100);
        stats.record_play(&library[1], 200);
        stats.record_play(&library[1], 300);
        stats.record_play(&library[2], 250);

        assert_eq!(titles(stats.smart(SmartKind::Favorites, &library)), ["c"]);
        assert_eq!(titles(stats.smart(SmartKind::MostPlayed, &library)), ["b", "c", "a"]);
        assert_eq!(titles(stats.smart(SmartKind::RecentlyPlayed, &library)), ["b", "c", "a"]);
        assert_eq!(titles(stats.smart(SmartKind::RecentlyAdded, &library)), ["a", "c", "b"]);
        assert_eq!(stats.get(&library[1]), Stat { plays: 2, last_played: 300, favorite: false });

        // Favoriden çıkan ve hiç çalınmamış parçanın kaydı kalmaz.
        stats.set_favorite(&library[3], true);
        stats.set_favorite(&library[3], false);
        assert_eq!(stats.tracks.len(), 3);
    }

    #[test]
    fn server_values_are_merged() {
        let remote = |favorite, plays| Track {
            path: "cache/x.mp3".into(),
            remote: Some(RemoteRef { id: "x".into(), favorite, plays, last_played: 50, ..Default::default() }),
            ..Default::default()
        };
        let mut stats = Stats::default();
        stats.record_play(&remote(false, 0), 400);
        stats.absorb_server(&[remote(true, 7)], |_| false);
        assert_eq!(stats.get(&remote(false, 0)), Stat { plays: 7, last_played: 400, favorite: true });

        // Az önce burada kaldırılan favori, sunucunun eski yanıtıyla geri gelmez.
        stats.set_favorite(&remote(false, 0), false);
        stats.absorb_server(&[remote(true, 7)], |id| id == "x");
        assert!(!stats.is_favorite(&remote(false, 0)));
        // Yol değişse de (kalite ayarı) sunucu parçası aynı kayıttır.
        let moved = Track { path: "cache/x-96.mp3".into(), ..remote(false, 0) };
        assert_eq!(stats.get(&moved).plays, 7);
    }

    #[test]
    fn kinds_round_trip_through_their_keys() {
        for kind in SmartKind::ALL {
            assert_eq!(SmartKind::from_key(kind.key()), Some(kind));
        }
        assert_eq!(SmartKind::from_key("yok"), None);
    }
}
