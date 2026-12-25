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

fn report_texts(report: &Report) -> (String, String) {
    let md_text = report.markdown();
    let json_value = report.json();
    let mut json_text =
        serde_json::to_string_pretty(&json_value).unwrap_or_else(|_| json_value.to_string());
    json_text.push('\n');
    (md_text, json_text)
}

/// Runs `build` on a worker and saves what it returns as the Markdown and JSON pair of `target`.
/// The build runs on the worker too, so a report over fifty thousand audit rows is not formatted
/// between two frames.
pub(crate) fn spawn_save(
    app: &mut VerilumeApp,
    target: &Path,
    build: impl FnOnce() -> Report + Send + 'static,
) -> u64 {
    spawn_save_pair(app, target, move || report_texts(&build()))
}

/// Runs `build` on a worker and saves the two texts it returns as the Markdown and JSON pair of
/// `target`, the Markdown first and the JSON beside it.
pub(crate) fn spawn_save_pair(
    app: &mut VerilumeApp,
    target: &Path,
    build: impl FnOnce() -> (String, String) + Send + 'static,
) -> u64 {
    let (md, json_path) = pair_paths(target);
    app.spawn_task(
        tr("Saving").to_string(),
        move |_: &Progress, _: &CancelToken| {
            let (md_text, json_text) = build();
            write_texts(&md, &md_text, &json_path, &json_text)
        },
    )
}

/// Refuses a target whose Markdown or JSON half is open in Verilume, then saves the pair there.
/// Writing over a document the window holds would lose its place and its undo steps.
pub(crate) fn save_pair_to(
    app: &mut VerilumeApp,
    target: &Path,
    build: impl FnOnce() -> (String, String) + Send + 'static,
) -> Option<u64> {
    let (md, json_path) = pair_paths(target);
    if open_document(app, &md) || open_document(app, &json_path) {
        app.error = Some(tr("That file is open in Verilume. Choose another file.").into());
        return None;
    }
    Some(spawn_save_pair(app, target, build))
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
    save_pair_to(app, &target, move || report_texts(&build()))
}

fn write_texts(md: &Path, md_text: &str, json_path: &Path, json_text: &str) -> TaskOutcome {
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
    fn a_text_pair_writes_both_halves_and_leaves_no_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("incident.md");
        let (md, json_path) = pair_paths(&target);
        let outcome = write_texts(
            &md,
            "# Incident\n",
            &json_path,
            "{\"kind\":\"verilume.case-report\"}\n",
        );
        match outcome {
            TaskOutcome::Done { open, .. } => assert_eq!(open.as_deref(), Some(md.as_path())),
            TaskOutcome::Failed(e) => panic!("{e}"),
            _ => panic!("unexpected outcome"),
        }
        assert_eq!(std::fs::read_to_string(&md).unwrap(), "# Incident\n");
        assert_eq!(
            std::fs::read_to_string(&json_path).unwrap(),
            "{\"kind\":\"verilume.case-report\"}\n"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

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
