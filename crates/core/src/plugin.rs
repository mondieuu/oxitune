//! Eklenti arayüzü.
//!
//! Ses eklentileri [`AudioProcessor`] uygular ve bir [`ProcessorChain`]'e
//! eklenir. Motor, çözülen sesi çıkış aygıtına göndermeden önce blok blok bu
//! zincirden geçirir; böylece bir eklenti sesi değiştirebilir (ekolayzır) ya da
//! yalnızca dinleyebilir (görselleştirici).

use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginInfo {
    pub name: &'static str,
    pub description: &'static str,
    pub version: &'static str,
}

pub trait AudioProcessor: Send {
    fn info(&self) -> PluginInfo;

    /// `buf` kanallar arası sıralı (interleaved) örnekler içerir; uzunluğu
    /// `channels`'ın katıdır. Eklenti örnekleri yerinde değiştirebilir.
    fn process(&mut self, buf: &mut [f32], channels: u16, sample_rate: u32);

    /// Akış kesintiye uğradığında (yeni parça, sarma) çağrılır; filtre
    /// geçmişi gibi iç durumlar burada sıfırlanır.
    fn reset(&mut self) {}
}

pub type SharedProcessor = Arc<Mutex<dyn AudioProcessor>>;

/// Zehirlenmiş kilidi de açar: bir eklentideki panik sesi kalıcı olarak
/// susturmamalı.
pub fn lock<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sırayla çalıştırılan ses eklentileri. Klonlar aynı zinciri paylaşır.
#[derive(Clone, Default)]
pub struct ProcessorChain {
    processors: Arc<Mutex<Vec<SharedProcessor>>>,
}

impl ProcessorChain {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&self, processor: SharedProcessor) {
        lock(&self.processors).push(processor);
    }

    pub fn infos(&self) -> Vec<PluginInfo> {
        lock(&self.processors).iter().map(|p| lock(p).info()).collect()
    }

    pub fn process(&self, buf: &mut [f32], channels: u16, sample_rate: u32) {
        for p in lock(&self.processors).iter() {
            lock(p).process(buf, channels, sample_rate);
        }
    }

    pub fn reset(&self) {
        for p in lock(&self.processors).iter() {
            lock(p).reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Gain(f32);
    impl AudioProcessor for Gain {
        fn info(&self) -> PluginInfo {
            PluginInfo { name: "gain", description: "", version: "1" }
        }
        fn process(&mut self, buf: &mut [f32], _: u16, _: u32) {
            buf.iter_mut().for_each(|s| *s *= self.0);
        }
    }

    #[test]
    fn chain_runs_processors_in_order() {
        let chain = ProcessorChain::new();
        chain.add(Arc::new(Mutex::new(Gain(2.0))));
        chain.add(Arc::new(Mutex::new(Gain(3.0))));
        let mut buf = [1.0, -0.5];
        chain.clone().process(&mut buf, 2, 44100);
        assert_eq!(buf, [6.0, -3.0]);
        assert_eq!(chain.infos().len(), 2);
    }
}
