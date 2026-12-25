//! Saving a run's report in both forms: Markdown for a person and JSON for a script, written side
//! by side through the temp-file writer the other exports use. One chosen name fixes the stem; a
//! name that already ends in either form keeps that half and takes the other beside it.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use verilume::jobs::{CancelToken, Progress};
use verilume::report::Report;

use super::filter_panel::file_name;
use super::i18n::{tr, trf};
use super::tasks::{self, TaskOutcome};
use super::{same_path, VerilumeApp};

/// The two files a chosen name stands for. A JSON name names the JSON half; any other name names
/// the Markdown half, with its extension replaced when it does not end in `.md`.
pub(crate) fn pair_paths(chosen: &Path) -> (PathBuf, PathBuf) {
    verilume::report::pair_paths(chosen)
}

fn open_document(app: &VerilumeApp, path: &Path) -> bool {
    app.docs
        .iter()
        .any(|d| d.path.as_deref().is_some_and(|open| same_path(open, path)))
}

/// Runs `build` on a worker and saves what it returns as the Markdown and JSON pair of `target`.
/// The build runs on the worker too, so a report over fifty thousand audit rows is not formatted
/// between two frames.
pub(crate) fn spawn_save(
    app: &mut VerilumeApp,
    target: &Path,
    build: impl FnOnce() -> Report + Send + 'static,
) -> u64 {
    let (md, json_path) = pair_paths(target);
    app.spawn_task(
        tr("Saving").to_string(),
        move |_: &Progress, _: &CancelToken| {
            let report = build();
            write_pair(&report, &md, &json_path)
        },
    )
}

/// Asks for the report's name and saves the pair where it says. The two files are refused when
/// either is open in Verilume, because writing over a document the window holds would lose its
/// place and its undo steps.
pub(crate) fn save_with_dialog(
    app: &mut VerilumeApp,
    title: &str,
    stem: &str,
    build: impl FnOnce() -> Report + Send + 'static,
) -> Option<u64> {
    let target = app.pick_output_file(title, &format!("{stem}.md"))?;
    let (md, json_path) = pair_paths(&target);
    if open_document(app, &md) || open_document(app, &json_path) {
        app.error = Some(tr("That file is open in Verilume. Choose another file.").into());
        return None;
    }
    Some(spawn_save(app, &target, build))
}

fn write_pair(report: &Report, md: &Path, json_path: &Path) -> TaskOutcome {
    let md_text = report.markdown();
    let json_value = report.json();
    let mut json_text =
        serde_json::to_string_pretty(&json_value).unwrap_or_else(|_| json_value.to_string());
    json_text.push('\n');
    let wrote = tasks::write_via_temp(md, |w| {
        w.write_all(md_text.as_bytes())?;
        Ok(Some(trf(
            "Report saved to {file}.",
            &[("file", &file_name(md))],
        )))
    });
    if !matches!(wrote, TaskOutcome::Done { .. }) {
        return wrote;
    }
    let wrote = tasks::write_via_temp(json_path, |w| {
        w.write_all(json_text.as_bytes())?;
        Ok(Some(trf(
            "Report saved to {file}.",
            &[("file", &file_name(json_path))],
        )))
    });
    match wrote {
        TaskOutcome::Done { .. } => TaskOutcome::Done {
            message: trf(
                "Report saved to {file}.",
                &[(
                    "file",
                    &format!("{} + {}", file_name(md), file_name(json_path)),
                )],
            ),
            open: Some(md.to_path_buf()),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_pair_keeps_one_stem_for_both_forms() {
        assert_eq!(
            pair_paths(Path::new("a.md")),
            (PathBuf::from("a.md"), PathBuf::from("a.json"))
        );
        assert_eq!(
            pair_paths(Path::new("a.json")),
            (PathBuf::from("a.md"), PathBuf::from("a.json"))
        );
        assert_eq!(
            pair_paths(Path::new("a")),
            (PathBuf::from("a.md"), PathBuf::from("a.json"))
        );
        assert_eq!(
            pair_paths(Path::new("a.txt")),
            (PathBuf::from("a.md"), PathBuf::from("a.json"))
        );
    }
}
