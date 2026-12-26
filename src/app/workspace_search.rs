//! The search half of the workspace window: one pattern over the files a manifest names, run on a
//! worker through `verilume::workspace::search` so the window and the terminal give the same hits
//! in the same order. The rows are grouped under the file that holds them; a hit opens the file at
//! its line in the main editor, and a file heading opens the file itself. Nothing here writes.

use std::path::{Path, PathBuf};

use egui::FontId;
use verilume::file::display_path;
use verilume::find_files;
use verilume::jobs::{CancelToken, Progress};
use verilume::search::Query;
use verilume::workspace::{
    default_jobs, search_with_progress, MatchRecord, SearchOpts, SearchSummary, DEFAULT_LIMIT,
};

use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::tasks::TaskOutcome;
use super::VerilumeApp;

/// The search controls and the last answer, kept in the workspace window so they live and clear
/// with the manifest list they describe.
#[derive(Default)]
pub(crate) struct SearchUi {
    pub pattern: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub names: String,
    pub except: String,
    pub view: Option<SearchView>,
    pub error: Option<String>,
    /// True while this window's search worker is the task it is waiting on.
    pub running: bool,
}

/// One row of the result list: a file heading or one of its hits. Flattened at the worker so the
/// list can be drawn a screenful at a time without grouping every frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HitRow {
    File {
        path: String,
        hits: usize,
    },
    Hit {
        path: String,
        line: u64,
        text: String,
    },
}

/// What one finished search holds: the summary, the grouped rows, and whether the walk was cut
/// short by cancellation.
pub(crate) struct SearchView {
    pub root: PathBuf,
    pub summary: SearchSummary,
    pub rows: Vec<HitRow>,
    pub cancelled: bool,
    pub limit: usize,
}

/// What the worker hands back: an answer or the reason there is none, in one shape so the caller
/// handles a failed pattern and a cancelled walk through the same arm.
pub(crate) struct Found {
    pub result: Option<SearchView>,
    pub error: Option<String>,
}

/// Builds the flat file-grouped rows from the hits the search returned. Hits arrive in manifest
/// order, which keeps each file's hits together; the grouping still walks contiguous runs rather
/// than trusting that order silently.
pub(crate) fn group_hits(
    root: PathBuf,
    summary: SearchSummary,
    hits: &[MatchRecord],
    cancelled: bool,
    limit: usize,
) -> SearchView {
    let mut rows = Vec::new();
    let mut i = 0;
    while i < hits.len() {
        let file = &hits[i].file;
        let start = i;
        while i < hits.len() && hits[i].file == *file {
            i += 1;
        }
        rows.push(HitRow::File {
            path: file.clone(),
            hits: i - start,
        });
        for hit in &hits[start..i] {
            rows.push(HitRow::Hit {
                path: hit.file.clone(),
                line: hit.line,
                text: hit.text.clone(),
            });
        }
    }
    SearchView {
        root,
        summary,
        rows,
        cancelled,
        limit,
    }
}

/// Where one result row leads: a file heading opens the file, a hit opens it at its line. A row
/// outside the answer has no target rather than a guessed one.
pub(crate) fn hit_target(
    root: &Path,
    rows: &[HitRow],
    idx: usize,
) -> Option<(PathBuf, Option<u64>)> {
    match rows.get(idx)? {
        HitRow::File { path, .. } => Some((root.join(path), None)),
        HitRow::Hit { path, line, .. } => Some((root.join(path), Some(*line))),
    }
}

fn read_search(
    index: &Path,
    query: &Query,
    opts: &SearchOpts,
    progress: &Progress,
    cancel: &CancelToken,
) -> Found {
    match search_with_progress(index, query, opts, Some(progress), cancel) {
        Ok(outcome) => {
            let cancelled = cancel.is_cancelled();
            let summary = outcome.summary;
            let root = summary.root.clone();
            let view = group_hits(root, summary, &outcome.hits, cancelled, opts.limit);
            Found {
                result: Some(view),
                error: None,
            }
        }
        Err(e) => Found {
            result: None,
            error: Some(e.to_string()),
        },
    }
}

fn counts_note(s: &SearchSummary) -> Option<String> {
    if s.changed == 0
        && s.skipped_missing == 0
        && s.skipped_unreadable == 0
        && s.skipped_binary == 0
        && s.skipped_large == 0
    {
        return None;
    }
    Some(trf(
        "Changed: {changed}; missing: {missing}; unreadable: {unreadable}; binary: {binary}; \
         too large: {large}.",
        &[
            ("changed", &fmt_count(s.changed)),
            ("missing", &fmt_count(s.skipped_missing)),
            ("unreadable", &fmt_count(s.skipped_unreadable)),
            ("binary", &fmt_count(s.skipped_binary)),
            ("large", &fmt_count(s.skipped_large)),
        ],
    ))
}

impl VerilumeApp {
    /// Starts a worker that searches the files the manifest names. A missing manifest takes the
    /// same path as every other action, and an empty pattern is refused before a thread is made.
    pub(crate) fn start_workspace_search(&mut self) {
        if self.ws_win.busy {
            return;
        }
        let pattern = self.ws_win.search.pattern.clone();
        if pattern.trim().is_empty() {
            self.ws_win.search.error = Some(tr("Type a pattern first.").into());
            return;
        }
        let Some(index) = self.workspace_manifest_path() else {
            return;
        };
        let query = Query {
            pattern,
            regex: self.ws_win.search.regex,
            case_sensitive: self.ws_win.search.case_sensitive,
            whole_word: self.ws_win.search.whole_word,
            dot_all: false,
        };
        let opts = SearchOpts {
            names: find_files::patterns(&self.ws_win.search.names),
            except: find_files::patterns(&self.ws_win.search.except),
            jobs: default_jobs(),
            limit: DEFAULT_LIMIT,
            max_file: None,
        };
        self.ws_win.search.error = None;
        // A new question makes the old answer mean something else, so it goes before the worker
        // starts rather than sitting under the controls while the new run is still reading.
        self.ws_win.search.view = None;
        self.ws_win.search.running = true;
        self.ws_win.busy = true;
        let label = tr("Search workspace").into();
        let id = self.spawn_task(label, move |progress, cancel| {
            TaskOutcome::WorkspaceSearch(Box::new(read_search(
                &index, &query, &opts, progress, cancel,
            )))
        });
        self.ws_win.task = Some(id);
    }

    /// Takes the finished search. A cancelled run keeps the hits it found before it stopped and
    /// says so beside them, rather than throwing away rows the person waited for.
    pub(crate) fn on_search_done(&mut self, f: Found) {
        self.ws_win.busy = false;
        self.ws_win.task = None;
        self.ws_win.search.running = false;
        if let Some(msg) = f.error {
            self.ws_win.search.error = Some(msg);
            self.ws_win.search.view = None;
            return;
        }
        self.ws_win.search.view = f.result;
    }

    /// Where one result row leads, read off the answer currently shown.
    pub(crate) fn workspace_hit_target(&self, idx: usize) -> Option<(PathBuf, Option<u64>)> {
        let v = self.ws_win.search.view.as_ref()?;
        hit_target(&v.root, &v.rows, idx)
    }

    /// Opens a result row: a file heading opens the file, a hit opens it at the matched line.
    pub(crate) fn open_workspace_hit(&mut self, idx: usize) {
        if let Some((path, line)) = self.workspace_hit_target(idx) {
            self.open_path_at(path, line);
        }
    }

    /// The search controls, the running state, and the grouped answer when one is held.
    pub(crate) fn workspace_search_block(&mut self, ui: &mut egui::Ui, font: &FontId) {
        let mut run = false;
        let mut open_hit: Option<usize> = None;
        let mut view = self.ws_win.search.view.take();
        let running_done = self
            .ws_win
            .task
            .and_then(|id| self.tasks.iter().find(|t| t.id == id))
            .map(|t| t.progress.done());
        ui.group(|ui| {
            let mut edited = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Search workspace"));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.ws_win.search.pattern)
                        .desired_width(210.0)
                        .hint_text(tr("Pattern")),
                );
                if r.changed() {
                    edited = true;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    run = true;
                }
                edited |= ui
                    .checkbox(&mut self.ws_win.search.case_sensitive, tr("Match case"))
                    .changed();
                edited |= ui
                    .checkbox(&mut self.ws_win.search.whole_word, tr("Whole word"))
                    .changed();
                edited |= ui
                    .checkbox(&mut self.ws_win.search.regex, tr("Regular expression"))
                    .changed();
                if ui
                    .add_enabled(!self.ws_win.busy, egui::Button::new(tr("Search")))
                    .on_hover_text(tr("Search the files this manifest names."))
                    .clicked()
                {
                    run = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("File names"));
                edited |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.ws_win.search.names)
                            .desired_width(150.0)
                            .hint_text(tr("*.log *.txt (empty: all files)")),
                    )
                    .changed();
                ui.label(tr("Except"));
                edited |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.ws_win.search.except)
                            .desired_width(150.0)
                            .hint_text(tr("node_modules; *.min.js (empty: nothing kept out)")),
                    )
                    .changed();
            });
            if edited {
                view = None;
                self.ws_win.search.error = None;
            }
            if let Some(e) = &self.ws_win.search.error {
                let fg = ui.visuals().error_fg_color;
                ui.colored_label(fg, e);
            }
            if self.ws_win.search.running {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Searching…"));
                });
                if let (Some(done), Some(root)) = (running_done, self.ws_win.root.as_ref()) {
                    if done > 0 {
                        ui.weak(trf(
                            "looked in {done} files of {dir}",
                            &[("done", &fmt_count(done)), ("dir", &display_path(root))],
                        ));
                    }
                }
            }
            let Some(v) = view.as_ref() else {
                return;
            };
            let s = &v.summary;
            ui.horizontal_wrapped(|ui| {
                if s.hits == 0 {
                    ui.weak(tr("No matches."));
                } else {
                    ui.weak(trf(
                        "{n} matches in {files} files",
                        &[
                            ("n", &fmt_count(s.hits)),
                            ("files", &fmt_count(s.matched_files)),
                        ],
                    ));
                }
                ui.weak(trf(
                    "looked in {done} files of {dir}",
                    &[
                        ("done", &fmt_count(s.searched)),
                        ("dir", &display_path(&v.root)),
                    ],
                ));
                if s.stopped_at_limit {
                    ui.weak(trf(
                        "(stopped at {n})",
                        &[("n", &fmt_count(v.limit as u64))],
                    ));
                }
                if v.cancelled {
                    ui.weak(tr("The operation was cancelled."));
                }
            });
            if let Some(note) = counts_note(s) {
                ui.weak(note);
            }
            if let Some(why) = &s.first_error {
                ui.weak(trf(
                    "First unreadable file: {why}",
                    &[("why", why.as_str())],
                ));
            }
            if v.rows.is_empty() {
                return;
            }
            let row_h = ui.ctx().fonts_mut(|f| f.row_height(font)) + 4.0;
            let gap = ui.spacing().item_spacing.y;
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical()
                .id_salt("workspace-search-rows")
                .auto_shrink([false, false])
                .max_height(220.0)
                .show_rows(ui, row_h, v.rows.len(), |ui, range| {
                    for idx in range {
                        let (text, hover_path) = match &v.rows[idx] {
                            HitRow::File { path, hits } => (
                                egui::RichText::new(format!(
                                    "{}  ({})",
                                    path,
                                    fmt_count(*hits as u64)
                                ))
                                .font(font.clone())
                                .strong(),
                                display_path(&v.root.join(path)),
                            ),
                            HitRow::Hit { path, line, text } => (
                                egui::RichText::new(format!("{:>6}  {}", line, text.trim_end()))
                                    .font(font.clone()),
                                format!("{}:{}", display_path(&v.root.join(path)), line),
                            ),
                        };
                        if ui
                            .add(egui::Button::new(text).truncate())
                            .on_hover_text(trf("Opens {path}.", &[("path", &hover_path)]))
                            .clicked()
                        {
                            open_hit = Some(idx);
                        }
                    }
                });
            ui.spacing_mut().item_spacing.y = gap;
        });
        self.ws_win.search.view = view;
        if run {
            self.start_workspace_search();
        }
        if let Some(i) = open_hit {
            self.open_workspace_hit(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(file: &str, line: u64, text: &str) -> MatchRecord {
        MatchRecord {
            file: file.into(),
            line,
            offset: (line - 1) * 10,
            text: text.into(),
        }
    }

    #[test]
    fn hits_group_under_one_heading_per_file() {
        let hits = vec![
            hit("a.txt", 1, "needle one"),
            hit("a.txt", 4, "needle two"),
            hit("sub/b.txt", 2, "needle three"),
        ];
        let summary = SearchSummary {
            hits: hits.len() as u64,
            matched_files: 2,
            searched: 3,
            ..Default::default()
        };
        let view = group_hits(PathBuf::from("/root"), summary, &hits, false, 1000);
        assert_eq!(
            view.rows,
            vec![
                HitRow::File {
                    path: "a.txt".into(),
                    hits: 2,
                },
                HitRow::Hit {
                    path: "a.txt".into(),
                    line: 1,
                    text: "needle one".into(),
                },
                HitRow::Hit {
                    path: "a.txt".into(),
                    line: 4,
                    text: "needle two".into(),
                },
                HitRow::File {
                    path: "sub/b.txt".into(),
                    hits: 1,
                },
                HitRow::Hit {
                    path: "sub/b.txt".into(),
                    line: 2,
                    text: "needle three".into(),
                },
            ]
        );
        assert_eq!(view.summary.hits, 3);
        assert_eq!(
            view.rows
                .iter()
                .filter(|r| matches!(r, HitRow::File { .. }))
                .count(),
            2
        );
        assert_eq!(
            view.rows
                .iter()
                .filter(|r| matches!(r, HitRow::Hit { .. }))
                .count(),
            3
        );
    }

    #[test]
    fn hit_targets_keep_the_line_on_a_hit_and_none_on_a_file() {
        let rows = vec![
            HitRow::File {
                path: "a.txt".into(),
                hits: 1,
            },
            HitRow::Hit {
                path: "a.txt".into(),
                line: 7,
                text: "needle".into(),
            },
        ];
        let root = Path::new("/root");
        assert_eq!(
            hit_target(root, &rows, 0),
            Some((PathBuf::from("/root/a.txt"), None))
        );
        assert_eq!(
            hit_target(root, &rows, 1),
            Some((PathBuf::from("/root/a.txt"), Some(7)))
        );
        assert_eq!(hit_target(root, &rows, 2), None);
    }
}
