use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use eframe::egui::{self, Align, Color32, Layout, RichText, Sense};
use egui_extras::{Column, TableBuilder};
use oxitune_core::plugin::lock;
use oxitune_core::{
    fmt_time, scan_paths, set_lang, tr, trf, AudioEngine, Cue, Lang, Library, PlaybackOrder, Playlist,
    PlaylistKind, PluginInfo, ProcessorChain, Queue, SmartKind, Stats, Track, SUPPORTED_EXTENSIONS,
};
use oxitune_plugins::{
    preset_label, Equalizer, Lyrics, SpectrumAnalyzer, BAND_FREQUENCIES, MAX_GAIN_DB, PRESETS,
};

use crate::covers::CoverCache;
use crate::enrich::{self, EnrichResult, Enricher};
use crate::state::{data_dir, Resume, SavedState, VisMode};
use crate::taskbar::{MediaInfo, MediaState, Taskbar, ThumbCmd};
use crate::theme::{self, ThemeKind};
use oxitune_plugins::biography::Biography;
use oxitune_plugins::jellyfin::ListOp;
use oxitune_plugins::update::Release;

mod modern;
mod outbox;
mod phone;
mod server;
mod settings;
mod upload;
mod vinyra;

pub use outbox::Outbox;
pub use phone::glass::GlassSettings;
pub use phone::{list_cover, Kept};
use phone::QUEUE;

const ACCENT: Color32 = Color32::from_rgb(240, 160, 60);
/// Filtreli kütüphane görünümünde çizilen en fazla satır.
const MAX_FILTER_ROWS: usize = 500;
/// Değişen durum en geç bu kadar sonra diske yazılır.
const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, PartialEq, Eq)]
enum PlayState {
    Stopped,
    Playing,
    Paused,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Çalan parçadan sonra kendiliğinden çalınacak parça.
struct Upcoming {
    playlist: usize,
    index: usize,
    path: PathBuf,
    /// Ses motoruna verildi mi (boşluksuz geçilecek mi)?
    queued: bool,
}

/// Uyku zamanlayıcısı: çalmayı kendiliğinden duraklatır.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Sleep {
    At(std::time::Instant),
    EndOfTrack,
}

/// Zamanlayıcı dolmadan önce sesin kısılmaya başladığı süre.
const SLEEP_FADE_SECS: f32 = 10.0;
/// Ok tuşlarıyla sarma adımı (saniye).
const SEEK_STEP_SECS: f64 = 5.0;
pub(crate) const CROSSFADE_CHOICES: [f32; 6] = [0.0, 2.0, 4.0, 6.0, 8.0, 12.0];
pub(crate) const SLEEP_CHOICES_MIN: [u64; 5] = [15, 30, 45, 60, 90];

enum ScanTarget {
    Playlist { index: usize, play_first: bool },
    /// Dosyaları listeye eklemeden hemen çal (telefon görünümü).
    Queue,
    Library,
}

/// Arka plan iş parçacıklarından arayüze gelen sonuçlar.
enum BgMsg {
    Scanned { target: ScanTarget, tracks: Vec<Track> },
    Lyrics { path: PathBuf, result: Result<Lyrics, String> },
    Enriched(EnrichResult),
    TagsWritten { path: PathBuf, result: Result<bool, String> },
    Bio { artist: String, result: Result<Option<Biography>, String> },
    Update { manual: bool, result: Result<Option<Release>, String> },
    UpdateDownloaded(Result<PathBuf, String>),
    Server(server::ServerMsg),
    Upload(u64, upload::UploadMsg),
    Vinyra(vinyra::VinyraMsg),
    /// Arka plandaki bir işin kullanıcıya gösterilecek hatası.
    Note(String),
    /// Klasör izleme: yeni bulunan parçalar ve artık bulunmayan dosyalar.
    Watched { tracks: Vec<Track>, gone: Vec<PathBuf> },
    TagsEdited { path: PathBuf, result: Result<Track, String> },
}

/// Açık "etiketleri düzenle" penceresi.
pub(crate) struct TagEditor {
    path: PathBuf,
    title: String,
    artist: String,
    album: String,
    album_artist: String,
    genre: String,
    year: String,
    track_no: String,
    disc_no: String,
    error: String,
    busy: bool,
}

/// Kitaplık klasörleri bu aralıkla yeni ve silinmiş dosyalar için denetlenir.
const WATCH_INTERVAL: Duration = Duration::from_secs(120);
/// Mini oynatıcının pencere boyutu.
const MINI_SIZE: egui::Vec2 = egui::vec2(380.0, 138.0);
/// Bu kadar yeni değişmiş dosya (kopyalanıyor olabilir) bir sonraki tura bırakılır.
const SETTLE_TIME: Duration = Duration::from_secs(10);

enum RowAction {
    Select(usize),
    Play(usize),
    Remove(usize),
    LookUp(usize),
    /// (satır, liste): parçayı seçilen çalma listesine ekle.
    AddTo(usize, usize),
    Favorite(usize),
    EditTags(usize),
    /// (satır, yeni sıra): parçayı liste içinde taşı.
    Move(usize, usize),
}

enum LibAction {
    /// Kütüphane indekslerini etkin listeye ekle; `play` ise ilkini çal.
    Add { indices: Vec<usize>, play: bool },
    /// Kütüphane indekslerini seçilen çalma listesine ekle.
    AddTo { indices: Vec<usize>, playlist: usize },
    /// Şarkıyı etkin listede bul (yoksa ekle), seç ve görünür alana kaydır.
    Open { index: usize, play: bool },
    /// Sanatçının şarkılarını yeni (ya da var olan) bir sekmede aç.
    OpenArtist(String),
    /// Kütüphane parçasının sanatçısı için sanatçı sekmesini aç.
    OpenArtistOf(usize),
    AddFolder,
    RemoveFolder(PathBuf),
    Rescan,
}

struct ArtistNode {
    name: String,
    count: usize,
    albums: Vec<(String, Vec<usize>)>,
}

pub struct App {
    ctx: egui::Context,
    engine: Option<AudioEngine>,
    eq: Arc<Mutex<Equalizer>>,
    spectrum: Arc<Mutex<SpectrumAnalyzer>>,
    /// Ses işleme zinciri (yüklü eklenti listesi için).
    chain: ProcessorChain,
    lang: Lang,
    /// Dil, Windows'un dilini mi izliyor?
    lang_auto: bool,
    /// Medya tuşları genel kısayol olarak kayıtlı mı (arka planda da çalışır).
    global_media_keys: bool,
    settings_open: bool,
    auto_update_check: bool,
    update: settings::UpdateState,
    /// Jellyfin sunucusu: oturum ve süren işler.
    server: server::ServerState,
    upload: upload::UploadState,
    /// Şarkı indirme (Vinyra).
    vinyra: vinyra::VinyraState,
    /// Telefon görünümünün durumu ve çalma sırası.
    phone: phone::PhoneState,
    queue: Queue,

    playlists: Vec<Playlist>,
    active: usize,
    selected: Option<usize>,
    /// Çalma listesinde bir sonraki karede görünür alana getirilecek satır.
    scroll_to: Option<(usize, Option<Align>)>,
    /// Çalan parçanın (liste, satır) konumu.
    playing: Option<(usize, usize)>,
    now_playing: Option<Track>,
    state: PlayState,
    order: PlaybackOrder,
    volume: f32,
    seek_preview: Option<f64>,

    library: Library,
    lib_filter: String,
    lib_tree: Vec<ArtistNode>,
    lib_tree_stale: bool,

    lyrics: Option<Lyrics>,
    lyrics_note: String,
    lyrics_loading: bool,
    lyrics_line: Option<usize>,
    /// Çalan parçanın albüm kapağı.
    cover: Option<egui::TextureHandle>,
    /// Çalan parçanın kapağından çıkarılan baskın renk.
    accent: Option<Color32>,
    /// Çalan kapağın öne çıkan üç rengi.
    cover_colors: Option<[Color32; 3]>,
    /// Windows medya kartı için yazılan kapak dosyası; iki ad dönüşümlü kullanılır
    /// (kart eskisini okurken yenisi yazılabilsin).
    media_cover: Option<PathBuf>,
    cover_serial: u8,
    /// Küçük kapaklar (kütüphane ızgarası, çalma listesi başlıkları).
    covers: CoverCache,
    theme: ThemeKind,
    modern: modern::ModernState,

    data_dir: PathBuf,
    enricher: Enricher,
    /// Görev çubuğu küçük resim düğmeleri (Windows).
    taskbar: Option<Taskbar>,
    auto_online: bool,
    write_tags: bool,
    /// Etiket yazımı süren ve bu oturumda yazılamayan dosyalar.
    tag_inflight: HashSet<PathBuf>,
    tag_failed: HashSet<PathBuf>,

    tx: mpsc::Sender<BgMsg>,
    rx: mpsc::Receiver<BgMsg>,
    pending_scans: usize,

    show_library: bool,
    show_lyrics: bool,
    show_visualizer: bool,
    show_eq: bool,
    show_plugins: bool,
    vis_mode: VisMode,
    vis_levels: Vec<f32>,

    renaming: Option<(usize, String)>,
    status: String,
    rng: u64,
    /// Son aralıklı kayıttan beri bir şey olmuş olabilir mi (girdi, arka plan iletisi)?
    touched: bool,
    upcoming: Option<Upcoming>,
    watch_at: Option<std::time::Instant>,
    /// Pencere kapatılınca program bildirim alanında çalışmayı sürdürsün mü?
    pub(crate) close_to_tray: bool,
    pub(crate) glass: GlassSettings,
    /// Pencere şu an bildirim alanına küçültülmüş mü?
    in_tray: bool,
    /// Gerçekten çıkılıyor (kapatma, bildirim alanına küçültmeye çevrilmez).
    quitting: bool,
    /// Mini oynatıcı açık mı ve açılmadan önceki pencere boyutu.
    pub(crate) mini: bool,
    before_mini: Option<egui::Vec2>,
    watching: bool,
    tag_editor: Option<TagEditor>,
    /// Favoriler, çalma sayıları ve son çalınma zamanları.
    pub(crate) stats: Stats,
    /// Çalan parça bu çalışta sayıldı mı?
    counted: bool,
    /// Çalan parçanın başladığı an (Unix saniyesi) ve ListenBrainz belirteci.
    listen_started: u64,
    pub(crate) listenbrainz: String,
    /// Sunucuya bildirilen son parçanın süresi (bittiği konum olarak bildirilir).
    last_duration: f64,
    /// Önceki oturumdan kalan parça ve konumu; çalmaya basılınca oradan sürer.
    resume: Option<(PathBuf, f64)>,
    pub(crate) sleep: Option<Sleep>,
    /// Parçalar arası karıştırma süresi (sn); 0 yalnızca boşluksuz geçiş.
    pub(crate) crossfade_secs: f32,
    /// Ses düzeyi, dosyalardaki ReplayGain etiketine göre dengelensin mi?
    pub(crate) normalize: bool,
    /// Seçilen çıkış aygıtı; `None` Windows'un varsayılanı.
    pub(crate) output_device: Option<String>,
    devices: (Option<std::time::Instant>, Vec<String>),
    last_autosave: std::time::Instant,
    /// En son yazılan durumun özeti; değişmediyse diske yazılmaz.
    saved_digest: Arc<Mutex<Option<u64>>>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Dil, durum okunmadan önce bilinmediğinden önce varsayılan (İngilizce)
        // kullanılır; sonra kayıtlı dil uygulanır.
        let saved = SavedState::load();
        set_lang(saved.lang);
        install_fonts(&cc.egui_ctx, saved.theme);
        theme::apply(&cc.egui_ctx, saved.theme);

        let eq = Arc::new(Mutex::new(Equalizer::new(saved.eq)));
        let spectrum = Arc::new(Mutex::new(SpectrumAnalyzer::new()));
        let chain = ProcessorChain::new();
        // Sıra önemli: görselleştirici ekolayzırdan çıkan sesi görür.
        chain.add(eq.clone());
        chain.add(spectrum.clone());
        let chain_handle = chain.clone();

        let mut status = String::from(tr("Ready", "Hazır"));
        let engine = match AudioEngine::with_device(chain, saved.output_device.as_deref()) {
            Ok(mut engine) => {
                engine.set_volume(saved.volume);
                engine.set_crossfade(saved.crossfade_secs);
                Some(engine)
            }
            Err(e) => {
                status = e;
                None
            }
        };

        let (tx, rx) = mpsc::channel();
        let data_dir = data_dir();
        let enricher = {
            let tx = tx.clone();
            let ctx = cc.egui_ctx.clone();
            Enricher::start(data_dir.clone(), move |result| {
                let _ = tx.send(BgMsg::Enriched(result));
                ctx.request_repaint();
            })
        };
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);

        let mut app = App {
            ctx: cc.egui_ctx.clone(),
            engine,
            eq,
            spectrum,
            chain: chain_handle,
            server: server::ServerState::start(&saved, data_dir.clone(), tx.clone(), cc.egui_ctx.clone()),
            upload: Default::default(),
            vinyra: vinyra::VinyraState::new(saved.vinyra),
            phone: phone::PhoneState::new(saved.local_only, saved.kept),
            queue: Queue::default(),
            lang: saved.lang,
            lang_auto: saved.lang_auto,
            global_media_keys: saved.global_media_keys,
            settings_open: false,
            auto_update_check: saved.auto_update_check,
            update: Default::default(),
            active: saved.active_playlist,
            playlists: saved.playlists,
            selected: None,
            scroll_to: None,
            playing: None,
            now_playing: None,
            state: PlayState::Stopped,
            order: saved.order,
            volume: saved.volume,
            seek_preview: None,
            library: saved.library,
            lib_filter: String::new(),
            lib_tree: Vec::new(),
            lib_tree_stale: true,
            lyrics: None,
            lyrics_note: String::new(),
            lyrics_loading: false,
            lyrics_line: None,
            cover: None,
            accent: None,
            media_cover: None,
            cover_serial: 0,
            covers: CoverCache::new(cc.egui_ctx.clone(), data_dir.clone()),
            theme: saved.theme,
            modern: Default::default(),
            data_dir,
            enricher,
            taskbar: Taskbar::install(cc),
            auto_online: saved.auto_online,
            write_tags: saved.write_tags,
            tag_inflight: HashSet::new(),
            tag_failed: HashSet::new(),
            tx,
            rx,
            pending_scans: 0,
            show_library: saved.show_library,
            show_lyrics: saved.show_lyrics,
            show_visualizer: saved.show_visualizer,
            show_eq: false,
            show_plugins: false,
            vis_mode: saved.vis_mode,
            vis_levels: Vec::new(),
            renaming: None,
            status,
            rng: seed | 1,
            touched: false,
            upcoming: None,
            watch_at: None,
            close_to_tray: saved.close_to_tray,
            glass: saved.glass,
            cover_colors: None,
            in_tray: false,
            quitting: false,
            mini: false,
            before_mini: None,
            watching: false,
            tag_editor: None,
            stats: saved.stats,
            counted: false,
            listen_started: 0,
            listenbrainz: saved.listenbrainz,
            last_duration: 0.0,
            resume: None,
            sleep: None,
            crossfade_secs: saved.crossfade_secs,
            normalize: saved.normalize,
            output_device: saved.output_device,
            devices: (None, Vec::new()),
            last_autosave: std::time::Instant::now(),
            saved_digest: Default::default(),
        };

        enrich::register_server_images(&app.library.tracks, &app.playlists);
        // Açılışta GitHub'dan yeni sürüm var mı (arka planda, ayardan kapatılabilir).
        if app.auto_update_check {
            app.check_for_updates(false);
        }
        // Medya tuşları (görev çubuğu penceresi hazır olduktan sonra).
        let global_media_keys = app.global_media_keys;
        if let Some(taskbar) = app.taskbar.as_mut() {
            taskbar.set_tray(app.close_to_tray);
            taskbar.set_media_keys(global_media_keys);
        }
        // "Birlikte aç" / komut satırı: verilen dosya ve klasörleri ekle, ilkini çal.
        let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        if !args.is_empty() {
            let target = app.play_target(true);
            app.scan(args, target);
        } else if let Some(resume) = saved.resume {
            app.restore(resume);
        }
        // Önceki oturumda bulunup henüz dosyaya yazılmamış bilgiler.
        app.queue_tag_writes();
        app
    }

    fn save_state(&self) -> Result<(), String> {
        self.snapshot().save()
    }

    /// Listeler, kitaplık ve ayarlar yalnızca kapanışta yazılırsa çökme ya da
    /// elektrik kesintisinde kaybolur; bu yüzden değiştikçe arka planda da
    /// kaydedilir. Boştayken (girdi ve ileti yokken) hiçbir şey yapmaz.
    fn autosave_tick(&mut self) {
        if !self.touched || self.last_autosave.elapsed() < AUTOSAVE_INTERVAL {
            return;
        }
        self.touched = false;
        self.last_autosave = std::time::Instant::now();
        let (snapshot, digest) = (self.snapshot(), self.saved_digest.clone());
        std::thread::spawn(move || {
            if let Err(e) = snapshot.save_if_changed(&digest) {
                eprintln!("Durum kaydedilemedi: {e}");
            }
        });
    }

    fn snapshot(&self) -> SavedState {
        SavedState {
            // Dinamik sekmelerin parçaları kütüphaneden yeniden üretilir.
            playlists: self
                .playlists
                .iter()
                .map(|p| if p.kind.is_dynamic() { Playlist { tracks: Vec::new(), ..p.clone() } } else { p.clone() })
                .collect(),
            active_playlist: self.active,
            library: self.library.clone(),
            volume: self.volume,
            order: self.order,
            eq: lock(&self.eq).settings(),
            show_library: self.show_library,
            show_lyrics: self.show_lyrics,
            show_visualizer: self.show_visualizer,
            vis_mode: self.vis_mode,
            theme: self.theme,
            lang: self.lang,
            lang_auto: self.lang_auto,
            local_only: self.phone.local_only,
            quality: self.server.quality,
            downloads: self.server.pinned.iter().map(phone::View::key).collect(),
            download_files: self.pinned_files(),
            global_media_keys: self.global_media_keys,
            auto_update_check: self.auto_update_check,
            auto_online: self.auto_online,
            write_tags: self.write_tags,
            server: self.server.connection.clone(),
            device_id: self.server.device_id.clone(),
            stats: self.stats.clone(),
            close_to_tray: self.close_to_tray,
            glass: self.glass,
            vinyra: self.vinyra.settings.clone(),
            kept: self.phone.kept.clone(),
            outbox: self.server.outbox.clone(),
            listenbrainz: self.listenbrainz.clone(),
            crossfade_secs: self.crossfade_secs,
            normalize: self.normalize,
            output_device: self.output_device.clone(),
            resume: self.now_playing.as_ref().zip(self.playing).map(|(track, (playlist, index))| Resume {
                queue: (playlist == QUEUE).then(|| self.queue.clone()),
                playlist: if playlist == QUEUE { 0 } else { playlist },
                index,
                track: track.clone(),
                position: self.position(),
            }),
        }
    }

    /// Önceki oturumda çalan parçayı (çalmadan) geri getirir.
    fn restore(&mut self, resume: Resume) {
        let playlist = match resume.queue {
            Some(queue) if resume.index < queue.tracks.len() => {
                self.queue = queue;
                QUEUE
            }
            Some(_) => return,
            None if resume.playlist < self.playlists.len() => resume.playlist,
            None => return,
        };
        self.playing = Some((playlist, resume.index));
        self.lyrics = enrich::load_lyrics(&self.data_dir, &resume.track.path);
        self.load_cover(&resume.track.path);
        self.resume = Some((resume.track.path.clone(), resume.position.max(0.0)));
        self.now_playing = Some(resume.track);
    }

    fn next_random(&mut self) -> u64 {
        // xorshift64
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    // ---- arka plan işleri -------------------------------------------------

    /// Sürüklenen ya da komut satırından gelen dosyaların gideceği yer.
    fn play_target(&mut self, play_first: bool) -> ScanTarget {
        if self.is_phone() {
            return ScanTarget::Queue;
        }
        ScanTarget::Playlist { index: self.target_playlist(), play_first }
    }

    fn scan(&mut self, paths: Vec<PathBuf>, target: ScanTarget) {
        if paths.is_empty() {
            return;
        }
        self.pending_scans += 1;
        self.status = tr("Scanning files…", "Dosyalar taranıyor…").into();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let tracks = scan_paths(&paths);
            let _ = tx.send(BgMsg::Scanned { target, tracks });
            ctx.request_repaint();
        });
    }

    fn poll_background(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            self.touched = true;
            match msg {
                BgMsg::Scanned { target, tracks } => {
                    self.pending_scans = self.pending_scans.saturating_sub(1);
                    let count = tracks.len();
                    match target {
                        ScanTarget::Library => {
                            self.library.merge(tracks);
                            self.lib_tree_stale = true;
                            self.status = trf!("Scanned {count} tracks into the library", "Kütüphaneye {count} parça tarandı");
                        }
                        ScanTarget::Queue if tracks.is_empty() => {
                            self.notify(tr("No audio files found", "Ses dosyası bulunamadı"));
                        }
                        ScanTarget::Queue => self.play_queue(tracks, 0, None),
                        ScanTarget::Playlist { index, play_first } => {
                            // Tarama sürerken liste silinmiş ya da dinamik bir sekmeye geçilmiş olabilir.
                            let normal = self.playlists.get(index).is_some_and(|p| p.kind == PlaylistKind::Normal && p.server_id.is_none());
                            let index = if normal { index } else { self.target_playlist() };
                            let first = self.playlists[index].tracks.len();
                            if self.auto_online {
                                for track in tracks.iter().filter(|t| !t.online_checked) {
                                    self.enricher.push(track.clone(), false);
                                }
                            }
                            self.playlists[index].tracks.extend(tracks);
                            self.status = trf!("Added {count} tracks", "{count} parça eklendi");
                            if play_first && count > 0 {
                                self.play_at(index, first);
                            }
                        }
                    }
                }
                BgMsg::Lyrics { path, result } => {
                    // Yanıt gelene kadar başka parçaya geçilmiş olabilir.
                    if self.now_playing.as_ref().map(|t| &t.path) != Some(&path) {
                        continue;
                    }
                    self.lyrics_loading = false;
                    match result {
                        Ok(lyrics) => {
                            self.lyrics_note.clear();
                            self.lyrics_line = None;
                            self.lyrics = Some(lyrics);
                        }
                        Err(e) => self.lyrics_note = e,
                    }
                }
                BgMsg::Enriched(result) => self.apply_enrichment(result),
                BgMsg::Update { manual, result } => self.on_update_checked(manual, result),
                BgMsg::Server(msg) => self.on_server(msg),
                BgMsg::Upload(run, msg) => self.on_upload(run, msg),
                BgMsg::Vinyra(msg) => self.on_vinyra(msg),
                BgMsg::Note(text) => self.status = text,
                BgMsg::Watched { tracks, gone } => {
                    self.watching = false;
                    if tracks.is_empty() && gone.is_empty() {
                        continue;
                    }
                    let (added, removed) = (tracks.len(), gone.len());
                    let gone: HashSet<PathBuf> = gone.into_iter().collect();
                    self.library.tracks.retain(|t| t.remote.is_some() || !gone.contains(&t.path));
                    self.library.merge(tracks);
                    self.lib_tree_stale = true;
                    self.status = trf!(
                        "Library updated: {added} new, {removed} removed",
                        "Kitaplık güncellendi: {added} yeni, {removed} silinmiş"
                    );
                }
                BgMsg::TagsEdited { path, result } => self.on_tags_edited(path, result),
                BgMsg::UpdateDownloaded(result) => self.on_update_downloaded(result),
                BgMsg::Bio { artist, result } => {
                    if self.modern.bio.artist == artist {
                        let bio = &mut self.modern.bio;
                        bio.loading = false;
                        match result {
                            Ok(Some(found)) => {
                                bio.text = Some(found.text);
                                bio.source = found.source;
                            }
                            Ok(None) => bio.note = tr("No biography found for this artist.", "Bu sanatçı için biyografi bulunamadı.").into(),
                            Err(e) => bio.note = trf!("Could not fetch the biography: {e}", "Biyografi getirilemedi: {e}"),
                        }
                    }
                }
                BgMsg::TagsWritten { path, result } => {
                    self.tag_inflight.remove(&path);
                    match result {
                        Ok(written) => {
                            let playlist_tracks = self.playlists.iter_mut().flat_map(|p| p.tracks.iter_mut());
                            for track in playlist_tracks
                                .chain(self.library.tracks.iter_mut())
                                .chain(self.now_playing.iter_mut())
                                .filter(|t| t.path == path)
                            {
                                track.tags_synced = true;
                                if written {
                                    self.status = trf!("Tags written to the file: {}", "Etiketler dosyaya yazıldı: {}", track.title);
                                }
                            }
                        }
                        Err(e) => {
                            self.status = trf!("Could not write tags ({}): {e}", "Etiket yazılamadı ({}): {e}", path.display());
                            self.tag_failed.insert(path);
                        }
                    }
                }
            }
        }
    }

    /// Çevrimiçi bulunan bilgileri aynı dosyayı gösteren tüm kayıtlara işler.
    fn apply_enrichment(&mut self, result: EnrichResult) {
        let checked = result.error.is_none();
        if result.cover_saved {
            self.covers.invalidate(&result.path);
        }
        let mut changed = false;
        let mut title = String::new();
        let playlist_tracks = self.playlists.iter_mut().flat_map(|p| p.tracks.iter_mut());
        for track in playlist_tracks
            .chain(self.library.tracks.iter_mut())
            .chain(self.queue.tracks.iter_mut())
            .chain(self.now_playing.iter_mut())
            .filter(|t| t.path == result.path)
        {
            if let Some(info) = &result.info {
                changed |= info.apply_to(track);
            }
            track.online_checked |= checked;
            title = track.title.clone();
        }
        if changed {
            self.lib_tree_stale = true;
        }

        let is_current = self.now_playing.as_ref().is_some_and(|t| t.path == result.path);
        if is_current {
            if self.cover.is_none() && result.cover_saved {
                self.load_cover(&result.path);
            }
            if self.lyrics.is_none() && result.lyrics_saved {
                self.lyrics = enrich::load_lyrics(&self.data_dir, &result.path);
                self.lyrics_line = None;
            }
            if changed && self.state != PlayState::Stopped {
                if let Some(track) = &self.now_playing {
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                        "{} — {} · {}",
                        track.title,
                        track.artist_or_unknown(),
                        crate::APP_NAME
                    )));
                }
                self.publish_media();
            }
        }

        let mut found = Vec::new();
        if changed {
            found.push(tr("info", "bilgiler"));
        }
        if result.cover_saved {
            found.push(tr("cover art", "kapak"));
        }
        if result.lyrics_saved {
            found.push(tr("lyrics", "söz"));
        }
        if !found.is_empty() {
            self.status = trf!("Found online ({}): {title}", "Çevrimiçi bulundu ({}): {title}", found.join(", "));
        } else if let Some(error) = result.error {
            self.status = trf!("Online lookup failed: {error}", "Çevrimiçi arama başarısız: {error}");
        }
        self.queue_tag_writes();
    }

    /// Çevrimiçi tamamlanmış ama henüz dosyasına yazılmamış parçaları arka
    /// planda etiketler. Çalmakta olan dosya, çözücü onu okurken
    /// değiştirilmesin diye parça bitene kadar bekletilir.
    fn queue_tag_writes(&mut self) {
        if !self.write_tags {
            return;
        }
        let playing = self
            .now_playing
            .as_ref()
            .filter(|_| self.state != PlayState::Stopped)
            .map(|t| t.path.clone());
        let mut batch: Vec<Track> = Vec::new();
        for track in self.playlists.iter().flat_map(|p| p.tracks.iter()).chain(self.library.tracks.iter()) {
            if track.online_checked
                && !track.tags_synced
                && playing.as_ref() != Some(&track.path)
                // Sıradaki parçanın dosyası da ses motorunda açıktır.
                && self.upcoming.as_ref().map_or(true, |u| !u.queued || u.path != track.path)
                && !self.tag_failed.contains(&track.path)
                && self.tag_inflight.insert(track.path.clone())
            {
                batch.push(track.clone());
            }
        }
        if batch.is_empty() {
            return;
        }
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let data_dir = self.data_dir.clone();
        std::thread::spawn(move || {
            for track in batch {
                let update = oxitune_core::TagUpdate {
                    // Dosya adından türetilmiş başlığı etiket diye yazma.
                    title: if track.title_is_file_name() { String::new() } else { track.title.clone() },
                    artist: track.artist.clone(),
                    album: track.album.clone(),
                    genre: track.genre.clone(),
                    year: track.year,
                    track_no: track.track_no,
                    cover: std::fs::read(enrich::cover_cache_path(&data_dir, &track.path)).ok(),
                    lyrics: std::fs::read_to_string(enrich::lyrics_cache_path(&data_dir, &track.path)).ok(),
                };
                let result = oxitune_core::write_missing_tags(&track.path, &update);
                let _ = tx.send(BgMsg::TagsWritten { path: track.path, result });
                ctx.request_repaint();
            }
        });
    }

    fn load_cover(&mut self, track_path: &std::path::Path) {
        self.accent = None;
        self.cover_colors = None;
        self.media_cover = None;
        self.cover = enrich::load_cover_bytes(&self.data_dir, track_path)
            .and_then(|bytes| image::load_from_memory(&bytes).ok())
            .map(|decoded| {
                let rgba = decoded.thumbnail(600, 600).to_rgba8();
                self.accent = crate::covers::dominant_color(&rgba);
                self.cover_colors = crate::covers::three_colors(&rgba);
                // Windows medya kartı kapağı dosyadan okur.
                self.cover_serial ^= 1;
                let file = self.data_dir.join(format!("media-cover-{}.png", self.cover_serial));
                self.media_cover = rgba.save(&file).ok().map(|_| file);
                let size = [rgba.width() as usize, rgba.height() as usize];
                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.ctx.load_texture("cover", pixels, crate::covers::SMOOTH)
            });
    }

    fn fetch_lyrics_online(&mut self) {
        let Some(track) = self.now_playing.clone() else { return };
        self.lyrics_loading = true;
        self.lyrics_note = tr("Searching lrclib.net…", "lrclib.net'te aranıyor…").into();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let data_dir = self.data_dir.clone();
        std::thread::spawn(move || {
            let result = match enrich::find_lyrics(&track) {
                Ok(Some(text)) => {
                    enrich::save_lyrics(&data_dir, &track.path, &text);
                    Ok(Lyrics::parse(&text, "lrclib.net"))
                }
                Ok(None) => Err(tr("No lyrics found for this track", "Bu parça için söz bulunamadı").to_string()),
                Err(e) => Err(e),
            };
            let _ = tx.send(BgMsg::Lyrics { path: track.path, result });
            ctx.request_repaint();
        });
    }

    // ---- çalma denetimi ---------------------------------------------------

    fn play_at(&mut self, playlist: usize, index: usize) {
        let Some(track) = self.tracks_of(playlist).get(index).cloned() else { return };
        if self.wait_for_download(playlist, index, &track) {
            return;
        }
        let cue = self.cue_for(&track);
        let Some(engine) = self.engine.as_mut() else {
            self.notify(tr("No audio device; cannot play", "Ses aygıtı yok; çalınamıyor"));
            return;
        };
        match engine.play(&cue) {
            Ok(()) => {
                // Önceki oturumdan kalan parçaysa kaldığı yerden sürer.
                if let Some((_, position)) = self.resume.take().filter(|(path, _)| *path == track.path) {
                    let _ = engine.seek(position);
                }
                self.track_started(playlist, index, track);
            }
            Err(e) => {
                // Bozuk dosyada takılıp kalma: konumu ilerlet ki İleri bir sonrakine geçsin.
                self.playing = Some((playlist, index));
                self.notify(format!("{}: {e}", track.title));
                self.stop_keep_position();
            }
        }
    }

    fn cue_for(&self, track: &Track) -> Cue {
        let gain_db = if self.normalize { oxitune_core::read_replay_gain(&track.path).unwrap_or(0.0) } else { 0.0 };
        Cue { path: track.path.clone(), gain_db, duration_secs: track.duration_secs }
    }

    /// Bir parça çalmaya başladığında (elle ya da boşluksuz geçişle) arayüzü günceller.
    fn track_started(&mut self, playlist: usize, index: usize, track: Track) {
        {
            {
                self.upcoming = None;
                self.counted = false;
                self.listen_started = unix_now();
                self.scrobble(&track, None);
                self.report_playback(Some(&track), 0.0, false);
                self.state = PlayState::Playing;
                self.playing = Some((playlist, index));
                if playlist == self.active {
                    // Sıradaki parçaya geçilince çalan satır görünür kalsın.
                    self.scroll_to = Some((index, None));
                }
                self.seek_preview = None;
                self.status = trf!("Playing: {}", "Çalıyor: {}", track.title);
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                    "{} — {} · {}",
                    track.title,
                    track.artist_or_unknown(),
                    crate::APP_NAME
                )));
                self.lyrics = enrich::load_lyrics(&self.data_dir, &track.path);
                self.lyrics_note.clear();
                self.lyrics_loading = false;
                self.lyrics_line = None;
                self.load_cover(&track.path);
                if self.auto_online && !track.online_checked {
                    // Çalan parça kuyruğun önüne geçer.
                    self.enricher.push(track.clone(), true);
                }
                self.now_playing = Some(track);
                self.publish_media();
                // Az önce çalan parça artık serbest; bekleyen etiketleri yaz.
                self.queue_tag_writes();
                self.prefetch_next();
            }
        }
    }

    /// Çalan parçadan sonra kendiliğinden gelecek parça: (liste, satır, dosya).
    fn peek_next(&mut self, playlist: usize, index: usize) -> Option<(usize, usize, PathBuf)> {
        if self.sleep == Some(Sleep::EndOfTrack) {
            return None;
        }
        let next = if playlist == QUEUE {
            self.queue.next(index, true)?
        } else {
            let tracks = &self.playlists.get(playlist)?.tracks;
            let len = tracks.len();
            // Karışık çalmada bir kez seçilen parça, liste değişmedikçe korunur.
            let kept = self
                .upcoming
                .as_ref()
                .filter(|u| self.order == PlaybackOrder::Shuffle && u.playlist == playlist)
                .filter(|u| tracks.get(u.index).is_some_and(|t| t.path == u.path))
                .map(|u| u.index);
            match kept {
                Some(index) => index,
                None => {
                    let random = self.next_random();
                    self.order.next(Some(index), len, true, random)?
                }
            }
        };
        let path = self.tracks_of(playlist).get(next)?.path.clone();
        Some((playlist, next, path))
    }

    /// Her karede: boşluksuz geçiş olduysa arayüzü yeni parçaya taşır ve
    /// sıradaki parçayı ses motoruna önceden verir.
    fn gapless_tick(&mut self) {
        if self.state == PlayState::Stopped {
            return;
        }
        if self.engine.as_mut().is_some_and(|e| e.take_advanced()) {
            if let Some(up) = self.upcoming.take() {
                let tracks = self.tracks_of(up.playlist);
                let index = match tracks.get(up.index).filter(|t| t.path == up.path) {
                    Some(_) => Some(up.index),
                    None => tracks.iter().position(|t| t.path == up.path),
                };
                match index.and_then(|i| Some((i, self.tracks_of(up.playlist).get(i)?.clone()))) {
                    Some((index, track)) => self.track_started(up.playlist, index, track),
                    None => self.stop_keep_position(),
                }
            }
        }
        let Some((playlist, index)) = self.playing.filter(|_| self.state != PlayState::Stopped) else { return };
        let expected = self.peek_next(playlist, index);
        let unchanged = match (&self.upcoming, &expected) {
            (Some(up), Some((pl, i, path))) => up.playlist == *pl && up.index == *i && up.path == *path,
            (None, None) => true,
            _ => false,
        };
        if unchanged {
            return;
        }
        let cue = expected.as_ref().filter(|(_, _, path)| path.is_file()).and_then(|(pl, i, _)| {
            self.tracks_of(*pl).get(*i).map(|track| self.cue_for(track))
        });
        let queued = self.engine.as_mut().is_some_and(|e| e.set_next(cue.as_ref()).unwrap_or(false));
        self.upcoming = expected.map(|(playlist, index, path)| Upcoming { playlist, index, path, queued });
    }

    /// Her karede: parça yeterince dinlendiyse çalma sayısını artırır ve
    /// sunucuya aralıklı olarak konum bildirir.
    fn stats_tick(&mut self) {
        if self.state == PlayState::Stopped {
            return;
        }
        let position = self.position();
        if self.server.report_due() {
            if let Some(track) = self.now_playing.clone() {
                self.report_playback(Some(&track), position, self.state == PlayState::Paused);
            }
        }
        let Some(track) = self.now_playing.as_ref().filter(|_| !self.counted) else { return };
        // Yaygın kural: parçanın yarısı ya da dört dakikası dinlendiyse "çalındı" sayılır.
        let needed = if track.duration_secs > 0.0 { (track.duration_secs / 2.0).min(240.0) } else { 30.0 };
        if position < needed {
            return;
        }
        self.counted = true;
        let track = track.clone();
        self.stats.record_play(&track, unix_now());
        self.scrobble(&track, Some(self.listen_started));
        self.listen_finished(&track);
        self.stats_changed();
    }

    /// Dinlemeyi ListenBrainz'e bildirir (belirteç girilmişse). `at` yoksa "şu an çalıyor".
    fn scrobble(&self, track: &Track, at: Option<u64>) {
        if self.listenbrainz.trim().is_empty() {
            return;
        }
        let (token, track, tx, ctx) = (self.listenbrainz.clone(), track.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            // "Şu an çalıyor" bildirimi başarısız olursa sessiz kalınır; asıl kayıt bildirilir.
            if let (Err(e), Some(_)) = (oxitune_plugins::scrobble::submit(&token, &track, at), at) {
                let _ = tx.send(BgMsg::Note(e));
                ctx.request_repaint();
            }
        });
    }

    /// İstatistiklerden türeyen listeleri (favoriler, en çok dinlenenler…) yeniler.
    fn stats_changed(&mut self) {
        self.phone.rev += 1;
        // Favoriler gibi indirilen bir akıllı listeye yeni giren şarkı da insin.
        if self.server.pinned.iter().any(|v| matches!(v, phone::View::Smart(_) | phone::View::Rule(_))) {
            self.pump_downloads();
        }
        if self.playlists.iter().any(|p| matches!(p.kind, PlaylistKind::Smart(_))) {
            self.refresh_smart_lists();
        }
    }

    pub(crate) fn toggle_favorite(&mut self, track: &Track) {
        let on = !self.stats.is_favorite(track);
        self.stats.set_favorite(track, on);
        self.send_favorite(track, on);
        self.stats_changed();
        self.notify(if on { tr("Added to Favorites", "Favorilere eklendi") } else { tr("Removed from Favorites", "Favorilerden çıkarıldı") });
    }

    /// Akıllı listeyi (favoriler, en çok dinlenenler…) sekme olarak açar.
    fn open_smart_tab(&mut self, kind: SmartKind) {
        let wanted = PlaylistKind::Smart(kind);
        let index = match self.playlists.iter().position(|p| p.kind == wanted) {
            Some(index) => index,
            None => {
                self.playlists.push(Playlist::smart(kind));
                self.refresh_smart_lists();
                self.playlists.len() - 1
            }
        };
        self.active = index;
        self.selected = None;
        self.renaming = None;
        self.scroll_to = None;
        self.modern.tab = modern::ModernTab::Playlist;
    }

    /// Kitaplık klasörlerini aralıklarla denetler: yeni dosyalar eklenir,
    /// silinenler kitaplıktan çıkar. Bulunamayan klasöre (çıkarılmış disk) dokunulmaz.
    fn watch_tick(&mut self) {
        let due = self.watch_at.map_or(true, |at| at.elapsed() >= WATCH_INTERVAL);
        if !due || self.watching || self.pending_scans > 0 || self.library.folders.is_empty() {
            return;
        }
        self.watching = true;
        self.watch_at = Some(std::time::Instant::now());
        let folders = self.library.folders.clone();
        let known: HashSet<PathBuf> =
            self.library.tracks.iter().filter(|t| t.remote.is_none()).map(|t| t.path.clone()).collect();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let (added, gone) = oxitune_core::folder_changes(&folders, &known);
            let settled = |path: &PathBuf| {
                let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
                modified.and_then(|at| at.elapsed().ok()).map_or(true, |age| age >= SETTLE_TIME)
            };
            let tracks = added.iter().filter(|p| settled(p)).map(|p| Track::from_path(p)).collect();
            let _ = tx.send(BgMsg::Watched { tracks, gone });
            ctx.request_repaint();
        });
    }

    // ---- bildirim alanı ve mini oynatıcı -------------------------------------------

    /// Programdan gerçekten çıkar (bildirim alanına küçültme ayarı açık olsa da).
    pub(crate) fn quit(&mut self) {
        self.quitting = true;
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub(crate) fn set_close_to_tray(&mut self, on: bool) {
        self.close_to_tray = on;
        if let Some(taskbar) = self.taskbar.as_mut() {
            taskbar.set_tray(on);
        }
    }

    /// Bildirim alanındaki pencereyi geri getirir.
    fn show_window(&mut self) {
        self.in_tray = false;
        if let Some(taskbar) = self.taskbar.as_mut() {
            taskbar.set_taskbar_button(true);
        }
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    /// Pencere kapatılmak istendiğinde: ayar açıksa program kapanmaz, bildirim
    /// alanına küçülür ve çalmayı sürdürür. Pencere gizlenmez, simge durumuna
    /// alınıp görev çubuğu düğmesi kaldırılır; böylece arayüz döngüsü (sıradaki
    /// parçaya geçiş, eşitleme) çalışmaya devam eder.
    fn tray_tick(&mut self, ctx: &egui::Context) {
        let (closing, minimized) = ctx.input(|i| (i.viewport().close_requested(), i.viewport().minimized.unwrap_or(false)));
        if closing && self.close_to_tray && !self.quitting && self.taskbar.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            if let Some(taskbar) = self.taskbar.as_mut() {
                taskbar.set_taskbar_button(false);
            }
            self.in_tray = true;
        } else if self.in_tray && !minimized && !closing {
            // Pencere başka bir yoldan (Alt+Tab) geri geldi.
            let settled = ctx.input(|i| i.viewport().focused.unwrap_or(false));
            if settled {
                self.show_window();
            }
        }
    }

    /// Mini oynatıcı: her zaman üstte duran küçük bir pencere.
    pub(crate) fn set_mini(&mut self, on: bool) {
        if on == self.mini {
            return;
        }
        self.mini = on;
        let ctx = self.ctx.clone();
        let send = |command| ctx.send_viewport_cmd(command);
        if on {
            self.before_mini = ctx.input(|i| i.viewport().inner_rect.map(|r| r.size()));
            self.settings_open = false;
            self.show_eq = false;
            self.show_plugins = false;
            send(egui::ViewportCommand::Maximized(false));
            send(egui::ViewportCommand::MinInnerSize(MINI_SIZE));
            send(egui::ViewportCommand::InnerSize(MINI_SIZE));
            send(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        } else {
            send(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            send(egui::ViewportCommand::MinInnerSize(egui::vec2(400.0, 560.0)));
            send(egui::ViewportCommand::InnerSize(self.before_mini.take().unwrap_or(egui::vec2(1120.0, 780.0))));
        }
    }

    fn ui_mini_player(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::none().fill(ctx.style().visuals.panel_fill).inner_margin(10.0);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let track = self.now_playing.clone();
            ui.horizontal(|ui| {
                let side = (ui.available_height() - 22.0).clamp(40.0, 96.0);
                let (cover, _) = ui.allocate_exact_size(egui::vec2(side, side), Sense::hover());
                match &self.cover {
                    Some(texture) => {
                        egui::Image::new(texture).rounding(6.0).paint_at(ui, cover);
                    }
                    None => {
                        ui.painter().rect_filled(cover, 6.0, ui.visuals().faint_bg_color);
                    }
                }
                ui.vertical(|ui| {
                    let (title, artist) = match &track {
                        Some(track) => (track.title.clone(), track.artist_or_unknown().to_string()),
                        None => (crate::APP_NAME.to_string(), tr("Nothing is playing", "Çalan bir şey yok").to_string()),
                    };
                    ui.add(egui::Label::new(RichText::new(title).strong().size(15.0)).truncate());
                    ui.add(egui::Label::new(RichText::new(artist).weak()).truncate());
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        let big = |s: &str| RichText::new(s).size(18.0);
                        if ui.button(big("⏮")).on_hover_text(tr("Previous", "Önceki")).clicked() {
                            self.step(false, false);
                        }
                        let icon = if self.state == PlayState::Playing { "⏸" } else { "▶" };
                        if ui.button(big(icon)).clicked() {
                            self.toggle_play();
                        }
                        if ui.button(big("⏭")).on_hover_text(tr("Next", "Sonraki")).clicked() {
                            self.step(true, false);
                        }
                        if let Some(track) = &track {
                            let loved = self.stats.is_favorite(track);
                            if ui.button(big(if loved { "♥" } else { "♡" })).on_hover_text(tr("Favorite", "Favori")).clicked() {
                                self.toggle_favorite(track);
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(tr("Full window", "Tam pencere")).on_hover_text("Ctrl+M").clicked() {
                                self.set_mini(false);
                            }
                        });
                    });
                });
            });
            let duration = track.as_ref().map_or(0.0, |t| t.duration_secs);
            let active = self.state != PlayState::Stopped && duration > 0.0;
            let mut shown = self.seek_preview.unwrap_or_else(|| self.position()).min(duration.max(0.0));
            ui.spacing_mut().slider_width = ui.available_width();
            let response = ui.add_enabled(active, egui::Slider::new(&mut shown, 0.0..=duration.max(0.1)).show_value(false));
            if response.dragged() {
                self.seek_preview = Some(shown);
            }
            if response.drag_stopped() || (response.changed() && !response.dragged()) {
                self.seek_preview = None;
                if let Some(Err(e)) = self.engine.as_ref().map(|engine| engine.seek(shown)) {
                    self.status = e;
                }
            }
        });
    }

    // ---- etiket düzenleme ---------------------------------------------------

    pub(crate) fn open_tag_editor(&mut self, track: &Track) {
        if track.remote.is_some() {
            return self.notify(tr("Songs that come from the server cannot be edited here.", "Sunucudan gelen şarkılar burada düzenlenemez."));
        }
        let edit = oxitune_core::TagEdit::of(track);
        let number = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
        self.tag_editor = Some(TagEditor {
            path: track.path.clone(),
            title: edit.title,
            artist: edit.artist,
            album: edit.album,
            album_artist: edit.album_artist,
            genre: edit.genre,
            year: number(edit.year),
            track_no: number(edit.track_no),
            disc_no: number(edit.disc_no),
            error: String::new(),
            busy: false,
        });
    }

    fn ui_tag_editor(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.tag_editor.take() else { return };
        let (mut open, mut save, mut cancel) = (true, false, false);
        egui::Window::new(tr("Edit tags", "Etiketleri düzenle"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                let name = editor.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(RichText::new(name).small().weak());
                egui::Grid::new("tag-editor").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                    let row = |ui: &mut egui::Ui, label: &str, value: &mut String, width: f32| {
                        ui.label(label);
                        ui.add(egui::TextEdit::singleline(value).desired_width(width));
                        ui.end_row();
                    };
                    row(ui, tr("Title", "Başlık"), &mut editor.title, 300.0);
                    row(ui, tr("Artist", "Sanatçı"), &mut editor.artist, 300.0);
                    row(ui, tr("Album", "Albüm"), &mut editor.album, 300.0);
                    row(ui, tr("Album artist", "Albüm sanatçısı"), &mut editor.album_artist, 300.0);
                    row(ui, tr("Genre", "Tür"), &mut editor.genre, 300.0);
                    row(ui, tr("Year", "Yıl"), &mut editor.year, 70.0);
                    row(ui, tr("Track number", "Parça no"), &mut editor.track_no, 70.0);
                    row(ui, tr("Disc number", "Disk no"), &mut editor.disc_no, 70.0);
                });
                if !editor.error.is_empty() {
                    ui.colored_label(Color32::from_rgb(235, 100, 90), &editor.error);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    save = ui.add_enabled(!editor.busy, egui::Button::new(tr("Save to the file", "Dosyaya kaydet"))).clicked();
                    cancel = ui.button(tr("Cancel", "Vazgeç")).clicked();
                    if editor.busy {
                        ui.spinner();
                    }
                });
            });
        if save {
            self.save_tags(&mut editor);
        }
        if open && !cancel {
            self.tag_editor = Some(editor);
        }
    }

    fn save_tags(&mut self, editor: &mut TagEditor) {
        // Boş kutu "yok" demektir; yazı girilmişse sayı olmalıdır.
        let number = |text: &str| match text.trim() {
            "" => Ok(None),
            digits => digits.parse::<u32>().map(Some).map_err(|_| ()),
        };
        let (Ok(year), Ok(track_no), Ok(disc_no)) = (number(&editor.year), number(&editor.track_no), number(&editor.disc_no)) else {
            editor.error = tr("Year, track and disc must be numbers.", "Yıl, parça ve disk numarası sayı olmalı.").into();
            return;
        };
        // Çalan (ya da sırada açılmış) dosya değiştirilemez: çözücü onu okuyor.
        let in_use = self.state != PlayState::Stopped && self.now_playing.as_ref().is_some_and(|t| t.path == editor.path)
            || self.upcoming.as_ref().is_some_and(|u| u.queued && u.path == editor.path);
        if in_use {
            editor.error = tr(
                "This song is playing right now. Stop it or wait until it ends, then save.",
                "Bu şarkı şu an çalıyor. Durdur ya da bitmesini bekle, sonra kaydet.",
            )
            .into();
            return;
        }
        let edit = oxitune_core::TagEdit {
            title: editor.title.clone(),
            artist: editor.artist.clone(),
            album: editor.album.clone(),
            album_artist: editor.album_artist.clone(),
            genre: editor.genre.clone(),
            year,
            track_no,
            disc_no,
        };
        editor.busy = true;
        editor.error.clear();
        let (path, tx, ctx) = (editor.path.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let result = oxitune_core::write_tags(&path, &edit).map(|()| Track::from_path(&path));
            let _ = tx.send(BgMsg::TagsEdited { path, result });
            ctx.request_repaint();
        });
    }

    fn on_tags_edited(&mut self, path: PathBuf, result: Result<Track, String>) {
        let new = match result {
            Ok(new) => new,
            Err(e) => {
                if let Some(editor) = self.tag_editor.as_mut().filter(|e| e.path == path) {
                    editor.busy = false;
                    editor.error = e;
                } else {
                    self.notify(e);
                }
                return;
            }
        };
        if self.tag_editor.as_ref().is_some_and(|e| e.path == path) {
            self.tag_editor = None;
        }
        let playlist_tracks = self.playlists.iter_mut().flat_map(|p| p.tracks.iter_mut());
        for track in playlist_tracks
            .chain(self.library.tracks.iter_mut())
            .chain(self.queue.tracks.iter_mut())
            .chain(self.now_playing.iter_mut())
            .filter(|t| t.path == path && t.remote.is_none())
        {
            // Elle yazılan bilgiler artık dosyadadır; çevrimiçi arama onları değiştirmesin.
            *track = Track { online_checked: true, tags_synced: true, added: track.added, ..new.clone() };
        }
        // Sanatçı ya da albüm değiştiyse parçanın kitaplıktaki yeri de değişir.
        self.library.merge(Vec::new());
        self.lib_tree_stale = true;
        self.notify(trf!("Tags saved: {}", "Etiketler kaydedildi: {}", new.title));
    }

    // ---- M3U ve liste içi sıralama ---------------------------------------------

    /// Bir M3U dosyasını bu bilgisayarda yeni bir çalma listesi olarak açar.
    pub(crate) fn import_m3u(&mut self) {
        let Some(file) = rfd::FileDialog::new().add_filter(tr("Playlists", "Çalma listeleri"), &["m3u", "m3u8"]).pick_file() else {
            return;
        };
        let Ok(bytes) = std::fs::read(&file) else {
            return self.notify(tr("The playlist file could not be read.", "Liste dosyası okunamadı."));
        };
        let base = file.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let paths = oxitune_core::read_m3u(&String::from_utf8_lossy(&bytes), &base);
        if paths.is_empty() {
            return self.notify(tr("No songs found in that playlist file.", "Liste dosyasında şarkı bulunamadı."));
        }
        let name = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| tr("Imported", "İçe aktarılan").into());
        self.playlists.push(Playlist::new(name));
        self.phone.rev += 1;
        let index = self.playlists.len() - 1;
        if !self.is_phone() {
            self.active = index;
            self.selected = None;
        }
        self.scan(paths, ScanTarget::Playlist { index, play_first: false });
    }

    /// Listeyi M3U8 dosyası olarak kaydeder.
    pub(crate) fn export_m3u(&mut self, playlist: usize) {
        let Some(list) = self.playlists.get(playlist) else { return };
        let file = rfd::FileDialog::new()
            .add_filter("M3U8", &["m3u8"])
            .set_file_name(format!("{}.m3u8", list.display_name().replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_")))
            .save_file();
        let Some(file) = file else { return };
        match std::fs::write(&file, oxitune_core::write_m3u(&list.tracks)) {
            Ok(()) => self.notify(trf!("Saved: {}", "Kaydedildi: {}", file.display())),
            Err(e) => self.notify(trf!("Could not save the playlist: {e}", "Liste kaydedilemedi: {e}")),
        }
    }

    /// Parçayı liste içinde `row` sırasından `to` sırasına taşır (sunucudaki listede de).
    pub(crate) fn move_in_list(&mut self, playlist: usize, row: usize, to: usize) {
        let Some(list) = self.playlists.get_mut(playlist).filter(|p| p.kind == PlaylistKind::Normal) else { return };
        if row == to || row >= list.tracks.len() || to >= list.tracks.len() {
            return;
        }
        let track = list.tracks.remove(row);
        let entry = track.remote.as_ref().map(|r| r.entry.clone()).unwrap_or_default();
        list.tracks.insert(to, track);
        let server = list.server_id.clone();
        // Taşınan ve arada kalan satırların yeni yerleri.
        let shifted = |at: usize| {
            if at == row {
                to
            } else if row < at && at <= to {
                at - 1
            } else if to <= at && at < row {
                at + 1
            } else {
                at
            }
        };
        if let Some((pl, at)) = self.playing.filter(|(pl, _)| *pl == playlist) {
            self.playing = Some((pl, shifted(at)));
        }
        if self.active == playlist {
            self.selected = self.selected.map(shifted);
        }
        self.phone.rev += 1;
        if let Some(id) = server.filter(|_| !entry.is_empty()) {
            self.server_op(ListOp::Move { id, entry, index: to });
        }
    }

    /// Uyku zamanlayıcısı: süre dolarken sesi kısar, dolunca duraklatır.
    fn sleep_tick(&mut self) {
        let Some(Sleep::At(at)) = self.sleep else { return };
        let left = at.saturating_duration_since(std::time::Instant::now()).as_secs_f32();
        if left > 0.0 {
            if left < SLEEP_FADE_SECS && self.state == PlayState::Playing {
                if let Some(engine) = self.engine.as_mut() {
                    engine.set_volume(self.volume * left / SLEEP_FADE_SECS);
                }
            }
            self.ctx.request_repaint_after(Duration::from_secs_f32(if left < SLEEP_FADE_SECS { 0.1 } else { left - SLEEP_FADE_SECS }));
            return;
        }
        self.sleep = None;
        if self.state == PlayState::Playing {
            self.toggle_play();
        }
        if let Some(engine) = self.engine.as_mut() {
            engine.set_volume(self.volume);
        }
        self.notify(tr("Sleep timer: playback paused", "Uyku zamanlayıcısı: çalma duraklatıldı"));
    }

    /// Zamanlayıcıyı kurar (`None`: kapat). Yarım kalmış kısma geri alınır.
    pub(crate) fn set_sleep(&mut self, sleep: Option<Sleep>) {
        self.sleep = sleep;
        self.upcoming = None;
        if let Some(engine) = self.engine.as_mut() {
            engine.set_volume(self.volume);
            if sleep == Some(Sleep::EndOfTrack) {
                let _ = engine.set_next(None);
            }
        }
    }

    pub(crate) fn sleep_text(&self) -> String {
        match self.sleep {
            None => tr("Off", "Kapalı").to_string(),
            Some(Sleep::EndOfTrack) => tr("End of this song", "Bu şarkının sonunda").to_string(),
            Some(Sleep::At(at)) => {
                let minutes = at.saturating_duration_since(std::time::Instant::now()).as_secs().div_ceil(60);
                trf!("{minutes} min left", "{minutes} dk kaldı")
            }
        }
    }

    pub(crate) fn set_crossfade(&mut self, secs: f32) {
        self.crossfade_secs = secs;
        if let Some(engine) = self.engine.as_mut() {
            engine.set_crossfade(secs);
        }
    }

    pub(crate) fn crossfade_text(&self) -> String {
        if self.crossfade_secs <= 0.0 {
            tr("Off (gapless)", "Kapalı (boşluksuz)").to_string()
        } else {
            trf!("{} s", "{} sn", self.crossfade_secs)
        }
    }

    pub(crate) fn set_normalize(&mut self, on: bool) {
        self.normalize = on;
        // Sıradaki parça yeni ayarla yeniden hazırlansın; çalan parça bir sonraki çalışta uyar.
        self.upcoming = None;
    }

    /// Ses çıkış aygıtlarının adları (birkaç saniyede bir yenilenir).
    pub(crate) fn output_devices(&mut self) -> Vec<String> {
        if self.devices.0.map_or(true, |at| at.elapsed() > Duration::from_secs(3)) {
            self.devices = (Some(std::time::Instant::now()), oxitune_core::output_devices());
        }
        self.devices.1.clone()
    }

    /// Çıkış aygıtını değiştirir; çalan parça yeni aygıtta kaldığı yerden sürer.
    pub(crate) fn set_output_device(&mut self, device: Option<String>) {
        let (position, state) = (self.position(), self.state);
        self.engine = None; // Eski akış kapansın ki iki aygıtta birden çalmasın.
        self.upcoming = None;
        match AudioEngine::with_device(self.chain.clone(), device.as_deref()) {
            Ok(mut engine) => {
                engine.set_volume(self.volume);
                engine.set_crossfade(self.crossfade_secs);
                if let Some(track) = self.now_playing.clone().filter(|_| state != PlayState::Stopped) {
                    match engine.play(&self.cue_for(&track)) {
                        Ok(()) => {
                            let _ = engine.seek(position);
                            if state == PlayState::Paused {
                                engine.pause();
                            }
                        }
                        Err(_) => self.state = PlayState::Stopped,
                    }
                }
                self.engine = Some(engine);
                self.output_device = device;
            }
            Err(e) => {
                self.state = PlayState::Stopped;
                self.notify(e);
            }
        }
    }

    /// Çalan parçada ileri ya da geri sarar.
    fn seek_by(&mut self, secs: f64) {
        if self.state == PlayState::Stopped {
            return;
        }
        let duration = self.now_playing.as_ref().map_or(0.0, |t| t.duration_secs);
        let target = (self.position() + secs).max(0.0);
        let target = if duration > 1.0 { target.min(duration - 1.0) } else { target };
        if let Some(Err(e)) = self.engine.as_ref().map(|engine| engine.seek(target)) {
            self.status = e;
        }
    }

    fn stop_keep_position(&mut self) {
        if self.state != PlayState::Stopped {
            self.report_playback(None, self.position(), false);
        }
        if let Some(engine) = self.engine.as_mut() {
            engine.stop();
        }
        self.upcoming = None;
        self.state = PlayState::Stopped;
        self.seek_preview = None;
        if let Some(taskbar) = self.taskbar.as_mut() {
            taskbar.set_media(None);
        }
        self.queue_tag_writes();
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Title(crate::APP_NAME.into()));
    }

    fn stop(&mut self) {
        self.cancel_waiting();
        self.stop_keep_position();
        self.status = tr("Stopped", "Durduruldu").into();
    }

    fn toggle_play(&mut self) {
        match self.state {
            PlayState::Playing => {
                if let Some(engine) = &self.engine {
                    engine.pause();
                }
                self.state = PlayState::Paused;
            }
            PlayState::Paused => {
                if let Some(engine) = &self.engine {
                    engine.resume();
                }
                self.state = PlayState::Playing;
            }
            PlayState::Stopped if self.is_phone() => {
                // Sırada bir şey yoksa çalınacak parça da yoktur.
                if let Some((playlist, index)) = self.playing {
                    self.play_at(playlist, index);
                }
            }
            PlayState::Stopped if self.resume.is_some() && self.playing.is_some() => {
                if let Some((playlist, index)) = self.playing {
                    self.play_at(playlist, index);
                }
            }
            PlayState::Stopped => {
                let index = self
                    .selected
                    .or(self.playing.filter(|(pl, _)| *pl == self.active).map(|(_, i)| i))
                    .unwrap_or(0);
                self.play_at(self.active, index);
            }
        }
    }

    /// Sıradaki (ya da önceki) parçaya geçer. `auto`: parça kendiliğinden bitti.
    fn step(&mut self, forward: bool, auto: bool) {
        if auto && self.sleep == Some(Sleep::EndOfTrack) {
            self.sleep = None;
            self.stop_keep_position();
            return self.notify(tr("Sleep timer: playback stopped", "Uyku zamanlayıcısı: çalma durduruldu"));
        }
        // Kendiliğinden geçişte önceden seçilen parça çalınır (karışık çalmada da aynı parça).
        if let Some(up) = self.upcoming.take().filter(|_| auto && forward) {
            return self.play_at(up.playlist, up.index);
        }
        if let Some((QUEUE, index)) = self.playing {
            return self.step_queue(index, forward, auto);
        }
        let (playlist, current) = match self.playing {
            Some((pl, i)) if pl < self.playlists.len() => (pl, Some(i)),
            _ => (self.active, None),
        };
        let len = self.playlists[playlist].tracks.len();
        let random = self.next_random();
        let target = if forward {
            self.order.next(current, len, auto, random)
        } else {
            self.order.previous(current, len, random)
        };
        match target {
            Some(index) => self.play_at(playlist, index),
            None => {
                self.stop_keep_position();
                self.status = tr("End of the list", "Liste sonu").into();
            }
        }
    }

    /// Dosya eklemek için normal bir çalma listesi döndürür. Etkin sekme
    /// "Tüm şarkılar" ya da sanatçı sekmesi gibi dinamik bir görünümse ilk
    /// normal listeye geçilir (hiç yoksa oluşturulur). Sunucudaki listeler
    /// burada kullanılmaz: bir albümü çalmak telefondaki listeyi değiştirmesin.
    fn target_playlist(&mut self) -> usize {
        let local = |p: &Playlist| p.kind == PlaylistKind::Normal && p.server_id.is_none();
        if local(&self.playlists[self.active]) {
            return self.active;
        }
        let index = match self.playlists.iter().position(local) {
            Some(index) => index,
            None => {
                self.playlists.push(Playlist::new(tr("Default", "Varsayılan")));
                self.playlists.len() - 1
            }
        };
        self.active = index;
        self.selected = None;
        index
    }

    /// Sanatçının sekmesine geç; yoksa şarkılarıyla yeni bir sekme aç.
    fn open_artist_tab(&mut self, name: String) {
        let kind = PlaylistKind::Artist(name.clone());
        let index = match self.playlists.iter().position(|p| p.kind == kind) {
            Some(index) => index,
            None => {
                self.playlists.push(Playlist::artist(name));
                self.refresh_smart_lists();
                self.playlists.len() - 1
            }
        };
        self.active = index;
        self.selected = None;
        self.renaming = None;
        self.scroll_to = None;
        self.modern.tab = modern::ModernTab::Playlist;
    }

    /// "Tüm şarkılar" ve sanatçı sekmelerinin parçalarını kütüphaneden yeniler.
    /// Çalan ve seçili satırın konumu yol üzerinden yeniden bulunur.
    fn refresh_smart_lists(&mut self) {
        let playing_path = self.now_playing.as_ref().map(|t| t.path.clone());
        for pl in 0..self.playlists.len() {
            let kind = self.playlists[pl].kind.clone();
            if !kind.is_dynamic() {
                continue;
            }
            let selected_path = if pl == self.active {
                self.selected.and_then(|i| self.playlists[pl].tracks.get(i)).map(|t| t.path.clone())
            } else {
                None
            };
            let tracks: Vec<Track> = match &kind {
                PlaylistKind::Smart(smart) => self.stats.smart(*smart, &self.library.tracks),
                _ => self.library.tracks.iter().filter(|t| kind.includes(t)).cloned().collect(),
            };
            if pl == self.active {
                self.selected = selected_path.and_then(|p| tracks.iter().position(|t| t.path == p));
            }
            if self.playing.is_some_and(|(playing_pl, _)| playing_pl == pl) {
                self.playing = playing_path
                    .as_ref()
                    .and_then(|p| tracks.iter().position(|t| &t.path == p))
                    .map(|i| (pl, i));
            }
            self.playlists[pl].tracks = tracks;
        }
    }

    fn remove_track(&mut self, index: usize) {
        let active = self.active;
        if self.playlists[active].kind != PlaylistKind::Normal {
            return; // Dinamik görünümlerden parça silinmez.
        }
        let Some(entry) = self.playlists[active].tracks.get(index).map(|t| t.remote.as_ref().map(|r| r.entry.clone())) else {
            return;
        };
        if let Some(id) = self.playlists[active].server_id.clone() {
            self.server_op(ListOp::Remove { id, entry: entry.unwrap_or_default() });
        }
        let tracks = &mut self.playlists[active].tracks;
        tracks.remove(index);
        self.selected = if tracks.is_empty() { None } else { Some(index.min(tracks.len() - 1)) };
        if let Some((pl, i)) = self.playing {
            if pl == active && index <= i {
                // Çalan satır silindiyse bir öncekine çek: İleri, silinenin
                // yerine gelen parçayla devam eder.
                self.playing = i.checked_sub(1).map(|i| (pl, i));
            }
        }
    }

    fn delete_playlist(&mut self, index: usize) {
        let kind = self.playlists[index].kind.clone();
        if kind == PlaylistKind::AllSongs {
            return;
        }
        // Hiç normal liste kalmayabilir: dosya eklenirken `target_playlist`
        // gerekirse "Varsayılan" adıyla yenisini oluşturur.
        self.playlists.remove(index);
        self.phone.rev += 1;
        self.playing = match self.playing {
            Some((pl, _)) if pl == index => None,
            Some((pl, i)) if pl != QUEUE && pl > index => Some((pl - 1, i)),
            other => other,
        };
        if self.active > index || self.active >= self.playlists.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.selected = None;
    }

    fn position(&self) -> f64 {
        match (&self.engine, self.state) {
            (Some(engine), PlayState::Playing | PlayState::Paused) => engine.position(),
            _ => self.resume.as_ref().map_or(0.0, |(_, position)| *position),
        }
    }

    // ---- girdiler ---------------------------------------------------------

    /// Görev çubuğu küçük resmindeki düğmelerden gelen komutları uygular ve
    /// oynat/duraklat simgesini güncel tutar.
    /// Çalan parçanın bilgisini ve kapağını Windows medya kartına gönderir.
    fn publish_media(&mut self) {
        let Some(track) = self.now_playing.as_ref() else { return };
        let info = MediaInfo {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            cover: self.media_cover.clone(),
        };
        if let Some(taskbar) = self.taskbar.as_mut() {
            taskbar.set_media(Some(info));
        }
    }

    fn handle_taskbar(&mut self) {
        let commands = self.taskbar.as_mut().map(Taskbar::poll).unwrap_or_default();
        for command in commands {
            match command {
                ThumbCmd::Stop => self.stop(),
                ThumbCmd::Prev => self.step(false, false),
                ThumbCmd::PlayPause => self.toggle_play(),
                ThumbCmd::Next => self.step(true, false),
                ThumbCmd::Show => self.show_window(),
                ThumbCmd::Mini => {
                    self.show_window();
                    self.set_mini(!self.mini);
                }
                ThumbCmd::Quit => self.quit(),
            }
        }
        let playing = self.state == PlayState::Playing;
        let media_state = match self.state {
            PlayState::Playing => MediaState::Playing,
            PlayState::Paused => MediaState::Paused,
            PlayState::Stopped => MediaState::Stopped,
        };
        if let Some(taskbar) = self.taskbar.as_mut() {
            taskbar.set_playing(playing);
            taskbar.set_media_state(media_state);
            if let Some(error) = taskbar.take_error() {
                self.status = error;
            }
        }
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            let list = dropped.iter().find(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"))).cloned();
            if let Some(list) = list.filter(|_| self.vinyra_open()) {
                // İndirme ekranına bırakılan TXT, şarkı listesidir.
                self.load_vinyra_list(&list);
            } else if self.is_phone() && self.upload.slide.is_open() && self.upload.stage == upload::Stage::Pick {
                // Yükleme ekranına bırakılan dosya yüklenir.
                self.send_upload(dropped[0].clone());
            } else {
                let target = self.play_target(self.state == PlayState::Stopped);
                self.scan(dropped, target);
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::M)) {
            self.set_mini(!self.mini);
        }
        if self.is_phone() && !self.mini {
            self.phone_keys(ctx);
        }

        if ctx.wants_keyboard_input() {
            return;
        }
        // Pencere odaktayken Ctrl + ok tuşları: sonraki/önceki parça, ses.
        let (next, prev, louder, quieter) = ctx.input(|i| {
            let ctrl = i.modifiers.command;
            (
                ctrl && i.key_pressed(egui::Key::ArrowRight),
                ctrl && i.key_pressed(egui::Key::ArrowLeft),
                ctrl && i.key_pressed(egui::Key::ArrowUp),
                ctrl && i.key_pressed(egui::Key::ArrowDown),
            )
        });
        if next {
            self.step(true, false);
        }
        if prev {
            self.step(false, false);
        }
        if louder || quieter {
            self.volume = (self.volume + if louder { 0.05 } else { -0.05 }).clamp(0.0, 1.0);
            if let Some(engine) = self.engine.as_mut() {
                engine.set_volume(self.volume);
            }
        }
        let (forward, back) = ctx.input(|i| {
            let plain = i.modifiers.is_none();
            (plain && i.key_pressed(egui::Key::ArrowRight), plain && i.key_pressed(egui::Key::ArrowLeft))
        });
        if forward || back {
            self.seek_by(if forward { SEEK_STEP_SECS } else { -SEEK_STEP_SECS });
        }
        let (space, delete, enter) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::Enter),
            )
        });
        if space {
            self.toggle_play();
        }
        if delete {
            if let Some(index) = self.selected {
                self.remove_track(index);
            }
        }
        if enter {
            if let Some(index) = self.selected {
                self.play_at(self.active, index);
            }
        }
    }

    fn pick_files(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter(tr("Audio files", "Ses dosyaları"), SUPPORTED_EXTENSIONS)
            .pick_files()
        {
            let index = self.target_playlist();
            self.scan(files, ScanTarget::Playlist { index, play_first: false });
        }
    }

    fn pick_folder_to_playlist(&mut self) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            let index = self.target_playlist();
            self.scan(vec![folder], ScanTarget::Playlist { index, play_first: false });
        }
    }

    fn pick_library_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
            if self.library.add_folder(folder.clone()) {
                self.scan(vec![folder], ScanTarget::Library);
            }
        }
    }

    // ---- arayüz -----------------------------------------------------------

    fn ui_menu(&mut self, ui: &mut egui::Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button(tr("File", "Dosya"), |ui| {
                if ui.button(tr("Add files…", "Dosya ekle…")).clicked() {
                    ui.close_menu();
                    self.pick_files();
                }
                if ui.button(tr("Add folder…", "Klasör ekle…")).clicked() {
                    ui.close_menu();
                    self.pick_folder_to_playlist();
                }
                if ui.button(tr("Download songs (Vinyra)…", "Şarkı indir (Vinyra)…")).clicked() {
                    ui.close_menu();
                    self.open_vinyra();
                }
                ui.separator();
                if ui.button(tr("New playlist", "Yeni çalma listesi")).clicked() {
                    ui.close_menu();
                    self.new_playlist();
                }
                if ui.button(tr("Import a playlist (M3U)…", "Çalma listesi içe aktar (M3U)…")).clicked() {
                    ui.close_menu();
                    self.import_m3u();
                }
                if ui.button(tr("Export this playlist (M3U)…", "Bu listeyi dışa aktar (M3U)…")).clicked() {
                    ui.close_menu();
                    self.export_m3u(self.active);
                }
                ui.separator();
                let settings_label = if self.update.release.is_some() {
                    format!("{} •", tr("Settings…", "Ayarlar…"))
                } else {
                    tr("Settings…", "Ayarlar…").to_string()
                };
                if ui.button(settings_label).clicked() {
                    ui.close_menu();
                    self.settings_open = true;
                }
                ui.separator();
                if ui.button(tr("Exit", "Çıkış")).clicked() {
                    self.quit();
                }
            });
            ui.menu_button(tr("Library", "Kütüphane"), |ui| {
                if ui.button(tr("Add music folder…", "Müzik klasörü ekle…")).clicked() {
                    ui.close_menu();
                    self.pick_library_folder();
                }
                if ui.button(tr("Rescan", "Yeniden tara")).clicked() {
                    ui.close_menu();
                    self.rescan_library();
                }
                ui.separator();
                for kind in SmartKind::ALL {
                    if ui.button(kind.label()).clicked() {
                        ui.close_menu();
                        self.open_smart_tab(kind);
                    }
                }
                ui.separator();
                if self.server.connected() {
                    if ui.button(tr("Sync with the server", "Sunucuyla eşitle")).clicked() {
                        ui.close_menu();
                        self.sync_server();
                    }
                } else if ui.button(tr("Connect to a Jellyfin server…", "Jellyfin sunucusuna bağlan…")).clicked() {
                    ui.close_menu();
                    self.settings_open = true;
                }
            });
            ui.menu_button(tr("View", "Görünüm"), |ui| {
                ui.menu_button(tr("Theme", "Tema"), |ui| {
                    for kind in ThemeKind::ALL {
                        if ui.selectable_label(self.theme == kind, kind.label()).clicked() {
                            self.set_theme(ui.ctx(), kind);
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button(tr("Language", "Dil"), |ui| {
                    for lang in Lang::ALL {
                        if ui.selectable_label(self.lang == lang, lang.label()).clicked() {
                            self.lang_auto = false;
                            self.set_language(lang);
                            ui.close_menu();
                        }
                    }
                });
                ui.separator();
                if !self.theme.is_modern() {
                    // Klasik düzendeki paneller; Modern temada sekmeler bunların yerini alır.
                    ui.checkbox(&mut self.show_library, tr("Library", "Kütüphane"));
                    ui.checkbox(&mut self.show_lyrics, tr("Cover art and lyrics", "Kapak ve şarkı sözü"));
                }
                ui.checkbox(&mut self.show_visualizer, tr("Visualizer", "Görselleştirici"));
                if ui
                    .checkbox(
                        &mut self.global_media_keys,
                        tr("Capture media keys globally", "Medya tuşlarını genel olarak yakala"),
                    )
                    .on_hover_text(tr(
                        "Normally not needed: Windows already sends the media keys to the player and shows the media card. Turn this on only if another app steals the keys; the card will not pop up while it is on.",
                        "Normalde gerekmez: Windows medya tuşlarını zaten çalara iletir ve medya kartını gösterir. Yalnızca başka bir uygulama tuşları çalıyorsa açın; açıkken kart görünmez.",
                    ))
                    .changed()
                {
                    let enabled = self.global_media_keys;
                    if let Some(taskbar) = self.taskbar.as_mut() {
                        taskbar.set_media_keys(enabled);
                    }
                }
                ui.checkbox(&mut self.show_eq, tr("Equalizer", "Ekolayzır"));
                ui.separator();
                if ui.button(tr("Mini player (Ctrl+M)", "Mini oynatıcı (Ctrl+M)")).clicked() {
                    ui.close_menu();
                    self.set_mini(true);
                }
            });
            ui.menu_button(tr("Plugins", "Eklentiler"), |ui| {
                if ui.button(tr("Equalizer…", "Ekolayzır…")).clicked() {
                    ui.close_menu();
                    self.show_eq = true;
                }
                if ui.button(tr("Installed plugins…", "Yüklü eklentiler…")).clicked() {
                    ui.close_menu();
                    self.show_plugins = true;
                }
                ui.separator();
                ui.checkbox(&mut self.auto_online, tr("Fetch info, cover art and lyrics online automatically", "Bilgi, kapak ve sözleri çevrimiçi otomatik getir"))
                    .on_hover_text(
                        tr(
                            "The names of added and played tracks are sent to iTunes and lrclib.net, and artist names to Wikipedia. Only empty fields are filled.",
                            "Eklenen ve çalınan parçaların adı iTunes ve lrclib.net'e, sanatçı adı Vikipedi'ye gönderilir. Yalnızca boş alanlar doldurulur.",
                        ),
                    );
                if ui
                    .checkbox(&mut self.write_tags, tr("Write found info to the file tags", "Bulunan bilgileri dosya etiketlerine yaz"))
                    .on_hover_text(
                        tr(
                            "Missing tags, cover art and lyrics are saved inside the music file. Fields that are already filled are not changed; the playing track is written when it ends.",
                            "Eksik etiketler, kapak ve söz müzik dosyasının içine kaydedilir. Dosyada zaten dolu olan alanlar değiştirilmez; çalan parça bitince yazılır.",
                        ),
                    )
                    .changed()
                {
                    self.queue_tag_writes();
                }
            });
        });
    }

    /// Arayüz dilini değiştirir. Dile bağlı önbellekler (kütüphane ağacı,
    /// albüm listesi, biyografi, görev çubuğu ipuçları) yenilenir.
    fn set_language(&mut self, lang: Lang) {
        self.lang = lang;
        set_lang(lang);
        // "Bilinmeyen sanatçı" gibi etiketler dile bağlıdır.
        self.lib_tree_stale = true;
        self.modern.selected_artist = None;
        self.modern.expanded = None;
        self.modern.bio = Default::default();
        if let Some(taskbar) = self.taskbar.as_mut() {
            taskbar.refresh_language();
        }
        self.status = tr("Ready", "Hazır").to_string();
    }

    fn rescan_library(&mut self) {
        // Şu an bulunamayan klasörlerin (çıkarılmış disk) parçaları kitaplıkta kalır.
        let present: Vec<PathBuf> = self.library.folders.iter().filter(|f| f.is_dir()).cloned().collect();
        self.library.tracks.retain(|t| t.remote.is_some() || !present.iter().any(|f| t.path.starts_with(f)));
        self.sync_server();
        self.lib_tree_stale = true;
        let folders = self.library.folders.clone();
        self.scan(folders, ScanTarget::Library);
    }

    fn ui_transport(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let big = |s: &str| RichText::new(s).size(18.0);
            if ui.button(big("⏮")).on_hover_text(tr("Previous", "Önceki")).clicked() {
                self.step(false, false);
            }
            let (icon, hint) = if self.state == PlayState::Playing {
                ("⏸", tr("Pause (Space)", "Duraklat (Boşluk)"))
            } else {
                ("▶", tr("Play (Space)", "Çal (Boşluk)"))
            };
            if ui.button(big(icon)).on_hover_text(hint).clicked() {
                self.toggle_play();
            }
            if ui.button(big("⏹")).on_hover_text(tr("Stop", "Durdur")).clicked() {
                self.stop();
            }
            if ui.button(big("⏭")).on_hover_text(tr("Next", "Sonraki")).clicked() {
                self.step(true, false);
            }
            ui.separator();

            let active = self.state != PlayState::Stopped;
            let duration = if active {
                self.now_playing.as_ref().map_or(0.0, |t| t.duration_secs)
            } else {
                0.0
            };
            let mut shown = self.seek_preview.unwrap_or_else(|| self.position()).min(duration.max(0.0));
            ui.monospace(fmt_time(shown));

            // Sağdaki süre, ses ve sıra denetimlerine yer bırak.
            ui.spacing_mut().slider_width = (ui.available_width() - 400.0).max(80.0);
            let response = ui.add_enabled(
                active && duration > 0.0,
                egui::Slider::new(&mut shown, 0.0..=duration.max(0.1)).show_value(false),
            );
            if response.dragged() {
                self.seek_preview = Some(shown);
            }
            if response.drag_stopped() || (response.changed() && !response.dragged()) {
                self.seek_preview = None;
                if let Some(engine) = &self.engine {
                    if let Err(e) = engine.seek(shown) {
                        self.status = e;
                    }
                }
            }
            ui.monospace(fmt_time(duration));
            ui.separator();

            ui.label("🔊");
            ui.spacing_mut().slider_width = 90.0;
            if ui
                .add(egui::Slider::new(&mut self.volume, 0.0..=1.0).show_value(false))
                .on_hover_text(trf!("Volume: {:.0}%", "Ses: %{:.0}", self.volume * 100.0))
                .changed()
            {
                if let Some(engine) = self.engine.as_mut() {
                    engine.set_volume(self.volume);
                }
            }
            egui::ComboBox::from_id_salt("order")
                .width(130.0)
                .selected_text(self.order.label())
                .show_ui(ui, |ui| {
                    for order in PlaybackOrder::ALL {
                        ui.selectable_value(&mut self.order, order, order.label());
                    }
                });
        });

        ui.horizontal(|ui| match (&self.now_playing, self.state) {
            (Some(track), PlayState::Playing | PlayState::Paused) => {
                ui.label(RichText::new(&track.title).strong().color(ACCENT));
                ui.label(format!("{} · {}", track.artist_or_unknown(), track.album_or_unknown()));
                let mut tech = Vec::new();
                if let Some(ext) = track.path.extension() {
                    tech.push(ext.to_string_lossy().to_uppercase());
                }
                if let Some(kbps) = track.bitrate_kbps {
                    tech.push(format!("{kbps} kbps"));
                }
                if let Some(hz) = track.sample_rate {
                    tech.push(format!("{hz} Hz"));
                }
                ui.weak(tech.join(" · "));
            }
            _ => {
                ui.weak(tr("Nothing playing", "Çalan parça yok"));
            }
        });
        ui.add_space(2.0);
    }

    fn ui_status(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let queued = self.enricher.pending();
            if self.pending_scans > 0 || queued > 0 {
                ui.spinner();
            }
            ui.label(&self.status);
            if queued > 0 {
                ui.weak(trf!("· online queue: {queued}", "· çevrimiçi kuyruk: {queued}"));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let playlist = &self.playlists[self.active];
                ui.weak(trf!("{} tracks · {}", "{} parça · {}",
                    playlist.tracks.len(),
                    fmt_time(playlist.total_duration())
                ));
            });
        });
    }

    fn ui_playlist_tabs(&mut self, ui: &mut egui::Ui) {
        let mut delete = None;
        ui.horizontal_wrapped(|ui| {
            for index in 0..self.playlists.len() {
                if let Some((_, name)) = self.renaming.as_mut().filter(|(i, _)| *i == index) {
                    let response = ui.add(egui::TextEdit::singleline(name).desired_width(120.0));
                    response.request_focus();
                    let confirmed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if confirmed || cancelled || response.clicked_elsewhere() {
                        if let Some((_, name)) = self.renaming.take() {
                            if !cancelled && !name.trim().is_empty() {
                                self.rename_playlist(index, name.trim());
                            }
                        }
                    }
                    continue;
                }

                let label = ui.selectable_label(self.active == index, self.playlists[index].display_name());
                if label.clicked() && self.active != index {
                    self.active = index;
                    self.selected = None;
                }
                let kind = self.playlists[index].kind.clone();
                if label.double_clicked() && kind == PlaylistKind::Normal {
                    self.renaming = Some((index, self.playlists[index].name.clone()));
                }
                label.context_menu(|ui| match &kind {
                    PlaylistKind::Normal => {
                        if ui.button(tr("Rename", "Yeniden adlandır")).clicked() {
                            self.renaming = Some((index, self.playlists[index].name.clone()));
                            ui.close_menu();
                        }
                        let local = self.playlists[index].server_id.is_none();
                        if local && ui.button(tr("Clear playlist", "Listeyi temizle")).clicked() {
                            self.playlists[index].tracks.clear();
                            if self.playing.is_some_and(|(pl, _)| pl == index) {
                                self.playing = None;
                            }
                            self.selected = None;
                            ui.close_menu();
                        }
                        if ui.button(tr("Delete playlist", "Listeyi sil")).clicked() {
                            delete = Some(index);
                            ui.close_menu();
                        }
                    }
                    PlaylistKind::Artist(_) | PlaylistKind::Smart(_) => {
                        if ui.button(tr("Close tab", "Sekmeyi kapat")).clicked() {
                            delete = Some(index);
                            ui.close_menu();
                        }
                    }
                    PlaylistKind::AllSongs => {
                        ui.weak(tr("All songs in the library", "Kütüphanedeki tüm şarkılar"));
                    }
                });
            }
            if ui.button("+").on_hover_text(tr("New playlist", "Yeni çalma listesi")).clicked() {
                self.new_playlist();
            }
        });
        if let Some(index) = delete {
            self.renaming = None;
            self.request_delete_playlist(index);
        }
    }

    fn ui_playlist(&mut self, ui: &mut egui::Ui) {
        self.ui_playlist_tabs(ui);
        ui.separator();

        let scroll_to = self.scroll_to.take();
        let dynamic = self.playlists[self.active].kind != PlaylistKind::Normal;
        let tracks = &self.playlists[self.active].tracks;
        if tracks.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.weak(if dynamic {
                    tr("No tracks in this view.\nAdd a music folder from the Library menu.", "Bu görünümde şarkı yok.\nKütüphane menüsünden bir müzik klasörü ekleyin.")
                } else {
                    tr("The playlist is empty.\nDrag files or folders here\nor add them from the File menu.", "Liste boş.\nDosya ya da klasörleri buraya sürükleyin\nya da Dosya menüsünden ekleyin.")
                });
            });
            return;
        }

        let playing_row = self
            .playing
            .filter(|(pl, _)| *pl == self.active)
            .map(|(_, i)| i)
            .filter(|i| {
                self.state != PlayState::Stopped
                    && tracks.get(*i).map(|t| &t.path) == self.now_playing.as_ref().map(|t| &t.path)
            });
        let selected = self.selected;
        let mut action = None;

        let mut table = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .sense(Sense::click());
        if let Some((row, align)) = scroll_to.filter(|(row, _)| *row < tracks.len()) {
            table = table.scroll_to_row(row, align);
        }
        table
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(40.0))
            // Başlık kalan genişliği alır; süre her zaman görünür kalır.
            .column(Column::remainder().at_least(120.0).clip(true))
            .column(Column::initial(150.0).at_least(60.0).clip(true))
            .column(Column::initial(170.0).at_least(60.0).clip(true))
            .column(Column::exact(56.0))
            .min_scrolled_height(0.0)
            .header(22.0, |mut header| {
                for title in ["#", tr("Title", "Başlık"), tr("Artist", "Sanatçı"), tr("Album", "Albüm"), tr("Length", "Süre")] {
                    header.col(|ui| {
                        ui.strong(title);
                    });
                }
            })
            .body(|body| {
                body.rows(21.0, tracks.len(), |mut row| {
                    let index = row.index();
                    let track = &tracks[index];
                    let is_playing = playing_row == Some(index);
                    row.set_selected(selected == Some(index));
                    let paint = |text: String| {
                        let text = RichText::new(text);
                        if is_playing { text.color(ACCENT).strong() } else { text }
                    };

                    row.col(|ui| {
                        ui.label(paint(if is_playing { "▶".into() } else { format!("{}", index + 1) }));
                    });
                    row.col(|ui| {
                        let heart = if self.stats.is_favorite(track) { "♥ " } else { "" };
                        ui.label(paint(format!("{heart}{}", track.title)));
                    });
                    row.col(|ui| {
                        ui.label(paint(track.artist.clone()));
                    });
                    row.col(|ui| {
                        ui.label(paint(track.album.clone()));
                    });
                    row.col(|ui| {
                        ui.label(paint(fmt_time(track.duration_secs)));
                    });

                    let response = row.response();
                    if response.double_clicked() {
                        action = Some(RowAction::Play(index));
                    } else if response.clicked() {
                        action = Some(RowAction::Select(index));
                    }
                    response.context_menu(|ui| {
                        if ui.button(tr("Play", "Çal")).clicked() {
                            action = Some(RowAction::Play(index));
                            ui.close_menu();
                        }
                        let favorite = if self.stats.is_favorite(track) {
                            tr("Remove from Favorites", "Favorilerden çıkar")
                        } else {
                            tr("Add to Favorites", "Favorilere ekle")
                        };
                        if ui.button(favorite).clicked() {
                            action = Some(RowAction::Favorite(index));
                            ui.close_menu();
                        }
                        if ui.button(tr("Look up info online", "Bilgileri çevrimiçi ara")).clicked() {
                            action = Some(RowAction::LookUp(index));
                            ui.close_menu();
                        }
                        if track.remote.is_none() && ui.button(tr("Edit tags…", "Etiketleri düzenle…")).clicked() {
                            action = Some(RowAction::EditTags(index));
                            ui.close_menu();
                        }
                        if !dynamic {
                            let last = tracks.len() - 1;
                            if index > 0 && ui.button(tr("Move up", "Yukarı taşı")).clicked() {
                                action = Some(RowAction::Move(index, index - 1));
                                ui.close_menu();
                            }
                            if index < last && ui.button(tr("Move down", "Aşağı taşı")).clicked() {
                                action = Some(RowAction::Move(index, index + 1));
                                ui.close_menu();
                            }
                            if index > 0 && ui.button(tr("Move to the top", "En üste taşı")).clicked() {
                                action = Some(RowAction::Move(index, 0));
                                ui.close_menu();
                            }
                        }
                        if let Some(playlist) = server::playlist_menu(ui, &self.playlists, track.remote.is_some()) {
                            action = Some(RowAction::AddTo(index, playlist));
                        }
                        if !dynamic && ui.button(tr("Remove from playlist", "Listeden kaldır")).clicked() {
                            action = Some(RowAction::Remove(index));
                            ui.close_menu();
                        }
                    });
                });
            });

        self.apply_row_action(action);
    }

    fn apply_row_action(&mut self, action: Option<RowAction>) {
        match action {
            Some(RowAction::Select(index)) => self.selected = Some(index),
            Some(RowAction::Play(index)) => {
                self.selected = Some(index);
                self.play_at(self.active, index);
            }
            Some(RowAction::Remove(index)) => self.remove_track(index),
            Some(RowAction::EditTags(index)) => {
                if let Some(track) = self.playlists[self.active].tracks.get(index).cloned() {
                    self.open_tag_editor(&track);
                }
            }
            Some(RowAction::Move(row, to)) => self.move_in_list(self.active, row, to),
            Some(RowAction::Favorite(index)) => {
                if let Some(track) = self.playlists[self.active].tracks.get(index).cloned() {
                    self.toggle_favorite(&track);
                }
            }
            Some(RowAction::AddTo(index, playlist)) => {
                if let Some(track) = self.playlists[self.active].tracks.get(index).cloned() {
                    self.add_tracks_to(playlist, vec![track]);
                }
            }
            Some(RowAction::LookUp(index)) => {
                if let Some(track) = self.playlists[self.active].tracks.get(index) {
                    self.status = trf!("Looking up online: {}", "Çevrimiçi aranıyor: {}", track.title);
                    self.enricher.push(track.clone(), true);
                }
            }
            None => {}
        }
    }

    fn rebuild_library_tree(&mut self) {
        self.lib_tree_stale = false;
        self.phone.rev += 1;
        self.lib_tree.clear();
        // Kütüphane sanatçı/albüm/parça sırasına göre sıralı tutulur.
        for (index, track) in self.library.tracks.iter().enumerate() {
            let artist = track.artist_or_unknown();
            let album = track.album_or_unknown();
            if self.lib_tree.last().map(|n| n.name.as_str()) != Some(artist) {
                self.lib_tree.push(ArtistNode { name: artist.to_string(), count: 0, albums: Vec::new() });
            }
            let node = self.lib_tree.last_mut().expect("az önce eklendi");
            node.count += 1;
            if node.albums.last().map(|(name, _)| name.as_str()) != Some(album) {
                node.albums.push((album.to_string(), Vec::new()));
            }
            node.albums.last_mut().expect("az önce eklendi").1.push(index);
        }
        self.rebuild_modern_albums();
        self.refresh_smart_lists();
    }

    fn ui_library(&mut self, ui: &mut egui::Ui) {
        if self.lib_tree_stale {
            self.rebuild_library_tree();
        }
        let mut action = None;

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.heading(tr("Library", "Kütüphane"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(tr("Folders", "Klasörler"), |ui| {
                    if ui.button(tr("Add music folder…", "Müzik klasörü ekle…")).clicked() {
                        action = Some(LibAction::AddFolder);
                        ui.close_menu();
                    }
                    if ui.button(tr("Rescan", "Yeniden tara")).clicked() {
                        action = Some(LibAction::Rescan);
                        ui.close_menu();
                    }
                    if !self.library.folders.is_empty() {
                        ui.separator();
                    }
                    for folder in &self.library.folders {
                        if ui
                            .button(format!("✖ {}", folder.display()))
                            .on_hover_text(tr("Remove the folder from the library (files are not deleted)", "Klasörü kütüphaneden çıkar (dosyalar silinmez)"))
                            .clicked()
                        {
                            action = Some(LibAction::RemoveFolder(folder.clone()));
                            ui.close_menu();
                        }
                    }
                });
            });
        });
        ui.add(
            egui::TextEdit::singleline(&mut self.lib_filter)
                .hint_text(tr("Search: title, artist, album", "Ara: başlık, sanatçı, albüm"))
                .desired_width(f32::INFINITY),
        );
        ui.separator();

        if self.library.tracks.is_empty() {
            ui.weak(if self.pending_scans > 0 {
                tr("Scanning…", "Taranıyor…")
            } else {
                tr("The library is empty. Add a music folder from the \"Folders\" menu.", "Kütüphane boş. \"Klasörler\" menüsünden bir müzik klasörü ekleyin.")
            });
        } else if self.lib_filter.trim().is_empty() {
            self.ui_library_tree(ui, &mut action);
        } else {
            self.ui_library_results(ui, &mut action);
        }

        self.apply_lib_action(action);
    }

    fn apply_lib_action(&mut self, action: Option<LibAction>) {
        match action {
            Some(LibAction::Add { indices, play }) => {
                let target = self.target_playlist();
                let first = self.playlists[target].tracks.len();
                let tracks: Vec<Track> =
                    indices.iter().filter_map(|i| self.library.tracks.get(*i).cloned()).collect();
                self.status = trf!("Added {} tracks", "{} parça eklendi", tracks.len());
                self.playlists[target].tracks.extend(tracks);
                if self.playlists[target].tracks.len() > first {
                    self.selected = Some(first);
                    self.scroll_to = Some((first, Some(Align::Center)));
                }
                if play {
                    self.play_at(target, first);
                }
            }
            Some(LibAction::AddTo { indices, playlist }) => {
                let tracks = indices.iter().filter_map(|i| self.library.tracks.get(*i).cloned()).collect();
                self.add_tracks_to(playlist, tracks);
            }
            Some(LibAction::Open { index, play }) => {
                if let Some(track) = self.library.tracks.get(index).cloned() {
                    // Etkin sekmede varsa orada göster; yoksa normal bir listeye ekle.
                    let found = self.playlists[self.active].tracks.iter().position(|t| t.path == track.path);
                    let row = match found {
                        Some(row) => row,
                        None => {
                            let target = self.target_playlist();
                            let tracks = &mut self.playlists[target].tracks;
                            match tracks.iter().position(|t| t.path == track.path) {
                                Some(row) => row,
                                None => {
                                    self.status = trf!("Added to the playlist: {}", "Listeye eklendi: {}", track.title);
                                    tracks.push(track);
                                    tracks.len() - 1
                                }
                            }
                        }
                    };
                    self.selected = Some(row);
                    self.scroll_to = Some((row, Some(Align::Center)));
                    if play {
                        self.play_at(self.active, row);
                    }
                }
            }
            Some(LibAction::OpenArtist(name)) => self.open_artist_tab(name),
            Some(LibAction::OpenArtistOf(index)) => {
                if let Some(track) = self.library.tracks.get(index) {
                    let name = track.artist_or_unknown().to_string();
                    self.open_artist_tab(name);
                }
            }
            Some(LibAction::AddFolder) => self.pick_library_folder(),
            Some(LibAction::Rescan) => self.rescan_library(),
            Some(LibAction::RemoveFolder(folder)) => {
                self.library.remove_folder(&folder);
                self.lib_tree_stale = true;
            }
            None => {}
        }
    }

    fn ui_library_tree(&self, ui: &mut egui::Ui, action: &mut Option<LibAction>) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (artist_index, artist) in self.lib_tree.iter().enumerate() {
                let header = egui::CollapsingHeader::new(format!("{} ({})", artist.name, artist.count))
                    .id_salt(("artist", artist_index))
                    .show(ui, |ui| {
                        for (album_index, (album, indices)) in artist.albums.iter().enumerate() {
                            let header = egui::CollapsingHeader::new(format!("{album} ({})", indices.len()))
                                .id_salt(("album", artist_index, album_index))
                                .show(ui, |ui| {
                                    for &index in indices {
                                        let track = &self.library.tracks[index];
                                        let text = match track.track_no {
                                            Some(no) => format!("{no:02}. {}", track.title),
                                            None => track.title.clone(),
                                        };
                                        library_track_row(ui, text, index, action);
                                    }
                                });
                            header.header_response.context_menu(|ui| {
                                if ui.button(tr("Add album to playlist", "Albümü listeye ekle")).clicked() {
                                    *action = Some(LibAction::Add { indices: indices.clone(), play: false });
                                    ui.close_menu();
                                }
                                if ui.button(tr("Play album", "Albümü çal")).clicked() {
                                    *action = Some(LibAction::Add { indices: indices.clone(), play: true });
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                if header.header_response.double_clicked() {
                    *action = Some(LibAction::OpenArtist(artist.name.clone()));
                }
                header.header_response.context_menu(|ui| {
                    if ui.button(tr("Open the artist's tracks in a tab", "Sanatçının şarkılarını sekmede aç")).clicked() {
                        *action = Some(LibAction::OpenArtist(artist.name.clone()));
                        ui.close_menu();
                    }
                    if ui.button(tr("Add artist to playlist", "Sanatçıyı listeye ekle")).clicked() {
                        let indices = artist.albums.iter().flat_map(|(_, i)| i.iter().copied()).collect();
                        *action = Some(LibAction::Add { indices, play: false });
                        ui.close_menu();
                    }
                });
            }
        });
    }

    fn ui_library_results(&self, ui: &mut egui::Ui, action: &mut Option<LibAction>) {
        let matches = self.library.search(&self.lib_filter);
        ui.horizontal(|ui| {
            ui.weak(trf!("{} results", "{} sonuç", matches.len()));
            if !matches.is_empty() && ui.small_button(tr("Add all to playlist", "Tümünü listeye ekle")).clicked() {
                *action = Some(LibAction::Add { indices: matches.clone(), play: false });
            }
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for &index in matches.iter().take(MAX_FILTER_ROWS) {
                let track = &self.library.tracks[index];
                let text = format!("{} — {}", track.artist_or_unknown(), track.title);
                library_track_row(ui, text, index, action);
            }
            if matches.len() > MAX_FILTER_ROWS {
                ui.weak(trf!("Showing the first {MAX_FILTER_ROWS} results; narrow your search.", "İlk {MAX_FILTER_ROWS} sonuç gösteriliyor; aramayı daraltın."));
            }
        });
    }

    fn ui_lyrics(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        let active = self.now_playing.is_some() && self.state != PlayState::Stopped;
        self.ui_cover(ui, active);
        ui.add_space(6.0);
        ui.heading(tr("Lyrics", "Şarkı sözü"));
        ui.horizontal_wrapped(|ui| {
            if let Some(lyrics) = &self.lyrics {
                ui.weak(trf!("Source: {}{}", "Kaynak: {}{}",
                    lyrics.source,
                    if lyrics.synced { tr(" · synced", " · eşzamanlı") } else { "" }
                ));
            }
            if ui
                .add_enabled(active && !self.lyrics_loading, egui::Button::new(tr("Search online", "Çevrimiçi ara")).small())
                .on_hover_text(tr("Sends the artist, track and album names to lrclib.net", "Sanatçı, parça ve albüm adını lrclib.net'e gönderir"))
                .clicked()
            {
                self.fetch_lyrics_online();
            }
            if self.lyrics_loading {
                ui.spinner();
            }
        });
        if !self.lyrics_note.is_empty() {
            ui.weak(&self.lyrics_note);
        }
        ui.separator();

        if !active {
            ui.weak(tr("Nothing playing.", "Çalan parça yok."));
            return;
        }
        let Some(lyrics) = &self.lyrics else {
            ui.weak(if self.enricher.pending() > 0 { tr("Searching for lyrics…", "Söz aranıyor…") } else { tr("No lyrics found for this track.", "Bu parça için söz bulunamadı.") });
            return;
        };

        let current = lyrics.current_index(self.position());
        let line_changed = current != self.lyrics_line;
        self.lyrics_line = current;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.add_space(8.0);
                for (index, line) in lyrics.lines.iter().enumerate() {
                    let text = if line.text.is_empty() { "♪" } else { line.text.as_str() };
                    let is_current = current == Some(index);
                    let rich = if is_current {
                        RichText::new(text).size(16.0).strong().color(ACCENT)
                    } else if lyrics.synced {
                        RichText::new(text).weak()
                    } else {
                        RichText::new(text)
                    };
                    let response = ui.add(egui::Label::new(rich).wrap());
                    if is_current && line_changed {
                        response.scroll_to_me(Some(Align::Center));
                    }
                    ui.add_space(3.0);
                }
                ui.add_space(8.0);
            });
        });
    }

    /// Albüm kapağı; kapak yoksa aynı boyutta boş bir çerçeve.
    fn ui_cover(&self, ui: &mut egui::Ui, active: bool) {
        let side = ui.available_width().min(260.0);
        ui.vertical_centered(|ui| match self.cover.as_ref().filter(|_| active) {
            Some(texture) => {
                let [w, h] = texture.size();
                let scale = side / w.max(h).max(1) as f32;
                let size = egui::vec2(w as f32 * scale, h as f32 * scale);
                ui.add(egui::Image::new((texture.id(), size)).rounding(6.0));
            }
            None => {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), Sense::hover());
                ui.painter().rect_filled(rect, 6.0, Color32::from_gray(38));
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "♪",
                    egui::FontId::proportional(side / 3.0),
                    Color32::from_gray(90),
                );
            }
        });
        if let Some(track) = self.now_playing.as_ref().filter(|_| active) {
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(&track.title).strong());
                let mut line = track.artist_or_unknown().to_string();
                if !track.album.is_empty() {
                    line += &format!(" · {}", track.album);
                }
                if let Some(year) = track.year {
                    line += &format!(" ({year})");
                }
                ui.weak(line);
            });
        }
    }

    fn ui_visualizer(&mut self, ui: &mut egui::Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        if response.clicked() {
            self.vis_mode = match self.vis_mode {
                VisMode::Spectrum => VisMode::Waveform,
                VisMode::Waveform => VisMode::Spectrum,
            };
        }
        response.on_hover_text(tr("Click: spectrum / waveform", "Tıklayın: spektrum / dalga formu"));
        let painter = ui.painter_at(rect);
        // Modern temada çubuklar kapağın rengindedir; Klasik'te turuncu kalır.
        let modern = self.theme.is_modern();
        let pal = theme::palette(self.theme);
        let accent = theme::normalize_accent(self.accent.unwrap_or(Color32::from_rgb(15, 177, 255)));
        painter.rect_filled(rect, 4.0, if modern { theme::mix(pal.bg, pal.text, 0.05) } else { Color32::from_gray(18) });
        let playing = self.state == PlayState::Playing;

        match self.vis_mode {
            VisMode::Spectrum => {
                let bars = ((rect.width() / 9.0) as usize).clamp(16, 96);
                let targets = if playing { lock(&self.spectrum).bands(bars) } else { vec![0.0; bars] };
                if self.vis_levels.len() != bars {
                    self.vis_levels = vec![0.0; bars];
                }
                let slot = rect.width() / bars as f32;
                for (i, (level, target)) in self.vis_levels.iter_mut().zip(targets).enumerate() {
                    // Hızlı yüksel, yavaş düş.
                    *level = target.max(*level - 0.035).max(0.0);
                    let height = (rect.height() - 6.0) * *level;
                    if height < 1.0 {
                        continue;
                    }
                    let left = rect.left() + i as f32 * slot + 1.0;
                    let bar = egui::Rect::from_min_max(
                        egui::pos2(left, rect.bottom() - 3.0 - height),
                        egui::pos2(left + slot - 2.0, rect.bottom() - 3.0),
                    );
                    let color = if modern {
                        theme::mix(accent, Color32::WHITE, 0.3 * *level)
                    } else {
                        Color32::from_rgb(240, (160.0 - 90.0 * *level) as u8, (60.0 - 30.0 * *level) as u8)
                    };
                    painter.rect_filled(bar, 1.5, color);
                }
            }
            VisMode::Waveform => {
                let points = (rect.width() as usize).clamp(2, 1024);
                let wave = if playing { lock(&self.spectrum).waveform(points) } else { vec![0.0; points] };
                let step = rect.width() / (points - 1) as f32;
                let line: Vec<egui::Pos2> = wave
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        egui::pos2(
                            rect.left() + i as f32 * step,
                            rect.center().y - v.clamp(-1.0, 1.0) * (rect.height() / 2.0 - 4.0),
                        )
                    })
                    .collect();
                painter.add(egui::Shape::line(line, egui::Stroke::new(1.5_f32, if modern { accent } else { ACCENT })));
            }
        }
    }

    fn ui_equalizer(&mut self, ui: &mut egui::Ui) {
        let before = lock(&self.eq).settings();
        let mut settings = before;

        ui.horizontal(|ui| {
            ui.checkbox(&mut settings.enabled, tr("Enabled", "Etkin"));
            ui.separator();
            let current = PRESETS
                .iter()
                .find(|(_, gains)| *gains == settings.gains_db)
                .map_or(tr("Custom", "Özel"), |(name, _)| preset_label(name));
            egui::ComboBox::from_id_salt("eq-preset")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (name, gains) in PRESETS {
                        if ui.selectable_label(current == preset_label(name), preset_label(name)).clicked() {
                            settings.gains_db = gains;
                        }
                    }
                });
        });
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 150.0;
            let band = |ui: &mut egui::Ui, value: &mut f32, label: String| {
                ui.vertical(|ui| {
                    ui.set_width(40.0);
                    ui.vertical_centered(|ui| {
                        ui.small(format!("{value:+.0}"));
                        ui.add(
                            egui::Slider::new(value, -MAX_GAIN_DB..=MAX_GAIN_DB)
                                .vertical()
                                .show_value(false),
                        );
                        ui.small(label);
                    });
                });
            };
            band(ui, &mut settings.preamp_db, tr("Pre", "Ön").into());
            ui.separator();
            for (gain, freq) in settings.gains_db.iter_mut().zip(BAND_FREQUENCIES) {
                let label = if freq >= 1000.0 { format!("{:.0}k", freq / 1000.0) } else { format!("{freq:.0}") };
                band(ui, gain, label);
            }
        });
        ui.add_space(4.0);
        ui.weak(tr("Values are in dB. Choose the \"Flat\" preset to reset.", "Değerler dB cinsindendir. Sıfırlamak için \"Düz\" ön ayarını seçin."));

        if settings != before {
            lock(&self.eq).set_settings(settings);
        }
    }
}

fn library_track_row(ui: &mut egui::Ui, text: String, index: usize, action: &mut Option<LibAction>) {
    let response = ui
        .add(egui::Label::new(text).truncate().sense(Sense::click()))
        .on_hover_text(tr("Click: show in playlist · Double-click: play", "Tıklama: listede göster · Çift tıklama: çal"));
    if response.double_clicked() {
        *action = Some(LibAction::Open { index, play: true });
    } else if response.clicked() {
        *action = Some(LibAction::Open { index, play: false });
    }
    response.context_menu(|ui| {
        if ui.button(tr("Open the artist's tracks in a tab", "Sanatçının şarkılarını sekmede aç")).clicked() {
            *action = Some(LibAction::OpenArtistOf(index));
            ui.close_menu();
        }
        if ui.button(tr("Add to playlist", "Listeye ekle")).clicked() {
            *action = Some(LibAction::Add { indices: vec![index], play: false });
            ui.close_menu();
        }
        if ui.button(tr("Add and play", "Ekle ve çal")).clicked() {
            *action = Some(LibAction::Add { indices: vec![index], play: true });
            ui.close_menu();
        }
    });
}

/// egui'nin gömülü yazı tipleri Latin dışı etiketleri (CJK vb.) çizemez;
/// sistemde varsa bunları yedek olarak ekler.
fn install_fonts(ctx: &egui::Context, theme: ThemeKind) {
    let fonts_dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    let mut fonts = egui::FontDefinitions::default();
    if theme == ThemeKind::Glass {
        // Inter 4.1 (SIL Open Font License) programın içinde gelir.
        for (name, bytes) in [
            ("inter", &include_bytes!("../../../assets/fonts/Inter-Regular.ttf")[..]),
            ("inter-semibold", &include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf")[..]),
            ("inter-bold", &include_bytes!("../../../assets/fonts/Inter-Bold.ttf")[..]),
        ] {
            fonts.font_data.insert(name.to_string(), egui::FontData::from_static(bytes));
        }
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "inter".to_string());
    } else if theme.is_modern() {
        // Modern tema, Windows'un Segoe UI yazı tipini kullanır.
        if let Ok(bytes) = std::fs::read(fonts_dir.join("segoeui.ttf")) {
            fonts.font_data.insert("segoeui".to_string(), egui::FontData::from_owned(bytes));
            fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoeui".to_string());
        }
    }
    // Kalın yazı için ayrı aileler (telefon görünümü kullanır).
    let base = fonts.families[&egui::FontFamily::Proportional].clone();
    for (family, file) in [("semibold", "seguisb.ttf"), ("bold", "segoeuib.ttf")] {
        let mut list = base.clone();
        if theme == ThemeKind::Glass {
            list.insert(0, format!("inter-{family}"));
        } else if let Ok(bytes) = std::fs::read(fonts_dir.join(file)) {
            fonts.font_data.insert(file.to_string(), egui::FontData::from_owned(bytes));
            list.insert(0, file.to_string());
        }
        fonts.families.insert(egui::FontFamily::Name(family.into()), list);
    }
    // Çince/Japonca için YaHei, Korece için Malgun; her biri belleğe
    // yüklendiğinden liste bilerek kısa tutuldu.
    for file in ["msyh.ttc", "malgun.ttf"] {
        let Ok(bytes) = std::fs::read(fonts_dir.join(file)) else { continue };
        fonts.font_data.insert(file.to_string(), egui::FontData::from_owned(bytes));
        for list in fonts.families.values_mut() {
            list.push(file.to_string());
        }
    }
    ctx.set_fonts(fonts);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background();
        self.handle_taskbar();
        if self.lib_tree_stale {
            // Kütüphane değişti: ağaç ve dinamik sekmeler (Tüm şarkılar, sanatçılar) yenilenir.
            self.rebuild_library_tree();
        }
        self.server_tick();
        self.tray_tick(ctx);
        self.handle_input(ctx);
        if ctx.input(|i| !i.raw.events.is_empty()) {
            self.touched = true;
        }
        self.autosave_tick();

        self.gapless_tick();
        self.stats_tick();
        if self.state == PlayState::Playing && self.engine.as_ref().is_some_and(|e| e.finished()) {
            self.step(true, true);
        }
        self.sleep_tick();
        self.watch_tick();

        if self.mini {
            self.ui_mini_player(ctx);
        } else if self.is_phone() {
            self.ui_phone(ctx);
        } else if self.theme.is_modern() {
            self.ui_modern(ctx);
        } else {
        egui::TopBottomPanel::top("menu").show(ctx, |ui| self.ui_menu(ui));
        egui::TopBottomPanel::top("transport").show(ctx, |ui| self.ui_transport(ui));
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| self.ui_status(ui));
        if self.show_visualizer {
            egui::TopBottomPanel::bottom("visualizer")
                .resizable(true)
                .default_height(110.0)
                .height_range(50.0..=320.0)
                .show(ctx, |ui| self.ui_visualizer(ui));
        }
        if self.show_library {
            egui::SidePanel::left("library")
                .default_width(270.0)
                .width_range(180.0..=520.0)
                .show(ctx, |ui| self.ui_library(ui));
        }
        if self.show_lyrics {
            egui::SidePanel::right("lyrics")
                .default_width(290.0)
                .width_range(180.0..=520.0)
                .show(ctx, |ui| self.ui_lyrics(ui));
        }
        egui::CentralPanel::default().show(ctx, |ui| self.ui_playlist(ui));
        }

        let mut eq_open = self.show_eq;
        egui::Window::new(tr("Equalizer", "Ekolayzır"))
            .open(&mut eq_open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| self.ui_equalizer(ui));
        self.show_eq = eq_open;

        let mut settings_open = self.settings_open;
        egui::Window::new(tr("Settings", "Ayarlar"))
            .default_pos(ctx.screen_rect().center_top() + egui::vec2(-237.0, 50.0))
            .open(&mut settings_open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                let height = (ctx.screen_rect().height() - 130.0).max(200.0);
                egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| self.ui_settings(ui));
            });
        self.settings_open = settings_open;
        self.ui_confirm_delete(ctx);
        self.ui_tag_editor(ctx);
        if !self.is_phone() && !self.mini {
            self.ui_vinyra_window(ctx);
        }

        let mut plugins_open = self.show_plugins;
        egui::Window::new(tr("Installed plugins", "Yüklü eklentiler"))
            .open(&mut plugins_open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                // Metinler her çizimde yeniden alınır; dil değişince güncellenir.
                let mut infos = self.chain.infos();
                infos.push(PluginInfo {
                    name: tr("Lyrics", "Şarkı sözü"),
                    description: tr(
                        "LRC / embedded lyrics reader, lrclib.net search",
                        "LRC / gömülü söz okuyucu, lrclib.net araması",
                    ),
                    version: env!("CARGO_PKG_VERSION"),
                });
                infos.push(PluginInfo {
                    name: tr("Online info", "Çevrimiçi bilgi"),
                    description: tr(
                        "Looks up missing tags and album art in the iTunes catalogue, and artist biographies on Wikipedia",
                        "Eksik etiketleri ve albüm kapağını iTunes kataloğunda, sanatçı biyografilerini Vikipedi'de arar",
                    ),
                    version: env!("CARGO_PKG_VERSION"),
                });
                for info in &infos {
                    ui.horizontal(|ui| {
                        ui.strong(info.name);
                        ui.weak(format!("v{}", info.version));
                    });
                    ui.label(info.description);
                    ui.add_space(6.0);
                }
            });
        self.show_plugins = plugins_open;

        // Görselleştirici ve konum göstergesi için sürekli yeniden çiz;
        // çalmıyorken çubuklar sönene kadar devam et.
        let bars_falling = self.show_visualizer && self.vis_levels.iter().any(|l| *l > 0.0);
        if self.state == PlayState::Playing || bars_falling {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.pending_scans > 0 || self.lyrics_loading || self.enricher.pending() > 0 || self.server.busy() {
            ctx.request_repaint_after(Duration::from_millis(200));
        } else if self.server.connected() {
            // Aralıklı eşitleme için ara sıra uyan.
            ctx.request_repaint_after(Duration::from_secs(60));
        }
        if !self.library.folders.is_empty() {
            ctx.request_repaint_after(WATCH_INTERVAL);
        }
        if self.touched {
            // Son değişiklikten sonra pencere boşta kalsa da kayıt yapılsın.
            ctx.request_repaint_after(AUTOSAVE_INTERVAL);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Err(e) = self.save_state() {
            eprintln!("Durum kaydedilemedi: {e}");
        }
    }
}
