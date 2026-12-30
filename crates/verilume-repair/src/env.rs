//! Environment lookups shared by the repair engine's helpers.

/// Reads `VERILUME_<name>`, or the older `BIGTEXT_<name>` when the first is not set.
pub(crate) fn env_var(name: &str) -> Option<std::ffi::OsString> {
    ["VERILUME_", "BIGTEXT_"]
        .into_iter()
        .find_map(|prefix| std::env::var_os(format!("{prefix}{name}")))
}

/// [`env_var`] as text; values that are not UTF-8 are skipped.
pub(crate) fn env_string(name: &str) -> Option<String> {
    ["VERILUME_", "BIGTEXT_"]
        .into_iter()
        .find_map(|prefix| std::env::var(format!("{prefix}{name}")).ok())
}
