//! Repair engine pieces shared by the application and library callers.

// The byte loops keep `chunks_exact`: with Rust 1.100, `as_chunks` was about 3% slower in
// `encoding::count_byte` (4.72 against 4.87 GB/s) and in the diff's line hash (4.2 against
// 4.3 GB/s) over a 1 GiB buffer.
#![allow(clippy::chunks_exact_to_as_chunks)]
// Library callers reach the engine through the facade; the lower-level modules are only all used
// when the Verilume application enables `internal`.
#![cfg_attr(not(feature = "internal"), allow(dead_code, unused_imports))]

macro_rules! engine_modules {
    ($($name:ident),* $(,)?) => {
        $(
            #[cfg(feature = "internal")]
            pub mod $name;
            #[cfg(not(feature = "internal"))]
            pub(crate) mod $name;
        )*
    };
}

engine_modules!(
    ansi,
    attribution,
    codec,
    column_edit,
    csv,
    csv_check,
    csv_expr,
    csv_fix,
    decompress,
    encoding,
    extsort,
    file,
    filter,
    find_files,
    fix_journal,
    fsops,
    index,
    index_cache,
    json,
    json_check,
    json_fields,
    json_fix,
    limits,
    lines,
    progress,
    readback,
    rename,
    repair_workshop,
    replace,
    replace_files,
    save,
    search,
    similarity,
    spill,
    sysinfo,
    text,
    textops,
    timestamp,
    witness,
    worker,
);

mod api;
pub use api::{
    repair, undo, Cancel, CancelFlag, Counts, CsvOverrides, FixOptions, Mode, ProofStatus,
    QuarantineOutcome, QuarantineReport, Repair, Row, RowStatus, Skips, Totals, UndoReport,
    UndoRow, UndoStatus, WorkshopReport,
};

pub(crate) mod env;

/// Tests that ask a volume how much is left in it. The answer comes from one process-wide
/// variable, so every such test in the crate takes the same lock while it holds one.
#[cfg(test)]
pub(crate) mod test_space {
    static HELD: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Runs `body` with the volume answering `free` bytes, and puts the answer back after.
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
pub(crate) mod test_support {
    /// How many times more fuzz inputs to try, from `VERILUME_FUZZ_ROUNDS`.
    pub(crate) fn rounds(n: u64) -> u64 {
        let k = crate::env::env_string("FUZZ_ROUNDS")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1);
        n * k.max(1)
    }
}
