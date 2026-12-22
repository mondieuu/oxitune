//! Oxitune çekirdeği: parça/etiket modeli, müzik kütüphanesi, çalma listeleri,
//! ses motoru ve eklentilerin bağlandığı ses işleme zinciri.

pub mod engine;
pub mod i18n;
pub mod library;
pub mod m3u;
mod mp4;
pub mod playlist;
pub mod plugin;
pub mod queue;
pub mod rules;
pub mod stats;
pub mod track;

pub use engine::{audio_fingerprint, open_source, output_devices, AudioEngine, Cue, Processed, TrackSource};
pub use m3u::{read_m3u, write_m3u};
pub use i18n::{lang, set_lang, tr, Lang};
pub use library::{folder_changes, is_supported, list_files, scan_paths, Library, SUPPORTED_EXTENSIONS};
pub use playlist::{PlaybackOrder, Playlist, PlaylistKind};
pub use queue::{Queue, Repeat};
pub use rules::{Collections, Folder, Rule, RuleField, RuleInput, RuleList, RuleOrder};
pub use stats::{SmartKind, Stat, Stats};
pub use plugin::{AudioProcessor, PluginInfo, ProcessorChain, SharedProcessor};
pub use track::{
    find_folder_cover, fmt_time, fold, is_unknown_artist_label, read_embedded_cover, read_embedded_lyrics, read_replay_gain, write_missing_tags, write_tags, RemoteRef, TagEdit, TagUpdate,
    Track,
};
