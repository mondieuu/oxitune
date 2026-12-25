//! Telefon uygulamasının görsel öğeleri: renkler, yazı, simgeler, kapaklar ve
//! düğmeler. Ölçüler telefondakiyle aynıdır (1 dp = 1 egui noktası).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{
    self, epaint::Shadow, pos2, text::LayoutJob, text::TextFormat, text::TextWrapping, vec2, Align, Align2, Color32,
    ColorImage, CursorIcon, FontFamily, FontId, Galley, Id, Pos2, Rect, Response, Rounding, Sense, TextureHandle,
    TextureOptions, Ui,
};

use crate::covers::CoverCache;

/// Saydam renk. Telefondaki gibi görünen değer üzerinden karışır; egui'nin hazır
/// dönüşümü koyu zeminde belirgin biçimde daha açık griler verir.
pub fn alpha(c: Color32, a: u8) -> Color32 {
    let mix = |v: u8| (v as u32 * a as u32 / 255) as u8;
    Color32::from_rgba_premultiplied(mix(c.r()), mix(c.g()), mix(c.b()), a)
}

pub const ACCENT: Color32 = Color32::from_rgb(0xFA, 0x2D, 0x48);

thread_local! {
    static ACCENT_NOW: Cell<Color32> = const { Cell::new(ACCENT) };
    /// Cam görünümü mü çiziliyor? Ortak öğeler ölçülerini buna göre seçer.
    static GLASS: Cell<bool> = const { Cell::new(false) };
    /// Telefon ölçülerindeki yazıların masaüstünde küçültülme oranı.
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    /// Sayfanın üstünde yüzen çubuğa bırakılan boşluk.
    static TOP_INSET: Cell<f32> = const { Cell::new(0.0) };
}

/// Geçerli vurgu rengi; cam görünümünde kapaktan gelebilir.
pub fn accent() -> Color32 {
    ACCENT_NOW.get()
}

pub fn set_accent(color: Color32) {
    ACCENT_NOW.set(color);
}

pub fn glass() -> bool {
    GLASS.get()
}

pub fn set_glass(on: bool) {
    GLASS.set(on);
}

pub fn top_inset() -> f32 {
    TOP_INSET.get()
}

/// Telefon için yazılmış bir sayfayı masaüstü ölçülerinde çizer.
pub fn desktop_page<R>(inset: f32, draw: impl FnOnce() -> R) -> R {
    TOP_INSET.set(inset);
    SCALE.set(0.86);
    let result = draw();
    SCALE.set(1.0);
    TOP_INSET.set(0.0);
    result
}
pub const BG: Color32 = Color32::BLACK;
pub const ELEVATED: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1E);
pub const ELEVATED2: Color32 = Color32::from_rgb(0x2C, 0x2C, 0x2E);
pub const TAB: Color32 = Color32::from_rgb(0x63, 0x63, 0x66);
pub const WHITE: Color32 = Color32::WHITE;
// Simge zeminlerindeki iOS sistem renkleri (koyu görünüm).
pub const RED: Color32 = Color32::from_rgb(0xFF, 0x45, 0x3A);
pub const ORANGE: Color32 = Color32::from_rgb(0xFF, 0x9F, 0x0A);
pub const GREEN: Color32 = Color32::from_rgb(0x30, 0xD1, 0x58);
pub const TEAL: Color32 = Color32::from_rgb(0x40, 0xC8, 0xE0);
pub const BLUE: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);
pub const INDIGO: Color32 = Color32::from_rgb(0x5E, 0x5C, 0xE6);
pub const PURPLE: Color32 = Color32::from_rgb(0xBF, 0x5A, 0xF2);
pub const GREY: Color32 = Color32::from_rgb(0x8E, 0x8E, 0x93);

/// Grup ve kart zemini; cam görünümünde arkadaki renk hafifçe geçer.
pub fn elevated() -> Color32 {
    if glass() {
        alpha(WHITE, 17)
    } else {
        ELEVATED
    }
}

/// Üzerine gelinen kart zemini.
pub fn elevated_hot() -> Color32 {
    if glass() {
        alpha(WHITE, 32)
    } else {
        ELEVATED2
    }
}

pub fn fill() -> Color32 {
    alpha(Color32::from_rgb(0x78, 0x78, 0x80), 0x3D)
}

pub fn secondary() -> Color32 {
    alpha(Color32::from_rgb(0xEB, 0xEB, 0xF5), 0x99)
}

pub fn tertiary() -> Color32 {
    alpha(Color32::from_rgb(0xEB, 0xEB, 0xF5), 0x4D)
}

pub fn separator() -> Color32 {
    alpha(Color32::from_rgb(0x54, 0x54, 0x58), 0x8C)
}

// ------------------------------------------------------------------ hareket

/// iOS geçişlerinin yavaşlama eğrisi: kübik Bézier (0.32, 0.72, 0, 1).
pub fn ease(x: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let curve = |a: f32, b: f32, t: f32| {
        let s = 1.0 - t;
        3.0 * s * s * t * a + 3.0 * s * t * t * b + t * t * t
    };
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if curve(0.32, 0.0, mid) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve(0.72, 1.0, (low + high) / 2.0)
}

/// Açılıp kapanan bir sayfanın hareketi.
#[derive(Default, Clone, Copy)]
pub struct Slide {
    open: bool,
    at: Option<f64>,
}

const SLIDE_SECS: f64 = 0.48;

impl Slide {
    pub fn set(&mut self, open: bool, ctx: &egui::Context) {
        if self.open != open {
            self.open = open;
            self.at = Some(ctx.input(|i| i.time));
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 0: kapalı, 1: tamamen açık. Hareket sürerken yeniden çizim ister.
    pub fn progress(&self, ctx: &egui::Context) -> f32 {
        let elapsed = self.at.map_or(SLIDE_SECS, |at| ctx.input(|i| i.time) - at);
        let t = if elapsed >= SLIDE_SECS {
            1.0
        } else {
            ctx.request_repaint();
            ease((elapsed / SLIDE_SECS) as f32)
        };
        if self.open {
            t
        } else {
            1.0 - t
        }
    }
}

/// Basılıyken hafifçe küçülme oranı.
pub fn bounce(ui: &Ui, response: &Response, pressed: f32) -> f32 {
    let target = if response.is_pointer_button_down_on() { pressed } else { 1.0 };
    ui.ctx().animate_value_with_time(response.id.with("bounce"), target, 0.12)
}

pub fn scaled(rect: Rect, scale: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * scale)
}

pub fn tap(ui: &Ui, id: Id, rect: Rect) -> Response {
    ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand)
}

// ------------------------------------------------------------------ yazı

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Semi,
    Bold,
}

pub fn font(size: f32, weight: Weight) -> FontId {
    let family = match weight {
        Weight::Regular => FontFamily::Proportional,
        Weight::Semi => FontFamily::Name("semibold".into()),
        Weight::Bold => FontFamily::Name("bold".into()),
    };
    // Büyük başlıklar olduğu gibi kalır.
    let scale = if size <= 20.0 { SCALE.get() } else { 1.0 };
    FontId::new(size * scale, family)
}

fn job(text: &str, size: f32, weight: Weight, color: Color32) -> LayoutJob {
    let format = TextFormat {
        font_id: font(size, weight),
        color,
        extra_letter_spacing: if size >= 30.0 { -0.5 } else { 0.0 },
        ..Default::default()
    };
    LayoutJob::single_section(text.to_string(), format)
}

/// Tek satır; sığmazsa sonu "…" olur.
pub fn line(ui: &Ui, text: &str, size: f32, weight: Weight, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = job(text, size, weight, color);
    job.wrap = TextWrapping::truncate_at_width(max_w.max(1.0));
    ui.fonts(|f| f.layout_job(job))
}

#[allow(clippy::too_many_arguments)]
pub fn text(ui: &Ui, pos: Pos2, anchor: Align2, text: &str, size: f32, weight: Weight, color: Color32, max_w: f32) -> Rect {
    let galley = line(ui, text, size, weight, color, max_w);
    let rect = anchor.anchor_size(pos, galley.size());
    ui.painter().galley(rect.min, galley, color);
    rect
}

/// Ortalanmış, gerektiği kadar satıra bölünen metin; kapladığı yüksekliği döndürür.
pub fn paragraph(ui: &Ui, top: Pos2, text: &str, size: f32, weight: Weight, color: Color32, width: f32) -> f32 {
    let mut job = job(text, size, weight, color);
    job.wrap.max_width = width;
    job.halign = Align::Center;
    let galley = ui.fonts(|f| f.layout_job(job));
    let height = galley.size().y;
    ui.painter().galley(top, galley, color);
    height
}

/// Tıklanabilir düz yazı.
#[allow(clippy::too_many_arguments)]
pub fn link(ui: &Ui, id: Id, pos: Pos2, anchor: Align2, label: &str, size: f32, weight: Weight, color: Color32) -> bool {
    let galley = line(ui, label, size, weight, color, 600.0);
    let rect = anchor.anchor_size(pos, galley.size());
    let response = tap(ui, id, rect.expand2(vec2(10.0, 8.0)));
    let color = if response.is_pointer_button_down_on() { alpha(color, 150) } else { color };
    ui.painter().galley_with_override_text_color(rect.min, galley, color);
    response.clicked()
}

pub fn hairline(ui: &Ui, x0: f32, x1: f32, y: f32) {
    let h = 1.0 / ui.ctx().pixels_per_point();
    let y = (y / h).round() * h;
    ui.painter().rect_filled(Rect::from_min_max(pos2(x0, y), pos2(x1, y + h)), 0.0, separator());
}

// ------------------------------------------------------------------ simgeler

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Back,
    Check,
    Close,
    Download,
    Downloaded,
    Edit,
    More,
    Next,
    Note,
    Pause,
    Play,
    Plus,
    Prev,
    Repeat,
    RepeatOne,
    Search,
    Settings,
    Shuffle,
    Sort,
    Volume,
    Lyrics,
    Heart,
    HeartOutline,
    Queue,
    Up,
    Down,
    Right,
    UpDown,
    Clock,
    Chart,
    Sparkle,
    Folder,
    FolderPlus,
    Person,
    Globe,
    Contrast,
    Moon,
    Speaker,
    Equalizer,
    Drive,
    Trash,
    Upload,
    Mini,
    Info,
    Refresh,
    Share,
    Grip,
    Home,
    Album,
    Tag,
    Menu,
    Import,
    VolumeOff,
}

impl Icon {
    #[cfg(test)]
    const ALL: [Icon; 53] = [
        Icon::Back,
        Icon::Check,
        Icon::Close,
        Icon::Download,
        Icon::Downloaded,
        Icon::Edit,
        Icon::More,
        Icon::Next,
        Icon::Note,
        Icon::Pause,
        Icon::Play,
        Icon::Plus,
        Icon::Prev,
        Icon::Repeat,
        Icon::RepeatOne,
        Icon::Search,
        Icon::Settings,
        Icon::Shuffle,
        Icon::Sort,
        Icon::Volume,
        Icon::Lyrics,
        Icon::Heart,
        Icon::HeartOutline,
        Icon::Queue,
        Icon::Up,
        Icon::Down,
        Icon::Right,
        Icon::UpDown,
        Icon::Clock,
        Icon::Chart,
        Icon::Sparkle,
        Icon::Folder,
        Icon::FolderPlus,
        Icon::Person,
        Icon::Globe,
        Icon::Contrast,
        Icon::Moon,
        Icon::Speaker,
        Icon::Equalizer,
        Icon::Drive,
        Icon::Trash,
        Icon::Upload,
        Icon::Mini,
        Icon::Info,
        Icon::Refresh,
        Icon::Share,
        Icon::Grip,
        Icon::Home,
        Icon::Album,
        Icon::Tag,
        Icon::Menu,
        Icon::Import,
        Icon::VolumeOff,
    ];

    /// Telefondaki simgenin 24×24 birimlik SVG yolu.
    fn path(self) -> &'static str {
        match self {
            Icon::Back => "M15.41,7.41L14,6l-6,6 6,6 1.41,-1.41L10.83,12z",
            Icon::Check => "M9,16.17L4.83,12l-1.42,1.41L9,19 21,7l-1.41,-1.41z",
            Icon::Close => "M19,6.41L17.59,5 12,10.59 6.41,5 5,6.41 10.59,12 5,17.59 6.41,19 12,13.41 17.59,19 19,17.59 13.41,12z",
            Icon::Download => "M5,20h14v-2H5V20zM19,9h-4V3H9v6H5l7,7L19,9z",
            Icon::Downloaded => "M12,2C6.48,2 2,6.48 2,12s4.48,10 10,10 10,-4.48 10,-10S17.52,2 12,2zM10,17l-5,-5 1.41,-1.41L10,14.17l7.59,-7.59L19,8l-9,9z",
            Icon::Edit => "M3,17.25V21h3.75L17.81,9.94l-3.75,-3.75L3,17.25zM20.71,7.04c0.39,-0.39 0.39,-1.02 0,-1.41l-2.34,-2.34c-0.39,-0.39 -1.02,-0.39 -1.41,0l-1.83,1.83l3.75,3.75L20.71,7.04z",
            Icon::More => "M6,10c1.1,0 2,0.9 2,2s-0.9,2 -2,2 -2,-0.9 -2,-2 0.9,-2 2,-2zM12,10c1.1,0 2,0.9 2,2s-0.9,2 -2,2 -2,-0.9 -2,-2 0.9,-2 2,-2zM18,10c1.1,0 2,0.9 2,2s-0.9,2 -2,2 -2,-0.9 -2,-2 0.9,-2 2,-2z",
            Icon::Next => "M6,18l8.5,-6L6,6v12zM16,6v12h2V6h-2z",
            Icon::Note => "M12,3v10.55c-0.59,-0.34 -1.27,-0.55 -2,-0.55 -2.21,0 -4,1.79 -4,4s1.79,4 4,4 4,-1.79 4,-4V7h4V3h-6z",
            Icon::Pause => "M6,19h4V5H6v14zM14,5v14h4V5h-4z",
            Icon::Play => "M8,5v14l11,-7z",
            Icon::Plus => "M11,5h2v6h6v2h-6v6h-2v-6H5v-2h6z",
            Icon::Prev => "M6,6h2v12H6zM9.5,12l8.5,6V6z",
            Icon::Repeat => "M7,7h10v3l4,-4 -4,-4v3H5v6h2V7zM17,17H7v-3l-4,4 4,4v-3h12v-6h-2v4z",
            Icon::RepeatOne => "M7,7h10v3l4,-4 -4,-4v3H5v6h2V7zM17,17H7v-3l-4,4 4,4v-3h12v-6h-2v4zM13,15V9h-1l-2,1v1h1.5v4H13z",
            Icon::Search => "M15.5,14h-0.79l-0.28,-0.27C15.41,12.59 16,11.11 16,9.5 16,5.91 13.09,3 9.5,3S3,5.91 3,9.5 5.91,16 9.5,16c1.61,0 3.09,-0.59 4.23,-1.57l0.27,0.28v0.79l5,4.99L20.49,19l-4.99,-5zM9.5,14C7.01,14 5,11.99 5,9.5S7.01,5 9.5,5 14,7.01 14,9.5 11.99,14 9.5,14z",
            Icon::Settings => "M19.14,12.94c0.04,-0.3 0.06,-0.61 0.06,-0.94c0,-0.32 -0.02,-0.64 -0.07,-0.94l2.03,-1.58c0.18,-0.14 0.23,-0.41 0.12,-0.61l-1.92,-3.32c-0.12,-0.22 -0.37,-0.29 -0.59,-0.22l-2.39,0.96c-0.5,-0.38 -1.03,-0.7 -1.62,-0.94L14.4,2.81c-0.04,-0.24 -0.24,-0.41 -0.48,-0.41h-3.84c-0.24,0 -0.43,0.17 -0.47,0.41L9.25,5.35C8.66,5.59 8.12,5.92 7.63,6.29L5.24,5.33c-0.22,-0.08 -0.47,0 -0.59,0.22L2.74,8.87C2.62,9.08 2.66,9.34 2.86,9.48l2.03,1.58C4.84,11.36 4.8,11.69 4.8,12s0.02,0.64 0.07,0.94l-2.03,1.58c-0.18,0.14 -0.23,0.41 -0.12,0.61l1.92,3.32c0.12,0.22 0.37,0.29 0.59,0.22l2.39,-0.96c0.5,0.38 1.03,0.7 1.62,0.94l0.36,2.54c0.05,0.24 0.24,0.41 0.48,0.41h3.84c0.24,0 0.44,-0.17 0.47,-0.41l0.36,-2.54c0.59,-0.24 1.13,-0.56 1.62,-0.94l2.39,0.96c0.22,0.08 0.47,0 0.59,-0.22l1.92,-3.32c0.12,-0.22 0.07,-0.47 -0.12,-0.61L19.14,12.94zM12,15.6c-1.98,0 -3.6,-1.62 -3.6,-3.6s1.62,-3.6 3.6,-3.6s3.6,1.62 3.6,3.6S13.98,15.6 12,15.6z",
            Icon::Shuffle => "M10.59,9.17L5.41,4 4,5.41l5.17,5.17 1.42,-1.41zM14.5,4l2.04,2.04L4,18.59 5.41,20 17.96,7.46 20,9.5V4h-5.5zM14.83,13.41l-1.41,1.41 3.13,3.13L14.5,20H20v-5.5l-2.04,2.04 -3.13,-3.13z",
            Icon::Sort => "M3,18h6v-2H3v2zM3,6v2h18V6H3zM3,13h12v-2H3v2z",
            Icon::Volume => "M3,9v6h4l5,5V4L7,9H3zM16.5,12c0,-1.77 -1.02,-3.29 -2.5,-4.03v8.05c1.48,-0.73 2.5,-2.25 2.5,-4.02zM14,3.23v2.06c2.89,0.86 5,3.54 5,6.71s-2.11,5.85 -5,6.71v2.06c4.01,-0.91 7,-4.49 7,-8.77s-2.99,-7.86 -7,-8.77z",
            Icon::Lyrics => "M14,17H4v2h10v-2zM20,9H4v2h16V9zM4,15h16v-2H4v2zM4,5v2h16V5H4z",
            Icon::Heart => "M12,21.35l-1.45,-1.32C5.4,15.36 2,12.28 2,8.5 2,5.42 4.42,3 7.5,3c1.74,0 3.41,0.81 4.5,2.09C13.09,3.81 14.76,3 16.5,3 19.58,3 22,5.42 22,8.5c0,3.78 -3.4,6.86 -8.55,11.54L12,21.35z",
            Icon::HeartOutline => "M16.5,3c-1.74,0 -3.41,0.81 -4.5,2.09C10.91,3.81 9.24,3 7.5,3 4.42,3 2,5.42 2,8.5c0,3.78 3.4,6.86 8.55,11.54L12,21.35l1.45,-1.32C18.6,15.36 22,12.28 22,8.5 22,5.42 19.58,3 16.5,3zM12.1,18.55l-0.1,0.1 -0.1,-0.1C7.14,14.24 4,11.39 4,8.5 4,6.5 5.5,5 7.5,5c1.54,0 3.04,0.99 3.57,2.36h1.87C13.46,5.99 14.96,5 16.5,5c2,0 3.5,1.5 3.5,3.5 0,2.89 -3.14,5.74 -7.9,10.05z",
            Icon::Queue => "M15,6H3v2h12V6zM15,10H3v2h12V10zM3,16h8v-2H3V16zM17,6v8.18C16.69,14.07 16.35,14 16,14c-1.66,0 -3,1.34 -3,3s1.34,3 3,3 3,-1.34 3,-3V8h3V6H17z",
            Icon::Up => "M7.41,15.41L12,10.83l4.59,4.58L18,14l-6,-6 -6,6z",
            Icon::Down => "M7.41,8.59L12,13.17l4.59,-4.58L18,10l-6,6 -6,-6z",
            Icon::Right => "M8.59,16.59L13.17,12 8.59,7.41 10,6l6,6 -6,6z",
            Icon::UpDown => "M12,5.83L15.17,9l1.41,-1.41L12,3 7.41,7.59 8.83,9 12,5.83zM12,18.17L8.83,15l-1.41,1.41L12,21l4.59,-4.59L15.17,15 12,18.17z",
            Icon::Clock => "M11.99,2C6.47,2 2,6.48 2,12s4.47,10 9.99,10C17.52,22 22,17.52 22,12S17.52,2 11.99,2zM12,20c-4.42,0 -8,-3.58 -8,-8s3.58,-8 8,-8 8,3.58 8,8 -3.58,8 -8,8zM12.5,7H11v6l5.25,3.15 0.75,-1.23 -4.5,-2.67z",
            Icon::Chart => "M5,9.2h3V19H5V9.2zM10.6,5h2.8v14h-2.8V5zM16.2,13H19v6h-2.8V13z",
            Icon::Sparkle => "M12,3C12.9,8.2 15.8,11.1 21,12C15.8,12.9 12.9,15.8 12,21C11.1,15.8 8.2,12.9 3,12C8.2,11.1 11.1,8.2 12,3z",
            Icon::Folder => "M10,4H4C2.9,4 2,4.9 2,6v12c0,1.1 0.9,2 2,2h16c1.1,0 2,-0.9 2,-2V8c0,-1.1 -0.9,-2 -2,-2h-8L10,4z",
            Icon::FolderPlus => "M20,6h-8l-2,-2H4C2.9,4 2,4.9 2,6v12c0,1.1 0.9,2 2,2h16c1.1,0 2,-0.9 2,-2V8C22,6.9 21.1,6 20,6zM19,14h-3v3h-2v-3h-3v-2h3V9h2v3h3V14z",
            Icon::Person => "M12,12c2.21,0 4,-1.79 4,-4s-1.79,-4 -4,-4 -4,1.79 -4,4 1.79,4 4,4zM12,14c-2.67,0 -8,1.34 -8,4v2h16v-2c0,-2.66 -5.33,-4 -8,-4z",
            Icon::Globe => "M11.99,2C6.47,2 2,6.48 2,12s4.47,10 9.99,10C17.52,22 22,17.52 22,12S17.52,2 11.99,2zM18.92,8h-2.95c-0.32,-1.25 -0.78,-2.45 -1.38,-3.56 1.84,0.63 3.37,1.91 4.33,3.56zM12,4.04c0.83,1.2 1.48,2.53 1.91,3.96h-3.82c0.43,-1.43 1.08,-2.76 1.91,-3.96zM4.26,14C4.1,13.36 4,12.69 4,12s0.1,-1.36 0.26,-2h3.38c-0.08,0.66 -0.14,1.32 -0.14,2 0,0.68 0.06,1.34 0.14,2L4.26,14zM5.08,16h2.95c0.32,1.25 0.78,2.45 1.38,3.56 -1.84,-0.63 -3.37,-1.9 -4.33,-3.56zM8.03,8L5.08,8c0.96,-1.66 2.49,-2.93 4.33,-3.56C8.81,5.55 8.35,6.75 8.03,8zM12,19.96c-0.83,-1.2 -1.48,-2.53 -1.91,-3.96h3.82c-0.43,1.43 -1.08,2.76 -1.91,3.96zM14.34,14L9.66,14c-0.09,-0.66 -0.16,-1.32 -0.16,-2 0,-0.68 0.07,-1.35 0.16,-2h4.68c0.09,0.65 0.16,1.32 0.16,2 0,0.68 -0.07,1.34 -0.16,2zM14.59,19.56c0.6,-1.11 1.06,-2.31 1.38,-3.56h2.95c-0.96,1.65 -2.49,2.93 -4.33,3.56zM16.36,14c0.08,-0.66 0.14,-1.32 0.14,-2 0,-0.68 -0.06,-1.34 -0.14,-2h3.38c0.16,0.64 0.26,1.31 0.26,2s-0.1,1.36 -0.26,2h-3.38z",
            Icon::Contrast => "M12,22c5.52,0 10,-4.48 10,-10S17.52,2 12,2 2,6.48 2,12s4.48,10 10,10zM13,4.07c3.94,0.49 7,3.85 7,7.93s-3.05,7.44 -7,7.93V4.07z",
            Icon::Moon => "M12,3c-4.97,0 -9,4.03 -9,9s4.03,9 9,9 9,-4.03 9,-9c0,-0.46 -0.04,-0.92 -0.1,-1.36 -0.98,1.37 -2.58,2.26 -4.4,2.26 -2.98,0 -5.4,-2.42 -5.4,-5.4 0,-1.81 0.89,-3.42 2.26,-4.4C12.92,3.04 12.46,3 12,3z",
            Icon::Speaker => "M17,2H7C5.9,2 5,2.9 5,4v16c0,1.1 0.9,1.99 2,1.99L17,22c1.1,0 2,-0.9 2,-2V4c0,-1.1 -0.9,-2 -2,-2zM12,4c1.1,0 2,0.9 2,2s-0.9,2 -2,2c-1.11,0 -2,-0.9 -2,-2s0.89,-2 2,-2zM12,20c-2.76,0 -5,-2.24 -5,-5s2.24,-5 5,-5 5,2.24 5,5 -2.24,5 -5,5zM12,12c-1.66,0 -3,1.34 -3,3s1.34,3 3,3 3,-1.34 3,-3 -1.34,-3 -3,-3z",
            Icon::Equalizer => "M10,20h4V4h-4v16zM4,20h4v-8H4v8zM16,9v11h4V9h-4z",
            Icon::Drive => "M2,20h20v-4H2v4zM4,17h2v2H4v-2zM2,4v4h20V4H2zM6,7H4V5h2v2zM2,14h20v-4H2v4zM4,11h2v2H4v-2z",
            Icon::Trash => "M6,19c0,1.1 0.9,2 2,2h8c1.1,0 2,-0.9 2,-2V7H6v12zM19,4h-3.5l-1,-1h-5l-1,1H5v2h14V4z",
            Icon::Upload => "M5,20h14v-2H5v2zM5,10h4v6h6v-6h4l-7,-7 -7,7z",
            Icon::Mini => "M19,7h-8v6h8V7zM21,3H3c-1.1,0 -2,0.9 -2,2v14c0,1.1 0.9,1.98 2,1.98h18c1.1,0 2,-0.88 2,-1.98V5c0,-1.1 -0.9,-2 -2,-2zM21,19.01H3V4.98h18v14.03z",
            Icon::Info => "M12,2C6.48,2 2,6.48 2,12s4.48,10 10,10 10,-4.48 10,-10S17.52,2 12,2zM13,17h-2v-6h2v6zM13,9h-2V7h2v2z",
            Icon::Refresh => "M17.65,6.35C16.2,4.9 14.21,4 12,4c-4.42,0 -7.99,3.58 -7.99,8s3.57,8 7.99,8c3.73,0 6.84,-2.55 7.73,-6h-2.08c-0.82,2.33 -3.04,4 -5.65,4 -3.31,0 -6,-2.69 -6,-6s2.69,-6 6,-6c1.66,0 3.14,0.69 4.22,1.78L13,11h7V4l-2.35,2.35z",
            Icon::Share => "M16,5l-1.42,1.42 -1.59,-1.59V16h-1.98V4.83L9.42,6.42 8,5l4,-4 4,4zM20,10v11c0,1.1 -0.9,2 -2,2H6c-1.11,0 -2,-0.9 -2,-2V10c0,-1.11 0.89,-2 2,-2h3v2H6v11h12V10h-3V8h3c1.1,0 2,0.89 2,2z",
            Icon::Grip => "M20,9H4v2h16V9zM4,15h16v-2H4v2z",
            Icon::Home => "M10,20v-6h4v6h5v-8h3L12,3 2,12h3v8z",
            Icon::Album => "M12,2C6.48,2 2,6.48 2,12s4.48,10 10,10 10,-4.48 10,-10S17.52,2 12,2zM12,16.5c-2.49,0 -4.5,-2.01 -4.5,-4.5S9.51,7.5 12,7.5s4.5,2.01 4.5,4.5 -2.01,4.5 -4.5,4.5zM12,11c-0.55,0 -1,0.45 -1,1s0.45,1 1,1 1,-0.45 1,-1 -0.45,-1 -1,-1z",
            Icon::Tag => "M21.41,11.58l-9,-9C12.05,2.22 11.55,2 11,2H4C2.9,2 2,2.9 2,4v7c0,0.55 0.22,1.05 0.59,1.42l9,9c0.36,0.36 0.86,0.58 1.41,0.58 0.55,0 1.05,-0.22 1.41,-0.59l7,-7c0.37,-0.36 0.59,-0.86 0.59,-1.41 0,-0.55 -0.23,-1.06 -0.59,-1.42zM5.5,7C4.67,7 4,6.33 4,5.5S4.67,4 5.5,4 7,4.67 7,5.5 6.33,7 5.5,7z",
            Icon::Menu => "M3,18h18v-2H3v2zM3,13h18v-2H3v2zM3,6v2h18V6H3z",
            Icon::Import => "M14,2H6C4.9,2 4,2.9 4,4v16c0,1.1 0.9,2 2,2h12c1.1,0 2,-0.9 2,-2V8l-6,-6zM12,19l-4,-4h2.5v-4h3v4H16l-4,4zM13,9V3.5L18.5,9H13z",
            Icon::VolumeOff => "M7,9v6h4l5,5V4l-5,5H7z",
        }
    }
}

enum Token {
    Command(char),
    Number(f32),
}

fn tokens(path: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut number = String::new();
    let flush = |number: &mut String, out: &mut Vec<Token>| {
        if let Ok(value) = number.parse() {
            out.push(Token::Number(value));
        }
        number.clear();
    };
    for c in path.chars() {
        match c {
            '0'..='9' | '.' => number.push(c),
            '-' => {
                flush(&mut number, &mut out);
                number.push(c);
            }
            _ => {
                flush(&mut number, &mut out);
                if c.is_ascii_alphabetic() {
                    out.push(Token::Command(c));
                }
            }
        }
    }
    flush(&mut number, &mut out);
    out
}

/// SVG yolunu (M L H V C S Z) kapalı çokgenlere çevirir.
fn polygons(path: &str) -> Vec<Vec<Pos2>> {
    const STEPS: usize = 14;
    let list = tokens(path);
    let mut shapes: Vec<Vec<Pos2>> = Vec::new();
    let (mut at, mut start, mut control) = (Pos2::ZERO, Pos2::ZERO, None::<Pos2>);
    let (mut i, mut command) = (0, 'M');
    while i < list.len() {
        if let Token::Command(c) = list[i] {
            command = c;
            i += 1;
            if matches!(c, 'z' | 'Z') {
                at = start;
                control = None;
                continue;
            }
        }
        let count = match command.to_ascii_uppercase() {
            'H' | 'V' => 1,
            'S' => 4,
            'C' => 6,
            _ => 2,
        };
        let mut n = [0.0f32; 6];
        for slot in n.iter_mut().take(count) {
            let Some(Token::Number(value)) = list.get(i) else { return shapes };
            *slot = *value;
            i += 1;
        }
        let origin = if command.is_ascii_lowercase() { at.to_vec2() } else { egui::Vec2::ZERO };
        let point = |k: usize| pos2(n[k], n[k + 1]) + origin;
        let before = control.take();
        match command.to_ascii_uppercase() {
            'M' => {
                at = point(0);
                start = at;
                shapes.push(vec![at]);
                // "M" sonrasında yinelenen çiftler çizgidir.
                command = if command == 'm' { 'l' } else { 'L' };
                continue;
            }
            'L' => at = point(0),
            'H' => at.x = n[0] + origin.x,
            'V' => at.y = n[0] + origin.y,
            _ => {
                let (c1, c2, end) = if count == 6 {
                    (point(0), point(2), point(4))
                } else {
                    (before.map_or(at, |c| at + (at - c)), point(0), point(2))
                };
                let from = at;
                if let Some(shape) = shapes.last_mut() {
                    for step in 1..STEPS {
                        let t = step as f32 / STEPS as f32;
                        let s = 1.0 - t;
                        let v = from.to_vec2() * (s * s * s)
                            + c1.to_vec2() * (3.0 * s * s * t)
                            + c2.to_vec2() * (3.0 * s * t * t)
                            + end.to_vec2() * (t * t * t);
                        shape.push(v.to_pos2());
                    }
                }
                at = end;
                control = Some(c2);
            }
        }
        if let Some(shape) = shapes.last_mut() {
            shape.push(at);
        }
    }
    shapes
}

/// Çokgenleri `size`×`size` piksellik kenar yumuşatmalı bir maskeye çizer
/// (sıfır olmayan sarım kuralı).
fn rasterize(path: &str, size: usize) -> Vec<f32> {
    const ROWS: usize = 6;
    let scale = size as f32 / 24.0;
    let shapes = polygons(path);
    let mut mask = vec![0.0f32; size * size];
    for sub in 0..size * ROWS {
        let y = (sub as f32 + 0.5) / ROWS as f32;
        let mut crossings: Vec<(f32, i32)> = Vec::new();
        for shape in &shapes {
            for k in 0..shape.len() {
                let (a, b) = (shape[k] * scale, shape[(k + 1) % shape.len()] * scale);
                if (a.y <= y) != (b.y <= y) {
                    crossings.push((a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x), if a.y < b.y { 1 } else { -1 }));
                }
            }
        }
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut winding = 0;
        for pair in crossings.windows(2) {
            winding += pair[0].1;
            if winding == 0 {
                continue;
            }
            let (x0, x1) = (pair[0].0.clamp(0.0, size as f32), pair[1].0.clamp(0.0, size as f32));
            for x in x0.floor() as usize..(x1.ceil() as usize).min(size) {
                let covered = (x1.min(x as f32 + 1.0) - x0.max(x as f32)).max(0.0);
                mask[sub / ROWS * size + x] += covered / ROWS as f32;
            }
        }
    }
    mask
}

#[derive(Default)]
struct Textures {
    icons: HashMap<(Icon, usize), TextureHandle>,
    gradients: HashMap<u16, TextureHandle>,
    shades: HashMap<Color32, TextureHandle>,
    logo: Option<TextureHandle>,
}

thread_local! {
    static TEXTURES: RefCell<Textures> = RefCell::default();
}

/// Simgeyi ortasından çizer; `scale` basınca küçülme içindir.
pub fn icon_scaled(ui: &Ui, icon: Icon, center: Pos2, size: f32, color: Color32, scale: f32) {
    let ppp = ui.ctx().pixels_per_point();
    let px = (size * ppp).round().max(1.0) as usize;
    let texture = TEXTURES.with_borrow_mut(|cache| {
        cache
            .icons
            .entry((icon, px))
            .or_insert_with(|| {
                let pixels = rasterize(icon.path(), px)
                    .into_iter()
                    .map(|a| Color32::from_white_alpha((a.clamp(0.0, 1.0) * 255.0).round() as u8))
                    .collect();
                let image = ColorImage { size: [px, px], pixels };
                ui.ctx().load_texture(format!("icon:{icon:?}:{px}"), image, TextureOptions::LINEAR)
            })
            .id()
    });
    let side = px as f32 / ppp;
    let snap = |v: f32| (v * ppp).round() / ppp;
    let rect = if scale == 1.0 {
        Rect::from_min_size(pos2(snap(center.x - side / 2.0), snap(center.y - side / 2.0)), vec2(side, side))
    } else {
        Rect::from_center_size(center, vec2(side, side) * scale)
    };
    ui.painter().image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
}

pub fn icon(ui: &Ui, which: Icon, center: Pos2, size: f32, color: Color32) {
    icon_scaled(ui, which, center, size, color, 1.0);
}

/// Yalnızca simgeden oluşan düğme.
#[allow(clippy::too_many_arguments)]
pub fn icon_button(ui: &Ui, id: Id, center: Pos2, area: f32, which: Icon, size: f32, color: Color32, hint: &str) -> bool {
    let response = tap(ui, id, Rect::from_center_size(center, vec2(area, area)));
    let scale = bounce(ui, &response, 0.86);
    icon_scaled(ui, which, center, size, color, scale);
    let clicked = response.clicked();
    if !hint.is_empty() {
        response.on_hover_text(hint);
    }
    clicked
}

pub fn logo(ui: &Ui, rect: Rect, rounding: f32) {
    let id = TEXTURES.with_borrow_mut(|cache| {
        cache
            .logo
            .get_or_insert_with(|| {
                let image = ColorImage::from_rgba_unmultiplied([256, 256], &crate::logo::render_rgba(256));
                ui.ctx().load_texture("logo", image, TextureOptions::LINEAR)
            })
            .id()
    });
    image(ui, id, vec2(256.0, 256.0), rect, rounding.into());
}

// ------------------------------------------------------------------ kapaklar

/// Addan üretilen renk tonu (telefondakiyle aynı hesap).
pub fn hue_of(text: &str) -> f32 {
    let hash = text.encode_utf16().fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32));
    (hash % 360) as f32
}

pub fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color32 {
    let a = saturation * lightness.min(1.0 - lightness);
    let channel = |n: f32| {
        let k = (n + hue.rem_euclid(360.0) / 30.0) % 12.0;
        ((lightness - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(channel(0.0), channel(8.0), channel(4.0))
}

fn gradient(ui: &Ui, seed: &str) -> egui::TextureId {
    let hue = hue_of(seed);
    TEXTURES.with_borrow_mut(|cache| {
        cache
            .gradients
            .entry(hue as u16)
            .or_insert_with(|| {
                const N: usize = 32;
                let (from, to) = (hsl(hue, 0.62, 0.46), hsl(hue + 36.0, 0.58, 0.24));
                let pixels = (0..N * N)
                    .map(|i| crate::theme::mix(from, to, (i % N + i / N) as f32 / (2 * N - 2) as f32))
                    .collect();
                let image = ColorImage { size: [N, N], pixels };
                ui.ctx().load_texture(format!("gradient:{hue}"), image, TextureOptions::LINEAR)
            })
            .id()
    })
}

/// Üstü hafifçe açık, altı rengin kendisi olan yuvarlak köşeli kare.
pub fn shaded_rect(ui: &Ui, rect: Rect, rounding: f32, color: Color32) {
    let id = TEXTURES.with_borrow_mut(|cache| {
        cache
            .shades
            .entry(color)
            .or_insert_with(|| {
                const N: usize = 16;
                let light = crate::theme::mix(color, WHITE, 0.22);
                let pixels = (0..N * N).map(|i| crate::theme::mix(light, color, (i / N) as f32 / (N - 1) as f32)).collect();
                let image = ColorImage { size: [N, N], pixels };
                ui.ctx().load_texture(format!("shade:{color:?}"), image, TextureOptions::LINEAR)
            })
            .id()
    });
    image(ui, id, vec2(1.0, 1.0), rect, rounding.into());
}

/// Resmi, oranını bozmadan ortasından kırparak köşeleri yuvarlak çizer.
fn image(ui: &Ui, id: egui::TextureId, size: egui::Vec2, rect: Rect, rounding: Rounding) {
    let wide = (size.x / size.y.max(1.0)) / (rect.width() / rect.height().max(1.0));
    let (u, v) = if wide > 1.0 { (0.5 / wide, 0.5) } else { (0.5, 0.5 * wide) };
    ui.painter().add(egui::epaint::RectShape {
        rect,
        rounding,
        fill: WHITE,
        stroke: egui::Stroke::NONE,
        blur_width: 0.0,
        fill_texture_id: id,
        uv: Rect::from_min_max(pos2(0.5 - u, 0.5 - v), pos2(0.5 + u, 0.5 + v)),
    });
}

/// Kapak: adından üretilen renk geçişi her zaman görünür, gerçek kapak varsa üstünü örter.
pub fn artwork(ui: &Ui, covers: &mut CoverCache, key: Option<&Path>, seed: &str, rect: Rect, rounding: impl Into<Rounding>) {
    let rounding = rounding.into();
    if let Some(cover) = key.and_then(|key| covers.get(key)) {
        image(ui, cover.id, cover.size, rect, rounding);
        return;
    }
    image(ui, gradient(ui, seed), vec2(1.0, 1.0), rect, rounding);
    icon(ui, Icon::Note, rect.center(), (rect.width() * 0.42).round(), alpha(WHITE, 217));
}

/// Çalan ekranındaki büyük kapak: yüksek çözünürlüklü doku varsa onu kullanır.
pub fn big_artwork(ui: &Ui, covers: &mut CoverCache, large: Option<&TextureHandle>, key: Option<&Path>, seed: &str, rect: Rect, rounding: f32) {
    match large {
        Some(texture) => image(ui, texture.id(), texture.size_vec2(), rect, rounding.into()),
        None => artwork(ui, covers, key, seed, rect, rounding),
    }
}

/// Dört kapak yan yana; dörtten azsa tek kapak.
pub fn collage(ui: &Ui, covers: &mut CoverCache, keys: &[PathBuf], seed: &str, rect: Rect, r: f32) {
    if keys.len() < 4 {
        return artwork(ui, covers, keys.first().map(PathBuf::as_path), seed, rect, r);
    }
    let half = rect.size() / 2.0;
    for (i, key) in keys.iter().take(4).enumerate() {
        let (col, row) = ((i % 2) as f32, (i / 2) as f32);
        let tile = Rect::from_min_size(rect.min + vec2(col * half.x, row * half.y), half);
        let corner = |at: usize| if at == i { r } else { 0.0 };
        let rounding = Rounding { nw: corner(0), ne: corner(1), sw: corner(2), se: corner(3) };
        artwork(ui, covers, Some(key), &key.to_string_lossy(), tile, rounding);
    }
}

/// Çalan parçanın yanında hareket eden üç çubuk.
pub fn playing_bars(ui: &Ui, center: Pos2, animate: bool) {
    const SIZE: f32 = 14.0;
    let p = if animate {
        let t = ui.input(|i| i.time) % 1.8;
        let t = (if t > 0.9 { 1.8 - t } else { t } / 0.9) as f32;
        t * t * (3.0 - 2.0 * t)
    } else {
        0.35
    };
    let bar = SIZE / 5.0;
    let origin = center - vec2(SIZE / 2.0, SIZE / 2.0);
    for (i, h) in [0.35 + 0.65 * p, 1.0 - 0.6 * p, 0.5 + 0.5 * (1.0 - p)].into_iter().enumerate() {
        let min = origin + vec2(i as f32 * bar * 2.0, SIZE * (1.0 - h));
        ui.painter().rect_filled(Rect::from_min_size(min, vec2(bar, SIZE * h)), bar / 2.0, accent());
    }
}

pub fn spinner(ui: &Ui, center: Pos2, size: f32, width: f32, color: Color32) {
    ui.ctx().request_repaint();
    let turn = ui.input(|i| i.time) as f32 * 5.0;
    arc(ui, center, size / 2.0 - width / 2.0, turn, 4.4, width, color);
}

pub fn arc(ui: &Ui, center: Pos2, radius: f32, from: f32, sweep: f32, width: f32, color: Color32) {
    let points = (0..=40).map(|i| center + radius * egui::Vec2::angled(from + sweep * i as f32 / 40.0)).collect();
    ui.painter().add(egui::Shape::line(points, egui::Stroke::new(width, color)));
}

pub fn shadow(ui: &Ui, rect: Rect, rounding: f32, blur: f32) {
    let shadow = Shadow { offset: vec2(0.0, blur / 4.0), blur, spread: 0.0, color: alpha(BG, 130) };
    ui.painter().add(shadow.as_shape(rect, rounding));
}

// ------------------------------------------------------------------ denetimler

/// Gri zeminli, kırmızı yazılı geniş düğme.
pub fn tinted_button(ui: &Ui, id: Id, rect: Rect, which: Icon, label: &str, enabled: bool) -> bool {
    let response = if enabled { tap(ui, id, rect) } else { ui.interact(rect, id, Sense::hover()) };
    let scale = if enabled { bounce(ui, &response, 0.96) } else { 1.0 };
    let r = scaled(rect, scale);
    ui.painter().rect_filled(r, 12.0, fill());
    if enabled && response.hovered() {
        ui.painter().rect_filled(r, 12.0, alpha(WHITE, 8));
    }
    let color = if enabled { accent() } else { alpha(accent(), 89) };
    let galley = line(ui, label, 17.0, Weight::Semi, color, rect.width() - 50.0);
    let x = r.center().x - (22.0 + 6.0 + galley.size().x) / 2.0;
    icon(ui, which, pos2(x + 11.0, r.center().y), 22.0, color);
    ui.painter().galley(pos2(x + 28.0, r.center().y - galley.size().y / 2.0), galley, color);
    response.clicked()
}

/// Her zeminde okunan dolu düğme.
pub fn solid_button(ui: &Ui, id: Id, rect: Rect, label: &str) -> bool {
    let response = tap(ui, id, rect);
    let r = scaled(rect, bounce(ui, &response, 0.96));
    ui.painter().rect_filled(r, 12.0, if response.hovered() { TAB } else { ELEVATED2 });
    text(ui, r.center(), Align2::CENTER_CENTER, label, 17.0, Weight::Semi, WHITE, rect.width() - 20.0);
    response.clicked()
}

/// Düz (çerçevesiz) yazı alanı.
pub fn field(ui: &mut Ui, id: Id, rect: Rect, value: &mut String, hint: &str, hint_color: Color32, password: bool) -> Response {
    let edit = egui::TextEdit::singleline(value)
        .id(id)
        .frame(false)
        .password(password)
        .font(font(17.0, Weight::Regular))
        .text_color(WHITE)
        .hint_text(egui::RichText::new(hint).font(font(17.0, Weight::Regular)).color(hint_color))
        .margin(egui::Margin::ZERO)
        .vertical_align(Align::Center)
        .min_size(rect.size())
        .desired_width(rect.width());
    ui.put(rect, edit)
}

pub fn search_field(ui: &mut Ui, id: Id, rect: Rect, value: &mut String, hint: &str, clear: &str) -> Response {
    ui.painter().rect_filled(rect, 11.0, fill());
    icon(ui, Icon::Search, pos2(rect.left() + 20.0, rect.center().y), 20.0, secondary());
    let inner = Rect::from_min_max(rect.min + vec2(36.0, 0.0), rect.max - vec2(42.0, 0.0));
    let response = field(ui, id, inner, value, hint, secondary(), false);
    if !value.is_empty() {
        let at = pos2(rect.right() - 22.0, rect.center().y);
        if icon_button(ui, id.with("clear"), at, 28.0, Icon::Close, 18.0, secondary(), clear) {
            value.clear();
            response.request_focus();
        }
    }
    response
}

/// Çekilebilen ince çubuk. Dönen: yeni oran ve parmağın (farenin) kalkıp kalkmadığı.
pub fn slider(ui: &Ui, id: Id, rect: Rect, value: f32, thumb: f32) -> Option<(f32, bool)> {
    let response = ui.interact(rect, id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
    let change = response
        .interact_pointer_pos()
        .map(|p| (((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0), response.drag_stopped() || response.clicked()));
    let shown = change.map_or(value, |c| c.0);
    let y = rect.center().y;
    let x = rect.left() + rect.width() * shown;
    let bar = |x0: f32, x1: f32, color| {
        ui.painter().rect_filled(Rect::from_min_max(pos2(x0, y - 2.0), pos2(x1, y + 2.0)), 2.0, color);
    };
    bar(rect.left(), rect.right(), alpha(WHITE, 56));
    bar(rect.left(), x, alpha(WHITE, 230));
    let hot = response.hovered() || response.dragged();
    ui.painter().circle_filled(pos2(x, y), if hot { thumb * 1.15 } else { thumb }, WHITE);
    change.filter(|c| c.1 || response.dragged() || response.is_pointer_button_down_on())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_a_shape_inside_its_box() {
        for icon in Icon::ALL {
            let mask = rasterize(icon.path(), 48);
            let covered: f32 = mask.iter().sum::<f32>() / (48.0 * 48.0);
            assert!((0.03..0.75).contains(&covered), "{icon:?}: {covered}");
            assert!(mask.iter().all(|a| *a <= 1.01), "{icon:?} taşıyor");
        }
    }

    #[test]
    fn holes_stay_empty() {
        let at = |icon: Icon, x: usize, y: usize| rasterize(icon.path(), 24)[y * 24 + x];
        assert!(at(Icon::Settings, 12, 12) < 0.01, "dişlinin ortası boş olmalı");
        assert!(at(Icon::Search, 9, 9) < 0.01, "büyütecin içi boş olmalı");
        assert!(at(Icon::Play, 11, 12) > 0.99);
        assert!(at(Icon::Downloaded, 4, 12) > 0.99);
    }

    #[test]
    fn colours_match_the_phone() {
        // Kotlin: h = h * 31 + kod, 360'a göre kalan.
        assert_eq!(hue_of(""), 0.0);
        assert_eq!(hue_of("a"), 97.0);
        assert_eq!(hue_of("ab"), ((97 * 31 + 98) % 360) as f32);
        assert_eq!(hsl(0.0, 1.0, 0.5), Color32::from_rgb(255, 0, 0));
        assert_eq!(hsl(120.0, 1.0, 0.5), Color32::from_rgb(0, 255, 0));
        assert_eq!(hsl(600.0, 1.0, 0.5), Color32::from_rgb(0, 0, 255));
    }

    #[test]
    fn easing_starts_and_ends_at_rest() {
        assert_eq!((ease(0.0), ease(1.0)), (0.0, 1.0));
        assert!(ease(0.3) > 0.5, "hızlı başlamalı: {}", ease(0.3));
        assert!((1..100).all(|i| ease(i as f32 / 100.0) <= ease((i + 1) as f32 / 100.0) + 1e-4));
    }
}
