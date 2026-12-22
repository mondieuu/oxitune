//! Ana sayfa rafları, akıllı listeler, klasörler, favori albüm ve sanatçılar,
//! son aramalar. Burada veri ve eylemler durur; çizim `home` ve `rules` içindedir.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use oxitune_core::{fold, tr, trf, Collections, Folder, RuleList, Stats, Track};
use oxitune_plugins::jellyfin::ListOp;
use serde::{Deserialize, Serialize};

use super::{album_key, Card, ListId, Tab, View};
use crate::app::{unix_now, App};

/// Ana sayfadaki bir rafta en fazla bu kadar albüm durur.
const SHELF: usize = 12;
const MAX_SEARCHES: usize = 8;

/// Oturumlar arasında saklanan, yalnızca bu bilgisayara ait bilgiler.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub collections: Collections,
    /// Son aramalar, en yenisi başta.
    pub searches: Vec<String>,
    /// Favori albüm ve sanatçılar (`loved_key`).
    pub loved: BTreeSet<String>,
    /// Sanatçıların sunucudaki kimlikleri; favorilemek için gerekir.
    pub artist_ids: BTreeMap<String, String>,
}

/// Favori albüm ya da sanatçının kararlı adı. Sanatçı adları sunucuda ve
/// etiketlerde farklı büyüklükte yazılmış olabilir.
pub fn loved_key(view: &View) -> String {
    match view {
        View::Artist(name) => format!("artist:{}", fold(name)),
        other => other.key(),
    }
}

/// Aramayı listenin başına koyar; yarım kalmış aynı arama tekrarlanmaz.
pub fn remember(searches: &mut Vec<String>, text: &str) {
    let text = text.trim();
    if text.chars().count() < 2 {
        return;
    }
    searches.retain(|s| fold(s) != fold(text));
    searches.insert(0, text.to_string());
    searches.truncate(MAX_SEARCHES);
}

/// Albümleri, parçalarının en yüksek `value` değerine göre sıralar; 0 olanlar girmez.
fn ranked(albums: &[Card], tracks: &[Track], value: impl Fn(&Track) -> u64) -> Vec<Card> {
    let mut best: HashMap<String, u64> = HashMap::new();
    for track in tracks {
        let at = value(track);
        if let Some(key) = album_key(track).filter(|_| at > 0) {
            let slot = best.entry(key).or_default();
            *slot = (*slot).max(at);
        }
    }
    let mut found: Vec<(u64, &Card)> = albums
        .iter()
        .filter_map(|card| match &card.view {
            View::Album(key) => Some((*best.get(key)?, card)),
            _ => None,
        })
        .collect();
    found.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    found.into_iter().take(SHELF).map(|(_, card)| card.clone()).collect()
}

pub fn recent_albums(albums: &[Card], tracks: &[Track], stats: &Stats) -> Vec<Card> {
    ranked(albums, tracks, |t| stats.get(t).last_played)
}

pub fn new_albums(albums: &[Card], tracks: &[Track]) -> Vec<Card> {
    ranked(albums, tracks, |t| t.added)
}

/// Sanatçının parçalarının geçtiği albümler, yenisi başta.
pub fn artist_albums(albums: &[Card], songs: &[Track]) -> Vec<Card> {
    let keys: HashSet<String> = songs.iter().filter_map(album_key).collect();
    let mut found: Vec<Card> = albums.iter().filter(|c| matches!(&c.view, View::Album(key) if keys.contains(key))).cloned().collect();
    found.sort_by_key(|c| std::cmp::Reverse(c.year));
    found
}

/// Kapakta gösterilecek, farklı albümlerden en çok dört parça.
pub fn covers_of(songs: &[Track]) -> Vec<std::path::PathBuf> {
    let mut albums = HashSet::new();
    songs.iter().filter(|t| albums.insert(album_key(t))).take(4).map(|t| t.path.clone()).collect()
}

pub fn lists_text(count: usize) -> String {
    if count == 1 {
        tr("1 playlist", "1 liste").to_string()
    } else {
        trf!("{count} playlists", "{count} liste")
    }
}

impl App {
    // ---------------------------------------------------------------- favoriler

    pub(super) fn can_love(view: &View) -> bool {
        matches!(view, View::Album(_) | View::Artist(_))
    }

    pub(super) fn is_loved(&self, view: &View) -> bool {
        self.phone.kept.loved.contains(&loved_key(view))
    }

    pub(super) fn toggle_loved(&mut self, view: &View) {
        let key = loved_key(view);
        let on = !self.phone.kept.loved.remove(&key);
        if on {
            self.phone.kept.loved.insert(key.clone());
        }
        // Sunucudaki albüm ve sanatçı orada da favori olur; gerisi bu bilgisayarda kalır.
        let id = match view {
            View::Album(id) => {
                let known = |t: &Track| t.remote.as_ref().is_some_and(|r| r.album_id == *id);
                self.library.tracks.iter().any(known).then(|| id.clone())
            }
            _ => self.phone.kept.artist_ids.get(&key).cloned(),
        };
        if let Some(id) = id {
            self.send_favorite_id(id, on);
        }
        self.phone.rev += 1;
        self.notify(if on { tr("Added to Favorites", "Favorilere eklendi") } else { tr("Removed from Favorites", "Favorilerden çıkarıldı") });
    }

    // ---------------------------------------------------------------- arama

    pub(super) fn remember_search(&mut self) {
        let query = self.phone.query.clone();
        remember(&mut self.phone.kept.searches, &query);
    }

    // ---------------------------------------------------------------- akıllı listeler

    pub(super) fn rule(&self, id: &str) -> Option<&RuleList> {
        self.phone.kept.collections.rules.iter().find(|r| r.id == id)
    }

    pub(super) fn rule_tracks(&self, rule: &RuleList) -> Vec<Track> {
        rule.tracks(&self.library.tracks, &self.stats, unix_now())
    }

    /// Kural düzenleme ekranını açar; `id` yoksa yeni bir akıllı liste için.
    pub(super) fn open_rule_editor(&mut self, id: Option<&str>) {
        let rule = id.and_then(|id| self.rule(id)).cloned().unwrap_or_default();
        self.phone.visit += 1;
        self.phone.draft = rule;
        if self.phone.draft.rules.is_empty() {
            self.phone.draft.rules.push(Default::default());
        }
        self.phone.rule_slide.set(true, &self.ctx);
    }

    pub(super) fn save_rule(&mut self) {
        let mut rule = self.phone.draft.clone();
        rule.name = rule.name.trim().to_string();
        if rule.name.is_empty() {
            return;
        }
        self.phone.rule_slide.set(false, &self.ctx);
        let name = rule.name.clone();
        let rules = &mut self.phone.kept.collections.rules;
        match rules.iter_mut().find(|r| r.id == rule.id) {
            Some(old) => *old = rule,
            None => {
                rule.id = crate::state::random_id();
                rules.push(rule);
            }
        }
        self.stats_changed();
        self.notify(trf!("“{name}” saved", "“{name}” kaydedildi"));
    }

    pub(super) fn delete_rule(&mut self, id: &str) {
        let view = View::Rule(id.to_string());
        if self.is_pinned(&view) {
            self.unpin_download(&view);
        }
        self.leave(&view);
        self.phone.kept.collections.move_list(&view.key(), None);
        self.phone.kept.collections.rules.retain(|r| r.id != id);
        self.phone.rev += 1;
    }

    // ---------------------------------------------------------------- klasörler

    pub(super) fn folder(&self, id: &str) -> Option<&Folder> {
        self.phone.kept.collections.folders.iter().find(|f| f.id == id)
    }

    /// Klasördeki listelerin kartları; silinmiş olanlar atlanır.
    pub(super) fn folder_content(&self, folder: &Folder) -> Vec<Card> {
        folder.lists.iter().filter_map(|key| self.card(&View::from_key(key)?)).collect()
    }

    pub(super) fn folder_cards(&self) -> Vec<Card> {
        let folders = &self.phone.kept.collections.folders;
        let mut cards: Vec<Card> = folders
            .iter()
            .map(|f| Card {
                view: View::Folder(f.id.clone()),
                title: f.name.clone(),
                artist: String::new(),
                count: self.folder_content(f).len(),
                secs: 0.0,
                year: 0,
                covers: Vec::new(),
            })
            .collect();
        cards.sort_by_cached_key(|c| fold(&c.title));
        cards
    }

    /// Klasör oluşturur; `with` verilirse o liste içine taşınır.
    pub(super) fn create_folder(&mut self, name: &str, with: Option<&View>) {
        let folder = Folder { id: crate::state::random_id(), name: name.trim().to_string(), lists: Vec::new() };
        let id = folder.id.clone();
        self.phone.kept.collections.folders.push(folder);
        if let Some(list) = with {
            self.phone.kept.collections.move_list(&list.key(), Some(&id));
        }
        self.notify(trf!("“{}” created", "“{}” oluşturuldu", name.trim()));
    }

    pub(super) fn rename_folder(&mut self, id: &str, name: &str) {
        if let Some(folder) = self.phone.kept.collections.folders.iter_mut().find(|f| f.id == id) {
            folder.name = name.trim().to_string();
        }
    }

    pub(super) fn delete_folder(&mut self, id: &str) {
        self.leave(&View::Folder(id.to_string()));
        self.phone.kept.collections.folders.retain(|f| f.id != id);
    }

    pub(super) fn move_to_folder(&mut self, list: &View, folder: Option<&str>) {
        self.phone.kept.collections.move_list(&list.key(), folder);
        match folder.and_then(|id| self.folder(id)).map(|f| f.name.clone()) {
            Some(name) => self.notify(trf!("Moved to “{name}”", "“{name}” klasörüne taşındı")),
            None => self.notify(tr("Removed from the folder", "Klasörden çıkarıldı")),
        }
    }

    // ---------------------------------------------------------------- liste kapağı

    pub(super) fn pick_list_cover(&mut self, id: &str) {
        let dialog = rfd::FileDialog::new().add_filter(tr("Pictures", "Resimler"), &["jpg", "jpeg", "png"]);
        let Some(file) = dialog.pick_file() else { return };
        let jpeg = std::fs::read(file).ok().and_then(|bytes| {
            let picture = image::load_from_memory(&bytes).ok()?.thumbnail(1000, 1000).to_rgb8();
            let mut out = std::io::Cursor::new(Vec::new());
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&picture).ok()?;
            Some(out.into_inner())
        });
        match jpeg {
            Some(jpeg) => self.server_op(ListOp::SetCover { id: id.to_string(), jpeg }),
            None => self.notify(tr("The picture could not be read.", "Resim okunamadı.")),
        }
    }

    // ---------------------------------------------------------------- arama sonuçları

    /// Aramaya uyan sanatçılar, albümler ve listeler (şarkıların üstünde görünür).
    pub(super) fn found_cards(&self, query: &str) -> Vec<Card> {
        let pick = |cards: &[Card], limit: usize| -> Vec<Card> {
            let fits = |c: &&Card| super::matches(query, &format!("{} {}", c.shown_title(), c.artist));
            cards.iter().filter(fits).take(limit).cloned().collect()
        };
        let mut found = pick(&self.cards(Tab::Artists), 6);
        found.extend(pick(&self.cards(Tab::Albums), 8));
        let lists: Vec<Card> = self.phone.playlists.iter().chain(self.phone.rules.iter()).cloned().collect();
        found.extend(pick(&lists, 6));
        found
    }

    /// Silinen sayfa açıksa ya da geri yolundaysa oradan çıkar.
    pub(super) fn leave(&mut self, view: &View) {
        self.phone.trail.retain(|(v, _)| v != view);
        if self.phone.detail.as_ref() == Some(view) && self.phone.detail_slide.is_open() {
            self.close_detail();
        }
    }

    /// Liste silindi ya da yerel adı değişti: klasördeki yeri de güncellenir.
    pub(super) fn list_renamed(&mut self, old: &ListId, new: Option<&ListId>) {
        let old = View::List(old.clone()).key();
        match new {
            Some(new) => self.phone.kept.collections.rename_list(&old, &View::List(new.clone()).key()),
            None => self.phone.kept.collections.move_list(&old, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::album_cards;
    use super::*;

    fn song(title: &str, artist: &str, album: &str, year: u32, added: u64) -> Track {
        Track {
            path: format!("{title}.mp3").into(),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            year: (year > 0).then_some(year),
            added,
            ..Default::default()
        }
    }

    fn titles(cards: &[Card]) -> Vec<&str> {
        cards.iter().map(|c| c.title.as_str()).collect()
    }

    #[test]
    fn searches_are_kept_newest_first_without_repeats() {
        let mut list = Vec::new();
        for text in ["Barış", " a ", "manço", "BARIS", ""] {
            remember(&mut list, text);
        }
        assert_eq!(list, ["BARIS", "manço"]);
        for i in 0..20 {
            remember(&mut list, &format!("arama {i}"));
        }
        assert_eq!((list.len(), list[0].as_str()), (8, "arama 19"));
    }

    #[test]
    fn home_shelves_follow_plays_and_additions() {
        let tracks = [song("1", "a", "Eski", 2001, 10), song("2", "a", "Yeni", 2020, 30), song("3", "b", "Eski", 2001, 0), song("4", "a", "", 0, 90)];
        let albums = album_cards(&tracks);
        assert_eq!(titles(&new_albums(&albums, &tracks)), ["Yeni", "Eski"]);
        let mut stats = Stats::default();
        assert!(recent_albums(&albums, &tracks, &stats).is_empty());
        stats.record_play(&tracks[0], 5);
        assert_eq!(titles(&recent_albums(&albums, &tracks, &stats)), ["Eski"]);
    }

    #[test]
    fn artist_albums_are_newest_first() {
        let tracks = [song("1", "a", "Eski", 2001, 1), song("2", "a", "Yeni", 2020, 1), song("3", "b", "Başka", 2022, 1), song("4", "a", "Yılsız", 0, 1)];
        let albums = album_cards(&tracks);
        let songs: Vec<Track> = tracks.iter().filter(|t| t.artist == "a").cloned().collect();
        assert_eq!(titles(&artist_albums(&albums, &songs)), ["Yeni", "Eski", "Yılsız"]);
    }

    #[test]
    fn artists_are_loved_regardless_of_case() {
        assert_eq!(loved_key(&View::Artist("BARIŞ Manço".into())), loved_key(&View::Artist("Barış manço".into())));
        assert_ne!(loved_key(&View::Album("x".into())), loved_key(&View::Artist("x".into())));
    }
}
