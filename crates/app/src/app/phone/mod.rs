//! Oxitune görünümü: telefondaki Oxitune uygulamasının tasarımı, ekranları ve
//! ayarları. Bu dosya durumu ve eylemleri tutar; çizim `screens`, `pages` ve
//! `draw` modüllerindedir.

mod collections;
pub mod draw;
pub mod glass;
mod home;
mod pages;
mod rules;
mod screens;
mod settings;
mod share;
mod shell;
mod vinyra;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use eframe::egui;
use oxitune_core::{fold, tr, trf, Playlist, PlaylistKind, Repeat, RuleList, SmartKind, Stats, Track};
use oxitune_plugins::jellyfin::ListOp;

use super::{App, PlayState};
use crate::theme::ThemeKind;
pub use collections::{loved_key, Kept};
use draw::Slide;

/// Çalma sırasının `App::playing` içindeki liste numarası.
pub const QUEUE: usize = usize::MAX;
/// Türü bilinmeyen parçalar; ekranda çevrilerek gösterilir.
const OTHER: &str = "Other";
const TOAST_SECS: f64 = 2.6;

#[derive(Clone, Copy, PartialEq, Eq, Default, Hash, Debug)]
pub enum Tab {
    #[default]
    Home,
    Playlists,
    Albums,
    Artists,
    Songs,
    Genres,
}

impl Tab {
    pub const ALL: [Tab; 6] = [Tab::Home, Tab::Playlists, Tab::Albums, Tab::Artists, Tab::Songs, Tab::Genres];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Home => tr("Home", "Ana Sayfa"),
            Tab::Playlists => tr("Playlists", "Listeler"),
            Tab::Artists => tr("Artists", "Sanatçılar"),
            Tab::Albums => tr("Albums", "Albümler"),
            Tab::Songs => tr("Songs", "Şarkılar"),
            Tab::Genres => tr("Genres", "Türler"),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ListId {
    Server(String),
    /// Yalnızca bu bilgisayardaki liste (adıyla bulunur).
    Local(String),
}

/// Açılabilen her şey: çalma listesi, albüm, tür, klasör…
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum View {
    List(ListId),
    Album(String),
    Genre(String),
    Artist(String),
    /// Favoriler, en çok dinlenenler gibi kendiliğinden dolan liste.
    Smart(SmartKind),
    /// Kullanıcının kurallarıyla dolan akıllı liste.
    Rule(String),
    /// Çalma listelerini toplayan klasör.
    Folder(String),
}

impl View {
    /// İndirilen listeleri kaydetmek için kararlı ad.
    pub fn key(&self) -> String {
        match self {
            View::List(ListId::Server(id)) => format!("list:{id}"),
            View::List(ListId::Local(name)) => format!("local:{name}"),
            View::Album(key) => format!("album:{key}"),
            View::Genre(name) => format!("genre:{name}"),
            View::Artist(name) => format!("artist:{name}"),
            View::Smart(kind) => format!("smart:{}", kind.key()),
            View::Rule(id) => format!("rule:{id}"),
            View::Folder(id) => format!("folder:{id}"),
        }
    }

    pub fn from_key(key: &str) -> Option<View> {
        let (kind, name) = key.split_once(':')?;
        let name = name.to_string();
        Some(match kind {
            "list" => View::List(ListId::Server(name)),
            "local" => View::List(ListId::Local(name)),
            "album" => View::Album(name),
            "genre" => View::Genre(name),
            "artist" => View::Artist(name),
            "smart" => View::Smart(SmartKind::from_key(&name)?),
            "rule" => View::Rule(name),
            "folder" => View::Folder(name),
            _ => return None,
        })
    }
}

/// Liste içindeki sıralama; yalnızca görünümü değiştirir.
#[derive(Clone, Copy, PartialEq, Eq, Default, Hash, Debug)]
pub enum Sort {
    #[default]
    ListOrder,
    Newest,
    Title,
    Artist,
    Album,
    Duration,
}

impl Sort {
    pub const ALL: [Sort; 6] = [Sort::ListOrder, Sort::Newest, Sort::Title, Sort::Artist, Sort::Album, Sort::Duration];

    pub fn label(self) -> &'static str {
        match self {
            Sort::ListOrder => tr("Playlist order", "Liste sırası"),
            Sort::Newest => tr("Recently added first", "Son eklenen önce"),
            Sort::Title => tr("Title", "Şarkı adı"),
            Sort::Artist => tr("Artist", "Sanatçı"),
            Sort::Album => tr("Album", "Albüm"),
            Sort::Duration => tr("Duration", "Süre"),
        }
    }
}

/// Izgaradaki bir kart ve açılan sayfanın başlığı.
#[derive(Clone, Debug)]
pub struct Card {
    pub view: View,
    pub title: String,
    pub artist: String,
    pub count: usize,
    pub secs: f64,
    /// Albümün yılı; bilinmiyorsa 0.
    pub year: u32,
    /// Kapak anahtarları; dört taneyse yan yana gösterilir.
    pub covers: Vec<PathBuf>,
}

/// Ad yazılan pencerenin ne için açıldığı.
#[derive(Clone)]
pub enum NameFor {
    NewList { with: Option<Box<Track>> },
    Rename(ListId),
    /// Yeni klasör; `with` verilirse o liste içine taşınır.
    NewFolder { with: Option<View> },
    RenameFolder(String),
    Upload,
    /// ListenBrainz belirteci.
    Token,
}

#[derive(Clone)]
pub enum Confirm {
    DeleteList(ListId, String),
    RemoveDownload(View),
    RemoveAllDownloads,
    DeleteRule(String, String),
    DeleteFolder(String, String),
    SignOut,
}

/// Seçeneklerinden biri işaretlenen pencere.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Theme,
    Language,
    Crossfade,
    Sleep,
    Output,
    Quality,
    /// Akıllı liste düzenlenirken: kaçıncı kuralın neye baktığı ve türü.
    Field(usize),
    Genre(usize),
    Order,
    Limit,
    /// Camın koyuluğu.
    Tint,
}

/// Görsel olarak paylaşılacak şarkı ve varsa sözleri.
#[derive(Clone)]
pub struct ShareCard {
    pub track: Track,
    pub lines: Vec<String>,
}

/// Üste açılan pencereler.
#[derive(Clone)]
pub enum Sheet {
    Track { track: Box<Track>, from: Option<ListId> },
    Sort,
    Quality(View),
    /// Bir kartın (liste, klasör, albüm…) seçenekleri.
    Card(View),
    /// "Oluştur": liste, akıllı liste ya da klasör.
    Create,
    /// Listenin taşınacağı klasör.
    MoveTo(View),
    Pick(Pick),
    Share(Box<ShareCard>),
    /// Paylaşılacak söz satırlarını seçme.
    ShareLines { card: Box<ShareCard>, chosen: Vec<usize> },
    UploadList,
    /// Sırada bekleyen şarkılar.
    Queue,
    Name { purpose: NameFor, text: String },
    Confirm(Confirm),
}

#[derive(Clone, PartialEq)]
struct RowsKey {
    rev: u64,
    view: Option<View>,
    query: String,
    sort: Sort,
}

#[derive(Default)]
pub struct PhoneState {
    pub tab: Tab,
    pub query: String,
    /// Sunucuya giriş yapmadan, bu bilgisayardaki müzikle kullanım.
    pub local_only: bool,
    /// Her açılışta artar: yeniden açılan sayfa en üstten başlar.
    visit: u32,
    /// Açık listenin sırası; üstünde başka sayfa açılıp kapanınca yeri korunur.
    detail_visit: u32,
    detail: Option<View>,
    /// Açık sayfanın altında kalanlar ve kaydırma yerleri; geri gidince açılır.
    trail: Vec<(View, u32)>,
    /// Geri gidilen sayfalar; "ileri" bunları yeniden açar.
    future: Vec<View>,
    /// Cam görünümü: sağdaki "Sıradakiler" paneli açık mı?
    drawer: bool,
    /// Cam görünümünün çalan ekranında sağda ne olduğu.
    side: shell::Side,
    /// Cam görünümünde kenar çubuğu darken açılan arama alanı: açıldığı an.
    finding: Option<f64>,
    /// Sesi kapatmadan önceki düzey.
    loud: f32,
    /// Pencerenin açılacağı yer (cam görünümünde menü, tıklanan yerde açılır).
    sheet_from: Option<egui::Pos2>,
    /// Liste sürüklenerek sıralanıyor.
    arranging: bool,
    /// Sürüklenen satır ve ne kadar kaydığı.
    dragged: Option<(usize, f32)>,
    detail_slide: Slide,
    searching: bool,
    detail_query: String,
    pub sort: Sort,
    settings: Slide,
    adder: Slide,
    adder_tab: Tab,
    adder_query: String,
    adder_pick: Option<View>,
    /// Sunucuya eklenmekte olan parçalar.
    pub adding: HashSet<PathBuf>,
    now: Slide,
    mini: Slide,
    now_drag: f32,
    lyrics: bool,
    sheet: Option<Sheet>,
    sheet_at: f64,
    toast: Option<(String, f64)>,
    show_server: bool,
    pub shake_at: Option<f64>,
    /// Kitaplık ya da listeler değiştikçe artar; önbellekler buna bakar.
    pub rev: u64,
    cards_rev: Option<u64>,
    /// Arama alanının son odaklandığı an; son aramalar o sırada görünür.
    search_at: Option<f64>,
    pub kept: Kept,
    /// Düzenlenen akıllı liste ve ona uyan şarkı sayısı.
    draft: RuleList,
    draft_count: Option<(RuleList, u64, usize)>,
    rule_slide: Slide,
    share: Option<(egui::Rect, share::ShareTo)>,
    smart: Vec<Card>,
    rules: Vec<Card>,
    /// Ana sayfa rafları.
    recent: Vec<Card>,
    new: Vec<Card>,
    loved: Vec<Card>,
    playlists: Vec<Card>,
    artists: Vec<Card>,
    albums: Vec<Card>,
    genres: Vec<Card>,
    rows: HashMap<&'static str, (RowsKey, Rc<Vec<Track>>)>,
}

impl PhoneState {
    pub fn new(local_only: bool, kept: Kept) -> Self {
        PhoneState { local_only, kept, ..Default::default() }
    }

    /// Çıkış yapılınca ekranlar başa döner. Akıllı listeler ve klasörler bu
    /// bilgisayarın olduğu için kalır; sunucudan gelen sanatçı kayıtları gider.
    pub fn reset(&mut self) {
        let mut kept = std::mem::take(&mut self.kept);
        let artists = std::mem::take(&mut kept.artist_ids);
        kept.loved.retain(|key| !artists.contains_key(key));
        *self = PhoneState { rev: self.rev + 1, kept, ..Default::default() };
    }
}

// ------------------------------------------------------------------ saf mantık

/// Aranan her kelime metinde geçiyorsa `true`; boş arama hepsiyle eşleşir.
pub fn matches(query: &str, text: &str) -> bool {
    let query = fold(query);
    let text = fold(text);
    query.split_whitespace().all(|word| text.contains(word))
}

fn track_matches(query: &str, track: &Track) -> bool {
    matches(query, &format!("{} {} {}", track.title, track.artist, track.album))
}

pub fn sort_tracks(tracks: &mut [Track], sort: Sort) {
    match sort {
        Sort::ListOrder => {}
        Sort::Newest => tracks.reverse(),
        Sort::Title => tracks.sort_by_cached_key(|t| fold(&t.title)),
        Sort::Artist => tracks.sort_by_cached_key(|t| (fold(&t.artist), fold(&t.title))),
        Sort::Album => tracks.sort_by_cached_key(|t| (fold(&t.album), fold(&t.title))),
        Sort::Duration => tracks.sort_by(|a, b| a.duration_secs.total_cmp(&b.duration_secs)),
    }
}

/// Parçanın albümünü tanıtan anahtar; albümü yoksa `None`.
pub fn album_key(track: &Track) -> Option<String> {
    if track.album.is_empty() {
        return None;
    }
    match track.remote.as_ref().filter(|r| !r.album_id.is_empty()) {
        Some(remote) => Some(remote.album_id.clone()),
        // Derleme albümler parça sanatçısına göre bölünmesin diye albüm sanatçısı kullanılır.
        None => Some(format!("{}/{}", fold(track.album_artist_or_artist()), fold(&track.album))),
    }
}

fn genre_of(track: &Track) -> &str {
    // "Music", YouTube'dan inen dosyalardaki video kategorisidir; tür sayılmaz.
    if track.genre.is_empty() || track.genre == "Music" {
        OTHER
    } else {
        &track.genre
    }
}

fn group(tracks: &[Track], key: impl Fn(&Track) -> Option<String>) -> Vec<(String, Vec<&Track>)> {
    let mut groups: Vec<(String, Vec<&Track>)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for track in tracks {
        let Some(key) = key(track) else { continue };
        let at = *index.entry(key.clone()).or_insert_with(|| {
            groups.push((key, Vec::new()));
            groups.len() - 1
        });
        groups[at].1.push(track);
    }
    groups
}

fn seconds(tracks: &[&Track]) -> f64 {
    tracks.iter().map(|t| t.duration_secs).sum()
}

pub fn album_cards(tracks: &[Track]) -> Vec<Card> {
    let mut cards: Vec<Card> = group(tracks, album_key)
        .into_iter()
        .map(|(key, songs)| {
            let first = songs[0];
            let artist = first.album_artist_or_artist().to_string();
            Card {
                view: View::Album(key),
                title: first.album.clone(),
                artist,
                count: songs.len(),
                secs: seconds(&songs),
                year: songs.iter().filter_map(|t| t.year).max().unwrap_or(0),
                covers: vec![first.path.clone()],
            }
        })
        .collect();
    cards.sort_by_cached_key(|c| fold(&c.title));
    cards
}

/// Parçanın sanatçılar sekmesinde altında göründüğü ad; bilinmiyorsa boş.
fn artist_of(track: &Track) -> &str {
    track.album_artist_or_artist()
}

fn in_artist(track: &Track, name: &str) -> bool {
    artist_of(track) == name || track.artist == name
}

/// Sanatçılar, ada göre sıralı; kapakta en çok dört albümü görünür.
pub fn artist_cards(tracks: &[Track]) -> Vec<Card> {
    let named = |t: &Track| Some(artist_of(t).to_string()).filter(|name| !name.is_empty());
    let mut cards: Vec<Card> = group(tracks, named)
        .into_iter()
        .map(|(name, songs)| {
            let mut albums = HashSet::new();
            let covers = songs.iter().filter(|t| albums.insert(album_key(t))).take(4).map(|t| t.path.clone()).collect();
            Card { view: View::Artist(name.clone()), title: name, artist: String::new(), count: songs.len(), secs: seconds(&songs), year: 0, covers }
        })
        .collect();
    cards.sort_by_cached_key(|c| fold(&c.title));
    cards
}

/// Favoriler, en çok dinlenenler… Boş olanlar gösterilmez.
pub fn smart_cards(stats: &Stats, tracks: &[Track]) -> Vec<Card> {
    SmartKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let songs = stats.smart(kind, tracks);
            let covers = collections::covers_of(&songs);
            (!songs.is_empty()).then(|| Card {
                view: View::Smart(kind),
                title: kind.label().to_string(),
                artist: String::new(),
                count: songs.len(),
                secs: songs.iter().map(|t| t.duration_secs).sum(),
                year: 0,
                covers,
            })
        })
        .collect()
}

/// Kapağı olmayan şarkının zemin renkleri, adından üretilir.
fn hsl_colors(seed: Option<&str>) -> [egui::Color32; 3] {
    let hue = seed.map_or(345.0, draw::hue_of);
    [draw::hsl(hue, 0.55, 0.42), draw::hsl(hue + 45.0, 0.5, 0.34), draw::hsl(hue + 300.0, 0.5, 0.36)]
}

/// Türler: en kalabalık olan önce, türü bilinmeyenler en sonda.
pub fn genre_cards(tracks: &[Track]) -> Vec<Card> {
    let mut cards: Vec<Card> = group(tracks, |t| Some(genre_of(t).to_string()))
        .into_iter()
        .map(|(name, songs)| {
            let mut artists = HashSet::new();
            let covers = songs.iter().filter(|t| artists.insert(&t.artist)).take(4).map(|t| t.path.clone()).collect();
            Card {
                view: View::Genre(name.clone()),
                title: name,
                artist: String::new(),
                count: songs.len(),
                secs: seconds(&songs),
                year: 0,
                covers,
            }
        })
        .collect();
    cards.sort_by_cached_key(|c| (c.title == OTHER, std::cmp::Reverse(c.count), fold(&c.title)));
    cards
}

pub fn songs_text(count: usize) -> String {
    if count == 1 {
        tr("1 song", "1 parça").to_string()
    } else {
        trf!("{count} songs", "{count} parça")
    }
}

pub fn length_text(secs: f64) -> String {
    let minutes = (secs / 60.0).round() as u64;
    let (h, m) = (minutes / 60, minutes % 60);
    if h > 0 {
        trf!("{h} hr {m} min", "{h} sa {m} dk")
    } else {
        trf!("{m} min", "{m} dk")
    }
}

pub fn size_text(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else {
        format!("{} MB", (bytes + 500_000) / 1_000_000)
    }
}

/// İndirme kaliteleri (kbps); 0 özgün dosyadır.
pub const QUALITIES: [u32; 4] = [96, 128, 192, 0];

pub fn quality_text(kbps: u32) -> String {
    match kbps {
        0 => tr("Original file", "Orijinal dosya").to_string(),
        96 => tr("Low · 96 kbps", "Düşük · 96 kbps").to_string(),
        128 => "Normal · 128 kbps".to_string(),
        192 => tr("High · 192 kbps", "Yüksek · 192 kbps").to_string(),
        other => format!("{other} kbps"),
    }
}

impl Card {
    /// Ekranda görünen ad ("Other" türü çevrilir).
    pub fn shown_title(&self) -> &str {
        if matches!(self.view, View::Genre(_)) && self.title == OTHER {
            tr("Other", "Diğer")
        } else {
            &self.title
        }
    }

    pub fn subtitle(&self) -> String {
        if self.artist.is_empty() {
            songs_text(self.count)
        } else {
            self.artist.clone()
        }
    }
}

impl App {
    // ---------------------------------------------------------------- veri

    /// `playing` içindeki numaranın gösterdiği parçalar (çalma sırası ya da liste).
    pub(super) fn tracks_of(&self, playlist: usize) -> &[Track] {
        if playlist == QUEUE {
            return &self.queue.tracks;
        }
        self.playlists.get(playlist).map_or(&[], |p| &p.tracks)
    }

    pub(super) fn list_index(&self, id: &ListId) -> Option<usize> {
        self.playlists.iter().position(|p| match id {
            ListId::Server(id) => p.server_id.as_ref() == Some(id),
            ListId::Local(name) => p.server_id.is_none() && p.kind == PlaylistKind::Normal && p.name == *name,
        })
    }

    pub(super) fn view_tracks(&self, view: &View) -> Vec<Track> {
        let pick = |keep: &dyn Fn(&Track) -> bool| self.library.tracks.iter().filter(|t| keep(t)).cloned().collect::<Vec<_>>();
        match view {
            View::List(id) => self.list_index(id).map(|i| self.playlists[i].tracks.clone()).unwrap_or_default(),
            View::Album(key) => {
                let mut tracks = pick(&|t| album_key(t).as_ref() == Some(key));
                tracks.sort_by_cached_key(|t| (t.disc_no.unwrap_or(1), t.track_no.unwrap_or(u32::MAX), fold(&t.title)));
                tracks
            }
            View::Artist(name) => {
                let mut tracks = pick(&|t| in_artist(t, name));
                tracks.sort_by_cached_key(|t| (fold(&t.album), t.disc_no.unwrap_or(1), t.track_no.unwrap_or(u32::MAX), fold(&t.title)));
                tracks
            }
            View::Smart(kind) => self.stats.smart(*kind, &self.library.tracks),
            View::Rule(id) => self.rule(id).map(|rule| self.rule_tracks(rule)).unwrap_or_default(),
            View::Folder(_) => Vec::new(),
            View::Genre(name) => {
                let mut tracks = pick(&|t| genre_of(t) == name);
                sort_tracks(&mut tracks, Sort::Title);
                tracks
            }
        }
    }

    /// Kartları, kitaplık değiştiyse yeniden hazırlar.
    fn phone_refresh(&mut self) {
        if self.phone.cards_rev == Some(self.phone.rev) {
            return;
        }
        self.phone.cards_rev = Some(self.phone.rev);
        self.phone.albums = album_cards(&self.library.tracks);
        self.phone.genres = genre_cards(&self.library.tracks);
        self.phone.artists = artist_cards(&self.library.tracks);
        let mut lists: Vec<Card> = self.playlists.iter().filter_map(list_card).collect();
        lists.sort_by_cached_key(|c| fold(&c.title));
        self.phone.playlists = lists;
        self.phone.smart = smart_cards(&self.stats, &self.library.tracks);
        let mut rules: Vec<Card> = self.phone.kept.collections.rules.iter().map(|rule| self.rule_card(rule)).collect();
        rules.sort_by_cached_key(|c| fold(&c.title));
        self.phone.rules = rules;
        self.phone.recent = collections::recent_albums(&self.phone.albums, &self.library.tracks, &self.stats);
        self.phone.new = collections::new_albums(&self.phone.albums, &self.library.tracks);
        let loved = self.phone.artists.iter().chain(&self.phone.albums).filter(|c| self.is_loved(&c.view)).cloned().collect();
        self.phone.loved = loved;
        // Açık liste başka bir cihazdan silindiyse kapat.
        let gone = |app: &Self, view: &View| matches!(view, View::List(id) if app.list_index(id).is_none());
        let trail = std::mem::take(&mut self.phone.trail);
        self.phone.trail = trail.into_iter().filter(|(view, _)| !gone(self, view)).collect();
        if self.phone.detail_slide.is_open() && self.phone.detail.as_ref().is_some_and(|view| gone(self, view)) {
            self.close_detail();
        }
    }

    fn rule_card(&self, rule: &RuleList) -> Card {
        let songs = self.rule_tracks(rule);
        Card {
            view: View::Rule(rule.id.clone()),
            title: rule.name.clone(),
            artist: String::new(),
            count: songs.len(),
            secs: songs.iter().map(|t| t.duration_secs).sum(),
            year: 0,
            covers: collections::covers_of(&songs),
        }
    }

    fn cards(&self, tab: Tab) -> &[Card] {
        match tab {
            Tab::Playlists => &self.phone.playlists,
            Tab::Artists => &self.phone.artists,
            Tab::Albums => &self.phone.albums,
            Tab::Genres => &self.phone.genres,
            Tab::Home | Tab::Songs => &[],
        }
    }

    fn card(&self, view: &View) -> Option<Card> {
        let cards = match view {
            View::List(_) => &self.phone.playlists,
            View::Smart(_) => &self.phone.smart,
            View::Rule(_) => &self.phone.rules,
            View::Artist(_) => &self.phone.artists,
            View::Album(_) => &self.phone.albums,
            View::Genre(_) => &self.phone.genres,
            View::Folder(_) => return self.folder_cards().into_iter().find(|c| c.view == *view),
        };
        cards.iter().find(|c| c.view == *view).cloned()
    }

    /// Ekranda görünen (sıralanmış, süzülmüş) parçalar. `view` yoksa bütün
    /// şarkılar. Sonuç, kitaplık ya da arama değişene kadar saklanır.
    fn rows(&mut self, slot: &'static str, view: Option<View>, query: &str, sort: Sort) -> Rc<Vec<Track>> {
        let key = RowsKey { rev: self.phone.rev, view, query: query.trim().to_string(), sort };
        if let Some((old, rows)) = self.phone.rows.get(slot) {
            if *old == key {
                return rows.clone();
            }
        }
        let mut tracks = match &key.view {
            Some(view) => self.view_tracks(view),
            None => self.library.tracks.clone(),
        };
        sort_tracks(&mut tracks, if key.view.is_none() { Sort::Title } else { sort });
        if !key.query.is_empty() {
            tracks.retain(|t| track_matches(&key.query, t));
        }
        let rows = Rc::new(tracks);
        self.phone.rows.insert(slot, (key, rows.clone()));
        rows
    }

    // ---------------------------------------------------------------- çalma

    pub(super) fn is_phone(&self) -> bool {
        self.theme.is_phone()
    }

    pub(super) fn is_glass(&self) -> bool {
        self.theme == ThemeKind::Glass
    }

    /// Görünen listeyi çalma sırası yapar ve `index`ten başlatır.
    pub(super) fn play_queue(&mut self, tracks: Vec<Track>, index: usize, shuffle: Option<bool>) {
        if index >= tracks.len() {
            return;
        }
        let mut seed = self.next_random();
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed >> 16
        };
        if let Some(on) = shuffle {
            self.queue.set_shuffle(on, None, &mut random);
        }
        self.queue.set(tracks, index, &mut random);
        self.play_at(QUEUE, index);
    }

    fn play_rows(&mut self, rows: &Rc<Vec<Track>>, index: usize, shuffle: Option<bool>) {
        self.play_queue(rows.to_vec(), index, shuffle);
    }

    fn play_all(&mut self, rows: &Rc<Vec<Track>>, shuffle: bool) {
        if rows.is_empty() {
            return;
        }
        let start = if shuffle { (self.next_random() >> 16) as usize % rows.len() } else { 0 };
        self.play_rows(rows, start, Some(shuffle));
    }

    /// Sırada ileri ya da geri gider. Geri: parçanın başındaysa öncekine, değilse başa döner.
    pub(super) fn step_queue(&mut self, current: usize, forward: bool, auto: bool) {
        let target = if forward {
            self.queue.next(current, auto)
        } else if self.position() > 3.0 {
            None
        } else {
            self.queue.previous(current)
        };
        match target {
            Some(index) => self.play_at(QUEUE, index),
            None if auto => self.stop_keep_position(),
            None if !forward => self.seek_to(0.0),
            None => {}
        }
    }

    pub(super) fn seek_to(&mut self, secs: f64) {
        if self.state == PlayState::Stopped {
            return;
        }
        if let Some(Err(e)) = self.engine.as_ref().map(|engine| engine.seek(secs)) {
            self.notify(e);
        }
    }

    /// Şarkıyı çalan şarkının hemen arkasına koyar; hiçbir şey çalmıyorsa çalar.
    fn play_next(&mut self, track: &Track) {
        match self.playing.filter(|(pl, _)| *pl == QUEUE && self.has_track()) {
            Some((_, current)) => {
                self.queue.insert_next(Some(current), track.clone());
                self.notify(tr("Plays next", "Sıradaki şarkı olarak eklendi"));
            }
            None => self.play_queue(vec![track.clone()], 0, None),
        }
    }

    fn add_to_queue(&mut self, track: &Track) {
        if self.playing.is_some_and(|(pl, _)| pl == QUEUE) && self.has_track() {
            self.queue.push(track.clone());
            self.notify(tr("Added to the queue", "Sıraya eklendi"));
        } else {
            self.play_queue(vec![track.clone()], 0, None);
        }
    }

    /// Sırada bekleyen bir şarkıyı çıkarır; çalan şarkının yeri korunur.
    fn remove_from_queue(&mut self, index: usize) {
        let Some((QUEUE, current)) = self.playing else { return };
        if index == current {
            return;
        }
        self.queue.remove(index);
        self.playing = Some((QUEUE, oxitune_core::Queue::shifted(current, index)));
    }

    fn toggle_shuffle(&mut self) {
        let current = self.playing.filter(|(pl, _)| *pl == QUEUE).map(|(_, i)| i);
        let on = !self.queue.shuffle();
        let seed = self.next_random() >> 16;
        let mut step = 0u64;
        self.queue.set_shuffle(on, current, || {
            step += 1;
            (seed ^ step.wrapping_mul(0x9E37_79B9_7F4A_7C15)) >> 20
        });
    }

    fn cycle_repeat(&mut self) {
        self.queue.repeat = match self.queue.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    /// Başka bir görünümden bu görünüme geçilirken çalan liste sıraya taşınır.
    pub(super) fn enter_phone(&mut self) {
        self.selected = None;
        if let Some((playlist, index)) = self.playing.filter(|(pl, _)| *pl != QUEUE) {
            let tracks = self.tracks_of(playlist).to_vec();
            self.queue.set(tracks, index, || 0);
            self.playing = Some((QUEUE, index));
        }
    }

    // ---------------------------------------------------------------- gezinme

    /// Sayfayı açar; açık bir sayfanın içindeyse onun üstüne gelir.
    fn open_view(&mut self, view: View) {
        self.phone.future.clear();
        if self.phone.detail.as_ref() != Some(&view) {
            self.phone.sort = Sort::ListOrder;
        }
        if !self.phone.detail_slide.is_open() {
            self.phone.trail.clear();
        } else if let Some(below) = self.phone.detail.take().filter(|v| *v != view) {
            self.phone.trail.push((below, self.phone.detail_visit));
        }
        self.phone.visit += 1;
        self.phone.detail_visit = self.phone.visit;
        self.phone.detail = Some(view);
        self.settle_detail();
        self.phone.detail_slide.set(true, &self.ctx);
    }

    /// Geri: altta kalan sayfa varsa ona, yoksa ana ekrana döner.
    fn close_detail(&mut self) {
        self.phone.adder.set(false, &self.ctx);
        self.phone.future.extend(self.phone.detail.clone());
        match self.phone.trail.pop() {
            Some((view, visit)) => {
                self.phone.detail = Some(view);
                self.phone.detail_visit = visit;
                self.phone.sort = Sort::ListOrder;
                self.settle_detail();
            }
            None => {
                self.phone.arranging = false;
                self.phone.detail_slide.set(false, &self.ctx);
            }
        }
    }

    fn settle_detail(&mut self) {
        self.phone.searching = false;
        self.phone.detail_query.clear();
        self.phone.arranging = false;
        self.phone.dragged = None;
    }

    fn open_sheet(&mut self, sheet: Sheet) {
        if self.is_glass() && matches!(sheet, Sheet::Queue) {
            self.phone.drawer = true;
            return;
        }
        // Menüden açılan alt menü, ilkinin yerinde kalır.
        if self.phone.sheet.is_none() || self.phone.sheet_from.is_none() {
            self.phone.sheet_from = self.ctx.input(|i| i.pointer.interact_pos());
        }
        self.phone.sheet = Some(sheet);
        self.phone.sheet_at = self.ctx.input(|i| i.time);
    }

    fn open_adder(&mut self) {
        self.phone.visit += 1;
        self.phone.adder_tab = Tab::Songs;
        self.phone.adder_query.clear();
        self.phone.adder_pick = None;
        self.phone.adder.set(true, &self.ctx);
    }

    /// Esc ya da farenin geri tuşu: en üstteki ekranı kapatır.
    pub(super) fn phone_back(&mut self) {
        let ctx = self.ctx.clone();
        if self.phone.sheet.take().is_some() {
        } else if self.phone.now.is_open() {
            self.phone.now.set(false, &ctx);
        } else if self.upload.slide.is_open() {
            self.close_upload();
        } else if self.vinyra.slide.is_open() {
            self.close_vinyra();
        } else if self.phone.rule_slide.is_open() {
            self.phone.rule_slide.set(false, &ctx);
        } else if self.phone.adder.is_open() {
            self.phone.adder_query.clear();
            if self.phone.adder_pick.take().is_none() {
                self.phone.adder.set(false, &ctx);
            }
        } else if self.phone.settings.is_open() {
            self.phone.settings.set(false, &ctx);
        } else if self.phone.detail_slide.is_open() {
            if self.phone.searching {
                self.phone.searching = false;
                self.phone.detail_query.clear();
            } else if self.phone.arranging {
                self.settle_detail();
            } else {
                self.close_detail();
            }
        } else {
            self.phone.query.clear();
        }
    }

    /// Kısa bildirim; öteki görünümlerde durum çubuğunda görünür.
    pub(super) fn notify(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.status = text.clone();
        self.phone.toast = Some((text, self.ctx.input(|i| i.time)));
    }

    // ---------------------------------------------------------------- listeler

    /// Liste oluşturur; `with` verilirse içine o parça konur.
    fn create_list(&mut self, name: &str, with: Option<Track>) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if self.server.connected() {
            let items = with.iter().filter_map(|t| t.remote.as_ref()).map(|r| r.id.clone()).collect();
            self.server_op(ListOp::Create { name: name.to_string(), items });
        } else {
            let tracks = with.into_iter().collect();
            self.playlists.push(Playlist { tracks, ..Playlist::new(name) });
            self.phone.rev += 1;
        }
        self.notify(trf!("“{name}” created", "“{name}” oluşturuldu"));
    }

    fn rename_list(&mut self, id: &ListId, name: &str) {
        let name = name.trim();
        let Some(index) = self.list_index(id).filter(|_| !name.is_empty()) else { return };
        self.rename_playlist(index, name);
        if let ListId::Local(_) = id {
            let new = ListId::Local(name.to_string());
            self.list_renamed(id, Some(&new));
            let (old, new) = (View::List(id.clone()), View::List(new));
            let open = self.phone.trail.iter_mut().map(|(view, _)| view).chain(self.phone.detail.iter_mut());
            open.filter(|view| **view == old).for_each(|view| *view = new.clone());
        }
        self.phone.rev += 1;
        self.notify(trf!("Renamed to “{name}”", "Yeni adı: “{name}”"));
    }

    fn delete_list(&mut self, id: &ListId, name: &str) {
        self.leave(&View::List(id.clone()));
        self.list_renamed(id, None);
        match (id, self.list_index(id)) {
            (ListId::Server(id), _) => self.server_op(ListOp::Delete { id: id.clone() }),
            (_, Some(index)) => self.delete_playlist(index),
            _ => {}
        }
        self.notify(trf!("“{name}” deleted", "“{name}” silindi"));
    }

    fn add_to_list(&mut self, id: &ListId, track: &Track) {
        let Some(index) = self.list_index(id) else { return };
        let name = self.playlists[index].name.clone();
        if self.playlists[index].tracks.iter().any(|t| same_song(t, track)) {
            return self.notify(trf!("Already in “{name}”", "Zaten “{name}” listesinde"));
        }
        if matches!(id, ListId::Server(_)) && track.remote.is_none() {
            return self.notify(tr(
                "This song is only on this PC. Upload it to add it to a playlist on the server.",
                "Bu şarkı yalnızca bu bilgisayarda. Sunucudaki listeye eklemek için önce yükle.",
            ));
        }
        self.add_tracks_to(index, vec![track.clone()]);
        self.notify(trf!("Added to “{name}”", "“{name}” listesine eklendi"));
    }

    /// "Şarkı Ekle" ekranındaki + düğmesi.
    fn add_from_adder(&mut self, id: &ListId, track: &Track) {
        let Some(index) = self.list_index(id) else { return };
        if self.phone.adding.contains(&track.path) || self.playlists[index].tracks.iter().any(|t| same_song(t, track)) {
            return;
        }
        if matches!(id, ListId::Server(_)) {
            if track.remote.is_none() {
                return self.add_to_list(id, track);
            }
            self.phone.adding.insert(track.path.clone());
        }
        self.add_tracks_to(index, vec![track.clone()]);
    }

    /// Şarkının listedeki satırı. Aynı şarkı listede iki kez olabilir; satır kimliği doğru olanı gösterir.
    pub(super) fn list_row(&self, list: usize, track: &Track) -> Option<usize> {
        let entry = track.remote.as_ref().map(|r| r.entry.as_str()).unwrap_or_default();
        let tracks = &self.playlists.get(list)?.tracks;
        tracks
            .iter()
            .position(|t| !entry.is_empty() && t.remote.as_ref().is_some_and(|r| r.entry == entry))
            .or_else(|| tracks.iter().position(|t| t.path == track.path))
    }

    /// Şarkıyı listede bir satır yukarı ya da aşağı taşır.
    fn nudge_in_list(&mut self, id: &ListId, track: &Track, up: bool) {
        let Some(index) = self.list_index(id) else { return };
        let Some(row) = self.list_row(index, track) else { return };
        let to = if up { row.checked_sub(1) } else { Some(row + 1).filter(|to| *to < self.playlists[index].tracks.len()) };
        if let Some(to) = to {
            self.move_in_list(index, row, to);
        }
    }

    fn remove_from_list(&mut self, id: &ListId, track: &Track) {
        let Some(index) = self.list_index(id) else { return };
        let entry = track.remote.as_ref().map(|r| r.entry.clone()).unwrap_or_default();
        let Some(row) = self.list_row(index, track) else { return };
        let tracks = &mut self.playlists[index].tracks;
        tracks.remove(row);
        self.phone.rev += 1;
        if let ListId::Server(id) = id {
            self.server_op(ListOp::Remove { id: id.clone(), entry });
        }
        self.notify(tr("Removed from playlist", "Listeden çıkarıldı"));
    }

    // ---------------------------------------------------------------- tuşlar

    pub(super) fn phone_keys(&mut self, ctx: &egui::Context) {
        let glass = self.is_glass();
        let (escape, back, forward, find) = ctx.input(|i| {
            let alt = glass && i.modifiers.alt;
            (
                i.key_pressed(egui::Key::Escape),
                i.pointer.button_pressed(egui::PointerButton::Extra1) || alt && i.key_pressed(egui::Key::ArrowLeft),
                i.pointer.button_pressed(egui::PointerButton::Extra2) || alt && i.key_pressed(egui::Key::ArrowRight),
                i.modifiers.command && i.key_pressed(egui::Key::F),
            )
        });
        if forward && self.phone.sheet.is_none() && !self.phone.now.is_open() {
            self.phone_forward();
        }
        if escape && self.phone.sheet.is_none() && !self.phone.now.is_open() && glass && self.phone.drawer {
            self.phone.drawer = false;
        } else if escape || back {
            self.phone_back();
        }
        if find && self.phone.sheet.is_none() && !self.phone.now.is_open() {
            let id = if self.phone.detail_slide.is_open() && !glass {
                self.phone.searching = true;
                "phone-detail-search"
            } else {
                "phone-home-search"
            };
            self.phone.finding = glass.then(|| ctx.input(|i| i.time));
            ctx.memory_mut(|m| m.request_focus(egui::Id::new(id)));
        }
    }
}

/// Aynı şarkı mı? Sunucudaki parçalar kimlikleriyle karşılaştırılır.
pub fn same_song(a: &Track, b: &Track) -> bool {
    match (&a.remote, &b.remote) {
        (Some(a), Some(b)) => a.id == b.id,
        _ => a.path == b.path,
    }
}

/// Liste kapağının önbellek anahtarı (gerçek bir dosya yolu değildir).
pub fn list_cover(id: &str, tag: &str) -> PathBuf {
    PathBuf::from(format!("oxitune-list/{id}-{tag}"))
}

fn list_card(playlist: &Playlist) -> Option<Card> {
    if playlist.kind != PlaylistKind::Normal {
        return None;
    }
    let default_name = matches!(playlist.name.as_str(), "Default" | "Varsayılan");
    if playlist.server_id.is_none() && playlist.tracks.is_empty() && default_name {
        return None; // Programın kendi açtığı boş liste.
    }
    let covers = match (&playlist.server_id, &playlist.image_tag) {
        (Some(id), Some(tag)) => vec![list_cover(id, tag)],
        _ => collections::covers_of(&playlist.tracks),
    };
    Some(Card {
        view: View::List(match &playlist.server_id {
            Some(id) => ListId::Server(id.clone()),
            None => ListId::Local(playlist.name.clone()),
        }),
        title: playlist.name.clone(),
        artist: String::new(),
        count: playlist.tracks.len(),
        secs: playlist.tracks.iter().map(|t| t.duration_secs).sum(),
        year: 0,
        covers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxitune_core::RemoteRef;

    fn song(title: &str, artist: &str, album: &str, genre: &str, secs: f64) -> Track {
        Track {
            path: format!("{title}.mp3").into(),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            genre: genre.into(),
            duration_secs: secs,
            ..Default::default()
        }
    }

    #[test]
    fn search_ignores_accents_and_word_order() {
        assert!(matches("sarki GUZEL", "Güzel Şarkı"));
        assert!(matches("  ", "herhangi"));
        assert!(!matches("güzel yok", "Güzel Şarkı"));
        assert!(track_matches("manco dag", &song("Dağlar Dağlar", "Barış Manço", "", "", 1.0)));
    }

    #[test]
    fn tracks_are_sorted_without_changing_the_list_order() {
        let list = vec![song("Çiçek", "B", "Z", "", 3.0), song("Abc", "B", "Y", "", 1.0), song("Dede", "a", "X", "", 2.0)];
        let titles = |sort| {
            let mut tracks = list.clone();
            sort_tracks(&mut tracks, sort);
            tracks.into_iter().map(|t| t.title).collect::<Vec<_>>()
        };
        assert_eq!(titles(Sort::ListOrder), ["Çiçek", "Abc", "Dede"]);
        assert_eq!(titles(Sort::Newest), ["Dede", "Abc", "Çiçek"]);
        assert_eq!(titles(Sort::Title), ["Abc", "Çiçek", "Dede"]);
        assert_eq!(titles(Sort::Artist), ["Dede", "Abc", "Çiçek"]);
        assert_eq!(titles(Sort::Duration), ["Abc", "Dede", "Çiçek"]);
    }

    #[test]
    fn genres_put_the_unknown_last() {
        let tracks = [
            song("1", "a", "", "", 60.0),
            song("2", "a", "", "", 60.0),
            song("3", "a", "", "", 60.0),
            song("4", "a", "", "Rock", 60.0),
            song("5", "b", "", "Rock", 60.0),
            song("6", "c", "", "Pop", 60.0),
        ];
        let cards = genre_cards(&tracks);
        let names: Vec<_> = cards.iter().map(|c| (c.title.as_str(), c.count, c.covers.len())).collect();
        assert_eq!(names, [("Rock", 2, 2), ("Pop", 1, 1), ("Other", 3, 1)]);
    }

    #[test]
    fn albums_follow_the_server_id() {
        let remote = |album_id: &str| {
            Some(RemoteRef { album_id: album_id.into(), album_artist: "Çeşitli".into(), ..Default::default() })
        };
        let mut tracks = vec![song("1", "a", "Derleme", "", 1.0), song("2", "b", "Derleme", "", 1.0)];
        assert_eq!(album_cards(&tracks).len(), 2, "yerelde sanatçı da ayırır");
        for track in &mut tracks {
            track.remote = remote("x");
        }
        let cards = album_cards(&tracks);
        assert_eq!((cards.len(), cards[0].count, cards[0].artist.as_str()), (1, 2, "Çeşitli"));
        assert!(album_cards(&[song("tek", "a", "", "", 1.0)]).is_empty());
    }

    #[test]
    fn empty_default_list_is_hidden() {
        assert!(list_card(&Playlist::new("Varsayılan")).is_none());
        assert!(list_card(&Playlist::all_songs()).is_none());
        assert!(list_card(&Playlist::new("Yolculuk")).is_some());
        let server = Playlist { server_id: Some("s".into()), ..Playlist::new("Default") };
        assert_eq!(list_card(&server).unwrap().view, View::List(ListId::Server("s".into())));
    }

    #[test]
    fn download_keys_survive_a_round_trip() {
        let views = [
            View::List(ListId::Server("a1".into())),
            View::List(ListId::Local("Yol: 2".into())),
            View::Album("barış manço/24 ayar".into()),
            View::Genre("Rock".into()),
            View::Rule("r1".into()),
            View::Folder("f1".into()),
        ];
        for view in views {
            assert_eq!(View::from_key(&view.key()), Some(view));
        }
        assert_eq!(View::from_key("bozuk"), None);
    }

    #[test]
    fn signing_out_keeps_what_belongs_to_this_pc() {
        let mut kept = Kept::default();
        kept.collections.folders.push(oxitune_core::Folder { id: "f".into(), ..Default::default() });
        let (server, local) = (View::Artist("Ada".into()), View::Album("ada/bir".into()));
        kept.loved = [loved_key(&server), loved_key(&local)].into();
        kept.artist_ids = [(loved_key(&server), "x1".to_string())].into();
        let mut phone = PhoneState::new(false, kept);
        phone.reset();
        assert_eq!(phone.kept.collections.folders.len(), 1);
        assert_eq!(phone.kept.loved, [loved_key(&local)].into());
        assert!(phone.kept.artist_ids.is_empty());
    }

    #[test]
    fn sizes_and_lengths() {
        assert_eq!(size_text(1_499_999), "1 MB");
        assert_eq!(size_text(2_500_000_000), "2.5 GB");
        assert_eq!(length_text(83.0 * 60.0), "1 hr 23 min");
        assert_eq!(length_text(16.0 * 60.0), "16 min");
    }
}
