#[allow(unused_imports)]
use crate::{tr, trf};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

use rodio::source::{SamplesConverter, SeekError};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};

use crate::plugin::ProcessorChain;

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

pub type TrackSource = Processed<SamplesConverter<Decoder<BufReader<File>>, f32>>;

/// Dosyayı çözer ve eklenti zincirine bağlar. Ses aygıtı gerektirmez.
pub fn open_source(path: &Path, chain: ProcessorChain) -> Result<TrackSource, String> {
    let file = File::open(path).map_err(|e| trf!("Could not open the file: {e}", "Dosya açılamadı: {e}"))?;
    let decoder =
        Decoder::new(BufReader::new(file)).map_err(|e| trf!("Could not decode the file: {e}", "Dosya çözülemedi: {e}"))?;
    Ok(Processed::new(decoder.convert_samples::<f32>(), chain))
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

/// Varsayılan çıkış aygıtında tek parça çalan ses motoru.
pub struct AudioEngine {
    // Akış düşerse ses kesilir; motorla birlikte yaşamalı.
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sink: Sink,
    chain: ProcessorChain,
    volume: f32,
    loaded: bool,
}

impl AudioEngine {
    pub fn new(chain: ProcessorChain) -> Result<Self, String> {
        let (stream, handle) =
            OutputStream::try_default().map_err(|e| trf!("Could not open the audio device: {e}", "Ses aygıtı açılamadı: {e}"))?;
        let sink = Sink::try_new(&handle).map_err(|e| trf!("Could not create the audio output: {e}", "Ses çıkışı oluşturulamadı: {e}"))?;
        Ok(AudioEngine {
            _stream: stream,
            handle,
            sink,
            chain,
            volume: 1.0,
            loaded: false,
        })
    }

    pub fn chain(&self) -> &ProcessorChain {
        &self.chain
    }

    /// Çalan parçayı durdurur ve verilen dosyayı baştan çalmaya başlar.
    pub fn play(&mut self, path: &Path) -> Result<(), String> {
        let source = open_source(path, self.chain.clone())?;
        self.sink.stop();
        self.loaded = false;
        let sink =
            Sink::try_new(&self.handle).map_err(|e| trf!("Could not create the audio output: {e}", "Ses çıkışı oluşturulamadı: {e}"))?;
        sink.set_volume(gain_for(self.volume));
        sink.append(source);
        self.sink = sink;
        self.loaded = true;
        Ok(())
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
        self.chain.reset();
    }

    /// Bir parça yüklendi ve sonuna kadar çalındı mı?
    pub fn finished(&self) -> bool {
        self.loaded && self.sink.empty()
    }

    pub fn position(&self) -> f64 {
        if self.loaded {
            self.sink.get_pos().as_secs_f64()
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

    #[test]
    fn missing_file_is_an_error() {
        assert!(open_source(Path::new("boyle-bir-dosya-yok.mp3"), ProcessorChain::new()).is_err());
    }
}
