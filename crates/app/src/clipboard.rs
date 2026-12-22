//! Görseli panoya koyma. egui'nin bu sürümü panoya yalnızca yazı koyabilir.

/// 24 bitlik, alttan üste satırlı DIB: pano görselinin en yaygın biçimi.
fn dib(picture: &image::RgbImage) -> Vec<u8> {
    let (w, h) = picture.dimensions();
    let stride = (w as usize * 3).div_ceil(4) * 4;
    let mut out = Vec::with_capacity(40 + stride * h as usize);
    out.extend(40u32.to_le_bytes());
    out.extend((w as i32).to_le_bytes());
    out.extend((h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    // Sıkıştırma yok; kalan alanlar 0 olabilir.
    out.extend([0u8; 24]);
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let [r, g, b] = picture.get_pixel(x, y).0;
            out.extend([b, g, r]);
        }
        out.resize(start + stride, 0);
    }
    out
}

#[cfg(windows)]
pub fn copy_image(picture: &image::RgbImage) -> bool {
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_DIB: u32 = 8;
    let bytes = dib(picture);
    // SAFETY: ayrılan bellek `bytes` kadar büyüktür ve kopyalama sırasında kilitlidir.
    // Pano belleği kabul ederse sahibi Windows olur; etmezse burada serbest bırakılır.
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { return false };
        let target = GlobalLock(memory);
        if target.is_null() {
            let _ = GlobalFree(memory);
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast(), bytes.len());
        let _ = GlobalUnlock(memory);
        let mut given = false;
        if OpenClipboard(HWND::default()).is_ok() {
            given = EmptyClipboard().is_ok() && SetClipboardData(CF_DIB, HANDLE(memory.0)).is_ok();
            let _ = CloseClipboard();
        }
        if !given {
            let _ = GlobalFree(memory);
        }
        given
    }
}

#[cfg(not(windows))]
pub fn copy_image(picture: &image::RgbImage) -> bool {
    let _ = dib(picture);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_flipped_and_padded() {
        let mut picture = image::RgbImage::new(1, 2);
        picture.put_pixel(0, 0, image::Rgb([1, 2, 3]));
        picture.put_pixel(0, 1, image::Rgb([4, 5, 6]));
        let bytes = dib(&picture);
        assert_eq!(bytes.len(), 48);
        assert_eq!(bytes[40..], [6, 5, 4, 0, 3, 2, 1, 0]);
    }

    /// Panodakini ezdiği için yalnızca elle çalıştırılır: `cargo test copies -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn copies_to_the_clipboard() {
        use windows::Win32::Foundation::{HGLOBAL, HWND};
        use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
        use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        let picture = image::RgbImage::from_pixel(3, 2, image::Rgb([10, 20, 30]));
        assert!(copy_image(&picture));
        let wanted = dib(&picture);
        // SAFETY: pano verisi en az `wanted` kadardır ve okunurken kilitlidir.
        unsafe {
            OpenClipboard(HWND::default()).unwrap();
            let memory = HGLOBAL(GetClipboardData(8).unwrap().0);
            let bytes = std::slice::from_raw_parts(GlobalLock(memory) as *const u8, wanted.len());
            assert_eq!(bytes, wanted);
            let _ = GlobalUnlock(memory);
            let _ = CloseClipboard();
        }
    }
}
