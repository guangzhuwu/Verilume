//! A copy of the facts a bug report needs — version, platform, update backend, where settings live
//! and the last error — made to be pasted by hand. Nothing is uploaded, no file contents are read,
//! and the error text is redacted before it reaches the clipboard.

use verilume::redact::{self, Options, Redactor};

use super::extras;

/// How many lines of the last error the copy carries, and how many characters in all.
const ERROR_LINES: usize = 3;
const ERROR_CHARS: usize = 240;

/// The text Help → Copy diagnostics puts on the clipboard.
pub(crate) fn current(error: Option<&str>) -> String {
    let config = match extras::state_file() {
        Some(p) => verilume::file::display_path(&p),
        None => "not saved (VERILUME_NO_STATE)".to_string(),
    };
    compose(
        env!("CARGO_PKG_VERSION"),
        &verilume::sysinfo::platform_text(),
        verilume::update::local_backend(),
        &config,
        error,
    )
}

/// The copy assembled from fixed facts, so a test can hand it what it wants to check.
pub(crate) fn compose(
    version: &str,
    platform: &str,
    backend: &str,
    config: &str,
    error: Option<&str>,
) -> String {
    format!(
        "Verilume diagnostics\n\
         version: {version}\n\
         platform: {platform}\n\
         update backend: {backend}\n\
         config: {config}\n\
         recent error: {}\n\
         local only: this text stays on this machine and was not uploaded.\n",
        error_summary(error)
    )
}

/// The last error in a few lines, with secrets hidden and a length a chat window can take.
fn error_summary(error: Option<&str>) -> String {
    let Some(error) = error else {
        return "none".to_string();
    };
    let Ok(mut redactor) = Redactor::new(&Options::default(), redact::random_salt()) else {
        return "hidden (could not be prepared for copying)".to_string();
    };
    let mut lines: Vec<String> = Vec::new();
    for line in error.lines().filter(|l| !l.trim().is_empty()) {
        let mut out = Vec::new();
        redactor.line(line.as_bytes(), &mut out);
        lines.push(String::from_utf8_lossy(&out).into_owned());
        if lines.len() == ERROR_LINES {
            break;
        }
    }
    if lines.is_empty() {
        return "none".to_string();
    }
    let joined = lines.join(" / ");
    if joined.chars().count() > ERROR_CHARS {
        let cut: String = joined.chars().take(ERROR_CHARS).collect();
        format!("{cut}…")
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_names_the_facts_and_hides_a_token() {
        let token = format!("ghp_{}", "A".repeat(36));
        let text = compose(
            "9.8.7",
            "macos / aarch64",
            "archive replacement",
            "/example/home/Verilume/state.txt",
            Some(&format!(
                "upload failed: Authorization: Bearer secret-value {token}\n\
                 second line\nthird\nfourth"
            )),
        );
        assert!(text.contains("version: 9.8.7"), "{text:?}");
        assert!(text.contains("platform: macos / aarch64"), "{text:?}");
        assert!(
            text.contains("update backend: archive replacement"),
            "{text:?}"
        );
        assert!(
            text.contains("config: /example/home/Verilume/state.txt"),
            "{text:?}"
        );
        assert!(text.contains("recent error: upload failed:"), "{text:?}");
        assert!(text.contains("<token-"), "{text:?}");
        assert!(!text.contains(&token), "the token leaked: {text:?}");
        assert!(
            !text.contains("secret-value"),
            "the bearer leaked: {text:?}"
        );
        assert!(
            !text.contains("fourth"),
            "the copy kept more than three lines: {text:?}"
        );
    }

    #[test]
    fn copy_says_when_there_was_no_error() {
        let text = compose("1.2.3", "linux / x86_64", "manual download", "none", None);
        assert!(text.contains("recent error: none"), "{text:?}");
        assert!(text.contains("not uploaded") || text.contains("stays on this machine"));
    }
}
