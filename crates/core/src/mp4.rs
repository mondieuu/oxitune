//! MP4 / M4A dosyalarının çözücüsü.
//!
//! rodio 0.20 bu biçimde dosyanın boyutunu symphonia'ya bildirmez; symphonia
//! hata döndürür ve rodio bunu `unreachable!` sayıp programı çökertir. Bu yüzden
//! MP4 kapları rodio'yu atlayıp doğrudan symphonia ile açılır.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use rodio::source::SeekError;
use rodio::Source;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

/// Dosya bir MP4 kabı mı? Uzantıya değil içeriğe bakılır.
pub fn is_mp4(path: &Path) -> bool {
    let mut head = [0u8; 8];
    File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head[4..] == b"ftyp"
}

pub struct Mp4Source {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track: u32,
    buffer: Vec<f32>,
    pos: usize,
    channels: u16,
    sample_rate: u32,
    duration: Option<Duration>,
}

impl Mp4Source {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        // `File`, boyutunu bildirir ve sarılabilir; rodio'nun sarmalayıcısında eksik olan budur.
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        hint.with_extension("m4a");
        let probed = symphonia::default::get_probe()
            .format(&hint, stream, &Default::default(), &Default::default())
            .map_err(|e| e.to_string())?;
        let format = probed.format;
        // Kapak resmi gibi ses olmayan izler atlanır.
        let audio = |t: &&symphonia::core::formats::Track| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some();
        let track = format.tracks().iter().find(audio).ok_or("no audio track")?;
        let params = track.codec_params.clone();
        let decoder =
            symphonia::default::get_codecs().make(&params, &DecoderOptions::default()).map_err(|e| e.to_string())?;
        let duration = params.time_base.zip(params.n_frames).map(|(base, frames)| {
            let time = base.calc_time(frames);
            Duration::from_secs_f64(time.seconds as f64 + time.frac)
        });
        let mut source = Mp4Source { track: track.id, format, decoder, buffer: Vec::new(), pos: 0, channels: 0, sample_rate: 0, duration };
        // Kanal sayısı ve örnekleme hızı ancak ilk paket çözülünce kesinleşir.
        if !source.refill() {
            return Err("no audio data".into());
        }
        Ok(source)
    }

    /// Sıradaki paketi çözer; dosya bittiyse `false`.
    fn refill(&mut self) -> bool {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) if packet.track_id() == self.track => packet,
                Ok(_) => continue,
                Err(_) => return false,
            };
            match self.decoder.decode(&packet) {
                Ok(audio) => {
                    let spec = *audio.spec();
                    let mut samples = SampleBuffer::<f32>::new(audio.capacity() as u64, spec);
                    samples.copy_interleaved_ref(audio);
                    if samples.samples().is_empty() {
                        continue;
                    }
                    self.channels = spec.channels.count() as u16;
                    self.sample_rate = spec.rate;
                    self.buffer.clear();
                    self.buffer.extend_from_slice(samples.samples());
                    self.pos = 0;
                    return true;
                }
                // Bozuk tek bir paket parçayı bitirmesin.
                Err(Error::DecodeError(_)) => continue,
                Err(_) => return false,
            }
        }
    }
}

impl Iterator for Mp4Source {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.pos >= self.buffer.len() && !self.refill() {
            return None;
        }
        let sample = self.buffer[self.pos];
        self.pos += 1;
        Some(sample)
    }
}

impl Source for Mp4Source {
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
        self.duration
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        // Sondan öteye sarmak hata değil, parçanın sonudur.
        let pos = self.duration.map_or(pos, |end| pos.min(end.saturating_sub(Duration::from_millis(50))));
        let to = SeekTo::Time { time: Time::from(pos.as_secs_f64()), track_id: Some(self.track) };
        let failed = |e: Error| SeekError::Other(Box::new(e));
        let seeked = self.format.seek(SeekMode::Accurate, to).map_err(failed)?;
        self.decoder.reset();
        self.buffer.clear();
        self.pos = 0;
        // Paketin başı ile istenen an arasındaki örnekler atlanır.
        let skip = seeked.required_ts.saturating_sub(seeked.actual_ts) as usize * self.channels as usize;
        for _ in 0..skip {
            if self.next().is_none() {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{audio_fingerprint, open_source};
    use crate::plugin::ProcessorChain;

    /// 3 saniyelik, 22050 Hz, mono, 440 Hz sinüs (AAC).
    const SINE: &[u8] = include_bytes!("../testdata/sine.m4a");

    #[test]
    fn m4a_files_play_and_seek() {
        // Uzantısı yanlış olsa da içeriğinden tanınır.
        for name in ["a.m4a", "b.mp3"] {
            let path = std::env::temp_dir().join(format!("oxitune-mp4-{}-{name}", std::process::id()));
            std::fs::write(&path, SINE).unwrap();
            let mut source = open_source(&path, ProcessorChain::new()).expect("m4a açılmalı");
            assert_eq!((source.channels(), source.sample_rate()), (1, 22050));
            let samples: Vec<f32> = source.by_ref().collect();
            let mut again = open_source(&path, ProcessorChain::new()).unwrap();
            let seeked = again.try_seek(Duration::from_secs(2));
            let rest = again.count();
            let mut end = open_source(&path, ProcessorChain::new()).unwrap();
            let past_end = end.try_seek(Duration::from_secs(60));
            let print = audio_fingerprint(&path);
            std::fs::remove_file(&path).ok();

            let secs = samples.len() as f64 / 22050.0;
            assert!((secs - 3.0).abs() < 0.15, "{secs} sn");
            let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!((0.05..=1.0).contains(&peak), "tepe {peak}");
            seeked.unwrap();
            assert!((rest as f64 / 22050.0 - 1.0).abs() < 0.15, "kalan {rest}");
            past_end.unwrap();
            assert_eq!(print.map(|p| p.0), Some(samples.len() as u64));
        }
    }

    #[test]
    fn broken_mp4_files_are_errors() {
        let path = std::env::temp_dir().join(format!("oxitune-mp4-bozuk-{}.m4a", std::process::id()));
        std::fs::write(&path, &SINE[..200]).unwrap();
        let broken = open_source(&path, ProcessorChain::new()).is_err();
        std::fs::remove_file(&path).ok();
        assert!(broken);
    }
}
