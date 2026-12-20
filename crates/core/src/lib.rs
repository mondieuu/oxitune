//! Oxitune çekirdeği: parça/etiket modeli, müzik kütüphanesi, çalma listeleri,
//! ses motoru ve eklentilerin bağlandığı ses işleme zinciri.

pub mod engine;
pub mod i18n;
pub mod library;
pub mod playlist;
pub mod plugin;
pub mod queue;
pub mod stats;
pub mod track;

pub use engine::{audio_fingerprint, open_source, output_devices, AudioEngine, Cue, Processed, TrackSource};
pub use i18n::{lang, set_lang, tr, Lang};
pub use library::{is_supported, scan_paths, Library, SUPPORTED_EXTENSIONS};
pub use playlist::{PlaybackOrder, Playlist, PlaylistKind};
pub use queue::{Queue, Repeat};
pub use stats::{SmartKind, Stat, Stats};
pub use plugin::{AudioProcessor, PluginInfo, ProcessorChain, SharedProcessor};
pub use track::{
    find_folder_cover, fmt_time, fold, is_unknown_artist_label, read_embedded_cover, read_embedded_lyrics, read_replay_gain, write_missing_tags, RemoteRef, TagUpdate,
    Track,
};
