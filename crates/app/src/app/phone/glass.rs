//! Cam yüzeyler: arkasındaki görüntüyü bulanıklaştıran, kenarında kıran ve
//! hafifçe renklendiren paneller. Ekran kartında çizilir: panelin altına o ana
//! kadar çizilenler bir dokuya kopyalanır, küçültülmüş kopyalarından (mipmap)
//! örneklenerek bulanıklaştırılır. Çalan ekranının hareketli renk zemini de buradadır.
//!
//! Ekran kartı gölgelendiriciyi derleyemezse yüzeyler düz (mat) çizilir.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui::{self, Color32, Rect, Rounding, Stroke, Ui};
use eframe::egui_glow::{self, ShaderVersion};
use eframe::glow::{self, HasContext as _};
use serde::{Deserialize, Serialize};

use super::draw::{alpha, shadow, WHITE};

/// Cam görünümünün ayarları.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlassSettings {
    /// Kapalıysa yüzeyler düz ve opaktır.
    pub clear: bool,
    /// Camın ne kadar koyu olduğu, 0–1.
    pub tint: f32,
    /// Oynatıcı çubuğu üstte değil altta dursun.
    pub bar_below: bool,
    /// Vurgu rengi çalan şarkının kapağından alınsın.
    pub cover_accent: bool,
    /// Hareketleri azalt.
    pub still: bool,
    /// Kenar çubuğu daraltılmış.
    pub narrow: bool,
}

impl Default for GlassSettings {
    fn default() -> Self {
        GlassSettings { clear: true, tint: 0.5, bar_below: false, cover_accent: false, still: false, narrow: false }
    }
}

/// Mat yüzeylerin rengi.
pub const MATTE: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x22);
/// Bulanıklığın yarıçapı (nokta).
const BLUR: f32 = 18.0;
/// Kenardaki kırılmanın genişliği (nokta).
const LENS: f32 = 14.0;

/// Gölgelendirici derlenemediyse açılır; sonraki kareler mat çizilir.
static BROKEN: AtomicBool = AtomicBool::new(false);

const VERTEX: &str = r"
const vec2 CORNERS[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
uniform vec2 u_size;
out vec2 v_pos;
void main() {
    vec2 p = CORNERS[gl_VertexID];
    v_pos = (p * 0.5 + 0.5) * u_size;
    gl_Position = vec4(p, 0.0, 1.0);
}
";

const PANE: &str = r"
uniform sampler2D u_back;
uniform vec2 u_size;
uniform vec2 u_offset;
uniform vec2 u_copy;
uniform vec4 u_tint;
uniform float u_radius;
uniform float u_blur;
uniform float u_lens;
uniform float u_px;
uniform float u_alpha;
in vec2 v_pos;
out vec4 f_color;

float box(vec2 p) {
    vec2 q = abs(p) - u_size * 0.5 + u_radius;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - u_radius;
}

void main() {
    vec2 p = v_pos - u_size * 0.5;
    float d = box(p);
    float inside = clamp(0.5 - d, 0.0, 1.0);
    vec2 n = vec2(box(p + vec2(1.0, 0.0)) - box(p - vec2(1.0, 0.0)), box(p + vec2(0.0, 1.0)) - box(p - vec2(0.0, 1.0)));
    n = n / max(length(n), 0.001);
    float edge = u_lens > 0.0 ? clamp(1.0 + d / u_lens, 0.0, 1.0) : 0.0;
    // Kenarda mercek gibi: görüntü panelin içine doğru bükülür.
    vec2 at = u_offset + v_pos - n * edge * edge * edge * u_lens * 1.6;
    float lod = log2(max(u_blur * 0.45, 1.0));
    vec3 sum = vec3(0.0);
    float total = 0.0;
    for (int i = 0; i < 24; i++) {
        float t = (float(i) + 0.5) / 24.0;
        float r = sqrt(t) * u_blur;
        float a = float(i) * 2.39996;
        float w = 1.0 - 0.6 * t;
        sum += textureLod(u_back, (at + vec2(cos(a), sin(a)) * r) / u_copy, lod).rgb * w;
        total += w;
    }
    vec3 c = sum / total;
    float grey = dot(c, vec3(0.299, 0.587, 0.114));
    c = max(mix(vec3(grey), c, 1.45), 0.0);
    c = mix(c, u_tint.rgb, u_tint.a);
    // İnce ışık çizgisi: ışık sol üstten gelir, karşı köşede zayıfça yansır.
    float rim = 1.0 - smoothstep(0.0, 1.2 * u_px, abs(d + 0.7 * u_px));
    float facing = dot(n, normalize(vec2(-0.45, 0.9)));
    c += rim * (0.10 + 0.24 * max(facing, 0.0) + 0.10 * max(-facing, 0.0)) * step(0.001, u_lens);
    c += edge * edge * 0.035 * max(facing, 0.0);
    float a = inside * u_alpha;
    f_color = vec4(c * a, a);
}
";

const FIELD: &str = r"
uniform vec2 u_size;
uniform vec4 u_base;
uniform vec4 u_a;
uniform vec4 u_b;
uniform vec4 u_c;
uniform float u_time;
uniform float u_alpha;
in vec2 v_pos;
out vec4 f_color;

float blob(vec2 uv, vec2 at, float r) {
    vec2 d = (uv - at) * vec2(u_size.x / u_size.y, 1.0);
    return exp(-dot(d, d) / (r * r));
}

void main() {
    vec2 uv = v_pos / u_size;
    float t = u_time;
    vec3 c = u_base.rgb;
    c = mix(c, u_a.rgb, u_a.a * blob(uv, vec2(0.18 + 0.12 * sin(t * 0.31), 0.78 + 0.10 * cos(t * 0.27)), 0.62));
    c = mix(c, u_b.rgb, u_b.a * blob(uv, vec2(0.82 + 0.10 * cos(t * 0.23), 0.70 + 0.14 * sin(t * 0.35)), 0.58));
    c = mix(c, u_c.rgb, u_c.a * blob(uv, vec2(0.52 + 0.20 * sin(t * 0.19 + 1.7), 0.12 + 0.12 * cos(t * 0.29)), 0.66));
    // Koyu geçişlerde şerit oluşmasın.
    float noise = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
    c += (noise - 0.5) / 255.0;
    f_color = vec4(c, 1.0) * u_alpha;
}
";

struct Programs {
    pane: glow::Program,
    field: glow::Program,
    vao: glow::VertexArray,
    copy: glow::Texture,
    max_side: i32,
}

thread_local! {
    // OpenGL nesneleri yalnızca arayüz iş parçacığında kullanılır.
    static PROGRAMS: RefCell<Option<Programs>> = const { RefCell::new(None) };
}

fn build(gl: &glow::Context, fragment: &str) -> Result<glow::Program, String> {
    let version = ShaderVersion::get(gl);
    if !version.is_new_shader_interface() {
        return Err("OpenGL too old".into());
    }
    let head = format!("{}precision highp float;\n", version.version_declaration());
    // SAFETY: geçerli OpenGL bağlamı egui'nin çizimi sırasında verilir.
    unsafe {
        let program = gl.create_program()?;
        for (kind, source) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, fragment)] {
            let shader = gl.create_shader(kind)?;
            gl.shader_source(shader, &format!("{head}{source}"));
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                return Err(gl.get_shader_info_log(shader));
            }
            gl.attach_shader(program, shader);
            gl.delete_shader(shader);
        }
        gl.link_program(program);
        if gl.get_program_link_status(program) {
            Ok(program)
        } else {
            Err(gl.get_program_info_log(program))
        }
    }
}

fn with_programs(gl: &glow::Context, draw: impl FnOnce(&Programs)) {
    if BROKEN.load(Ordering::Relaxed) {
        return;
    }
    PROGRAMS.with_borrow_mut(|slot| {
        if slot.is_none() {
            // SAFETY: `build` ile aynı.
            let made = unsafe {
                build(gl, PANE).and_then(|pane| {
                    let (field, vao, copy) = (build(gl, FIELD)?, gl.create_vertex_array()?, gl.create_texture()?);
                    Ok(Programs { pane, field, vao, copy, max_side: gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) })
                })
            };
            match made {
                Ok(programs) => *slot = Some(programs),
                Err(e) => {
                    eprintln!("Cam yüzey çizilemiyor, mat görünüm kullanılacak: {e}");
                    BROKEN.store(true, Ordering::Relaxed);
                }
            }
        }
        if let Some(programs) = slot {
            draw(programs);
        }
    });
}

fn rgba(c: Color32) -> [f32; 4] {
    [c.r(), c.g(), c.b(), c.a()].map(|v| v as f32 / 255.0)
}

/// Bir cam yüzeyin görünüşü.
#[derive(Clone, Copy)]
struct Look {
    radius: f32,
    blur: f32,
    lens: f32,
    tint: Color32,
    /// `tint` renginin oranı.
    strength: f32,
    alpha: f32,
}

fn paint_pane(gl: &glow::Context, info: &egui::PaintCallbackInfo, look: Look) {
    with_programs(gl, |p| {
        let view = info.viewport_in_pixels();
        let ppp = info.pixels_per_point;
        let [screen_w, screen_h] = info.screen_size_px.map(|v| v as i32);
        // Bulanıklık ve kırılma panelin dışından da örnek alır.
        // Mercek yoksa (buzlu başlık) dışarısı karışmasın diye yalnızca iç kısım kopyalanır.
        let margin = if look.lens > 0.0 { ((look.blur + look.lens * 1.6) * ppp).ceil() as i32 + 4 } else { -(look.radius * 0.35 * ppp) as i32 };
        let (x0, y0) = ((view.left_px - margin).max(0), (view.from_bottom_px - margin).max(0));
        let x1 = (view.left_px + view.width_px + margin).min(screen_w);
        let y1 = (view.from_bottom_px + view.height_px + margin).min(screen_h);
        let (w, h) = (x1 - x0, y1 - y0);
        if w < 1 || h < 1 || w > p.max_side || h > p.max_side {
            return;
        }
        let tint = rgba(look.tint);
        // SAFETY: yalnızca bu modülün oluşturduğu nesneler kullanılır; egui, geri
        // çağrıdan sonra kendi durumunu yeniden kurar.
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(p.copy));
            gl.copy_tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB, x0, y0, w, h, 0);
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            gl.generate_mipmap(glow::TEXTURE_2D);

            gl.use_program(Some(p.pane));
            let at = |name: &str| gl.get_uniform_location(p.pane, name);
            gl.uniform_1_i32(at("u_back").as_ref(), 0);
            gl.uniform_2_f32(at("u_size").as_ref(), view.width_px as f32, view.height_px as f32);
            gl.uniform_2_f32(at("u_offset").as_ref(), (view.left_px - x0) as f32, (view.from_bottom_px - y0) as f32);
            gl.uniform_2_f32(at("u_copy").as_ref(), w as f32, h as f32);
            gl.uniform_4_f32(at("u_tint").as_ref(), tint[0], tint[1], tint[2], look.strength);
            gl.uniform_1_f32(at("u_radius").as_ref(), look.radius * ppp);
            gl.uniform_1_f32(at("u_blur").as_ref(), look.blur * ppp);
            gl.uniform_1_f32(at("u_lens").as_ref(), look.lens * ppp);
            gl.uniform_1_f32(at("u_px").as_ref(), ppp);
            gl.uniform_1_f32(at("u_alpha").as_ref(), look.alpha);
            gl.bind_vertex_array(Some(p.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
        }
    });
}

fn add_pane(ui: &Ui, rect: Rect, look: Look) {
    let callback = egui_glow::CallbackFn::new(move |info, painter| paint_pane(painter.gl(), &info, look));
    ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(callback) });
}

/// Yüzen cam panel: gölge, bulanık zemin ve ince ışık çizgisi. `t`: beliriş (0–1).
pub fn pane(ui: &Ui, settings: &GlassSettings, rect: Rect, radius: f32, t: f32) {
    if t <= 0.0 || !rect.is_positive() {
        return;
    }
    if t >= 1.0 {
        shadow(ui, rect, radius, 26.0);
    }
    if !settings.clear || BROKEN.load(Ordering::Relaxed) {
        ui.painter().rect_filled(rect, radius, MATTE.gamma_multiply(t));
        ui.painter().rect_stroke(rect.shrink(0.5), radius, Stroke::new(1.0_f32, alpha(WHITE, (22.0 * t) as u8)));
        return;
    }
    let strength = 0.16 + 0.60 * settings.tint.clamp(0.0, 1.0);
    let tint = Color32::from_rgb(0x1A, 0x1A, 0x1F);
    add_pane(ui, rect, Look { radius, blur: BLUR, lens: LENS.min(radius), tint, strength, alpha: t });
}

/// Neredeyse renksiz küçük cam (kapağın üstündeki çal düğmesi).
pub fn clear_pane(ui: &Ui, settings: &GlassSettings, rect: Rect, radius: f32) {
    if !settings.clear || BROKEN.load(Ordering::Relaxed) {
        ui.painter().rect_filled(rect, radius, alpha(Color32::BLACK, 150));
        return;
    }
    add_pane(ui, rect, Look { radius, blur: 7.0, lens: 9.0, tint: Color32::BLACK, strength: 0.22, alpha: 1.0 });
}

/// Altındaki görüntüyü yalnızca bulanıklaştırıp koyulaştırır (sanatçı sayfasının başlığı).
pub fn frost(ui: &Ui, settings: &GlassSettings, rect: Rect, radius: f32) {
    if !settings.clear || BROKEN.load(Ordering::Relaxed) {
        ui.painter().rect_filled(rect, Rounding::same(radius), alpha(Color32::BLACK, 170));
        return;
    }
    add_pane(ui, rect, Look { radius, blur: 46.0, lens: 0.0, tint: Color32::BLACK, strength: 0.42, alpha: 1.0 });
}

/// Üç rengin yumuşakça karıştığı zemin. `strength`: renklerin gücü (0–1).
pub fn field(ui: &Ui, rect: Rect, base: Color32, colors: [Color32; 3], strength: f32, time: f64, alpha: f32) {
    if BROKEN.load(Ordering::Relaxed) {
        ui.painter().rect_filled(rect, 0.0, crate::theme::mix(base, colors[0], strength * 0.35).gamma_multiply(alpha));
        return;
    }
    let time = (time % 3600.0) as f32;
    let callback = egui_glow::CallbackFn::new(move |info, painter| {
        let gl = painter.gl();
        with_programs(gl, |p| {
            let view = info.viewport_in_pixels();
            let base = rgba(base);
            // SAFETY: `paint_pane` ile aynı.
            unsafe {
                gl.use_program(Some(p.field));
                let at = |name: &str| gl.get_uniform_location(p.field, name);
                gl.uniform_2_f32(at("u_size").as_ref(), view.width_px as f32, view.height_px as f32);
                gl.uniform_4_f32(at("u_base").as_ref(), base[0], base[1], base[2], 1.0);
                for (name, color) in ["u_a", "u_b", "u_c"].into_iter().zip(colors) {
                    let c = rgba(color);
                    gl.uniform_4_f32(at(name).as_ref(), c[0], c[1], c[2], strength);
                }
                gl.uniform_1_f32(at("u_time").as_ref(), time);
                gl.uniform_1_f32(at("u_alpha").as_ref(), alpha);
                gl.bind_vertex_array(Some(p.vao));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                gl.bind_vertex_array(None);
            }
        });
    });
    ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(callback) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_settings_fall_back_to_the_defaults() {
        let saved: GlassSettings = serde_json::from_str(r#"{"tint":0.2,"bar_below":true}"#).unwrap();
        assert_eq!(saved, GlassSettings { tint: 0.2, bar_below: true, ..Default::default() });
        assert!(saved.clear && !saved.cover_accent);
    }
}
