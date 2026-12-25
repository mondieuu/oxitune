//! Küçük albüm kapakları için arka planda çözen doku önbelleği. Kütüphane
//! ızgarası ve çalma listesi başlıkları yüzlerce kapak gösterebilir; çözme
//! arayüz iş parçacığını bloklamasın diye tek bir işçi iş parçacığında yapılır.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui::{self, Color32, TextureHandle, TextureId, Vec2};

use crate::enrich;

/// Kapak dokusunun uzun kenarı (piksel).
const THUMB: u32 = 360;
/// Bu kadar doku aşılırsa en uzun süredir kullanılmayanlar bırakılır.
const MAX_TEXTURES: usize = 300;
const KEEP_TEXTURES: usize = 220;
/// Küçük gösterilen kapaklar kırçıllı görünmesin diye ara boylar da üretilir.
pub const SMOOTH: egui::TextureOptions =
    egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
/// Kare başına en fazla bu kadar doku oluşturulur (takılmayı önler).
const UPLOADS_PER_FRAME: usize = 6;

#[derive(Clone, Copy)]
pub struct CoverRef {
    pub id: TextureId,
    pub size: Vec2,
    pub accent: Option<Color32>,
}

enum State {
    Loading,
    Missing,
    Ready(TextureHandle, Option<Color32>),
}

struct Entry {
    state: State,
    used: u64,
}

struct Loaded {
    key: PathBuf,
    image: Option<(egui::ColorImage, Option<Color32>)>,
}

pub struct CoverCache {
    requests: Sender<PathBuf>,
    results: Receiver<Loaded>,
    entries: HashMap<PathBuf, Entry>,
    tick: u64,
}

impl CoverCache {
    pub fn new(ctx: egui::Context, data_dir: PathBuf) -> Self {
        let (requests, request_rx) = mpsc::channel::<PathBuf>();
        let (result_tx, results) = mpsc::channel::<Loaded>();
        std::thread::spawn(move || {
            for key in request_rx {
                let image = enrich::load_or_fetch_cover(&data_dir, &key).and_then(|bytes| decode(&bytes));
                if result_tx.send(Loaded { key, image }).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        CoverCache { requests, results, entries: HashMap::new(), tick: 0 }
    }

    /// Her karenin başında çağrılır: biten çözmeleri dokuya çevirir.
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        self.tick += 1;
        for _ in 0..UPLOADS_PER_FRAME {
            let Ok(loaded) = self.results.try_recv() else { break };
            let state = match loaded.image {
                Some((image, accent)) => {
                    let name = format!("cover:{}", loaded.key.display());
                    State::Ready(ctx.load_texture(name, image, SMOOTH), accent)
                }
                None => State::Missing,
            };
            self.entries.insert(loaded.key, Entry { state, used: self.tick });
        }
        if self.entries.len() > MAX_TEXTURES {
            let mut by_age: Vec<(u64, PathBuf)> =
                self.entries.iter().map(|(k, e)| (e.used, k.clone())).collect();
            by_age.sort();
            for (_, key) in by_age.into_iter().take(self.entries.len() - KEEP_TEXTURES) {
                self.entries.remove(&key);
            }
        }
        // Sırada bekleyen çözme varken kalan kareler de çizilsin.
        if self.entries.values().any(|e| matches!(e.state, State::Loading)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }

    /// Kapak hazırsa döndürür; ilk istekte arka planda yüklemeyi başlatır.
    pub fn get(&mut self, key: &Path) -> Option<CoverRef> {
        let tick = self.tick;
        if let Some(entry) = self.entries.get_mut(key) {
            entry.used = tick;
            return match &entry.state {
                State::Ready(texture, accent) => {
                    Some(CoverRef { id: texture.id(), size: texture.size_vec2(), accent: *accent })
                }
                _ => None,
            };
        }
        self.entries.insert(key.to_path_buf(), Entry { state: State::Loading, used: tick });
        let _ = self.requests.send(key.to_path_buf());
        None
    }

    /// "Yok" kayıtlarını atar; sunucuya bağlanınca kapaklar yeniden denenir.
    pub fn forget_missing(&mut self) {
        self.entries.retain(|_, e| !matches!(e.state, State::Missing));
    }

    /// Yeni kapak indirildiğinde eski ("yok") kaydı atar; yeniden yüklenir.
    pub fn invalidate(&mut self, key: &Path) {
        self.entries.remove(key);
    }
}

fn decode(bytes: &[u8]) -> Option<(egui::ColorImage, Option<Color32>)> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let rgba = decoded.thumbnail(THUMB, THUMB).to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let accent = dominant_color(&rgba);
    Some((egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), accent))
}

/// Resmin baskın (canlı) rengi: doygun ve parlak pikseller daha çok sayılır,
/// böylece gri/siyah zeminli bir kapakta da öne çıkan renk bulunur.
pub fn dominant_color(img: &image::RgbaImage) -> Option<Color32> {
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    let small = image::imageops::thumbnail(img, 24, 24);
    let (mut r, mut g, mut b, mut total) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for px in small.pixels() {
        if px[3] < 128 {
            continue;
        }
        let (rf, gf, bf) = (px[0] as f64 / 255.0, px[1] as f64 / 255.0, px[2] as f64 / 255.0);
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
        // Canlı VE parlak pikseller öne çıkar: koyu ama doygun bir zemin (lacivert gibi)
        // parlak bir nesnenin (turuncu güneş gibi) rengini bastırıp donuk bir karışım üretmesin.
        let weight = 0.03 + saturation * saturation * max * max;
        r += rf * weight;
        g += gf * weight;
        b += bf * weight;
        total += weight;
    }
    (total > 0.0).then(|| {
        Color32::from_rgb((r / total * 255.0) as u8, (g / total * 255.0) as u8, (b / total * 255.0) as u8)
    })
}

/// Kapağın birbirinden farklı üç rengi, en çok yer kaplayandan başlayarak.
/// Çok koyu renkler zeminde seçilsin diye biraz açılır.
pub fn three_colors(img: &image::RgbaImage) -> Option<[Color32; 3]> {
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    let small = image::imageops::thumbnail(img, 28, 28);
    let pixels: Vec<[f32; 3]> = small.pixels().filter(|p| p[3] >= 128).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    let distance = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
    // Başlangıç merkezleri birbirinden uzak seçilir; sonuç her çalıştırmada aynıdır.
    let mut centers = vec![*pixels.first()?];
    while centers.len() < 3 {
        let nearest = |p: &[f32; 3]| centers.iter().map(|c| distance(p, c)).fold(f32::MAX, f32::min);
        let far = pixels.iter().max_by(|a, b| nearest(a).total_cmp(&nearest(b)))?;
        centers.push(*far);
    }
    let mut counts = [0usize; 3];
    for _ in 0..8 {
        let mut sums = [[0.0f32; 3]; 3];
        counts = [0; 3];
        for p in &pixels {
            let best = (0..3).min_by(|a, b| distance(p, &centers[*a]).total_cmp(&distance(p, &centers[*b])))?;
            (0..3).for_each(|i| sums[best][i] += p[i]);
            counts[best] += 1;
        }
        for k in 0..3 {
            if counts[k] > 0 {
                centers[k] = sums[k].map(|v| v / counts[k] as f32);
            }
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by_key(|k| std::cmp::Reverse(counts[*k]));
    Some(order.map(|k| {
        let [r, g, b] = centers[k].map(|v| v as u8);
        let color = Color32::from_rgb(r, g, b);
        let light = crate::theme::luma(color);
        if light < 0.16 {
            crate::theme::mix(color, Color32::WHITE, 0.16 - light)
        } else {
            color
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(color: [u8; 4], w: u32, h: u32) -> image::RgbaImage {
        image::RgbaImage::from_pixel(w, h, image::Rgba(color))
    }

    #[test]
    fn solid_colours_are_returned_as_they_are() {
        let red = dominant_color(&solid([200, 20, 20, 255], 40, 40)).unwrap();
        assert!(red.r() > 190 && red.g() < 40 && red.b() < 40, "{red:?}");
        let grey = dominant_color(&solid([120, 120, 120, 255], 40, 40)).unwrap();
        assert!((grey.r() as i32 - 120).abs() <= 1 && grey.r() == grey.g() && grey.g() == grey.b());
    }

    #[test]
    fn vivid_pixels_win_over_a_grey_background() {
        let mut img = solid([100, 100, 100, 255], 48, 48);
        for y in 0..48 {
            for x in 0..16 {
                img.put_pixel(x, y, image::Rgba([20, 60, 230, 255]));
            }
        }
        let c = dominant_color(&img).unwrap();
        assert!(c.b() > c.r() + 40, "mavi öne çıkmalı: {c:?}");
    }

    #[test]
    fn the_three_main_colours_are_found() {
        let mut img = solid([220, 30, 30, 255], 60, 60);
        for y in 0..60 {
            for x in 0..60 {
                if y >= 48 {
                    img.put_pixel(x, y, image::Rgba([30, 200, 40, 255]));
                } else if x >= 40 {
                    img.put_pixel(x, y, image::Rgba([40, 60, 230, 255]));
                }
            }
        }
        let [a, b, c] = three_colors(&img).unwrap();
        assert!(a.r() > 180 && a.g() < 70, "{a:?}");
        assert!(b.b() > 180 && b.r() < 90, "{b:?}");
        assert!(c.g() > 160 && c.r() < 80, "{c:?}");
        assert_eq!(three_colors(&solid([0; 4], 8, 8)), None);
        assert!(three_colors(&solid([0, 0, 0, 255], 8, 8)).is_some());
    }

    #[test]
    fn transparent_or_empty_images_have_no_colour() {
        assert_eq!(dominant_color(&solid([255, 0, 0, 0], 10, 10)), None);
        assert_eq!(dominant_color(&image::RgbaImage::new(0, 0)), None);
    }
}
