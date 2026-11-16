//! Uygulama logosu: koyu yuvarlak köşeli bir zemin üzerinde, nota başı yerine
//! bir yerinden açık ince beyaz halka; halkadan yükselen sap ve akıcı bir
//! bayrak. Tek bir geometriden hem çalışma anındaki pencere simgesi hem de
//! derleme sırasında exe simgesi (`.res`) üretilir; ayrıca `PNG` ve `ICO`
//! dosyaları dışa aktarılabilir.
//!
//! Bu dosya yalnızca `std` kullanır: `build.rs` de `#[path]` ile içine alır.
#![allow(dead_code)]

/// Zemin ve çizgi renkleri.
pub const TILE: [u8; 3] = [28, 28, 30];
pub const MARK: [u8; 3] = [245, 245, 245];

/// Zeminin köşe yarıçapı (birim kareye göre).
const TILE_RADIUS: f32 = 0.225;
/// Halka merkezi, orta çizgi yarıçapı ve çizgi kalınlığı.
const RING_CENTER: (f32, f32) = (0.4125, 0.61);
const RING_RADIUS: f32 = 0.185;
const STROKE: f32 = 0.075;
/// Halkadaki boşluk: üst-sol yönde, ±GAP_HALF açıyla.
const GAP_CENTER: f32 = -2.356_194_5; // -135°, ekran koordinatlarında üst-sol
const GAP_HALF: f32 = 0.33; // ≈ 19°

struct Geometry {
    /// Sap ve bayrağı oluşturan doğru parçaları.
    segments: Vec<((f32, f32), (f32, f32))>,
    /// Halkanın iki ucundaki yuvarlak uç noktaları.
    caps: [(f32, f32); 2],
}

fn geometry() -> Geometry {
    let stem_x = RING_CENTER.0 + RING_RADIUS;
    let stem_top = (stem_x, 0.21);
    let mut segments = vec![((stem_x, RING_CENTER.1), stem_top)];

    // Bayrak: sapın tepesinden sağa ve aşağı akan kübik Bezier.
    let p = [stem_top, (stem_x + 0.075, 0.25), (stem_x + 0.19, 0.32), (stem_x + 0.19, 0.46)];
    let point = |t: f32| {
        let u = 1.0 - t;
        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        (
            w[0] * p[0].0 + w[1] * p[1].0 + w[2] * p[2].0 + w[3] * p[3].0,
            w[0] * p[0].1 + w[1] * p[1].1 + w[2] * p[2].1 + w[3] * p[3].1,
        )
    };
    const STEPS: usize = 28;
    for i in 0..STEPS {
        segments.push((point(i as f32 / STEPS as f32), point((i + 1) as f32 / STEPS as f32)));
    }

    let cap = |angle: f32| (RING_CENTER.0 + RING_RADIUS * angle.cos(), RING_CENTER.1 + RING_RADIUS * angle.sin());
    Geometry { segments, caps: [cap(GAP_CENTER - GAP_HALF), cap(GAP_CENTER + GAP_HALF)] }
}

fn segment_distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let len2 = abx * abx + aby * aby;
    let t = if len2 == 0.0 { 0.0 } else { (((p.0 - a.0) * abx + (p.1 - a.1) * aby) / len2).clamp(0.0, 1.0) };
    let (cx, cy) = (a.0 + abx * t, a.1 + aby * t);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

/// [-π, π] aralığındaki açı farkı.
fn angle_difference(a: f32, b: f32) -> f32 {
    let mut d = (a - b) % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    } else if d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

fn in_mark(g: &Geometry, p: (f32, f32)) -> bool {
    let half = STROKE / 2.0;
    let (dx, dy) = (p.0 - RING_CENTER.0, p.1 - RING_CENTER.1);
    let radius = (dx * dx + dy * dy).sqrt();
    if (radius - RING_RADIUS).abs() <= half && angle_difference(dy.atan2(dx), GAP_CENTER).abs() > GAP_HALF {
        return true;
    }
    if g.caps.iter().any(|c| ((p.0 - c.0).powi(2) + (p.1 - c.1).powi(2)).sqrt() <= half) {
        return true;
    }
    g.segments.iter().any(|(a, b)| segment_distance(p, *a, *b) <= half)
}

fn in_tile(p: (f32, f32)) -> bool {
    let inner = 0.5 - TILE_RADIUS;
    let dx = ((p.0 - 0.5).abs() - inner).max(0.0);
    let dy = ((p.1 - 0.5).abs() - inner).max(0.0);
    p.0 >= 0.0 && p.0 <= 1.0 && p.1 >= 0.0 && p.1 <= 1.0 && dx * dx + dy * dy <= TILE_RADIUS * TILE_RADIUS
}

/// `size` × `size` piksellik RGBA (ardışık, doğrudan alfa) görüntü. Kenarlar
/// 4×4 alt örnekleme ile yumuşatılır.
pub fn render_rgba(size: usize) -> Vec<u8> {
    const SUB: usize = 4;
    let g = geometry();
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut r, mut gr, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let p = (
                        (x as f32 + (sx as f32 + 0.5) / SUB as f32) / size as f32,
                        (y as f32 + (sy as f32 + 0.5) / SUB as f32) / size as f32,
                    );
                    let color = if !in_tile(p) {
                        continue;
                    } else if in_mark(&g, p) {
                        MARK
                    } else {
                        TILE
                    };
                    r += color[0] as f32;
                    gr += color[1] as f32;
                    b += color[2] as f32;
                    a += 1.0;
                }
            }
            let n = (SUB * SUB) as f32;
            if a == 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                out.extend_from_slice(&[
                    (r / a).round() as u8,
                    (gr / a).round() as u8,
                    (b / a).round() as u8,
                    (a / n * 255.0).round() as u8,
                ]);
            }
        }
    }
    out
}

// ------------------------------------------------------------------ PNG

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in data {
        a = (a + *byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// RGBA görüntüyü PNG olarak kodlar. Sıkıştırma yoktur ("stored" deflate
/// blokları): dosyalar büyük ama kod kısa ve bağımlılıksızdır.
pub fn png(size: usize, rgba: &[u8]) -> Vec<u8> {
    assert_eq!(rgba.len(), size * size * 4);
    let mut raw = Vec::with_capacity(size * (size * 4 + 1));
    for row in rgba.chunks(size * 4) {
        raw.push(0); // süzgeç yok
        raw.extend_from_slice(row);
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, block) in blocks.iter().enumerate() {
        zlib.push(u8::from(i + 1 == blocks.len()));
        zlib.extend_from_slice(&(block.len() as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(size as u32).to_be_bytes());
    ihdr.extend_from_slice(&(size as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bit, RGBA
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

pub fn png_at(size: usize) -> Vec<u8> {
    png(size, &render_rgba(size))
}

// ------------------------------------------------------------------ ICO ve Windows kaynağı

/// `.ico` dosyası (Vista ve sonrası: PNG kodlu girdiler).
pub fn ico(sizes: &[usize]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes.iter().map(|s| png_at(*s)).collect();
    let mut out = vec![0, 0, 1, 0];
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (size, image) in sizes.iter().zip(&images) {
        let dim = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += image.len() as u32;
    }
    for image in images {
        out.extend_from_slice(&image);
    }
    out
}

fn push_resource(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes()); // başlık boyutu
    out.extend_from_slice(&[0xFF, 0xFF]);
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&[0xFF, 0xFF]);
    out.extend_from_slice(&name.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // veri sürümü
    out.extend_from_slice(&0x1030u16.to_le_bytes()); // bellek bayrakları
    out.extend_from_slice(&0x0409u16.to_le_bytes()); // dil: en-US
    out.extend_from_slice(&0u32.to_le_bytes()); // sürüm
    out.extend_from_slice(&0u32.to_le_bytes()); // özellikler
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

/// Derlenmiş Windows kaynak dosyası (`.res`): exe'ye gömülecek simge grubu.
/// Dosya gezgini ve görev çubuğu bu simgeyi kullanır.
pub fn win_res(sizes: &[usize]) -> Vec<u8> {
    let mut out = Vec::new();
    push_resource(&mut out, 0, 0, &[]); // zorunlu boş ilk girdi
    let mut group = vec![0, 0, 1, 0];
    group.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    for (i, size) in sizes.iter().enumerate() {
        let image = png_at(*size);
        let id = (i + 1) as u16;
        push_resource(&mut out, 3, id, &image); // RT_ICON
        let dim = if *size >= 256 { 0 } else { *size as u8 };
        group.extend_from_slice(&[dim, dim, 0, 0, 1, 0, 32, 0]);
        group.extend_from_slice(&(image.len() as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    push_resource(&mut out, 14, 1, &group); // RT_GROUP_ICON
    out
}

/// Vektör sürüm: aynı geometrinin SVG karşılığı.
pub fn svg() -> String {
    let (cx, cy) = RING_CENTER;
    let at = |angle: f32| (cx + RING_RADIUS * angle.cos(), cy + RING_RADIUS * angle.sin());
    let (start, end) = (at(GAP_CENTER + GAP_HALF), at(GAP_CENTER - GAP_HALF));
    let stem_x = cx + RING_RADIUS;
    let s = 512.0;
    let f = |v: f32| format!("{:.2}", v * s);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <rect width="512" height="512" rx="{rx}" fill="#{tile}"/>
  <g fill="none" stroke="#{mark}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round">
    <path d="M {sx} {sy} A {r} {r} 0 1 1 {ex} {ey}"/>
    <path d="M {stx} {cy} L {stx} {top} C {c1x} {c1y} {c2x} {c2y} {fx} {fy}"/>
  </g>
</svg>
"##,
        rx = f(TILE_RADIUS),
        tile = format!("{:02x}{:02x}{:02x}", TILE[0], TILE[1], TILE[2]),
        mark = format!("{:02x}{:02x}{:02x}", MARK[0], MARK[1], MARK[2]),
        w = f(STROKE),
        sx = f(start.0),
        sy = f(start.1),
        ex = f(end.0),
        ey = f(end.1),
        r = f(RING_RADIUS),
        stx = f(stem_x),
        cy = f(cy),
        top = f(0.21),
        c1x = f(stem_x + 0.075),
        c1y = f(0.25),
        c2x = f(stem_x + 0.19),
        c2y = f(0.32),
        fx = f(stem_x + 0.19),
        fy = f(0.46),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(buf: &[u8], size: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * size + x) * 4;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    }

    #[test]
    fn checksums_match_known_values() {
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn tile_corners_are_transparent_and_the_mark_is_white() {
        let n = 128;
        let img = render_rgba(n);
        assert_eq!(img.len(), n * n * 4);
        assert_eq!(pixel(&img, n, 0, 0)[3], 0, "yuvarlak köşe saydam olmalı");
        assert_eq!(pixel(&img, n, 4, n / 2), [TILE[0], TILE[1], TILE[2], 255], "zemin");

        // Halkanın alt noktası beyaz.
        let (cx, cy) = RING_CENTER;
        let bottom = pixel(&img, n, (cx * n as f32) as usize, ((cy + RING_RADIUS) * n as f32) as usize);
        assert_eq!(bottom, [MARK[0], MARK[1], MARK[2], 255]);
        // Sapın ortası beyaz, bayrağın ucu dolu.
        let stem_x = ((cx + RING_RADIUS) * n as f32) as usize;
        assert_eq!(pixel(&img, n, stem_x, (0.4 * n as f32) as usize)[0], MARK[0]);
    }

    #[test]
    fn the_ring_is_open_where_the_gap_is() {
        let n = 128;
        let img = render_rgba(n);
        let (cx, cy) = RING_CENTER;
        let on_ring = |angle: f32| {
            let (x, y) = (cx + RING_RADIUS * angle.cos(), cy + RING_RADIUS * angle.sin());
            pixel(&img, n, (x * n as f32) as usize, (y * n as f32) as usize)
        };
        assert_eq!(on_ring(GAP_CENTER), [TILE[0], TILE[1], TILE[2], 255], "boşluk zemin renginde");
        assert_eq!(on_ring(GAP_CENTER + 1.5)[0], MARK[0], "boşluğun dışı halka");
    }

    #[test]
    fn png_has_valid_structure() {
        let data = png_at(16);
        assert_eq!(&data[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&data[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(data[16..20].try_into().unwrap()), 16);
        assert_eq!(&data[data.len() - 8..data.len() - 4], b"IEND");
    }

    #[test]
    fn ico_and_resource_describe_every_size() {
        let sizes = [16, 32, 256];
        let icon = ico(&sizes);
        assert_eq!(&icon[..6], &[0, 0, 1, 0, 3, 0]);
        assert_eq!(icon[6], 16);
        assert_eq!(icon[6 + 16 * 2], 0, "256 piksel 0 olarak yazılır");
        let first_offset = u32::from_le_bytes(icon[18..22].try_into().unwrap()) as usize;
        assert_eq!(&icon[first_offset..first_offset + 4], &[0x89, b'P', b'N', b'G']);

        let res = win_res(&sizes);
        // İlk girdi boş, başlık 32 bayt.
        assert_eq!(&res[..8], &[0, 0, 0, 0, 32, 0, 0, 0]);
        assert_eq!(res.len() % 4, 0);
        assert!(res.windows(4).filter(|w| *w == [0x89, b'P', b'N', b'G']).count() >= 3);
    }

    #[test]
    fn svg_mentions_both_strokes() {
        let svg = svg();
        assert!(svg.starts_with("<svg") && svg.contains("viewBox=\"0 0 512 512\""));
        assert_eq!(svg.matches("<path").count(), 2);
    }

    /// Logo dosyalarını `assets/` klasörüne yazar:
    /// `cargo test -p oxitune export_logo_assets -- --ignored`
    #[test]
    #[ignore]
    fn export_logo_assets() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("logo.svg"), svg()).unwrap();
        std::fs::write(dir.join("logo-512.png"), png_at(512)).unwrap();
        std::fs::write(dir.join("logo.ico"), ico(&[16, 24, 32, 48, 64, 128, 256])).unwrap();
    }
}
