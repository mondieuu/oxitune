//! Rust'ın `gnullvm` araç zinciri kendi bağlayıcısıyla gelir ama yalnızca
//! birkaç Windows içe aktarma kitaplığı içerir (kernel32, user32, …).
//! Bazı bağımlılıklar `-lopengl32`, `-lgdi32` gibi kitaplıkları adıyla ister;
//! bu kitaplıkların sembolleri zaten `windows` crate'inin getirdiği
//! `libwindows.*.a` içinde bulunduğundan, bağlayıcının "kitaplık bulunamadı"
//! demesini önlemek için aynı adlarla boş arşivler üretmek yeterlidir.
//! Tam bir MinGW/MSVC kurulumunda bu adım hiçbir şey yapmaz.

use std::{env, fs, path::PathBuf};

// Uygulama logosu: exe simgesi için Windows kaynağı buradan üretilir.
#[path = "src/logo.rs"]
mod logo;

const STUBBED: &[&str] = &["opengl32", "shell32", "gdi32", "advapi32", "msimg32", "winspool"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/logo.rs");
    let var = |name: &str| env::var(name).unwrap_or_default();

    // Gezgin ve görev çubuğunda görünen exe simgesi (yalnızca Windows).
    if var("CARGO_CFG_TARGET_OS") == "windows" {
        let res = PathBuf::from(var("OUT_DIR")).join("icon.res");
        fs::write(&res, logo::win_res(&[16, 24, 32, 48, 64, 128, 256])).expect("simge kaynağı yazılamadı");
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }
    let gnullvm = var("CARGO_CFG_TARGET_OS") == "windows"
        && var("CARGO_CFG_TARGET_ENV") == "gnu"
        && var("CARGO_CFG_TARGET_ABI") == "llvm";
    if !gnullvm {
        return;
    }
    let out = PathBuf::from(var("OUT_DIR")).join("stub-libs");
    fs::create_dir_all(&out).expect("stub klasörü oluşturulamadı");
    for name in STUBBED {
        // Üyesi olmayan geçerli bir `ar` arşivi.
        fs::write(out.join(format!("lib{name}.a")), b"!<arch>\n").expect("stub yazılamadı");
    }
    println!("cargo:rustc-link-search=native={}", out.display());
}
