//! Jellyfin sunucusuyla eşitleme: kitaplık, çalma listeleri ve sunucudaki
//! parçaların çalınmadan önce indirilmesi. Ağ işleri arka planda yapılır;
//! sonuçlar `BgMsg::Server` ile arayüze döner.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use oxitune_core::{tr, trf, Playlist, PlaylistKind, Track};
use oxitune_plugins::jellyfin::{self, Connection, ListOp, ServerList};

use super::{App, BgMsg, PlayState};
use crate::enrich;

/// Telefonda yapılan değişiklikler görünsün diye bu aralıkla yeniden eşitlenir.
const SYNC_INTERVAL: Duration = Duration::from_secs(300);
/// İndirilen parçaların kaplayabileceği en fazla yer.
const CACHE_LIMIT: u64 = 3 * 1024 * 1024 * 1024;

enum Job {
    SignIn { url: String, user: String, password: String, device_id: String },
    SignOut(Connection),
    Sync(Connection),
    Op(Connection, ListOp),
}

pub enum ServerMsg {
    SignedIn(Result<Connection, String>),
    Synced { url: String, user_id: String, result: Result<(Vec<Track>, Vec<ServerList>), String> },
    Edited { url: String, user_id: String, created: Option<String>, result: Result<Vec<ServerList>, String> },
    Fetched { path: PathBuf, result: Result<(), String> },
}

pub struct ServerState {
    pub connection: Option<Connection>,
    pub device_id: String,
    jobs: Sender<Job>,
    /// Sırada ya da sürmekte olan sunucu işi sayısı.
    busy: usize,
    last_sync: Option<Instant>,
    form_url: String,
    form_user: String,
    form_password: String,
    note: String,
    /// İnmekte olan parçalar.
    inflight: HashSet<PathBuf>,
    /// İnince çalınacak parça: (liste, satır, dosya).
    waiting: Option<(usize, usize, PathBuf)>,
    /// Silinmesi onay bekleyen liste: (kimlik, ad).
    confirm_delete: Option<(String, String)>,
}

impl ServerState {
    pub fn start(
        connection: Option<Connection>,
        device_id: String,
        data_dir: PathBuf,
        tx: Sender<BgMsg>,
        ctx: egui::Context,
    ) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        // İşler sırayla yapılır: ard arda iki düzenleme birbirinin sonucunu ezmez.
        std::thread::spawn(move || {
            jellyfin::trim_cache(&data_dir, CACHE_LIMIT);
            for job in queue {
                let msg = match job {
                    Job::SignIn { url, user, password, device_id } => {
                        ServerMsg::SignedIn(jellyfin::sign_in(&url, &user, &password, &device_id))
                    }
                    Job::SignOut(connection) => {
                        let _ = connection.sign_out();
                        continue;
                    }
                    Job::Sync(c) => {
                        let result = c.tracks(&data_dir).and_then(|tracks| Ok((tracks, c.playlists()?)));
                        ServerMsg::Synced { url: c.url, user_id: c.user_id, result }
                    }
                    Job::Op(c, op) => {
                        let (created, result) = match c.apply(&op) {
                            Ok(created) => (created, c.playlists()),
                            Err(e) => (None, Err(e)),
                        };
                        ServerMsg::Edited { url: c.url, user_id: c.user_id, created, result }
                    }
                };
                if tx.send(BgMsg::Server(msg)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        enrich::set_server(connection.clone());
        ServerState {
            form_url: connection.as_ref().map_or_else(|| "http://localhost:8096".to_string(), |c| c.url.clone()),
            form_user: connection.as_ref().map_or_else(String::new, |c| c.user_name.clone()),
            connection,
            device_id,
            jobs,
            busy: 0,
            last_sync: None,
            form_password: String::new(),
            note: String::new(),
            inflight: HashSet::new(),
            waiting: None,
            confirm_delete: None,
        }
    }

    pub fn connected(&self) -> bool {
        self.connection.is_some()
    }

    /// Giriş ya da eşitleme sürüyor mu?
    pub fn syncing(&self) -> bool {
        self.busy > 0
    }

    pub fn busy(&self) -> bool {
        self.busy > 0 || !self.inflight.is_empty()
    }

    fn is_current(&self, url: &str, user_id: &str) -> bool {
        self.connection.as_ref().is_some_and(|c| c.url == url && c.user_id == user_id)
    }

    fn send(&mut self, job: Job) {
        if self.jobs.send(job).is_ok() {
            self.busy += 1;
        }
    }
}

/// Sunucudaki listeyi, kitaplıktaki parçalarla doldurulmuş hâle getirir.
/// Kitaplıkta henüz olmayan parçalar atlanır; kaç tane oldukları da döner.
fn resolve(list: &ServerList, by_id: &HashMap<&str, &Track>) -> (Vec<Track>, usize) {
    let mut missing = 0;
    let tracks = list
        .entries
        .iter()
        .filter_map(|e| {
            let Some(track) = by_id.get(e.item.as_str()) else {
                missing += 1;
                return None;
            };
            let mut track = (*track).clone();
            if let Some(remote) = track.remote.as_mut() {
                remote.entry = e.entry.clone();
            }
            Some(track)
        })
        .collect();
    (tracks, missing)
}

impl App {
    /// Her karede çağrılır: açılışta ve belirli aralıklarla eşitler.
    pub(super) fn server_tick(&mut self) {
        let due = self.server.last_sync.map_or(true, |at| at.elapsed() >= SYNC_INTERVAL);
        if due && self.server.busy == 0 && self.server.connected() {
            self.sync_server();
        }
    }

    pub(super) fn sync_server(&mut self) {
        let Some(connection) = self.server.connection.clone() else { return };
        self.server.last_sync = Some(Instant::now());
        if self.state == PlayState::Stopped {
            self.status = tr("Syncing with the server…", "Sunucuyla eşitleniyor…").into();
        }
        self.server.send(Job::Sync(connection));
    }

    pub(super) fn server_op(&mut self, op: ListOp) {
        let Some(connection) = self.server.connection.clone() else {
            self.status = tr("Sign in to the server first", "Önce sunucuya giriş yapın").into();
            return;
        };
        self.server.send(Job::Op(connection, op));
    }

    pub(super) fn on_server(&mut self, msg: ServerMsg) {
        if !matches!(msg, ServerMsg::Fetched { .. }) {
            self.server.busy = self.server.busy.saturating_sub(1);
        }
        match msg {
            ServerMsg::SignedIn(Ok(connection)) => {
                self.server.note.clear();
                self.server.form_url = connection.url.clone();
                self.status = trf!("Signed in: {}", "Giriş yapıldı: {}", connection.user_name);
                enrich::set_server(Some(connection.clone()));
                self.server.connection = Some(connection);
                self.covers.forget_missing();
                if let Err(e) = self.save_state() {
                    self.status = e;
                }
                self.sync_server();
            }
            ServerMsg::SignedIn(Err(e)) => self.server.note = e,
            ServerMsg::Synced { url, user_id, result } if self.server.is_current(&url, &user_id) => match result {
                Ok((tracks, lists)) => {
                    let count = tracks.len();
                    self.merge_server_tracks(tracks);
                    self.apply_server_lists(&lists, None);
                    self.server.note.clear();
                    if self.state == PlayState::Stopped {
                        self.status = trf!("{count} tracks on the server", "Sunucuda {count} parça var");
                    }
                }
                Err(e) => {
                    self.status = e.clone();
                    self.server.note = e;
                }
            },
            ServerMsg::Edited { url, user_id, created, result } if self.server.is_current(&url, &user_id) => match result {
                Ok(lists) => {
                    if self.apply_server_lists(&lists, created.as_deref()) > 0 {
                        // Listede kitaplığın henüz bilmediği yeni parçalar var.
                        self.sync_server();
                    }
                }
                Err(e) => {
                    self.status = e;
                    // Ekrandaki liste sunucudakinden farklı kalmasın.
                    self.sync_server();
                }
            },
            ServerMsg::Synced { .. } | ServerMsg::Edited { .. } => {}
            ServerMsg::Fetched { path, result } => {
                self.server.inflight.remove(&path);
                let Some((playlist, index, _)) = self.server.waiting.take_if(|(_, _, wanted)| *wanted == path) else {
                    return;
                };
                match result {
                    Ok(()) => {
                        self.covers.invalidate(&path);
                        // İndirme sürerken liste değişmiş olabilir; satırı yeniden bul.
                        let tracks = self.playlists.get(playlist).map_or(&[][..], |p| &p.tracks);
                        let index = match tracks.get(index).filter(|t| t.path == path) {
                            Some(_) => Some(index),
                            None => tracks.iter().position(|t| t.path == path),
                        };
                        if let Some(index) = index {
                            self.play_at(playlist, index);
                        }
                    }
                    Err(e) => self.status = e,
                }
            }
        }
    }

    /// Kitaplığın sunucudan gelen bölümünü yeniler; yerel klasörlere dokunmaz.
    fn merge_server_tracks(&mut self, mut tracks: Vec<Track>) {
        let checked: HashSet<PathBuf> =
            self.library.tracks.iter().filter(|t| t.online_checked).map(|t| t.path.clone()).collect();
        for track in &mut tracks {
            track.online_checked = checked.contains(&track.path);
        }
        // Aynı dosya hem klasörden hem sunucudan geliyorsa sunucudaki kayıt kalır.
        let paths: HashSet<&PathBuf> = tracks.iter().map(|t| &t.path).collect();
        self.library.tracks.retain(|t| t.remote.is_none() && !paths.contains(&t.path));
        self.library.merge(tracks);
        enrich::register_server_images(&self.library.tracks);
        self.covers.forget_missing();
        self.lib_tree_stale = true;
    }

    /// Sunucudaki listeleri sekmelere işler. `activate`: yeni oluşturulan liste
    /// öne getirilir. Kitaplıkta bulunmayan parça sayısını döndürür.
    fn apply_server_lists(&mut self, lists: &[ServerList], activate: Option<&str>) -> usize {
        let gone: Vec<usize> = (0..self.playlists.len())
            .rev()
            .filter(|i| {
                let id = self.playlists[*i].server_id.as_deref();
                id.is_some_and(|id| !lists.iter().any(|l| l.id == id))
            })
            .collect();
        for index in gone {
            self.delete_playlist(index);
        }

        let resolved: Vec<(Vec<Track>, usize)> = {
            let by_id: HashMap<&str, &Track> =
                self.library.tracks.iter().filter_map(|t| Some((t.remote.as_ref()?.id.as_str(), t))).collect();
            lists.iter().map(|l| resolve(l, &by_id)).collect()
        };
        let playing_path = self.now_playing.as_ref().map(|t| t.path.clone());
        let mut missing = 0;
        for (list, (tracks, skipped)) in lists.iter().zip(resolved) {
            missing += skipped;
            let index = match self.playlists.iter().position(|p| p.server_id.as_deref() == Some(list.id.as_str())) {
                Some(index) => index,
                None => {
                    self.playlists.push(Playlist { server_id: Some(list.id.clone()), ..Playlist::new("") });
                    self.playlists.len() - 1
                }
            };
            // Seçili ve çalan satır, liste değişse de aynı parçada kalsın.
            let relocate = |old: usize, path: Option<&PathBuf>| match path {
                Some(path) if tracks.get(old).is_some_and(|t| t.path == *path) => Some(old),
                Some(path) => tracks.iter().position(|t| t.path == *path),
                None => None,
            };
            if let Some((pl, old)) = self.playing.filter(|(pl, _)| *pl == index) {
                // Çalan parça listeden çıktıysa sıradaki, yerine gelen parça olsun.
                self.playing = relocate(old, playing_path.as_ref()).or(old.checked_sub(1)).map(|i| (pl, i));
            }
            if self.active == index {
                if let Some(old) = self.selected {
                    let path = self.playlists[index].tracks.get(old).map(|t| t.path.clone());
                    self.selected =
                        relocate(old, path.as_ref()).or_else(|| tracks.len().checked_sub(1).map(|last| old.min(last)));
                }
            }
            self.playlists[index].name = list.name.clone();
            self.playlists[index].tracks = tracks;
        }
        if let Some(index) = activate.and_then(|id| self.playlists.iter().position(|p| p.server_id.as_deref() == Some(id))) {
            self.active = index;
            self.selected = None;
        }
        missing
    }

    fn sign_out_server(&mut self) {
        let Some(connection) = self.server.connection.take() else { return };
        let _ = self.server.jobs.send(Job::SignOut(connection));
        enrich::set_server(None);
        self.server.waiting = None;
        self.library.tracks.retain(|t| t.remote.is_none());
        for index in (0..self.playlists.len()).rev() {
            if self.playlists[index].server_id.is_some() {
                self.delete_playlist(index);
            }
        }
        // Yerel listelere eklenmiş sunucu parçaları da artık çalınamaz.
        for playlist in &mut self.playlists {
            playlist.tracks.retain(|t| t.remote.is_none());
        }
        if self.playing.is_some_and(|(pl, i)| self.playlists.get(pl).map_or(true, |p| i >= p.tracks.len())) {
            self.playing = None;
        }
        self.selected = None;
        self.lib_tree_stale = true;
        self.status = tr("Signed out of the server", "Sunucudan çıkış yapıldı").into();
        if let Err(e) = self.save_state() {
            self.status = e;
        }
    }

    // ---- çalma --------------------------------------------------------------

    /// Parça henüz diskte değilse indirmeyi başlatır ve `true` döner; inince
    /// kendiliğinden çalar.
    pub(super) fn wait_for_download(&mut self, playlist: usize, index: usize, track: &Track) -> bool {
        self.server.waiting = None;
        if track.remote.is_none() || track.path.is_file() {
            return false;
        }
        if !self.fetch(track) {
            self.status = tr("Sign in to the server first", "Önce sunucuya giriş yapın").into();
            return true;
        }
        self.stop_keep_position();
        self.playing = Some((playlist, index));
        self.status = trf!("Loading: {}", "Yükleniyor: {}", track.title);
        self.server.waiting = Some((playlist, index, track.path.clone()));
        true
    }

    /// Sıradaki parçayı önceden indirir ki araya boşluk girmesin.
    pub(super) fn prefetch_next(&mut self) {
        let Some((playlist, index)) = self.playing else { return };
        if self.order == oxitune_core::PlaybackOrder::Shuffle {
            return; // Sıradaki parça önceden bilinmez.
        }
        let tracks = &self.playlists[playlist].tracks;
        let next = self.order.next(Some(index), tracks.len(), true, 0).and_then(|i| tracks.get(i)).cloned();
        if let Some(track) = next.filter(|t| t.remote.is_some() && !t.path.is_file()) {
            self.fetch(&track);
        }
    }

    pub(super) fn cancel_waiting(&mut self) {
        self.server.waiting = None;
    }

    fn fetch(&mut self, track: &Track) -> bool {
        let Some(connection) = self.server.connection.clone() else { return false };
        if !self.server.inflight.insert(track.path.clone()) {
            return true; // Zaten iniyor.
        }
        let (tx, ctx, track) = (self.tx.clone(), self.ctx.clone(), track.clone());
        let data_dir = self.data_dir.clone();
        std::thread::spawn(move || {
            let result = connection.download(&track);
            if result.is_ok() {
                // Kapak da hazır olsun; arayüz yalnızca diskten okur.
                enrich::load_or_fetch_cover(&data_dir, &track.path);
            }
            let _ = tx.send(BgMsg::Server(ServerMsg::Fetched { path: track.path, result }));
            ctx.request_repaint();
        });
        true
    }

    // ---- listeler -----------------------------------------------------------

    /// Yeni çalma listesi: sunucuya bağlıyken sunucuda (telefonda da görünür),
    /// değilken yalnızca bu bilgisayarda oluşturulur.
    pub(super) fn new_playlist(&mut self) {
        let name = trf!("Playlist {}", "Liste {}", self.playlists.len() + 1);
        if self.server.connected() {
            self.server_op(ListOp::Create { name, items: Vec::new() });
            return;
        }
        self.playlists.push(Playlist::new(name));
        self.active = self.playlists.len() - 1;
        self.selected = None;
    }

    pub(super) fn rename_playlist(&mut self, index: usize, name: &str) {
        if self.playlists[index].name == name {
            return;
        }
        self.playlists[index].name = name.to_string();
        if let Some(id) = self.playlists[index].server_id.clone() {
            self.server_op(ListOp::Rename { id, name: name.to_string() });
        }
    }

    /// Parçaları seçilen listeye ekler; sunucudaki listeye yalnızca sunucudaki
    /// parçalar eklenebilir.
    pub(super) fn add_tracks_to(&mut self, playlist: usize, tracks: Vec<Track>) {
        let Some(target) = self.playlists.get_mut(playlist).filter(|p| p.kind == PlaylistKind::Normal) else { return };
        let name = target.name.clone();
        let Some(id) = target.server_id.clone() else {
            let count = tracks.len();
            target.tracks.extend(tracks);
            self.status = trf!("Added {count} tracks to {name}", "{count} parça eklendi: {name}");
            return;
        };
        let items: Vec<String> = tracks.iter().filter_map(|t| t.remote.as_ref()).map(|r| r.id.clone()).collect();
        if items.is_empty() {
            self.status = tr(
                "Only tracks that are on the server can be added to this playlist",
                "Bu listeye yalnızca sunucudaki parçalar eklenebilir",
            )
            .into();
            return;
        }
        self.status = trf!("Added {} tracks to {name}", "{} parça eklendi: {name}", items.len());
        self.server_op(ListOp::Add { id, items });
    }

    /// Sunucudaki liste silinmeden önce onay ister; yerel liste hemen silinir.
    pub(super) fn request_delete_playlist(&mut self, index: usize) {
        match &self.playlists[index].server_id {
            Some(id) => self.server.confirm_delete = Some((id.clone(), self.playlists[index].name.clone())),
            None => self.delete_playlist(index),
        }
    }

    pub(super) fn ui_confirm_delete(&mut self, ctx: &egui::Context) {
        let Some((id, name)) = self.server.confirm_delete.clone() else { return };
        let (mut delete, mut close) = (false, false);
        egui::Window::new(tr("Delete playlist", "Listeyi sil"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(trf!("Delete \"{name}\" from the server?", "\"{name}\" sunucudan silinsin mi?"));
                ui.label(
                    RichText::new(tr(
                        "It disappears from your other devices too. The songs stay in the library.",
                        "Diğer cihazlarınızdan da kalkar. Şarkılar kitaplıkta kalır.",
                    ))
                    .small()
                    .weak(),
                );
                ui.horizontal(|ui| {
                    delete = ui.button(tr("Delete", "Sil")).clicked();
                    close = ui.button(tr("Cancel", "Vazgeç")).clicked();
                });
            });
        if delete {
            self.server_op(ListOp::Delete { id });
        }
        if delete || close {
            self.server.confirm_delete = None;
        }
    }

    // ---- ayarlar ------------------------------------------------------------

    pub(super) fn ui_server_settings(&mut self, ui: &mut egui::Ui) {
        if let Some(connection) = self.server.connection.clone() {
            ui.label(trf!("Signed in as {}", "Giriş yapan: {}", connection.user_name));
            let tracks = self.library.tracks.iter().filter(|t| t.remote.is_some()).count();
            let lists = self.playlists.iter().filter(|p| p.server_id.is_some()).count();
            ui.label(
                RichText::new(trf!(
                    "{} · {tracks} tracks · {lists} playlists",
                    "{} · {tracks} parça · {lists} liste",
                    connection.url
                ))
                .small()
                .weak(),
            );
            let (mut sync, mut sign_out) = (false, false);
            ui.horizontal(|ui| {
                let idle = self.server.busy == 0;
                sync = ui.add_enabled(idle, egui::Button::new(tr("Sync now", "Şimdi eşitle"))).clicked();
                sign_out = ui.button(tr("Sign out", "Çıkış yap")).clicked();
                if !idle {
                    ui.spinner();
                }
            });
            if sync {
                self.sync_server();
            }
            if sign_out {
                self.sign_out_server();
            }
        } else {
            ui.label(
                RichText::new(tr(
                    "Play the library and playlists of your own Jellyfin server.",
                    "Kendi Jellyfin sunucunuzdaki kitaplığı ve listeleri çalın.",
                ))
                .small()
                .weak(),
            );
            let mut submit = false;
            egui::Grid::new("settings-server").num_columns(2).spacing([20.0, 10.0]).show(ui, |ui| {
                ui.label(tr("Address", "Adres"));
                ui.add(egui::TextEdit::singleline(&mut self.server.form_url).desired_width(260.0));
                ui.end_row();
                ui.label(tr("User name", "Kullanıcı adı"));
                ui.add(egui::TextEdit::singleline(&mut self.server.form_user).desired_width(260.0));
                ui.end_row();
                ui.label(tr("Password", "Parola"));
                let field = ui.add(egui::TextEdit::singleline(&mut self.server.form_password).password(true).desired_width(260.0));
                submit = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                let ready = self.server.busy == 0 && !self.server.form_user.trim().is_empty();
                submit |= ui.add_enabled(ready, egui::Button::new(tr("Sign in", "Giriş yap"))).clicked();
                submit &= ready;
                if self.server.busy > 0 {
                    ui.spinner();
                }
            });
            if submit {
                self.server.note.clear();
                let job = Job::SignIn {
                    url: self.server.form_url.clone(),
                    user: self.server.form_user.clone(),
                    password: std::mem::take(&mut self.server.form_password),
                    device_id: self.server.device_id.clone(),
                };
                self.server.send(job);
            }
        }
        if !self.server.note.is_empty() {
            ui.label(&self.server.note);
        }
    }
}

/// "Listeye ekle" alt menüsü: normal listeler; seçilenin indeksini döndürür.
pub(super) fn playlist_menu(ui: &mut egui::Ui, playlists: &[Playlist], on_server: bool) -> Option<usize> {
    let mut picked = None;
    ui.menu_button(tr("Add to playlist", "Listeye ekle"), |ui| {
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (index, playlist) in playlists.iter().enumerate() {
                let usable = playlist.kind == PlaylistKind::Normal && (on_server || playlist.server_id.is_none());
                if usable && ui.button(&playlist.name).clicked() {
                    picked = Some(index);
                    ui.close_menu();
                }
            }
        });
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxitune_core::RemoteRef;
    use oxitune_plugins::jellyfin::ListEntry;

    #[test]
    fn server_lists_are_filled_from_the_library() {
        let track = Track {
            title: "Afterglow".into(),
            remote: Some(RemoteRef { id: "a".into(), ..Default::default() }),
            ..Default::default()
        };
        let by_id = HashMap::from([("a", &track)]);
        let entry = |item: &str, entry: &str| ListEntry { item: item.into(), entry: entry.into() };
        let list = ServerList {
            id: "l".into(),
            name: "Liste".into(),
            // Aynı parça iki kez eklenebilir; satır kimlikleri farklıdır.
            entries: vec![entry("a", "e1"), entry("yeni", "e2"), entry("a", "e3")],
        };
        let (tracks, missing) = resolve(&list, &by_id);
        let entries: Vec<_> = tracks.iter().map(|t| t.remote.as_ref().unwrap().entry.as_str()).collect();
        assert_eq!((entries, missing), (vec!["e1", "e3"], 1));
    }
}
