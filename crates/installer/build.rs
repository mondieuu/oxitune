//! Kurulum programının derleme betiği:
//!
//! * Uygulamanın exe'sini (`OXITUNE_PAYLOAD` ya da `target/release/oxitune.exe`)
//!   sıkıştırıp kurucunun içine gömer.
//! * Kurucunun kendi simgesini (uygulama logosu) Windows kaynağı olarak ekler.
//! * `gnullvm` araç zincirinde eksik içe aktarma kitaplıkları için boş
//!   arşivler üretir (uygulamanın `build.rs` dosyasıyla aynı yöntem).

use std::{env, fs, path::PathBuf};

#[path = "../app/src/logo.rs"]
mod logo;

const STUBBED: &[&str] = &["opengl32", "shell32", "gdi32", "advapi32", "msimg32", "winspool"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../app/src/logo.rs");
    println!("cargo:rerun-if-env-changed=OXITUNE_PAYLOAD");
    let var = |name: &str| env::var(name).unwrap_or_default();
    let out = PathBuf::from(var("OUT_DIR"));

    let payload_path = match env::var("OXITUNE_PAYLOAD") {
        Ok(path) => PathBuf::from(path),
        Err(_) => PathBuf::from(var("CARGO_MANIFEST_DIR")).join("../../target/release/oxitune.exe"),
    };
    println!("cargo:rerun-if-changed={}", payload_path.display());
    let data = fs::read(&payload_path).unwrap_or_else(|_| {
        println!(
            "cargo:warning=uygulama exe'si bulunamadı ({}); kurucu yüklenecek dosya olmadan derleniyor. \
             Önce `cargo build --release -p oxitune` çalıştırın.",
            payload_path.display()
        );
        Vec::new()
    });
    fs::write(out.join("payload.bin"), miniz_oxide::deflate::compress_to_vec(&data, 9)).expect("yük yazılamadı");
    fs::write(out.join("payload.len"), data.len().to_string()).expect("yük boyutu yazılamadı");

    if var("CARGO_CFG_TARGET_OS") == "windows" {
        let res = out.join("icon.res");
        fs::write(&res, logo::win_res(&[16, 24, 32, 48, 64, 128, 256])).expect("simge kaynağı yazılamadı");
        println!("cargo:rustc-link-arg-bins={}", res.display());
    }

    let gnullvm = var("CARGO_CFG_TARGET_OS") == "windows"
        && var("CARGO_CFG_TARGET_ENV") == "gnu"
        && var("CARGO_CFG_TARGET_ABI") == "llvm";
    if gnullvm {
        let stubs = out.join("stub-libs");
        fs::create_dir_all(&stubs).expect("stub klasörü oluşturulamadı");
        for name in STUBBED {
            fs::write(stubs.join(format!("lib{name}.a")), b"!<arch>\n").expect("stub yazılamadı");
        }
        println!("cargo:rustc-link-search=native={}", stubs.display());
    }
}
