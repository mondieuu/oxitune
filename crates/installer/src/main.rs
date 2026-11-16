//! Oxitune kurulum programı. Bu tek dosya hem kurucu hem kaldırıcıdır
//! (`uninstall.exe` olarak kurulum klasörüne kopyalanır) ve uygulamanın kendini
//! güncellemesi için sessiz modda da çalışır.
//!
//! ```text
//! oxitune-setup.exe                  arayüzle kur
//! oxitune-setup.exe --uninstall      arayüzle kaldır
//! oxitune-setup.exe --silent         arayüzsüz kur   (kısa: /S)
//! oxitune-setup.exe --update         uygulama kapanınca üstüne kur ve yeniden başlat
//! seçenekler: --dir <klasör> --no-shortcuts --no-register --no-launch --delete-data --lang en|tr
//! ```
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;
#[path = "../../app/src/logo.rs"]
mod logo;
mod shortcut;
mod ui;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static TURKISH: AtomicBool = AtomicBool::new(false);

/// Kurucunun dili (Windows'un arayüz diline göre ya da `--lang` ile).
pub fn t(en: &'static str, tr: &'static str) -> &'static str {
    if TURKISH.load(Ordering::Relaxed) {
        tr
    } else {
        en
    }
}

pub fn is_turkish() -> bool {
    TURKISH.load(Ordering::Relaxed)
}

fn windows_ui_is_turkish() -> bool {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    // Birincil dil kimliği: Türkçe = 0x1F
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x1F }
}

#[derive(Debug, Default, PartialEq)]
pub struct Cli {
    pub silent: bool,
    pub update: bool,
    pub uninstall: bool,
    pub dir: Option<PathBuf>,
    pub no_shortcuts: bool,
    pub no_register: bool,
    pub no_launch: bool,
    pub delete_data: bool,
    pub lang: Option<String>,
}

pub fn parse_args(args: impl IntoIterator<Item = String>) -> Cli {
    let mut cli = Cli::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_lowercase().as_str() {
            "--silent" | "/s" | "/silent" | "-s" => cli.silent = true,
            "--update" => {
                cli.update = true;
                cli.silent = true;
            }
            "--uninstall" | "/uninstall" => cli.uninstall = true,
            "--dir" | "/dir" => cli.dir = args.next().map(PathBuf::from),
            "--no-shortcuts" => cli.no_shortcuts = true,
            "--no-register" => cli.no_register = true,
            "--no-launch" => cli.no_launch = true,
            "--delete-data" => cli.delete_data = true,
            "--lang" => cli.lang = args.next(),
            _ => {}
        }
    }
    cli
}

fn is_uninstaller_exe() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(install::UNINSTALLER_NAME)))
        .unwrap_or(false)
}

/// Arayüzsüz çalışma: çıkış kodu 0 başarı, 1 hata.
fn run_silent(cli: &Cli) -> i32 {
    let mut progress = |_: f32, _: &str| {};
    if cli.uninstall {
        let dir = cli
            .dir
            .clone()
            .or_else(install::existing_dir)
            .or_else(|| std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())));
        let Some(dir) = dir else { return 1 };
        return i32::from(install::uninstall(&dir, cli.delete_data, !cli.no_register, &mut progress).is_err());
    }

    let existing = install::existing_dir();
    let dir = cli.dir.clone().or(existing.clone()).unwrap_or_else(install::default_dir);
    let opts = install::Options {
        dir: dir.clone(),
        // Güncellemede kullanıcının kısayol tercihine dokunulmaz.
        desktop_shortcut: !cli.update && !cli.no_shortcuts,
        start_menu_shortcut: !cli.update && !cli.no_shortcuts,
        register: !cli.no_register,
        // Güncelleme, uygulamanın kapanmasını bekler.
        wait_for_unlock: Duration::from_secs(if cli.update { 60 } else { 5 }),
    };
    match install::install(&opts, &mut progress) {
        Ok(()) => {
            if !cli.no_launch {
                install::launch(&dir);
            }
            0
        }
        Err(_) => 1,
    }
}

fn main() {
    let cli = parse_args(std::env::args().skip(1));
    let turkish = match cli.lang.as_deref() {
        Some("tr") => true,
        Some(_) => false,
        None => windows_ui_is_turkish(),
    };
    TURKISH.store(turkish, Ordering::Relaxed);

    if cli.silent {
        std::process::exit(run_silent(&cli));
    }
    if let Err(e) = ui::run(cli) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_flags_in_any_case_and_style() {
        assert_eq!(parse(&[]), Cli::default());
        assert!(parse(&["/S"]).silent && parse(&["--SILENT"]).silent);
        let update = parse(&["--update"]);
        assert!(update.update && update.silent, "güncelleme sessizdir");
        assert!(parse(&["--uninstall", "--delete-data"]).delete_data);
        let full = parse(&["--silent", "--dir", r"C:\Oxi tune", "--no-shortcuts", "--no-register", "--no-launch", "--lang", "tr"]);
        assert_eq!(full.dir, Some(PathBuf::from(r"C:\Oxi tune")));
        assert!(full.no_shortcuts && full.no_register && full.no_launch);
        assert_eq!(full.lang.as_deref(), Some("tr"));
        // Bilinmeyen bağımsız değişkenler yok sayılır.
        assert_eq!(parse(&["--bilinmeyen", "x"]), Cli::default());
        // Değeri eksik --dir çökmez.
        assert_eq!(parse(&["--dir"]).dir, None);
    }

    #[test]
    fn language_helper_follows_the_flag() {
        TURKISH.store(false, Ordering::Relaxed);
        assert_eq!(t("Install", "Kur"), "Install");
        TURKISH.store(true, Ordering::Relaxed);
        assert_eq!(t("Install", "Kur"), "Kur");
        TURKISH.store(false, Ordering::Relaxed);
    }
}
