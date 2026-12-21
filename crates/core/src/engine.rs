#[allow(unused_imports)]
use crate::{tr, trf};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::source::{SamplesConverter, SeekError};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};

use crate::mp4::{is_mp4, Mp4Source};
use crate::plugin::{lock, ProcessorChain};

/// Eklenti zincirine her seferinde verilen kare (frame) sayısı.
const BLOCK_FRAMES: usize = 512;

/// Bir kaynağı bloklar hâlinde eklenti zincirinden geçiren sarmalayıcı.
pub struct Processed<S> {
    inner: S,
    chain: ProcessorChain,
    buf: Vec<f32>,
    pos: usize,
    channels: u16,
    sample_rate: u32,
}

impl<S: Source<Item = f32>> Processed<S> {
    pub fn new(inner: S, chain: ProcessorChain) -> Self {
        let channels = inner.channels().max(1);
        let sample_rate = inner.sample_rate();
        chain.reset();
        Processed {
            inner,
            chain,
            buf: Vec::with_capacity(BLOCK_FRAMES * channels as usize),
            pos: 0,
            channels,
            sample_rate,
        }
    }

    fn refill(&mut self) {
        self.channels = self.inner.channels().max(1);
        self.sample_rate = self.inner.sample_rate();
        self.buf.clear();
        self.pos = 0;
        let want = BLOCK_FRAMES * self.channels as usize;
        while self.buf.len() < want {
            match self.inner.next() {
                Some(s) => self.buf.push(s),
                None => break,
            }
        }
        if !self.buf.is_empty() {
            self.chain.process(&mut self.buf, self.channels, self.sample_rate);
        }
    }
}

impl<S: Source<Item = f32>> Iterator for Processed<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.buf.len() {
            self.refill();
            if self.buf.is_empty() {
                return None;
            }
        }
        let s = self.buf[self.pos];
        self.pos += 1;
        Some(s)
    }
}

impl<S: Source<Item = f32>> Source for Processed<S> {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)?;
        self.buf.clear();
        self.pos = 0;
        self.chain.reset();
        Ok(())
    }
}

/// Çözülmüş ses: MP4 kapları kendi çözücümüzle, ötekiler rodio ile açılır.
pub enum Decoded {
    Rodio(SamplesConverter<Decoder<BufReader<File>>, f32>),
    Mp4(Mp4Source),
}

impl Iterator for Decoded {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        match self {
            Decoded::Rodio(source) => source.next(),
            Decoded::Mp4(source) => source.next(),
        }
    }
}

impl Source for Decoded {
    fn current_frame_len(&self) -> Option<usize> {
        match self {
            Decoded::Rodio(source) => source.current_frame_len(),
            Decoded::Mp4(source) => source.current_frame_len(),
        }
    }
    fn channels(&self) -> u16 {
        match self {
            Decoded::Rodio(source) => source.channels(),
            Decoded::Mp4(source) => source.channels(),
        }
    }
    fn sample_rate(&self) -> u32 {
        match self {
            Decoded::Rodio(source) => source.sample_rate(),
            Decoded::Mp4(source) => source.sample_rate(),
        }
    }
    fn total_duration(&self) -> Option<Duration> {
        match self {
            Decoded::Rodio(source) => source.total_duration(),
            Decoded::Mp4(source) => source.total_duration(),
        }
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        match self {
            Decoded::Rodio(source) => source.try_seek(pos),
            Decoded::Mp4(source) => source.try_seek(pos),
        }
    }
}
pub type TrackSource = Processed<Decoded>;

fn open_decoder(path: &Path) -> Result<Decoded, String> {
    let file = File::open(path).map_err(|e| trf!("Could not open the file: {e}", "Dosya açılamadı: {e}"))?;
    let failed = |e: String| trf!("Could not decode the file: {e}", "Dosya çözülemedi: {e}");
    if is_mp4(path) {
        return Mp4Source::open(path).map(Decoded::Mp4).map_err(failed);
    }
    let decoder = Decoder::new(BufReader::new(file)).map_err(|e| failed(e.to_string()))?;
    Ok(Decoded::Rodio(decoder.convert_samples::<f32>()))
}

/// Dosyayı çözer ve eklenti zincirine bağlar. Ses aygıtı gerektirmez.
pub fn open_source(path: &Path, chain: ProcessorChain) -> Result<TrackSource, String> {
    Ok(Processed::new(open_decoder(path)?, chain))
}

/// Dosyanın çözülmüş sesinin özeti: (örnek sayısı, örneklerin FNV-1a özeti).
/// Etiket yazıldıktan sonra sesin değişmediğini doğrulamak için kullanılır.
/// Dosya çözülemiyorsa `None`.
pub fn audio_fingerprint(path: &Path) -> Option<(u64, u64)> {
    let source = open_source(path, ProcessorChain::new()).ok()?;
    let mut count = 0u64;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for sample in source {
        count += 1;
        hash = (hash ^ sample.to_bits() as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some((count, hash))
}

/// Çalınacak parça: dosya, ses düzeyi düzeltmesi (ReplayGain) ve bilinen süre.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cue {
    pub path: PathBuf,
    /// Uygulanacak kazanç (dB); 0 değişiklik yok demektir.
    pub gain_db: f32,
    /// Etiketlerden bilinen süre; 0 ise çözücünün bildirdiği kullanılır.
    pub duration_secs: f64,
}

impl Cue {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Cue { path: path.into(), ..Default::default() }
    }
}

/// Düzeltme kazancının sınırları (dB): bozuk bir etiket sesi patlatmasın.
const MIN_GAIN_DB: f32 = -18.0;
const MAX_GAIN_DB: f32 = 12.0;
/// Sıradaki parçaya ve geçiş anına bu kadar örnekte bir bakılır.
const CHECK_EVERY: u32 = 256;

struct Loaded {
    source: Decoded,
    gain: f32,
    /// Parçanın toplam kare sayısı (biliniyorsa); geçişin başlayacağı an buna göre bulunur.
    frames_total: Option<u64>,
}

fn load(cue: &Cue) -> Result<Loaded, String> {
    let source = open_decoder(&cue.path)?;
    let secs = if cue.duration_secs > 0.0 {
        Some(cue.duration_secs)
    } else {
        source.total_duration().map(|d| d.as_secs_f64())
    };
    Ok(Loaded {
        gain: 10f32.powf(cue.gain_db.clamp(MIN_GAIN_DB, MAX_GAIN_DB) / 20.0),
        frames_total: secs.map(|s| (s * source.sample_rate() as f64) as u64),
        source,
    })
}

/// Ses iş parçacığı ile motor arasında paylaşılan durum.
#[derive(Default)]
struct DeckShared {
    /// Çalan parça bitince (ya da geçiş başlayınca) devralacak parça.
    next: Mutex<Option<Loaded>>,
    /// Sıradaki parçaya kaç kez geçildi.
    advanced: AtomicU64,
    /// Çalan parçanın çalınmış kare sayısı.
    frames: AtomicU64,
    crossfade_ms: AtomicU32,
}

/// Bir parçadan sonrakine geçerken eski parçanın sönen kuyruğu.
struct Fade {
    from: Decoded,
    gain: f32,
    done: u64,
    len: u64,
}

/// Parçaları arada boşluk bırakmadan art arda çalan kaynak. Sıradaki parça
/// önceden verilirse çalan parça biter bitmez (ya da geçiş süresi kadar önce,
/// ikisi karıştırılarak) ona geçilir; çıkış akışı hiç kesilmez.
pub struct Deck {
    current: Loaded,
    fade: Option<Fade>,
    shared: Arc<DeckShared>,
    channels: u16,
    sample_rate: u32,
    /// Çalan parçadan okunan örnek sayısı.
    played: u64,
    check: u32,
}

impl Deck {
    fn new(current: Loaded, shared: Arc<DeckShared>) -> Self {
        let channels = current.source.channels().max(1);
        let sample_rate = current.source.sample_rate();
        Deck { current, fade: None, shared, channels, sample_rate, played: 0, check: 0 }
    }

    fn take_next(&self) -> Option<Loaded> {
        lock(&self.shared.next).take()
    }

    fn switch_to(&mut self, next: Loaded) -> Loaded {
        self.played = 0;
        self.shared.frames.store(0, Ordering::Relaxed);
        self.shared.advanced.fetch_add(1, Ordering::Relaxed);
        std::mem::replace(&mut self.current, next)
    }

    /// Geçiş süresi geldiyse ve sıradaki parça hazırsa karıştırmaya başlar.
    fn maybe_start_fade(&mut self) {
        let ms = self.shared.crossfade_ms.load(Ordering::Relaxed) as u64;
        let Some(total) = self.current.frames_total.filter(|_| ms > 0 && self.fade.is_none()) else { return };
        let frame = self.played / self.channels as u64;
        let fade_frames = (ms * self.sample_rate as u64 / 1000).min(total / 2);
        if fade_frames == 0 || frame + fade_frames < total {
            return;
        }
        let Some(next) = self.take_next() else { return };
        let old = self.switch_to(next);
        let remaining = total.saturating_sub(frame).clamp(1, fade_frames);
        self.fade = Some(Fade { from: old.source, gain: old.gain, done: 0, len: remaining * self.channels as u64 });
    }
}

impl Iterator for Deck {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.check == 0 {
            self.check = CHECK_EVERY;
            self.shared.frames.store(self.played / self.channels as u64, Ordering::Relaxed);
            self.maybe_start_fade();
        }
        self.check -= 1;

        let mut sample = loop {
            match self.current.source.next() {
                Some(sample) => break sample * self.current.gain,
                None => {
                    // Parça bitti: sıradaki hazırsa boşluk bırakmadan sürdür.
                    let next = self.take_next()?;
                    self.switch_to(next);
                }
            }
        };
        self.played += 1;

        if let Some(fade) = self.fade.as_mut() {
            match fade.from.next().filter(|_| fade.done < fade.len) {
                Some(old) => {
                    // Eşit güçlü geçiş: toplam ses düzeyi ortada düşmez.
                    let angle = fade.done as f32 / fade.len as f32 * std::f32::consts::FRAC_PI_2;
                    sample = sample * angle.sin() + old * fade.gain * angle.cos();
                    fade.done += 1;
                }
                None => self.fade = None,
            }
        }
        Some(sample.clamp(-1.0, 1.0))
    }
}

impl Source for Deck {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        // Geçiş sırasında sarılırsa eski parçanın kuyruğu bırakılır.
        self.fade = None;
        self.current.source.try_seek(pos)?;
        let frame = (pos.as_secs_f64() * self.sample_rate as f64) as u64;
        self.played = frame * self.channels as u64;
        self.shared.frames.store(frame, Ordering::Relaxed);
        Ok(())
    }
}

/// Bilgisayardaki ses çıkış aygıtlarının adları.
pub fn output_devices() -> Vec<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let mut names: Vec<String> = rodio::cpal::default_host()
        .output_devices()
        .map(|devices| devices.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default();
    names.dedup();
    names
}

/// Adı verilen aygıtı açar; bulunamazsa (çıkarılmışsa) varsayılan aygıta döner.
fn open_stream(device: Option<&str>) -> Result<(OutputStream, OutputStreamHandle), String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    let named = device.and_then(|name| {
        let mut devices = rodio::cpal::default_host().output_devices().ok()?;
        let device = devices.find(|d| d.name().is_ok_and(|n| n == name))?;
        OutputStream::try_from_device(&device).ok()
    });
    match named {
        Some(stream) => Ok(stream),
        None => OutputStream::try_default().map_err(|e| trf!("Could not open the audio device: {e}", "Ses aygıtı açılamadı: {e}")),
    }
}

/// Seçilen çıkış aygıtında çalan ses motoru.
pub struct AudioEngine {
    // Akış düşerse ses kesilir; motorla birlikte yaşamalı.
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sink: Sink,
    chain: ProcessorChain,
    volume: f32,
    loaded: bool,
    deck: Arc<DeckShared>,
    /// Çalan akışın biçimi (kanal, örnekleme hızı); sıradaki parça buna uymalı.
    format: (u16, u32),
    /// `deck.advanced` değerinin arayüze bildirilen son hâli.
    seen: u64,
    crossfade_ms: u32,
}

impl AudioEngine {
    pub fn new(chain: ProcessorChain) -> Result<Self, String> {
        Self::with_device(chain, None)
    }

    /// `device`: `output_devices` içinden bir ad; `None` varsayılan aygıt.
    pub fn with_device(chain: ProcessorChain, device: Option<&str>) -> Result<Self, String> {
        let (stream, handle) = open_stream(device)?;
        let sink = Sink::try_new(&handle).map_err(|e| trf!("Could not create the audio output: {e}", "Ses çıkışı oluşturulamadı: {e}"))?;
        Ok(AudioEngine {
            _stream: stream,
            handle,
            sink,
            chain,
            volume: 1.0,
            loaded: false,
            deck: Arc::default(),
            format: (0, 0),
            seen: 0,
            crossfade_ms: 0,
        })
    }

    pub fn chain(&self) -> &ProcessorChain {
        &self.chain
    }

    /// Çalan parçayı durdurur ve verilen dosyayı baştan çalmaya başlar.
    pub fn play(&mut self, cue: &Cue) -> Result<(), String> {
        let current = load(cue)?;
        self.sink.stop();
        self.loaded = false;
        let sink =
            Sink::try_new(&self.handle).map_err(|e| trf!("Could not create the audio output: {e}", "Ses çıkışı oluşturulamadı: {e}"))?;
        sink.set_volume(gain_for(self.volume));
        let shared = Arc::new(DeckShared { crossfade_ms: AtomicU32::new(self.crossfade_ms), ..Default::default() });
        let deck = Deck::new(current, shared.clone());
        self.format = (deck.channels, deck.sample_rate);
        sink.append(Processed::new(deck, self.chain.clone()));
        self.sink = sink;
        self.deck = shared;
        self.seen = 0;
        self.loaded = true;
        Ok(())
    }

    /// Çalan parçadan sonra boşluksuz çalınacak parçayı verir (`None`: yok).
    /// Parça kabul edildiyse `true`; biçimi (kanal sayısı, örnekleme hızı)
    /// çalan akışa uymuyorsa `false` döner ve o parça olağan yoldan başlatılır.
    pub fn set_next(&mut self, cue: Option<&Cue>) -> Result<bool, String> {
        let next = match cue.filter(|_| self.loaded) {
            Some(cue) => Some(load(cue)?).filter(|l| (l.source.channels().max(1), l.source.sample_rate()) == self.format),
            None => None,
        };
        let accepted = next.is_some();
        *lock(&self.deck.next) = next;
        Ok(accepted)
    }

    /// Son sorulduğundan beri sıradaki parçaya kendiliğinden geçildi mi?
    pub fn take_advanced(&mut self) -> bool {
        let count = self.deck.advanced.load(Ordering::Relaxed);
        std::mem::replace(&mut self.seen, count) != count
    }

    /// Parçalar arası karıştırma süresi (saniye); 0 yalnızca boşluksuz geçiş.
    pub fn set_crossfade(&mut self, secs: f32) {
        self.crossfade_ms = (secs.clamp(0.0, 12.0) * 1000.0) as u32;
        self.deck.crossfade_ms.store(self.crossfade_ms, Ordering::Relaxed);
    }

    pub fn pause(&self) {
        self.sink.pause();
    }

    pub fn resume(&self) {
        self.sink.play();
    }

    pub fn is_paused(&self) -> bool {
        self.sink.is_paused()
    }

    pub fn stop(&mut self) {
        self.sink.stop();
        self.loaded = false;
        *lock(&self.deck.next) = None;
        self.chain.reset();
    }

    /// Bir parça yüklendi ve sonuna kadar çalındı mı?
    pub fn finished(&self) -> bool {
        self.loaded && self.sink.empty()
    }

    pub fn position(&self) -> f64 {
        if self.loaded && self.format.1 > 0 {
            self.deck.frames.load(Ordering::Relaxed) as f64 / self.format.1 as f64
        } else {
            0.0
        }
    }

    pub fn seek(&self, secs: f64) -> Result<(), String> {
        if !self.loaded {
            return Ok(());
        }
        self.sink
            .try_seek(Duration::from_secs_f64(secs.max(0.0)))
            .map_err(|e| trf!("Seek failed: {e}", "Sarma başarısız: {e}"))
    }

    /// 0.0–1.0 arası kaydırıcı değeri.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.sink.set_volume(gain_for(self.volume));
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }
}

/// Kaydırıcı konumunu kulağa doğrusal gelen bir kazanca çevirir.
fn gain_for(volume: f32) -> f32 {
    volume * volume
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::{AudioProcessor, PluginInfo};
    use std::sync::{Arc, Mutex};

    /// 16 bit PCM WAV yazar: `secs` saniyelik `freq` Hz sinüs.
    pub(crate) fn write_sine_wav(path: &Path, freq: f32, secs: f32, rate: u32, channels: u16) {
        let frames = (secs * rate as f32) as u32;
        let data_len = frames * channels as u32 * 2;
        let mut out = Vec::with_capacity(44 + data_len as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
        out.extend_from_slice(&(channels * 2).to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..frames {
            let v = (i as f32 * freq * std::f32::consts::TAU / rate as f32).sin() * 0.5;
            for _ in 0..channels {
                out.extend_from_slice(&((v * i16::MAX as f32) as i16).to_le_bytes());
            }
        }
        std::fs::write(path, out).unwrap();
    }

    #[derive(Default)]
    struct Counter {
        samples: usize,
        resets: usize,
        peak: f32,
    }
    impl AudioProcessor for Counter {
        fn info(&self) -> PluginInfo {
            PluginInfo { name: "counter", description: "", version: "1" }
        }
        fn process(&mut self, buf: &mut [f32], channels: u16, rate: u32) {
            assert_eq!(buf.len() % channels as usize, 0);
            assert_eq!(rate, 22050);
            self.samples += buf.len();
            for s in buf.iter_mut() {
                self.peak = self.peak.max(s.abs());
                *s = 0.0;
            }
        }
        fn reset(&mut self) {
            self.resets += 1;
        }
    }

    #[test]
    fn decodes_wav_through_the_plugin_chain() {
        let path = std::env::temp_dir().join(format!("oxitune-engine-{}.wav", std::process::id()));
        write_sine_wav(&path, 440.0, 2.5, 22050, 2);

        let counter = Arc::new(Mutex::new(Counter::default()));
        let chain = ProcessorChain::new();
        chain.add(counter.clone());

        let mut source = open_source(&path, chain.clone()).unwrap();
        assert_eq!(source.channels(), 2);
        assert_eq!(source.sample_rate(), 22050);
        let samples: Vec<f32> = source.by_ref().collect();

        // 2,5 sn x 22050 Hz x 2 kanal
        assert_eq!(samples.len(), 110_250);
        // Eklenti sesi susturdu; cikis bunu yansitmali.
        assert!(samples.iter().all(|s| *s == 0.0));
        {
            let c = counter.lock().unwrap();
            assert_eq!(c.samples, 110_250);
            assert!((c.peak - 0.5).abs() < 0.01, "tepe {}", c.peak);
            assert_eq!(c.resets, 1);
        }

        // Calarken sarma: yeni akistan biraz okuyup 1. saniyeye atla.
        // (rodio 0.20 toplam sureyi asagi yuvarladigi icin son bir saniyenin
        // icine sarmak parcanin sonuna gider; test bu yuzden ortaya sariyor.)
        let mut source = open_source(&path, chain).unwrap();
        assert_eq!(source.by_ref().take(3000).count(), 3000);
        let seek_result = source.try_seek(Duration::from_secs_f64(1.0));
        let rest = source.count();
        std::fs::remove_file(&path).ok();
        seek_result.unwrap();
        // Kalan 1,5 sn = 66150 ornek (paket sinirina yuvarlama payiyla).
        assert!((64_000..=68_000).contains(&rest), "kalan {rest}");
        // Acilista bir, sarmada bir sifirlama daha.
        assert_eq!(counter.lock().unwrap().resets, 3);
    }

    #[test]
    fn writes_only_missing_tags_and_keeps_audio_intact() {
        use crate::track::{write_missing_tags, TagUpdate, Track};

        let dir = std::env::temp_dir().join(format!("oxitune-tags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("parca.wav");
        write_sine_wav(&path, 440.0, 2.0, 22050, 2);
        let audio_before: Vec<f32> = open_source(&path, ProcessorChain::new()).unwrap().collect();

        let update = TagUpdate {
            title: "Başlık".into(),
            artist: "Sanatçı".into(),
            album: "Albüm".into(),
            genre: "Pop".into(),
            ..Default::default()
        };
        assert_eq!(write_missing_tags(&path, &update), Ok(true));
        let track = Track::from_path(&path);
        assert_eq!((track.title.as_str(), track.artist.as_str(), track.album.as_str()), ("Başlık", "Sanatçı", "Albüm"));
        assert!((track.duration_secs - 2.0).abs() < 0.01);

        // Dolu alanların üzerine yazılmaz; yapılacak iş yoksa dosyaya dokunulmaz.
        let other = TagUpdate { title: "Başka".into(), artist: "Başkası".into(), ..update.clone() };
        assert_eq!(write_missing_tags(&path, &other), Ok(false));
        assert_eq!(Track::from_path(&path).artist, "Sanatçı");

        let audio_after: Vec<f32> = open_source(&path, ProcessorChain::new()).unwrap().collect();
        let leftovers = std::fs::read_dir(&dir).unwrap().count();
        let missing = write_missing_tags(&dir.join("yok.wav"), &update);
        std::fs::remove_dir_all(&dir).ok();

        assert_eq!(audio_before, audio_after, "ses verisi değişmemeli");
        assert_eq!(leftovers, 1, "geçici dosya kalmamalı");
        assert!(missing.is_err());
    }

    /// Sıkıştırmasız (verbatim) alt çerçevelerle geçerli bir FLAC yazar:
    /// 8 kHz, mono, 16 bit, `blocks` × 4096 örnek. `with_comment_block`:
    /// gerçek kodlayıcılar gibi STREAMINFO'dan sonra boş bir VORBIS_COMMENT
    /// bloğu ekle; `false` ise dosyada yalnızca STREAMINFO bulunur.
    fn write_test_flac(path: &Path, blocks: u32, with_comment_block: bool) {
        const BLOCK: u32 = 4096;
        fn crc(data: &[u8], poly: u32, bits: u32) -> u32 {
            let (top, mask) = (1u32 << (bits - 1), (1u32 << bits) - 1);
            data.iter().fold(0u32, |mut c, byte| {
                c ^= (*byte as u32) << (bits - 8);
                for _ in 0..8 {
                    c = if c & top != 0 { ((c << 1) ^ poly) & mask } else { (c << 1) & mask };
                }
                c
            })
        }
        let total = (BLOCK * blocks) as u128;
        // STREAMINFO: blok boyutları, örnekleme hızı, kanal, bit derinliği, toplam örnek, MD5 (boş).
        let info: u128 = (8000u128 << 44) | (15u128 << 36) | total;
        let mut out = b"fLaC".to_vec();
        out.extend_from_slice(&[if with_comment_block { 0x00 } else { 0x80 }, 0, 0, 34]);
        out.extend_from_slice(&(BLOCK as u16).to_be_bytes());
        out.extend_from_slice(&(BLOCK as u16).to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(&info.to_be_bytes()[8..]);
        out.extend_from_slice(&[0; 16]);
        if with_comment_block {
            // Son blok: satıcı adı boş, yorum sayısı 0.
            out.extend_from_slice(&[0x84, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0]);
        }
        for n in 0..blocks {
            // Eşitleme, 4096'lık blok, 16 bit mono, çerçeve numarası (< 128).
            let mut frame = vec![0xFF, 0xF8, 0xC0, 0x08, n as u8];
            frame.push(crc(&frame, 0x07, 8) as u8);
            frame.push(0x02);
            for i in 0..BLOCK {
                let t = (n * BLOCK + i) as f32 / 8000.0;
                let sample = ((t * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
                frame.extend_from_slice(&sample.to_be_bytes());
            }
            let footer = crc(&frame, 0x8005, 16) as u16;
            out.extend_from_slice(&frame);
            out.extend_from_slice(&footer.to_be_bytes());
        }
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn embeds_cover_and_lyrics_in_flac_once() {
        use crate::track::{read_embedded_cover, read_embedded_lyrics, write_missing_tags, TagUpdate, Track};

        let dir = std::env::temp_dir().join(format!("oxitune-flac-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("parca.flac");
        write_test_flac(&path, 4, true);

        let before = Track::from_path(&path);
        assert!((before.duration_secs - 2.048).abs() < 0.01, "süre {}", before.duration_secs);
        let audio_before: Vec<f32> = open_source(&path, ProcessorChain::new()).unwrap().collect();
        assert_eq!(audio_before.len(), 4 * 4096);

        let update = TagUpdate {
            title: "Başlık".into(),
            artist: "Sanatçı".into(),
            album: "Albüm".into(),
            genre: "Pop".into(),
            year: Some(2001),
            track_no: Some(3),
            // 1×1 piksellik geçerli bir PNG.
            cover: Some(vec![
                0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
                0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
                0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
                0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
                0x42, 0x60, 0x82,
            ]),
            lyrics: Some("[00:01.00]Söz".into()),
        };
        assert_eq!(write_missing_tags(&path, &update), Ok(true));

        let after = Track::from_path(&path);
        let cover = read_embedded_cover(&path);
        let lyrics = read_embedded_lyrics(&path);
        // Aynı bilgiyi ikinci kez yazmaya çalışmak dosyaya dokunmamalı.
        let second = write_missing_tags(&path, &update);
        let audio_after: Vec<f32> = open_source(&path, ProcessorChain::new()).unwrap().collect();
        std::fs::remove_dir_all(&dir).ok();

        assert_eq!((after.title.as_str(), after.artist.as_str(), after.album.as_str()), ("Başlık", "Sanatçı", "Albüm"));
        assert_eq!((after.year, after.track_no, after.genre.as_str()), (Some(2001), Some(3), "Pop"));
        assert!((after.duration_secs - before.duration_secs).abs() < 0.001);
        assert_eq!(cover, update.cover);
        assert_eq!(lyrics, update.lyrics);
        assert_eq!(second, Ok(false));
        assert_eq!(audio_before, audio_after, "ses verisi değişmemeli");
    }

    #[test]
    fn edited_tags_replace_the_old_ones_and_keep_the_audio() {
        use crate::track::{write_missing_tags, write_tags, TagEdit, TagUpdate, Track};

        let dir = std::env::temp_dir().join(format!("oxitune-edit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("parca.flac");
        write_test_flac(&path, 3, true);
        let old = TagUpdate { title: "Eski".into(), artist: "Eski Sanatçı".into(), genre: "Pop".into(), year: Some(1999), ..Default::default() };
        assert_eq!(write_missing_tags(&path, &old), Ok(true));
        let audio_before: Vec<f32> = open_source(&path, ProcessorChain::new()).unwrap().collect();

        let edit = TagEdit {
            title: " Yeni ".into(),
            artist: "Yeni Sanatçı".into(),
            album: "Albüm".into(),
            album_artist: "Çeşitli".into(),
            genre: String::new(),
            year: None,
            track_no: Some(4),
            disc_no: Some(2),
        };
        let result = write_tags(&path, &edit);
        let track = Track::from_path(&path);
        let audio_after: Vec<f32> = open_source(&path, ProcessorChain::new()).unwrap().collect();
        let files = std::fs::read_dir(&dir).unwrap().count();
        std::fs::remove_dir_all(&dir).ok();

        assert_eq!(result, Ok(()));
        assert_eq!((track.title.as_str(), track.artist.as_str(), track.album.as_str()), ("Yeni", "Yeni Sanatçı", "Albüm"));
        assert_eq!((track.album_artist.as_str(), track.track_no, track.disc_no), ("Çeşitli", Some(4), Some(2)));
        // Boş bırakılan alanlar dosyadan silinir.
        assert_eq!((track.genre.as_str(), track.year), ("", None));
        assert_eq!(TagEdit::of(&track), TagEdit { title: "Yeni".into(), ..edit });
        assert_eq!(audio_before, audio_after, "ses verisi değişmemeli");
        assert_eq!(files, 1, "geçici dosya kalmamalı");
    }

    /// lofty, yalnızca STREAMINFO içeren FLAC'a etiketi okunamaz biçimde
    /// ekliyor. Doğrulama bunu yakalamalı ve özgün dosyayı bozmamalı.
    #[test]
    fn refuses_to_replace_file_when_written_tags_cannot_be_read_back() {
        use crate::track::{write_missing_tags, TagUpdate};

        let dir = std::env::temp_dir().join(format!("oxitune-flac-bare-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("parca.flac");
        write_test_flac(&path, 2, false);
        let original = std::fs::read(&path).unwrap();

        let update = TagUpdate { title: "Başlık".into(), artist: "Sanatçı".into(), ..Default::default() };
        let result = write_missing_tags(&path, &update);
        let unchanged = std::fs::read(&path).unwrap() == original;
        let files = std::fs::read_dir(&dir).unwrap().count();
        std::fs::remove_dir_all(&dir).ok();

        match result {
            // Kitaplık bu durumu düzgün yazıyorsa sorun yok.
            Ok(true) => {}
            Ok(false) => panic!("yazılacak alan vardı"),
            Err(_) => assert!(unchanged, "başarısız yazma özgün dosyayı değiştirmemeli"),
        }
        assert_eq!(files, 1, "geçici dosya kalmamalı");
    }

    fn deck(path: &Path, secs: f64, crossfade_ms: u32) -> (Deck, Arc<DeckShared>) {
        let shared = Arc::new(DeckShared { crossfade_ms: AtomicU32::new(crossfade_ms), ..Default::default() });
        let cue = Cue { path: path.into(), duration_secs: secs, ..Default::default() };
        (Deck::new(load(&cue).unwrap(), shared.clone()), shared)
    }

    #[test]
    fn the_next_track_follows_without_a_gap() {
        let dir = std::env::temp_dir().join(format!("oxitune-gapless-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.wav"), dir.join("b.wav"));
        write_sine_wav(&a, 440.0, 1.0, 22050, 2);
        write_sine_wav(&b, 880.0, 0.5, 22050, 2);

        let (mut deck, shared) = deck(&a, 1.0, 0);
        *lock(&shared.next) = Some(load(&Cue { path: b.clone(), gain_db: -6.0, ..Default::default() }).unwrap());
        let first: Vec<f32> = deck.by_ref().take(44_100).collect();
        assert_eq!(shared.advanced.load(Ordering::Relaxed), 0);
        let rest: Vec<f32> = deck.by_ref().collect();
        std::fs::remove_dir_all(&dir).ok();

        // İkinci parça aynı akışta, tek örnek atlamadan sürer.
        assert_eq!((first.len(), rest.len()), (44_100, 22_050));
        assert_eq!(shared.advanced.load(Ordering::Relaxed), 1);
        let peak = |samples: &[f32]| samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak(&first) - 0.5).abs() < 0.01);
        // -6 dB kazanç genliği yarıya indirir.
        assert!((peak(&rest) - 0.25).abs() < 0.01, "{}", peak(&rest));
        // Konum yeni parçayla birlikte baştan sayılır.
        assert!(shared.frames.load(Ordering::Relaxed) <= 11_025);
    }

    #[test]
    fn crossfade_overlaps_the_two_tracks() {
        let dir = std::env::temp_dir().join(format!("oxitune-xfade-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.wav"), dir.join("b.wav"));
        write_sine_wav(&a, 440.0, 2.0, 8000, 1);
        write_sine_wav(&b, 660.0, 2.0, 8000, 1);

        let (mut deck, shared) = deck(&a, 2.0, 500);
        *lock(&shared.next) = Some(load(&Cue::new(&b)).unwrap());
        let head: Vec<f32> = deck.by_ref().take(8000).collect();
        let early = shared.advanced.load(Ordering::Relaxed);
        let rest: Vec<f32> = deck.by_ref().collect();
        std::fs::remove_dir_all(&dir).ok();

        assert_eq!((head.len(), early), (8000, 0), "geçiş son yarım saniyeden önce başlamamalı");
        assert_eq!(shared.advanced.load(Ordering::Relaxed), 1);
        // Yarım saniye üst üste bindiği için toplam, iki parçanın toplamından o kadar kısadır.
        let total = head.len() + rest.len();
        assert!((27_700..=28_300).contains(&total), "toplam {total}");
        assert!(rest.iter().all(|s| s.abs() <= 1.0));

        // Sıradaki parça yoksa çalan parça sonuna kadar çalar.
        let (alone, _) = deck_from_bytes(8000);
        assert_eq!(alone, 16_000);
    }

    fn deck_from_bytes(rate: u32) -> (usize, ()) {
        let path = std::env::temp_dir().join(format!("oxitune-alone-{}.wav", std::process::id()));
        write_sine_wav(&path, 440.0, 2.0, rate, 1);
        let (deck, _) = deck(&path, 2.0, 500);
        let count = deck.count();
        std::fs::remove_file(&path).ok();
        (count, ())
    }

    #[test]
    fn seeking_moves_the_reported_position() {
        let path = std::env::temp_dir().join(format!("oxitune-deckseek-{}.wav", std::process::id()));
        write_sine_wav(&path, 440.0, 3.0, 8000, 2);
        let (mut deck, shared) = deck(&path, 3.0, 0);
        let result = deck.try_seek(Duration::from_secs(1));
        let rest = deck.count();
        std::fs::remove_file(&path).ok();
        result.unwrap();
        assert!((30_000..=34_000).contains(&rest), "kalan {rest}");
        let frames = shared.frames.load(Ordering::Relaxed);
        assert!((23_000..=24_100).contains(&frames), "konum {frames}");
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(open_source(Path::new("boyle-bir-dosya-yok.mp3"), ProcessorChain::new()).is_err());
    }
}
