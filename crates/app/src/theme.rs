//! Arayüz temaları. "Cam" (varsayılan) yüzen cam panelli geniş ekran görünümüdür;
//! "Oxitune" telefon uygulamasının tasarımıdır. "Klasik" önceki görünümü korur; "Modern" koyu/açık,
//! sekmeli, kapak ağırlıklı yeni görünümdür. Modern temanın paleti ve düzeni,
//! foobar2000 için Eole temasından (JStheme_common.js) esinlenmiştir.

use eframe::egui::{self, Color32, Stroke};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeKind {
    /// Telefondaki Oxitune'un görünümü: siyah zemin, kırmızı vurgu.
    Oxitune,
    /// Önceki (egui varsayılanına yakın) görünüm.
    Classic,
    #[serde(alias = "EoleDark")]
    ModernDark,
    #[serde(alias = "EoleLight")]
    ModernLight,
    /// Geniş ekran düzeni: yüzen cam kenar çubuğu ve oynatıcı. Sayfalar Oxitune görünümüyle ortaktır.
    /// İlerideki sürümlerden gelen bilinmeyen görünüm adları da varsayılana düşer.
    #[default]
    #[serde(other)]
    Glass,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 5] = [ThemeKind::Glass, ThemeKind::Oxitune, ThemeKind::ModernDark, ThemeKind::ModernLight, ThemeKind::Classic];

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Oxitune => "Oxitune",
            ThemeKind::Glass => oxitune_core::tr("Glass", "Cam"),
            ThemeKind::Classic => oxitune_core::tr("Classic", "Klasik"),
            ThemeKind::ModernDark => oxitune_core::tr("Modern (dark)", "Modern (koyu)"),
            ThemeKind::ModernLight => oxitune_core::tr("Modern (light)", "Modern (açık)"),
        }
    }

    /// Telefon uygulamasının sayfalarını kullanan görünümler.
    pub fn is_phone(self) -> bool {
        matches!(self, ThemeKind::Oxitune | ThemeKind::Glass)
    }

    pub fn is_modern(self) -> bool {
        self != ThemeKind::Classic
    }
}

/// Modern temanın renkleri (Eole'nin `get_colors_global()` değerlerinden).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Ana zemin (`normal_bg`).
    pub bg: Color32,
    /// Yan paneller ve kontrol çubuğu.
    pub panel: Color32,
    pub text: Color32,
    pub faded: Color32,
    pub superfaded: Color32,
    pub full: Color32,
    /// Seçili satır (`selected_bg`).
    pub selected: Color32,
    /// Vurgu (`highlight`).
    pub highlight: Color32,
    /// Ayırıcı çizgiler (`sidesline`).
    pub line: Color32,
}

fn grey(v: u8) -> Color32 {
    Color32::from_gray(v)
}

pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn palette(kind: ThemeKind) -> Palette {
    if kind == ThemeKind::Glass {
        Palette { bg: Color32::from_rgb(0x13, 0x13, 0x16), panel: Color32::from_rgb(0x1E, 0x1E, 0x22), ..palette(ThemeKind::Oxitune) }
    } else if kind == ThemeKind::Oxitune {
        Palette {
            dark: true,
            bg: grey(0),
            panel: Color32::from_rgb(0x1C, 0x1C, 0x1E),
            text: grey(255),
            faded: grey(150),
            superfaded: grey(90),
            full: grey(255),
            selected: Color32::from_rgba_unmultiplied(0xFA, 0x2D, 0x48, 110),
            highlight: Color32::from_rgb(0xFA, 0x2D, 0x48),
            line: Color32::from_rgba_unmultiplied(0x54, 0x54, 0x58, 0x8C),
        }
    } else if kind == ThemeKind::ModernLight {
        Palette {
            dark: false,
            bg: grey(255),
            panel: grey(245),
            text: grey(0),
            faded: grey(140),
            superfaded: grey(200),
            full: grey(0),
            selected: Color32::from_rgba_unmultiplied(15, 177, 255, 100),
            highlight: Color32::from_rgb(255, 175, 50),
            line: Color32::from_rgba_unmultiplied(0, 0, 0, 37),
        }
    } else {
        Palette {
            dark: true,
            bg: grey(30),
            panel: grey(27),
            text: grey(240),
            faded: grey(110),
            superfaded: grey(60),
            full: grey(255),
            selected: Color32::from_rgba_unmultiplied(15, 177, 255, 160),
            highlight: Color32::from_rgb(255, 175, 50),
            line: Color32::from_rgba_unmultiplied(255, 255, 255, 25),
        }
    }
}

/// `a` ile `b` arasında doğrusal karışım (`t` = 0 → a, 1 → b).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

/// Algısal parlaklık, 0.0–1.0.
pub fn luma(c: Color32) -> f32 {
    (0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32) / 255.0
}

/// Kapaktan çıkan rengi koyu/açık zeminde okunur bir vurguya çevirir:
/// çok koyuysa beyaza, çok açıksa siyaha doğru çeker.
pub fn normalize_accent(c: Color32) -> Color32 {
    const MIN: f32 = 0.32;
    const MAX: f32 = 0.66;
    let l = luma(c);
    if l < MIN {
        mix(c, Color32::WHITE, (MIN - l) / (1.0 - l).max(0.01))
    } else if l > MAX {
        mix(c, Color32::BLACK, 1.0 - MAX / l)
    } else {
        c
    }
}

/// Üzerine beyaz yazı konacak, kapak renginden türeyen koyu bir zemin.
pub fn text_panel_color(accent: Color32) -> Color32 {
    let l = luma(accent);
    const MAX: f32 = 0.34;
    if l > MAX {
        mix(accent, Color32::BLACK, 1.0 - MAX / l)
    } else {
        accent
    }
}

pub fn apply(ctx: &egui::Context, kind: ThemeKind) {
    let mut style = egui::Style::default();
    // Seçilebilir etiketler satır tıklamalarını yutmasın.
    style.interaction.selectable_labels = false;

    if kind == ThemeKind::Classic {
        style.visuals.selection.bg_fill = Color32::from_rgb(110, 72, 24);
        style.visuals.selection.stroke.color = Color32::WHITE;
        ctx.set_style(style);
        return;
    }

    let p = palette(kind);
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.extreme_bg_color = if p.dark { grey(22) } else { grey(240) };
    v.faint_bg_color = alpha(p.text, 8);
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.window_rounding = 4.0_f32.into();
    v.menu_rounding = 3.0_f32.into();
    v.selection.bg_fill = p.selected;
    v.selection.stroke = Stroke::new(1.0_f32, p.full);
    v.hyperlink_color = p.highlight;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.rounding = 3.0_f32.into();
        state.bg_stroke = Stroke::NONE;
    }
    w.inactive.bg_fill = alpha(p.text, 18);
    w.inactive.weak_bg_fill = alpha(p.text, 14);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.hovered.bg_fill = alpha(p.text, 34);
    w.hovered.weak_bg_fill = alpha(p.text, 30);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.full);
    w.active.bg_fill = alpha(p.text, 55);
    w.active.weak_bg_fill = alpha(p.text, 50);
    w.active.fg_stroke = Stroke::new(1.0_f32, p.full);
    w.open.bg_fill = alpha(p.text, 34);
    w.open.weak_bg_fill = alpha(p.text, 30);
    w.open.fg_stroke = Stroke::new(1.0_f32, p.full);
    if kind.is_phone() {
        v.window_rounding = 16.0_f32.into();
        v.menu_rounding = 10.0_f32.into();
        v.text_cursor.stroke.color = p.highlight;
    }
    style.visuals = v;

    use egui::{FontFamily::Proportional, FontId, TextStyle};
    style.text_styles.insert(TextStyle::Heading, FontId::new(19.0, Proportional));
    style.text_styles.insert(TextStyle::Body, FontId::new(14.0, Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(14.0, Proportional));
    style.text_styles.insert(TextStyle::Small, FontId::new(12.0, Proportional));
    // Ferah yerleşim: öğeler, menü çubuğu ve düğmeler birbirine yapışmaz.
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.menu_margin = egui::Margin::symmetric(8.0, 6.0);
    style.spacing.interact_size = egui::vec2(40.0, 26.0);
    ctx.set_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_matches_eole_constants() {
        let d = palette(ThemeKind::ModernDark);
        assert_eq!(d.bg, Color32::from_gray(30));
        assert_eq!(d.text, Color32::from_gray(240));
        assert_eq!(d.faded, Color32::from_gray(110));
        assert_eq!(d.selected, Color32::from_rgba_unmultiplied(15, 177, 255, 160));
        assert_eq!(d.highlight, Color32::from_rgb(255, 175, 50));

        let l = palette(ThemeKind::ModernLight);
        assert_eq!((l.bg, l.text, l.faded), (Color32::from_gray(255), Color32::from_gray(0), Color32::from_gray(140)));
        assert!(!l.dark && d.dark);
    }

    #[test]
    fn mixing_and_luma() {
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.5), Color32::from_gray(128));
        assert_eq!(mix(Color32::RED, Color32::BLUE, 0.0), Color32::RED);
        assert_eq!(mix(Color32::RED, Color32::BLUE, 2.0), Color32::BLUE);
        assert!(luma(Color32::WHITE) > 0.99 && luma(Color32::BLACK) < 0.01);
    }

    #[test]
    fn accents_are_made_readable() {
        let dark = normalize_accent(Color32::from_rgb(10, 10, 20));
        let bright = normalize_accent(Color32::from_rgb(250, 250, 240));
        let fine = Color32::from_rgb(200, 60, 60);
        assert!((0.30..=0.68).contains(&luma(dark)), "{}", luma(dark));
        assert!((0.30..=0.68).contains(&luma(bright)), "{}", luma(bright));
        assert_eq!(normalize_accent(fine), fine);
        assert!(luma(text_panel_color(Color32::from_rgb(255, 230, 120))) <= 0.35);
    }

    #[test]
    fn theme_defaults_and_serde() {
        assert_eq!(ThemeKind::default(), ThemeKind::Glass);
        assert!(!ThemeKind::Classic.is_modern() && ThemeKind::ModernLight.is_modern());
        let json = serde_json::to_string(&ThemeKind::Classic).unwrap();
        assert_eq!(serde_json::from_str::<ThemeKind>(&json).unwrap(), ThemeKind::Classic);
        let glass = serde_json::to_string(&ThemeKind::Glass).unwrap();
        assert_eq!(glass, "\"Glass\"");
        assert_eq!(serde_json::from_str::<ThemeKind>(&glass).unwrap(), ThemeKind::Glass);
        assert_eq!(serde_json::from_str::<ThemeKind>("\"FutureLook\"").unwrap(), ThemeKind::default());
        assert_eq!(serde_json::from_str::<ThemeKind>("\"EoleDark\"").unwrap(), ThemeKind::ModernDark);
    }
}
