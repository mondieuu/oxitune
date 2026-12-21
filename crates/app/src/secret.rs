//! Sunucu oturum belirtecini diske yazmadan önce Windows'un DPAPI'siyle
//! şifreler: veri klasörü başkasına kopyalansa da belirteç okunamaz, çünkü
//! yalnızca aynı Windows kullanıcısı açabilir.

#[cfg(windows)]
mod imp {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
    }

    /// Windows'un ayırdığı çıktıyı kopyalar ve serbest bırakır.
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() {
            return Vec::new();
        }
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(out.pbData as *mut _));
        data
    }

    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: girdi çağrı boyunca yaşar; çıktı `take` ile serbest bırakılır.
        unsafe {
            CryptProtectData(&blob(data), PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
            Some(take(out))
        }
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: yukarıdaki ile aynı.
        unsafe {
            CryptUnprotectData(&blob(data), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
            Some(take(out))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        Some(data.to_vec())
    }
    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        Some(data.to_vec())
    }
}

/// Metni şifreler ve onaltılık yazıyla döndürür.
pub fn seal(text: &str) -> Option<String> {
    imp::protect(text.as_bytes()).map(|data| data.iter().map(|b| format!("{b:02x}")).collect())
}

/// `seal` çıktısını açar; başka bir kullanıcıya aitse ya da bozuksa `None`.
pub fn open(sealed: &str) -> Option<String> {
    if !sealed.is_ascii() || sealed.len() % 2 != 0 {
        return None;
    }
    let data: Option<Vec<u8>> =
        (0..sealed.len()).step_by(2).map(|i| u8::from_str_radix(&sealed[i..i + 2], 16).ok()).collect();
    String::from_utf8(imp::unprotect(&data?)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let sealed = seal("belirteç-123").unwrap();
        // Çıktı onaltılık yazıldığından açık metin de o biçimde aranır.
        let plain: String = "belirteç-123".bytes().map(|b| format!("{b:02x}")).collect();
        assert!(!sealed.contains(&plain));
        assert_eq!(open(&sealed).as_deref(), Some("belirteç-123"));
        assert_eq!(open("zz"), None);
        assert_eq!(open("abc"), None);
        assert_eq!(open("00ff"), None);
    }
}
