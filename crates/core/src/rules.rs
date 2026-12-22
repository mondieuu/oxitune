//! Akıllı listeler ve klasörler. Akıllı listede şarkılar kurallara göre
//! kitaplıktan süzülür; kitaplık değiştikçe kendiliğinden güncellenir. İkisi de
//! yalnızca bu bilgisayarda durur: Jellyfin'de böyle bir liste türü yoktur.

use serde::{Deserialize, Serialize};

use crate::i18n::tr;
use crate::stats::Stats;
use crate::track::{fold, Track};
use crate::trf;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RuleField {
    Artist,
    Album,
    Title,
    #[default]
    Genre,
    YearFrom,
    YearTo,
    Favorite,
    NotFavorite,
    PlayedAtLeast,
    NeverPlayed,
    AddedWithin,
    LongerThan,
    ShorterThan,
}

/// Kuralın yanında ne sorulduğu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleInput {
    Text,
    Genre,
    Number,
    None,
}

impl RuleField {
    pub const ALL: [RuleField; 13] = [
        RuleField::Artist,
        RuleField::Album,
        RuleField::Title,
        RuleField::Genre,
        RuleField::YearFrom,
        RuleField::YearTo,
        RuleField::Favorite,
        RuleField::NotFavorite,
        RuleField::PlayedAtLeast,
        RuleField::NeverPlayed,
        RuleField::AddedWithin,
        RuleField::LongerThan,
        RuleField::ShorterThan,
    ];

    pub fn input(self) -> RuleInput {
        match self {
            RuleField::Artist | RuleField::Album | RuleField::Title => RuleInput::Text,
            RuleField::Genre => RuleInput::Genre,
            RuleField::Favorite | RuleField::NotFavorite | RuleField::NeverPlayed => RuleInput::None,
            _ => RuleInput::Number,
        }
    }

    pub fn default_number(self) -> u32 {
        match self {
            RuleField::YearFrom => 2010,
            RuleField::YearTo => 2009,
            RuleField::PlayedAtLeast | RuleField::LongerThan => 5,
            RuleField::AddedWithin => 30,
            RuleField::ShorterThan => 3,
            _ => 0,
        }
    }

    /// Sayının alabileceği en küçük ve en büyük değer.
    pub fn number_range(self) -> (u32, u32) {
        match self {
            RuleField::YearFrom | RuleField::YearTo => (1900, 2100),
            _ => (1, 365),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RuleField::Artist => tr("Artist contains", "Sanatçıda geçen"),
            RuleField::Album => tr("Album contains", "Albümde geçen"),
            RuleField::Title => tr("Title contains", "Şarkı adında geçen"),
            RuleField::Genre => tr("Genre is", "Tür"),
            RuleField::YearFrom => tr("Year from", "Bu yıldan yeni"),
            RuleField::YearTo => tr("Year up to", "Bu yıldan eski"),
            RuleField::Favorite => tr("Is a favorite", "Favorilerde olan"),
            RuleField::NotFavorite => tr("Is not a favorite", "Favorilerde olmayan"),
            RuleField::PlayedAtLeast => tr("Played at least", "En az şu kadar çalınan"),
            RuleField::NeverPlayed => tr("Never played", "Hiç çalınmayan"),
            RuleField::AddedWithin => tr("Added in the last", "Son günlerde eklenen"),
            RuleField::LongerThan => tr("Longer than", "Şundan uzun"),
            RuleField::ShorterThan => tr("Shorter than", "Şundan kısa"),
        }
    }

    pub fn number_text(self, n: u32) -> String {
        match self {
            RuleField::PlayedAtLeast if n == 1 => tr("1 time", "1 kez").into(),
            RuleField::PlayedAtLeast => trf!("{n} times", "{n} kez"),
            RuleField::AddedWithin if n == 1 => tr("1 day", "1 gün").into(),
            RuleField::AddedWithin => trf!("{n} days", "{n} gün"),
            RuleField::LongerThan | RuleField::ShorterThan if n == 1 => tr("1 minute", "1 dakika").into(),
            RuleField::LongerThan | RuleField::ShorterThan => trf!("{n} minutes", "{n} dakika"),
            _ => n.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RuleOrder {
    #[default]
    Title,
    Artist,
    Newest,
    MostPlayed,
    RecentlyPlayed,
}

impl RuleOrder {
    pub const ALL: [RuleOrder; 5] =
        [RuleOrder::Title, RuleOrder::Artist, RuleOrder::Newest, RuleOrder::MostPlayed, RuleOrder::RecentlyPlayed];

    pub fn label(self) -> &'static str {
        match self {
            RuleOrder::Title => tr("Title", "Ada göre"),
            RuleOrder::Artist => tr("Artist", "Sanatçıya göre"),
            RuleOrder::Newest => tr("Newest first", "Son eklenen önce"),
            RuleOrder::MostPlayed => tr("Most played first", "En çok çalınan önce"),
            RuleOrder::RecentlyPlayed => tr("Recently played first", "Son çalınan önce"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub field: RuleField,
    pub text: String,
    pub number: u32,
}

impl Rule {
    /// Metin bekleyip boş bırakılan kural yok sayılır.
    pub fn is_ready(&self) -> bool {
        match self.field.input() {
            RuleInput::Text | RuleInput::Genre => !self.text.trim().is_empty(),
            RuleInput::Number | RuleInput::None => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleList {
    pub id: String,
    pub name: String,
    /// Bütün kurallara mı uymalı, herhangi birine mi?
    pub match_all: bool,
    pub rules: Vec<Rule>,
    pub order: RuleOrder,
    /// En fazla parça sayısı; 0 sınırsız.
    pub limit: usize,
}

impl Default for RuleList {
    fn default() -> Self {
        RuleList { id: String::new(), name: String::new(), match_all: true, rules: vec![Rule::default()], order: RuleOrder::Title, limit: 0 }
    }
}

/// Aranan her kelime metinde geçiyor mu? `words` önceden `fold` edilmiştir.
fn contains(words: &str, text: &str) -> bool {
    let text = fold(text);
    words.split_whitespace().all(|word| text.contains(word))
}

impl RuleList {
    /// Kurallara uyan parçalar. `now`: Unix saniyesi ("son günlerde eklenen" için).
    pub fn tracks(&self, library: &[Track], stats: &Stats, now: u64) -> Vec<Track> {
        let active: Vec<(&Rule, String)> = self.rules.iter().filter(|r| r.is_ready()).map(|r| (r, fold(&r.text))).collect();
        let fits = |(rule, words): &(&Rule, String), t: &Track| {
            let n = rule.number;
            match rule.field {
                RuleField::Artist => contains(words, &t.artist),
                RuleField::Album => contains(words, &t.album),
                RuleField::Title => contains(words, &t.title),
                RuleField::Genre => t.genre == rule.text,
                RuleField::YearFrom => t.year.is_some_and(|y| y > 0 && y >= n),
                RuleField::YearTo => t.year.is_some_and(|y| y > 0 && y <= n),
                RuleField::Favorite => stats.is_favorite(t),
                RuleField::NotFavorite => !stats.is_favorite(t),
                RuleField::PlayedAtLeast => stats.get(t).plays >= n,
                RuleField::NeverPlayed => stats.get(t).plays == 0,
                RuleField::AddedWithin => t.added > 0 && t.added >= now.saturating_sub(n as u64 * 86_400),
                RuleField::LongerThan => t.duration_secs > n as f64 * 60.0,
                RuleField::ShorterThan => t.duration_secs > 0.0 && t.duration_secs < n as f64 * 60.0,
            }
        };
        let mut found: Vec<Track> = library
            .iter()
            .filter(|t| {
                active.is_empty() || if self.match_all { active.iter().all(|r| fits(r, t)) } else { active.iter().any(|r| fits(r, t)) }
            })
            .cloned()
            .collect();
        match self.order {
            RuleOrder::Title => found.sort_by_cached_key(|t| fold(&t.title)),
            RuleOrder::Artist => found.sort_by_cached_key(|t| (fold(&t.artist), fold(&t.title))),
            RuleOrder::Newest => found.sort_by_key(|t| std::cmp::Reverse(t.added)),
            RuleOrder::MostPlayed => found.sort_by_cached_key(|t| std::cmp::Reverse(stats.get(t).plays)),
            RuleOrder::RecentlyPlayed => {
                found.retain(|t| stats.get(t).last_played > 0);
                found.sort_by_cached_key(|t| std::cmp::Reverse(stats.get(t).last_played));
            }
        }
        if self.limit > 0 {
            found.truncate(self.limit);
        }
        found
    }
}

/// Çalma listelerini gruplayan klasör; listelerin kendisi olduğu gibi kalır.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub id: String,
    pub name: String,
    /// İçindeki listelerin kararlı adları (ör. `list:<kimlik>`).
    pub lists: Vec<String>,
}

/// Bir kullanıcının akıllı listeleri ve klasörleri.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Collections {
    pub rules: Vec<RuleList>,
    pub folders: Vec<Folder>,
}

impl Collections {
    /// Listeyi klasöre taşır; `folder` yoksa bulunduğu klasörden çıkarır.
    pub fn move_list(&mut self, list: &str, folder: Option<&str>) {
        for f in &mut self.folders {
            f.lists.retain(|l| l != list);
        }
        if let Some(target) = folder.and_then(|id| self.folders.iter_mut().find(|f| f.id == id)) {
            target.lists.push(list.to_string());
        }
    }

    pub fn folder_of(&self, list: &str) -> Option<&Folder> {
        self.folders.iter().find(|f| f.lists.iter().any(|l| l == list))
    }

    /// Adıyla tanınan (yerel) listenin adı değişince klasördeki yeri korunur.
    pub fn rename_list(&mut self, old: &str, new: &str) {
        for list in self.folders.iter_mut().flat_map(|f| f.lists.iter_mut()).filter(|l| *l == old) {
            *list = new.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_700_000_000;

    fn song(title: &str, artist: &str, genre: &str, year: u32, days_ago: u64, secs: f64) -> Track {
        Track {
            path: title.into(),
            title: title.into(),
            artist: artist.into(),
            genre: genre.into(),
            year: (year > 0).then_some(year),
            added: NOW - days_ago * 86_400,
            duration_secs: secs,
            ..Default::default()
        }
    }

    fn library() -> Vec<Track> {
        vec![
            song("Çınar", "Ada Öz", "Rock", 2008, 400, 200.0),
            song("Işık", "Ilgaz Deniz", "Pop", 2019, 5, 100.0),
            song("Deniz", "Ilgaz Deniz", "Rock", 2021, 40, 600.0),
            song("Adsız", "Efe Can", "", 0, 1, 0.0),
        ]
    }

    fn titles(list: &RuleList, stats: &Stats) -> Vec<String> {
        list.tracks(&library(), stats, NOW).into_iter().map(|t| t.title).collect()
    }

    fn rule(field: RuleField, text: &str, number: u32) -> Rule {
        Rule { field, text: text.into(), number }
    }

    fn list(rules: Vec<Rule>) -> RuleList {
        RuleList { rules, ..Default::default() }
    }

    #[test]
    fn each_field_filters_the_library() {
        let stats = Stats::default();
        let one = |field, text: &str, number| titles(&list(vec![rule(field, text, number)]), &stats);
        assert_eq!(one(RuleField::Artist, "ILGAZ", 0), ["Deniz", "Işık"]);
        assert_eq!(one(RuleField::Title, "cinar", 0), ["Çınar"]);
        assert_eq!(one(RuleField::Genre, "Rock", 0), ["Çınar", "Deniz"]);
        assert_eq!(one(RuleField::YearFrom, "", 2019), ["Deniz", "Işık"]);
        // Yılı bilinmeyen şarkı "eski" sayılmaz.
        assert_eq!(one(RuleField::YearTo, "", 2009), ["Çınar"]);
        assert_eq!(one(RuleField::AddedWithin, "", 30), ["Adsız", "Işık"]);
        assert_eq!(one(RuleField::LongerThan, "", 5), ["Deniz"]);
        assert_eq!(one(RuleField::ShorterThan, "", 3), ["Işık"]);
        assert_eq!(one(RuleField::NeverPlayed, "", 0).len(), 4);
    }

    #[test]
    fn rules_combine_and_empty_ones_are_ignored() {
        let stats = Stats::default();
        let mut both = list(vec![rule(RuleField::Genre, "Rock", 0), rule(RuleField::YearFrom, "", 2010), rule(RuleField::Artist, "  ", 0)]);
        assert_eq!(titles(&both, &stats), ["Deniz"]);
        both.match_all = false;
        assert_eq!(titles(&both, &stats), ["Çınar", "Deniz", "Işık"]);
        assert_eq!(titles(&list(vec![Rule::default()]), &stats).len(), 4);
    }

    #[test]
    fn order_and_limit_use_the_statistics() {
        let songs = library();
        let mut stats = Stats::default();
        stats.record_play(&songs[0], 50);
        stats.record_play(&songs[2], 10);
        stats.record_play(&songs[2], 20);
        stats.set_favorite(&songs[1], true);
        let mut all = RuleList { order: RuleOrder::RecentlyPlayed, ..list(vec![]) };
        assert_eq!(titles(&all, &stats), ["Çınar", "Deniz"]);
        all.order = RuleOrder::MostPlayed;
        all.limit = 1;
        assert_eq!(titles(&all, &stats), ["Deniz"]);
        assert_eq!(titles(&list(vec![rule(RuleField::Favorite, "", 0)]), &stats), ["Işık"]);
        assert_eq!(titles(&list(vec![rule(RuleField::PlayedAtLeast, "", 2)]), &stats), ["Deniz"]);
    }

    #[test]
    fn a_list_lives_in_one_folder_at_most() {
        let folder = |id: &str| Folder { id: id.into(), name: id.into(), lists: Vec::new() };
        let mut all = Collections { folders: vec![folder("a"), folder("b")], ..Default::default() };
        all.move_list("list:1", Some("a"));
        all.move_list("list:1", Some("b"));
        assert_eq!(all.folder_of("list:1").map(|f| f.id.as_str()), Some("b"));
        assert!(all.folders[0].lists.is_empty());
        all.rename_list("list:1", "list:2");
        assert!(all.folder_of("list:2").is_some());
        all.move_list("list:2", None);
        assert!(all.folder_of("list:2").is_none());
    }

    #[test]
    fn saved_rules_survive_a_round_trip() {
        let saved = RuleList { id: "x".into(), name: "Yeni rock".into(), limit: 50, ..list(vec![rule(RuleField::YearFrom, "", 2015)]) };
        let text = serde_json::to_string(&saved).unwrap();
        assert_eq!(serde_json::from_str::<RuleList>(&text).unwrap(), saved);
    }
}
