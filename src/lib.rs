//! Verilume core: file access, encodings, line index, piece table, search, replace and save.
//! Nothing in this crate depends on the GUI; `main.rs` hosts the egui front end.

// The byte loops keep `chunks_exact`: with Rust 1.100, `as_chunks` was about 3% slower in
// `encoding::count_byte` (4.72 against 4.87 GB/s) and in the diff's line hash (4.2 against
// 4.3 GB/s) over a 1 GiB buffer.
#![allow(clippy::chunks_exact_to_as_chunks)]

pub mod ai;
pub mod ansi;
pub mod attribution;
pub mod bench_report;
pub mod bindiff;
pub mod brackets;
pub mod case;
pub mod chat_check;
pub mod codec;
pub mod column_edit;
pub mod columnar;
pub mod correlate;
pub mod csv;
pub mod csv_chart;
pub mod csv_check;
pub mod csv_diff;
pub mod csv_expr;
pub mod csv_fix;
pub mod csv_join;
pub mod csv_pivot;
pub mod csv_rows;
pub mod decompress;
pub mod diff;
pub mod duplicates;
pub mod encoding;
pub mod extract;
pub mod extsort;
pub mod fields;
pub mod file;
pub mod filter;
pub mod find_files;
pub mod fix_journal;
pub mod folder_diff;
pub mod fsops;
pub mod gaps;
pub mod headless;
pub mod histogram;
pub mod index;
pub mod index_cache;
pub mod jobs;
pub mod json;
pub mod json_check;
pub mod json_diff;
pub mod json_fields;
pub mod json_findings;
pub mod json_fix;
pub mod jsonq;
pub mod keydiff;
pub mod large_alloc;
pub mod limits;
pub mod lines;
pub mod log_compare;
pub mod logformat;
pub mod loglevel;
pub mod logsources;
pub mod markdown;
pub mod mcp;
pub mod merge;
pub mod near_dup;
pub mod net_proxy;
pub mod patch;
pub mod patterns;
pub mod pdf;
pub mod pipe;
pub mod print;
pub mod proposal;
pub mod readback;
pub mod redact;
pub mod remote;
pub mod rename;
pub mod repair;
pub mod repair_workshop;
pub mod replace;
pub mod replace_files;
pub mod report;
#[cfg(test)]
mod robustness;
pub mod s3;
pub mod save;
pub mod search;
pub mod setdiff;
pub mod settings_file;
pub mod similarity;
pub mod smart_alerts;
mod spill;
pub mod split;
pub mod sqldump;
pub mod sqlite;
pub mod startup;
pub mod stats;
pub mod sysinfo;
pub mod table_export;
pub mod template;
pub mod text;
pub mod textops;
pub mod timestamp;
pub mod trace;
pub mod unified;
pub mod update;
pub mod watch;
pub mod witness;
pub mod workspace;
pub mod xml;

/// A block at or above `large_alloc::MAP_THRESHOLD` is mapped on its own and released whole, so a
/// transient buffer an index build or a replace run needed returns to the operating system when
/// that work ends rather than when an arena decides. Installed only where the effect was measured.
#[cfg(any(target_os = "macos", windows))]
#[global_allocator]
static ALLOC: large_alloc::LargeBlocks = large_alloc::LargeBlocks;

/// Reads the environment variable `VERILUME_<name>`, or the name older releases used,
/// `BIGTEXT_<name>`, when the first is not set.
pub fn env_var(name: &str) -> Option<std::ffi::OsString> {
    ["VERILUME_", "BIGTEXT_"]
        .into_iter()
        .find_map(|prefix| std::env::var_os(format!("{prefix}{name}")))
}

/// [`env_var`] as text; values that are not UTF-8 are skipped.
pub fn env_string(name: &str) -> Option<String> {
    ["VERILUME_", "BIGTEXT_"]
        .into_iter()
        .find_map(|prefix| std::env::var(format!("{prefix}{name}")).ok())
}

/// Tests that ask a volume how much is left in it. The answer comes from one process-wide variable,
/// so every such test, in whichever module it lives, takes the same lock while it holds one.
#[cfg(test)]
pub(crate) mod test_space {
    static HELD: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Runs `body` with the volume answering `free` bytes whatever the disk actually holds, and puts
    /// the answer back afterwards, including when `body` panics.
    pub(crate) fn with_free<T>(free: u64, body: impl FnOnce() -> T) -> T {
        let held = HELD.lock().unwrap_or_else(|p| p.into_inner());
        std::env::set_var("VERILUME_FAKE_FREE", free.to_string());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
        std::env::remove_var("VERILUME_FAKE_FREE");
        drop(held);
        r.unwrap_or_else(|p| std::panic::resume_unwind(p))
    }
}

#[cfg(test)]
mod packaging_tests {
    const MANIFEST: &str = include_str!("../assets/verilume.exe.manifest");
    const BUILD_RS: &str = include_str!("../build.rs");
    const CARGO_TOML: &str = include_str!("../Cargo.toml");

    #[test]
    fn windows_binaries_embed_a_long_path_aware_manifest() {
        let compact = MANIFEST.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(compact.contains(
            "<assembly xmlns=\"urn:schemas-microsoft-com:asm.v1\" manifestVersion=\"1.0\">"
        ));
        assert!(compact.contains(
            "<longPathAware xmlns=\"http://schemas.microsoft.com/SMI/2016/WindowsSettings\">\
             true</longPathAware>"
        ));
        assert!(
            compact.contains("<requestedExecutionLevel level=\"asInvoker\" uiAccess=\"false\"/>")
        );
        assert!(compact.contains("<supportedOS Id=\"{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}\"/>"));
        assert!(BUILD_RS.contains(".set_manifest(include_str!(\"assets/verilume.exe.manifest\"))"));
        assert!(BUILD_RS.contains("cargo:rerun-if-changed=assets/verilume.exe.manifest"));
        assert!(CARGO_TOML.contains("\"/assets/verilume.exe.manifest\""));
    }
}

#[cfg(all(test, windows))]
mod windows_resource_tests {
    use windows_sys::Win32::System::LibraryLoader::{
        FindResourceW, LoadResource, LockResource, SizeofResource,
    };

    #[test]
    fn the_running_windows_binary_embeds_the_long_path_manifest() {
        const RT_MANIFEST: u16 = 24;
        let res = unsafe {
            FindResourceW(
                std::ptr::null_mut(),
                1 as *const u16,
                RT_MANIFEST as *const u16,
            )
        };
        assert!(!res.is_null(), "the executable has no application manifest");
        let size = unsafe { SizeofResource(std::ptr::null_mut(), res) } as usize;
        let data = unsafe { LockResource(LoadResource(std::ptr::null_mut(), res)) };
        assert!(!data.is_null(), "the manifest resource could not be read");
        let text = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), size) };
        let text = String::from_utf8_lossy(text);
        let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            compact.contains(
                "<longPathAware xmlns=\"http://schemas.microsoft.com/SMI/2016/WindowsSettings\">\
                 true</longPathAware>"
            ),
            "manifest: {compact}"
        );
    }
}
