//! Görselleştirici eklentisi: çalan sesi dinler, istenildiğinde spektrum
//! çubuklarını ya da dalga formunu hesaplar. Sesi değiştirmez.

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use std::collections::VecDeque;
use std::sync::Arc;

use oxitune_core::{AudioProcessor, PluginInfo};
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

pub const FFT_SIZE: usize = 2048;
const MIN_FREQ: f32 = 40.0;
const MAX_FREQ: f32 = 16000.0;
/// Çubuğun en altına karşılık gelen seviye.
const FLOOR_DB: f32 = -70.0;

pub struct SpectrumAnalyzer {
    /// Mono'ya indirilmiş son `FFT_SIZE` örnek.
    history: VecDeque<f32>,
    sample_rate: u32,
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    scratch: Vec<Complex32>,
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let window = (0..FFT_SIZE)
            .map(|i| {
                let x = i as f32 / (FFT_SIZE - 1) as f32;
                0.5 - 0.5 * (std::f32::consts::TAU * x).cos()
            })
            .collect();
        SpectrumAnalyzer {
            history: VecDeque::with_capacity(FFT_SIZE),
            sample_rate: 44100,
            fft: FftPlanner::new().plan_fft_forward(FFT_SIZE),
            window,
            scratch: vec![Complex32::default(); FFT_SIZE],
        }
    }

    /// Logaritmik aralıklı `count` bandın alt/üst frekans sınırları (Hz).
    pub fn band_edges(count: usize) -> Vec<(f32, f32)> {
        let ratio = (MAX_FREQ / MIN_FREQ).powf(1.0 / count.max(1) as f32);
        (0..count)
            .map(|i| (MIN_FREQ * ratio.powi(i as i32), MIN_FREQ * ratio.powi(i as i32 + 1)))
            .collect()
    }

    /// Her bant için 0.0 (sessiz) – 1.0 (tam seviye) arası değer.
    pub fn bands(&mut self, count: usize) -> Vec<f32> {
        if self.history.len() < FFT_SIZE {
            return vec![0.0; count];
        }
        for (i, (slot, sample)) in self.scratch.iter_mut().zip(self.history.iter()).enumerate() {
            *slot = Complex32::new(sample * self.window[i], 0.0);
        }
        self.fft.process(&mut self.scratch);

        let bin_hz = self.sample_rate as f32 / FFT_SIZE as f32;
        let last_bin = FFT_SIZE / 2 - 1;
        // Hann pencereli tam genlikli sinüsün tepe büyüklüğü N/4'tür.
        let full_scale = FFT_SIZE as f32 / 4.0;

        Self::band_edges(count)
            .into_iter()
            .map(|(lo, hi)| {
                let first = ((lo / bin_hz).round() as usize).clamp(1, last_bin);
                let last = ((hi / bin_hz).round() as usize).clamp(first, last_bin);
                let peak = self.scratch[first..=last]
                    .iter()
                    .map(|c| c.norm())
                    .fold(0.0f32, f32::max);
                let db = 20.0 * (peak / full_scale).max(1e-9).log10();
                ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0)
            })
            .collect()
    }

    /// Osiloskop görünümü için son örneklerden `points` nokta (-1.0..1.0).
    pub fn waveform(&self, points: usize) -> Vec<f32> {
        if self.history.is_empty() || points == 0 {
            return vec![0.0; points];
        }
        let len = self.history.len();
        (0..points).map(|i| self.history[i * len / points]).collect()
    }
}

impl AudioProcessor for SpectrumAnalyzer {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: tr("Visualizer", "Görselleştirici"),
            description: tr("Spectrum and waveform visualizer", "Spektrum ve dalga formu görselleştirici"),
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn process(&mut self, buf: &mut [f32], channels: u16, sample_rate: u32) {
        self.sample_rate = sample_rate;
        let channels = channels.max(1) as usize;
        for frame in buf.chunks(channels) {
            if self.history.len() == FFT_SIZE {
                self.history.pop_front();
            }
            self.history.push_back(frame.iter().sum::<f32>() / frame.len() as f32);
        }
    }

    fn reset(&mut self) {
        self.history.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_sine(an: &mut SpectrumAnalyzer, freq: f32, amp: f32, rate: u32) {
        let mut buf: Vec<f32> = (0..FFT_SIZE * 2)
            .map(|i| (i as f32 * freq * std::f32::consts::TAU / rate as f32).sin() * amp)
            .flat_map(|s| [s, s])
            .collect();
        let before = buf.clone();
        an.process(&mut buf, 2, rate);
        assert_eq!(buf, before, "görselleştirici sesi değiştirmemeli");
    }

    #[test]
    fn silent_until_enough_samples() {
        let mut an = SpectrumAnalyzer::new();
        assert_eq!(an.bands(8), vec![0.0; 8]);
        assert_eq!(an.waveform(4), vec![0.0; 4]);
    }

    #[test]
    fn peak_lands_in_the_band_containing_the_tone() {
        for freq in [100.0f32, 1000.0, 5000.0] {
            let mut an = SpectrumAnalyzer::new();
            feed_sine(&mut an, freq, 1.0, 44100);
            let bands = an.bands(24);
            let loudest = bands
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i)
                .unwrap();
            let (lo, hi) = SpectrumAnalyzer::band_edges(24)[loudest];
            // Komşu banda taşma payı: bir FFT kutusu.
            let slack = 44100.0 / FFT_SIZE as f32;
            assert!(lo - slack <= freq && freq <= hi + slack, "{freq} Hz → {lo}..{hi}");
            assert!(bands[loudest] > 0.95, "tam genlik ≈ 1.0, bulunan {}", bands[loudest]);
        }
    }

    #[test]
    fn level_follows_amplitude() {
        let mut an = SpectrumAnalyzer::new();
        feed_sine(&mut an, 1000.0, 0.1, 48000); // -20 dB
        let peak = an.bands(24).into_iter().fold(0.0f32, f32::max);
        let expected = (-20.0 - FLOOR_DB) / -FLOOR_DB;
        assert!((peak - expected).abs() < 0.03, "{peak} ≠ {expected}");

        an.reset();
        assert_eq!(an.bands(4), vec![0.0; 4]);
    }

    #[test]
    fn band_edges_cover_the_range() {
        let edges = SpectrumAnalyzer::band_edges(10);
        assert!((edges[0].0 - 40.0).abs() < 0.01);
        assert!((edges[9].1 - 16000.0).abs() < 1.0);
        assert!(edges.windows(2).all(|w| (w[0].1 - w[1].0).abs() < 0.01));
    }
}
