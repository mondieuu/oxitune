//! Kurma ve kaldırma mantığı (arayüzden bağımsız, test edilebilir).
//!
//! Kurulum kullanıcıya özeldir (`%LOCALAPPDATA%\Programs\Oxitune`): yönetici
//! yetkisi gerekmez ve uygulama kendi klasörüne yazabildiği için ayarlar
//! (`oxitune-data`) güncellemelerde korunur.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

pub const APP_NAME: &str = "Oxitune";
pub const EXE_NAME: &str = "oxitune.exe";
pub const UNINSTALLER_NAME: &str = "uninstall.exe";
/// Uygulamanın ayar, kütüphane ve önbelleklerini tuttuğu klasör.
pub const DATA_DIR: &str = "oxitune-data";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_URL: &str = "https://github.com/mondieuu/oxitune";
const REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Oxitune";

static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));
const PAYLOAD_LEN: usize = include!(concat!(env!("OUT_DIR"), "/payload.len"));

/// Gömülü uygulamanın açılmış boyutu (bayt); kurucu yüksüz derlendiyse 0.
pub fn payload_size() -> usize {
    PAYLOAD_LEN
}

fn payload() -> Result<Vec<u8>, String> {
    if PAYLOAD_LEN == 0 {
        return Err(crate::t(
            "This installer was built without the application inside it.",
            "Bu kurucu, uygulama içinde olmadan derlenmiş.",
        )
        .into());
    }
    let data = miniz_oxide::inflate::decompress_to_vec(PAYLOAD)
        .map_err(|e| format!("{}: {e:?}", crate::t("The installer is damaged", "Kurucu bozuk")))?;
    if data.len() != PAYLOAD_LEN {
        return Err(crate::t("The installer is damaged", "Kurucu bozuk").into());
    }
    Ok(data)
}

#[derive(Debug, Clone)]
pub struct Options {
    pub dir: PathBuf,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
    /// "Uygulamalar ve özellikler" listesine kaydet (testlerde kapatılır).
    pub register: bool,
    /// Dosya başka bir işlem tarafından kullanılıyorsa en fazla bu kadar bekle
    /// (güncelleme sırasında uygulama kapanırken).
    pub wait_for_unlock: Duration,
}

pub fn default_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Programs").join(APP_NAME)
}

/// Daha önce kurulmuşsa kurulum klasörü.
pub fn existing_dir() -> Option<PathBuf> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(REG_PATH).ok()?;
    let dir: String = key.get_value("InstallLocation").ok()?;
    let dir = PathBuf::from(dir);
    dir.join(EXE_NAME).is_file().then_some(dir)
}

pub fn app_exe(dir: &Path) -> PathBuf {
    dir.join(EXE_NAME)
}

/// `from` dosyasını `to` yerine koyar; dosya kullanımdaysa süre dolana kadar dener.
fn replace_file(from: &Path, to: &Path, wait: Duration) -> Result<(), String> {
    let started = Instant::now();
    loop {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if started.elapsed() < wait => {
                let _ = e;
                std::thread::sleep(Duration::from_millis(300));
            }
            Err(e) => {
                let _ = std::fs::remove_file(from);
                return Err(format!(
                    "{} ({e})",
                    crate::t(
                        "Could not replace the file. Is Oxitune still running? Close it and try again.",
                        "Dosya değiştirilemedi. Oxitune hâlâ açık mı? Kapatıp tekrar deneyin.",
                    )
                ));
            }
        }
    }
}

pub fn install(opts: &Options, progress: &mut dyn FnMut(f32, &str)) -> Result<(), String> {
    use crate::t;
    progress(0.05, t("Preparing…", "Hazırlanıyor…"));
    std::fs::create_dir_all(&opts.dir).map_err(|e| format!("{} ({e})", t("Could not create the folder", "Klasör oluşturulamadı")))?;

    progress(0.15, t("Unpacking…", "Açılıyor…"));
    let data = payload()?;

    progress(0.4, t("Copying files…", "Dosyalar kopyalanıyor…"));
    let tmp = opts.dir.join(format!("{EXE_NAME}.new"));
    std::fs::write(&tmp, &data).map_err(|e| format!("{} ({e})", t("Could not write the file", "Dosya yazılamadı")))?;
    replace_file(&tmp, &app_exe(&opts.dir), opts.wait_for_unlock)?;

    progress(0.65, t("Adding the uninstaller…", "Kaldırıcı ekleniyor…"));
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let uninstaller = opts.dir.join(UNINSTALLER_NAME);
    if me != uninstaller {
        let tmp = opts.dir.join(format!("{UNINSTALLER_NAME}.new"));
        std::fs::copy(&me, &tmp).map_err(|e| format!("{} ({e})", t("Could not write the file", "Dosya yazılamadı")))?;
        replace_file(&tmp, &uninstaller, opts.wait_for_unlock)?;
    }

    progress(0.8, t("Creating shortcuts…", "Kısayollar oluşturuluyor…"));
    let exe = app_exe(&opts.dir);
    if opts.start_menu_shortcut {
        crate::shortcut::create(crate::shortcut::Place::StartMenu, &exe).map_err(|e| e.to_string())?;
    }
    if opts.desktop_shortcut {
        crate::shortcut::create(crate::shortcut::Place::Desktop, &exe).map_err(|e| e.to_string())?;
    }

    if opts.register {
        progress(0.92, t("Registering the app…", "Uygulama kaydediliyor…"));
        register(&opts.dir, (data.len() * 2 / 1024) as u32).map_err(|e| e.to_string())?;
    }
    progress(1.0, t("Done", "Bitti"));
    Ok(())
}

fn register(dir: &Path, size_kb: u32) -> io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(REG_PATH)?;
    let exe = app_exe(dir);
    let uninstaller = dir.join(UNINSTALLER_NAME);
    key.set_value("DisplayName", &APP_NAME)?;
    key.set_value("DisplayVersion", &VERSION)?;
    key.set_value("Publisher", &APP_NAME)?;
    key.set_value("InstallLocation", &dir.to_string_lossy().to_string())?;
    key.set_value("DisplayIcon", &exe.to_string_lossy().to_string())?;
    key.set_value("UninstallString", &format!("\"{}\" --uninstall", uninstaller.display()))?;
    key.set_value("URLInfoAbout", &REPO_URL)?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    key.set_value("EstimatedSize", &size_kb)?;
    Ok(())
}

fn unregister() {
    let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(REG_PATH);
}

/// Kaldırır. `delete_data`: ayarlar, kütüphane ve önbellekler de silinir.
/// `touch_system`: kısayolları siler ve "Uygulamalar ve özellikler" kaydını kaldırır
/// (testlerde kapatılır).
/// Çalışan `uninstall.exe` kendini silemez; bu yüzden son temizlik, kaldırıcı
/// kapandıktan sonra çalışan küçük bir komutla yapılır.
pub fn uninstall(
    dir: &Path,
    delete_data: bool,
    touch_system: bool,
    progress: &mut dyn FnMut(f32, &str),
) -> Result<(), String> {
    use crate::t;
    progress(0.1, t("Removing files…", "Dosyalar siliniyor…"));
    let exe = app_exe(dir);
    let started = Instant::now();
    while exe.exists() {
        match std::fs::remove_file(&exe) {
            Ok(()) => break,
            Err(_) if started.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(300)),
            Err(e) => {
                return Err(format!(
                    "{} ({e})",
                    t(
                        "Could not remove Oxitune. Is it still running? Close it and try again.",
                        "Oxitune kaldırılamadı. Hâlâ açık mı? Kapatıp tekrar deneyin.",
                    )
                ))
            }
        }
    }

    if touch_system {
        progress(0.5, t("Removing shortcuts…", "Kısayollar siliniyor…"));
        crate::shortcut::remove(crate::shortcut::Place::StartMenu);
        crate::shortcut::remove(crate::shortcut::Place::Desktop);
    }

    if delete_data {
        progress(0.7, t("Deleting your settings and library…", "Ayarlarınız ve kütüphaneniz siliniyor…"));
        let _ = std::fs::remove_dir_all(dir.join(DATA_DIR));
    }
    if touch_system {
        progress(0.85, t("Unregistering…", "Kayıt siliniyor…"));
        unregister();
    }
    schedule_cleanup(dir);
    progress(1.0, t("Done", "Bitti"));
    Ok(())
}

/// Kaldırıcı kapandıktan sonra `uninstall.exe`'yi ve (boşsa) klasörü siler.
/// Kullanıcı verisi korunduysa klasör doluysa kalır.
fn schedule_cleanup(dir: &Path) {
    use std::os::windows::process::CommandExt;
    let script = format!(
        "/C ping 127.0.0.1 -n 3 >nul & del /f /q \"{}\" & rmdir \"{}\"",
        dir.join(UNINSTALLER_NAME).display(),
        dir.display()
    );
    // CREATE_NO_WINDOW
    let _ = std::process::Command::new("cmd").raw_arg(script).creation_flags(0x0800_0000).spawn();
}

/// Uygulamayı kurucudan bağımsız (ayrı bir işlem olarak) başlatır.
pub fn launch(dir: &Path) {
    use std::os::windows::process::CommandExt;
    // DETACHED_PROCESS
    let _ = std::process::Command::new(app_exe(dir)).current_dir(dir).creation_flags(0x0000_0008).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oxitune-installer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn default_dir_is_per_user() {
        let dir = default_dir();
        assert!(dir.ends_with(r"Programs\Oxitune"), "{dir:?}");
    }

    #[test]
    fn replace_file_swaps_and_reports_failures() {
        let dir = temp_dir("replace");
        std::fs::create_dir_all(&dir).unwrap();
        let (new, old) = (dir.join("a.new"), dir.join("a"));
        std::fs::write(&old, "eski").unwrap();
        std::fs::write(&new, "yeni").unwrap();
        replace_file(&new, &old, Duration::ZERO).unwrap();
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "yeni");
        assert!(!new.exists());
        // Kaynak yoksa hata verir ve beklemez.
        assert!(replace_file(&dir.join("yok"), &old, Duration::ZERO).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn installs_and_uninstalls_without_touching_the_system() {
        if payload_size() == 0 {
            eprintln!("uygulama exe'si gömülü değil; atlandı");
            return;
        }
        let dir = temp_dir("full");
        let opts = Options {
            dir: dir.clone(),
            desktop_shortcut: false,
            start_menu_shortcut: false,
            register: false,
            wait_for_unlock: Duration::ZERO,
        };
        let mut steps = Vec::new();
        install(&opts, &mut |p, _| steps.push(p)).unwrap();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]), "ilerleme geriye gitmemeli: {steps:?}");
        assert_eq!(steps.last(), Some(&1.0));

        let exe = std::fs::read(app_exe(&dir)).unwrap();
        assert_eq!(exe.len(), payload_size(), "yüklenen dosya gömülenle aynı boyutta olmalı");
        assert_eq!(&exe[..2], b"MZ", "geçerli bir exe olmalı");
        assert!(dir.join(UNINSTALLER_NAME).is_file());

        // Güncelleme: üstüne yeniden kurulur, ayarlar korunur.
        std::fs::create_dir_all(dir.join(DATA_DIR)).unwrap();
        std::fs::write(dir.join(DATA_DIR).join("state.json"), "{}").unwrap();
        install(&opts, &mut |_, _| {}).unwrap();
        assert!(dir.join(DATA_DIR).join("state.json").is_file());

        // Kaldırma: ayarlar istenmedikçe korunur.
        uninstall(&dir, false, false, &mut |_, _| {}).unwrap();
        assert!(!app_exe(&dir).exists());
        assert!(dir.join(DATA_DIR).join("state.json").is_file());
        uninstall(&dir, true, false, &mut |_, _| {}).unwrap();
        assert!(!dir.join(DATA_DIR).exists());
        std::thread::sleep(Duration::from_millis(100));
        std::fs::remove_dir_all(&dir).ok();
    }
}
