//! Embeds the application icon and version information into the Windows executables, so
//! Explorer, the "Open with Verilume" context-menu entry and the taskbar show the Verilume icon, and
//! tells the build which winit it links.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(vendored_winit)");
    // The published crate drops the `[patch.crates-io]` table, so `vendor/winit` is what says whether
    // the two macOS fixes in that copy are in this build.
    let vendored = std::path::Path::new("vendor/winit/Cargo.toml").exists();
    if vendored {
        println!("cargo:rerun-if-changed=vendor/winit/Cargo.toml");
        println!("cargo:rustc-cfg=vendored_winit");
    } else if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!(
            "cargo:warning=linking the published winit: opening a document from Finder and the \
             punctuation a Chinese or Japanese input method inserts without composing need the copy \
             in vendor/winit, which a published crate drops along with its [patch] table. The release \
             binaries, and an install from the repository, keep both."
        );
    }
    println!("cargo:rerun-if-changed=assets/verilume.ico");
    println!("cargo:rerun-if-changed=assets/verilume.exe.manifest");
    // docs.rs builds documentation on Linux without a resource compiler.
    let docs_rs = std::env::var_os("DOCS_RS").is_some();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && !docs_rs {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/verilume.ico")
            .set_manifest(include_str!("assets/verilume.exe.manifest"))
            .set("FileDescription", "Verilume")
            .set("ProductName", "Verilume")
            .set("CompanyName", "Verilume contributors")
            .set(
                "LegalCopyright",
                "Copyright (c) 2026 Verilume contributors; \
                 BigText Copyright (c) 2026 Erkin Pardayev, MIT license",
            );
        if let Err(e) = res.compile() {
            panic!("embedding Windows resources failed: {e}");
        }
    }
}
