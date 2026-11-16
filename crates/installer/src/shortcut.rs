//! Başlat menüsü ve masaüstü kısayolları (`IShellLink`).

use std::path::{Path, PathBuf};

use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Desktop,
    StartMenu,
}

fn folder(place: Place) -> Option<PathBuf> {
    let id = match place {
        Place::Desktop => &FOLDERID_Desktop,
        Place::StartMenu => &FOLDERID_Programs,
    };
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.as_ptr() as *const _));
        text.map(PathBuf::from)
    }
}

/// Kısayol dosyasının yolu (klasör bulunamazsa `None`).
pub fn path(place: Place) -> Option<PathBuf> {
    folder(place).map(|dir| dir.join(format!("{}.lnk", crate::install::APP_NAME)))
}

pub fn create(place: Place, exe: &Path) -> Result<(), windows::core::Error> {
    let Some(file) = path(place) else { return Ok(()) };
    unsafe {
        // Çağıran iş parçacığında COM yoksa başlatılır; zaten varsa hata yok sayılır.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_os_str()))?;
        if let Some(dir) = exe.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
        link.SetDescription(&HSTRING::from("Oxitune"))?;
        let persist: IPersistFile = link.cast()?;
        persist.Save(&HSTRING::from(file.as_os_str()), true)?;
    }
    Ok(())
}

pub fn remove(place: Place) {
    if let Some(file) = path(place) {
        let _ = std::fs::remove_file(file);
    }
}
