//! Workspace / corpus mode: a persistent metadata manifest for a folder of many small files,
//! incremental reads of that manifest, bounded parallel search over its entries, and corpus stats.
//!
//! The manifest is JSON Lines so a corpus of a million files can be written and read without
//! loading it into memory. The first line is a header naming the root; every later line is one
//! file's relative path, size and modification time. Search checks each entry against the file
//! on disk and reports changed, missing, binary and unreadable files rather than hiding them.
//!
//! Three files make up the mode: `manifest` owns the format and everything that compares an index
//! with a folder or with another index, `search` owns the parallel search over its entries, and
//! `audit` asks the other question of the same entries, which files cannot be trusted. Both walks
//! share one per-file measuring so that they cannot disagree about what a changed or binary file.

mod audit;
mod manifest;
mod search;

pub use audit::*;
pub use manifest::*;
pub use search::*;

pub const DEFAULT_MAX_FILES: u64 = 1_000_000;
pub const DEFAULT_LIMIT: usize = 1000;
pub const MAX_JOBS: usize = 64;

/// A file's modification time in whole seconds, or `None` when the filesystem does not report one.
pub(crate) fn mtime_secs(md: &std::fs::Metadata) -> Option<u64> {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

/// A file's modification time in nanoseconds, which is what tells two writes in the same second
/// apart. `None` before 1970 or when the filesystem reports no timestamp at all.
pub(crate) fn mtime_ns(md: &std::fs::Metadata) -> Option<u64> {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
}
