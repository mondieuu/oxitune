//! 10 bantlı grafik ekolayzır: her bant bir "peaking" biquad süzgecidir
//! (RBJ Audio EQ Cookbook katsayıları).

#[allow(unused_imports)]
use oxitune_core::{tr, trf};
use oxitune_core::{AudioProcessor, PluginInfo};
use serde::{Deserialize, Serialize};

pub const BAND_COUNT: usize = 10;
pub const BAND_FREQUENCIES: [f32; BAND_COUNT] =
    [31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const MAX_GAIN_DB: f32 = 12.0;
/// Bir oktav aralıklı bantlar için bant genişliği.
const Q: f32 = 1.41;

pub const PRESETS: [(&str, [f32; BAND_COUNT]); 6] = [
    ("Flat", [0.0; BAND_COUNT]),
    ("Rock", [5.0, 4.0, 3.0, 1.0, -1.0, -1.0, 1.0, 3.0, 4.0, 5.0]),
    ("Pop", [-1.0, 1.0, 3.0, 4.0, 3.0, 1.0, 0.0, -1.0, -1.0, -1.0]),
    ("Jazz", [3.0, 2.0, 1.0, 2.0, -1.0, -1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Classical", [4.0, 3.0, 2.0, 1.0, -1.0, -1.0, 0.0, 2.0, 3.0, 4.0]),
    ("Bass boost", [7.0, 6.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];

/// Ön ayar anahtarının (`PRESETS`) geçerli dildeki görünen adı.
pub fn preset_label(key: &str) -> &'static str {
    match key {
        "Flat" => oxitune_core::tr("Flat", "Düz"),
        "Rock" => "Rock",
        "Pop" => "Pop",
        "Jazz" => oxitune_core::tr("Jazz", "Caz"),
        "Classical" => oxitune_core::tr("Classical", "Klasik"),
        "Bass boost" => oxitune_core::tr("Bass boost", "Bas güçlendirme"),
        _ => "",
    }
}

/// Kullanıcının ayarladığı, diske kaydedilen değerler.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EqSettings {
    pub enabled: bool,
    pub preamp_db: f32,
    pub gains_db: [f32; BAND_COUNT],
}

impl Default for EqSettings {
    fn default() -> Self {
        EqSettings {
            enabled: false,
            preamp_db: 0.0,
            gains_db: [0.0; BAND_COUNT],
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Coefficients {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl Coefficients {
    fn peaking(freq: f32, gain_db: f32, sample_rate: f32) -> Self {
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = std::f32::consts::TAU * freq / sample_rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * Q);
        let a0 = 1.0 + alpha / a;
        Coefficients {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos) / a0,
            a2: (1.0 - alpha / a) / a0,
        }
    }
}

/// Bir kanalın bir banttaki süzgeç geçmişi (transposed direct form II).
#[derive(Debug, Clone, Copy, Default)]
struct State {
    z1: f32,
    z2: f32,
}

pub struct Equalizer {
    settings: EqSettings,
    /// Etkin bantların katsayıları (kazancı 0 olan ve Nyquist üstündekiler atlanır).
    active: Vec<(usize, Coefficients)>,
    /// `states[kanal][bant]`
    states: Vec<[State; BAND_COUNT]>,
    sample_rate: u32,
    dirty: bool,
}

impl Default for Equalizer {
    fn default() -> Self {
        Self::new(EqSettings::default())
    }
}

impl Equalizer {
    pub fn new(settings: EqSettings) -> Self {
        Equalizer {
            settings,
            active: Vec::new(),
            states: Vec::new(),
            sample_rate: 0,
            dirty: true,
        }
    }

    pub fn settings(&self) -> EqSettings {
        self.settings
    }

    pub fn set_settings(&mut self, mut settings: EqSettings) {
        settings.preamp_db = settings.preamp_db.clamp(-MAX_GAIN_DB, MAX_GAIN_DB);
        for g in &mut settings.gains_db {
            *g = g.clamp(-MAX_GAIN_DB, MAX_GAIN_DB);
        }
        if settings != self.settings {
            self.settings = settings;
            self.dirty = true;
        }
    }

    fn update_coefficients(&mut self, sample_rate: u32) {
        self.sample_rate = sample_rate;
        self.dirty = false;
        let nyquist = sample_rate as f32 / 2.0;
        self.active = BAND_FREQUENCIES
            .iter()
            .zip(self.settings.gains_db)
            .enumerate()
            .filter(|(_, (freq, gain))| gain.abs() > 0.01 && **freq < nyquist * 0.95)
            .map(|(i, (freq, gain))| (i, Coefficients::peaking(*freq, gain, sample_rate as f32)))
            .collect();
    }
}

impl AudioProcessor for Equalizer {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: tr("Equalizer", "Ekolayzır"),
            description: tr("10-band graphic equalizer", "10 bantlı grafik ekolayzır"),
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn process(&mut self, buf: &mut [f32], channels: u16, sample_rate: u32) {
        if !self.settings.enabled || sample_rate == 0 {
            return;
        }
        if self.dirty || self.sample_rate != sample_rate {
            self.update_coefficients(sample_rate);
        }
        let channels = channels.max(1) as usize;
        if self.states.len() != channels {
            self.states = vec![[State::default(); BAND_COUNT]; channels];
        }
        let preamp = 10f32.powf(self.settings.preamp_db / 20.0);

        for frame in buf.chunks_mut(channels) {
            for (sample, states) in frame.iter_mut().zip(self.states.iter_mut()) {
                let mut x = *sample * preamp;
                for (band, c) in &self.active {
                    let st = &mut states[*band];
                    let y = c.b0 * x + st.z1;
                    st.z1 = c.b1 * x - c.a1 * y + st.z2;
                    st.z2 = c.b2 * x - c.a2 * y;
                    x = y;
                }
                *sample = x.clamp(-1.0, 1.0);
            }
        }
    }

    fn reset(&mut self) {
        self.states.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, rate: u32, len: usize, amp: f32) -> Vec<f32> {
        (0..len)
            .map(|i| (i as f32 * freq * std::f32::consts::TAU / rate as f32).sin() * amp)
            .collect()
    }

    fn rms(buf: &[f32]) -> f32 {
        (buf.iter().map(|s| s * s).sum::<f32>() / buf.len() as f32).sqrt()
    }

    /// Geçici durumu atlayıp kazancı dB olarak ölçer.
    fn measured_gain_db(eq: &mut Equalizer, freq: f32) -> f32 {
        let input = sine(freq, 44100, 44100, 0.1);
        let mut out = input.clone();
        eq.reset();
        eq.process(&mut out, 1, 44100);
        20.0 * (rms(&out[22050..]) / rms(&input[22050..])).log10()
    }

    #[test]
    fn disabled_or_flat_is_passthrough() {
        let input = sine(1000.0, 44100, 4096, 0.5);

        let mut eq = Equalizer::default();
        let mut out = input.clone();
        eq.process(&mut out, 1, 44100);
        assert_eq!(out, input);

        eq.set_settings(EqSettings { enabled: true, ..Default::default() });
        eq.process(&mut out, 1, 44100);
        assert_eq!(out, input);
    }

    #[test]
    fn band_gain_is_applied_at_its_centre_only() {
        let mut settings = EqSettings { enabled: true, ..Default::default() };
        settings.gains_db[5] = 6.0; // 1 kHz
        let mut eq = Equalizer::new(settings);

        let at_centre = measured_gain_db(&mut eq, 1000.0);
        assert!((at_centre - 6.0).abs() < 0.2, "1 kHz: {at_centre} dB");
        let far_below = measured_gain_db(&mut eq, 60.0);
        assert!(far_below.abs() < 0.3, "60 Hz: {far_below} dB");
        let far_above = measured_gain_db(&mut eq, 12000.0);
        assert!(far_above.abs() < 0.3, "12 kHz: {far_above} dB");

        settings.gains_db[5] = -9.0;
        eq.set_settings(settings);
        let cut = measured_gain_db(&mut eq, 1000.0);
        assert!((cut + 9.0).abs() < 0.2, "kesme: {cut} dB");
    }

    #[test]
    fn preamp_and_clamping() {
        let mut eq = Equalizer::default();
        eq.set_settings(EqSettings { enabled: true, preamp_db: 99.0, gains_db: [-50.0; BAND_COUNT] });
        assert_eq!(eq.settings().preamp_db, MAX_GAIN_DB);
        assert_eq!(eq.settings().gains_db[0], -MAX_GAIN_DB);

        eq.set_settings(EqSettings { enabled: true, preamp_db: -6.0, ..Default::default() });
        let g = measured_gain_db(&mut eq, 440.0);
        assert!((g + 6.0).abs() < 0.05, "ön kazanç: {g} dB");
    }

    #[test]
    fn stereo_channels_are_filtered_independently() {
        let mut settings = EqSettings { enabled: true, ..Default::default() };
        settings.gains_db[5] = 12.0;
        let mut eq = Equalizer::new(settings);
        // Sol kanalda 1 kHz, sağ kanalda sessizlik.
        let mut buf: Vec<f32> = sine(1000.0, 44100, 8192, 0.1).into_iter().flat_map(|s| [s, 0.0]).collect();
        eq.process(&mut buf, 2, 44100);
        assert!(buf.iter().skip(1).step_by(2).all(|s| *s == 0.0));
        assert!(buf.iter().step_by(2).any(|s| s.abs() > 0.2));
    }

    #[test]
    fn bands_above_nyquist_are_skipped() {
        let mut eq = Equalizer::new(EqSettings { enabled: true, preamp_db: 0.0, gains_db: [12.0; BAND_COUNT] });
        let mut buf = sine(100.0, 8000, 2048, 0.01);
        eq.process(&mut buf, 1, 8000);
        assert!(buf.iter().all(|s| s.is_finite()));
        // 8 kHz'te Nyquist 4 kHz: 4, 8 ve 16 kHz bantları devre dışı.
        assert_eq!(eq.active.len(), 7);
    }
}
