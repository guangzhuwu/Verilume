//! Named sessions (File → Sessions): the open files with their positions, bookmarks and pins,
//! each tab's filter, the highlights, and the folder the side bar was showing, saved under a name
//! such as "Incident 2026-10-28" and opened again later. A session can be kept in a file beside the
//! folder it works on instead, which is what makes a project a person can carry, version and hand
//! to someone else: one file says which folder, which files, and how each was being read.
//! And Edit → Copy file:line, a `path:line` reference that `verilume path:line` opens at that line.

use std::path::{Path, PathBuf};

use verilume::file;
use verilume::loglevel::Levels;
use verilume::search::Query;

use super::document::Restore;
use super::extras::{self, TabState};
use super::folder_tree::{Order, Sort, EXPANDED_MAX};
use super::i18n::{tr, trf};
use super::marks::Mark;
use super::VerilumeApp;

/// A tab's filter, to run again when the session opens.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedFilter {
    pub query: Query,
    pub invert: bool,
    pub levels: Option<Levels>,
    /// Conditions added with the Narrow row: (query, lines must lack it).
    pub terms: Vec<(Query, bool)>,
}

/// The side bar as the work was left in: which folder, whether it showed, what was open inside it
/// and how its files were ordered. A session without one leaves the tree where it stands, which is
/// right for "the three files I was reading" and wrong for "the project I came back to".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FolderView {
    pub path: PathBuf,
    /// The side bar shows the folder (it stays open when hidden).
    pub visible: bool,
    pub expanded: Vec<PathBuf>,
    pub order: Order,
}

#[derive(Clone, Debug, Default)]
pub struct Session {
    pub tabs: Vec<(TabState, bool, Option<SavedFilter>)>,
    /// What was chosen for the files (encoding, view, table layout).
    pub opts: Vec<extras::FileOpts>,
    pub active: usize,
    pub marks: Vec<Mark>,
    /// The folder of the side bar, kept with the files so that a project opens whole.
    pub folder: Option<FolderView>,
}

#[derive(Default)]
pub struct SessionsUi {
    pub name: String,
}

/// The lines that say a file is one of these, which both readers and the writer agree on.
const HEADER: &str = "# Verilume session\n";
/// The header older releases wrote; still recognized when opening a project.
const LEGACY_HEADER: &str = "# BigText session\n";
/// The extension a project file is kept under, which is what a session file has always used.
pub const EXTENSION: &str = "session";
/// Projects remembered in the menu, which is a run of places to get back to rather than a history.
const RECENT_SHOWN: usize = 6;

/// The folder sessions are kept in (next to the state file).
pub fn sessions_dir() -> Option<PathBuf> {
    Some(extras::state_file()?.parent()?.join("sessions"))
}

/// A name a file can hold: letters, digits, spaces, `-`, `_` and `.` kept, the rest stepped over.
fn safe_name(name: &str) -> String {
    name.trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches(['.', ' '])
        .to_string()
}

/// A file for a session name, in Verilume's own folder.
fn file_for(name: &str) -> Option<PathBuf> {
    let safe = safe_name(name);
    (!safe.is_empty())
        .then(|| sessions_dir().map(|d| d.join(format!("{safe}.{EXTENSION}"))))
        .flatten()
}

/// The name a file is called by in a report, without its extension.
fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Whether this text is one of ours: the header is its first line, whose ending may be the one a
/// Windows checkout of a versioned project file gives it.
fn is_session_text(text: &str) -> bool {
    [HEADER, LEGACY_HEADER].iter().any(|h| {
        let marker = h.trim_end();
        text.strip_prefix(marker)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['\n', '\r']))
    })
}

/// Whether a file the system names is one of these rather than text to read: its first line is the
/// header. Only the head of the file is looked at, and a file that cannot be read is not one. This is
/// for the command line and the double-click alone — File → Open takes any file as the text it holds,
/// which is what a person means when they ask a reader for a name.
pub fn is_project_file(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = String::new();
    // One byte more than the marker, so that a name whose line goes on (`# Verilume session 2`) is
    // seen not to be it, while a file that is only the marker still counts as one of these.
    let longest = HEADER.trim_end().len().max(LEGACY_HEADER.trim_end().len());
    if f.by_ref()
        .take((longest + 1) as u64)
        .read_to_string(&mut head)
        .is_err()
    {
        return false;
    }
    is_session_text(&head)
}

/// Saved sessions by name, newest first.
pub fn list() -> Vec<String> {
    let Some(dir) = sessions_dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<(std::time::SystemTime, String)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = p.file_stem()?.to_string_lossy().into_owned();
            (p.extension()? == "session").then(|| {
                (
                    e.metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::UNIX_EPOCH),
                    name,
                )
            })
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.into_iter().map(|x| x.1).collect()
}

pub fn serialize(s: &Session) -> String {
    let mut out = String::from(HEADER);
    for (i, (t, pinned, filter)) in s.tabs.iter().enumerate() {
        out.push_str(&format!("tab={}\n", extras::tab_line(t)));
        out.push_str(&extras::note_lines(i, t));
        if *pinned {
            out.push_str(&format!("pinned={i}\n"));
        }
        if let Some(f) = filter
            .as_ref()
            .filter(|f| !f.query.pattern.contains(['\n', '\r']))
        {
            let levels = f.levels.map(|l| l.bits().to_string()).unwrap_or_default();
            out.push_str(&format!(
                "filter={i}|{levels}|{}|{}|{}\n",
                u8::from(f.invert),
                extras::query_flags(&f.query),
                f.query.pattern
            ));
            for (q, negated) in f
                .terms
                .iter()
                .filter(|t| !t.0.pattern.contains(['\n', '\r']))
            {
                out.push_str(&format!(
                    "filterterm={i}|{}|{}|{}\n",
                    u8::from(*negated),
                    extras::query_flags(q),
                    q.pattern
                ));
            }
        }
    }
    for o in &s.opts {
        out.push_str(&format!("fileopt={}\n", extras::file_opts_line(o)));
    }
    for m in &s.marks {
        out.push_str(&format!("mark={}\n", extras::mark_line(m)));
    }
    if let Some(f) = &s.folder {
        out.push_str(&format!("folder={}\n", f.path.display()));
        out.push_str(&format!("folder_open={}\n", u8::from(f.visible)));
        // In order, because the set it comes from is a hash set and a file whose lines shuffle
        // every time it is written says nothing in a diff of it.
        let mut expanded: Vec<PathBuf> = f.expanded.clone();
        expanded.sort();
        for x in expanded
            .into_iter()
            .filter(|x| x.starts_with(&f.path))
            .take(EXPANDED_MAX)
        {
            out.push_str(&format!("folder_expand={}\n", x.display()));
        }
        if f.order.sort != Sort::default() {
            out.push_str(&format!("folder_sort={}\n", f.order.sort.id()));
        }
        if f.order.desc {
            out.push_str("folder_desc=1\n");
        }
    }
    out.push_str(&format!("active={}\n", s.active));
    out
}

pub fn parse(text: &str) -> Session {
    let mut s = Session::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k {
            "tab" => s
                .tabs
                .extend(extras::parse_tab(v).map(|t| (t, false, None))),
            "note" => {
                if let Some((i, n)) = extras::parse_note(v) {
                    if let Some(t) = s.tabs.get_mut(i) {
                        t.0.notes.push(n);
                    }
                }
            }
            "pinned" => {
                if let Some(t) = v.parse::<usize>().ok().and_then(|i| s.tabs.get_mut(i)) {
                    t.1 = true;
                }
            }
            "filter" => {
                let mut it = v.splitn(5, '|');
                let (Some(i), Some(levels), Some(invert), Some(flags), Some(pattern)) =
                    (it.next(), it.next(), it.next(), it.next(), it.next())
                else {
                    continue;
                };
                let f = SavedFilter {
                    query: extras::query_from(pattern.to_string(), flags),
                    invert: invert == "1",
                    levels: levels.parse().ok().map(Levels::from_bits),
                    terms: Vec::new(),
                };
                if let Some(t) = i.parse::<usize>().ok().and_then(|i| s.tabs.get_mut(i)) {
                    t.2 = Some(f);
                }
            }
            "filterterm" => {
                let mut it = v.splitn(4, '|');
                let (Some(i), Some(negated), Some(flags), Some(pattern)) =
                    (it.next(), it.next(), it.next(), it.next())
                else {
                    continue;
                };
                if let Some(f) = i
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| s.tabs.get_mut(i))
                    .and_then(|t| t.2.as_mut())
                {
                    f.terms.push((
                        extras::query_from(pattern.to_string(), flags),
                        negated == "1",
                    ));
                }
            }
            "mark" => s.marks.extend(extras::parse_mark(v)),
            "fileopt" => s.opts.extend(extras::parse_file_opts(v)),
            "folder" => {
                if !v.is_empty() {
                    s.folder = Some(FolderView {
                        path: PathBuf::from(v),
                        visible: true,
                        ..Default::default()
                    });
                }
            }
            "folder_open" => {
                if let Some(f) = s.folder.as_mut() {
                    f.visible = v == "1";
                }
            }
            "folder_expand" => {
                if let Some(f) = s.folder.as_mut() {
                    if f.expanded.len() < EXPANDED_MAX && !v.is_empty() {
                        f.expanded.push(PathBuf::from(v));
                    }
                }
            }
            "folder_sort" => {
                if let Some(f) = s.folder.as_mut() {
                    f.order.sort = Sort::from_id(v).unwrap_or_default();
                }
            }
            "folder_desc" => {
                if let Some(f) = s.folder.as_mut() {
                    f.order.desc = v == "1";
                }
            }
            "active" => s.active = v.parse().unwrap_or(0),
            _ => {}
        }
    }
    s
}

impl VerilumeApp {
    /// The open files (not temporary ones), their state, and the highlights.
    pub(crate) fn current_session(&self) -> Session {
        let mut s = Session {
            marks: self.settings.marks.clone(),
            // The tree as it stands, so that a project's file carries the folder it looks at.
            folder: self.folder.root.clone().map(|root| FolderView {
                path: root,
                visible: self.folder.visible,
                expanded: self.folder.expanded.iter().cloned().collect(),
                order: self.folder.order,
            }),
            ..Default::default()
        };
        for (i, d) in self.docs.iter().enumerate() {
            if (d.temporary && d.unpacked_from.is_none()) || d.columnar_part || d.raw {
                continue;
            }
            let Some(path) = d.unpacked_from.as_deref().or(d.path.as_deref()) else {
                continue;
            };
            if i == self.active {
                s.active = s.tabs.len();
            }
            let tab = TabState {
                path: PathBuf::from(file::display_path(path)),
                member: d.member.clone(),
                caret: d.view.caret,
                top: d.view.top,
                wrap: d.view.wrap,
                bookmarks: d.bookmarks.clone(),
                notes: d.notes_list(),
            };
            let filter = d.filter.as_ref().map(|f| SavedFilter {
                query: f.query.clone(),
                invert: f.spec.invert,
                levels: f.levels,
                terms: f
                    .terms
                    .iter()
                    .map(|t| (t.query.clone(), t.negated))
                    .collect(),
            });
            s.tabs.push((tab, d.pinned, filter));
            s.opts
                .extend(extras::doc_opts(d).filter(|o| o.worth_keeping()));
        }
        s
    }

    /// Saves the current session under `name` (replacing one of that name).
    pub(crate) fn save_session(&mut self, name: &str) -> Result<PathBuf, String> {
        let path = file_for(name).ok_or_else(|| tr("Type a name for the session.").to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        super::extras::write_atomic(&path, serialize(&self.current_session()).as_bytes())
            .map_err(|e| super::friendly_io(&e, &path))?;
        Ok(path)
    }

    /// Opens the files of session `name` (already open ones keep their tabs) at their
    /// positions, with their filters, and adds its highlights.
    pub(crate) fn open_session(&mut self, name: &str) {
        let Some(path) = file_for(name) else { return };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.error = Some(super::friendly_io(&e, &path));
                return;
            }
        };
        self.apply_session(parse(&text));
        self.notify(trf("Opened the session “{name}”.", &[("name", name)]), None);
    }

    pub(crate) fn apply_session(&mut self, s: Session) {
        // The folder first, so that its listing job is already running while the files open.
        if let Some(f) = s.folder.as_ref() {
            self.restore_folder(f.path.clone(), f.visible, f.expanded.clone(), f.order);
        }
        for o in s.opts.into_iter().rev() {
            extras::merge_opts(&mut self.file_opts, o);
        }
        for m in s.marks {
            if !self.settings.marks.iter().any(|x| x.query == m.query) {
                self.settings.marks.push(m);
            }
        }
        let mut active = None;
        for (i, (t, pinned, filter)) in s.tabs.into_iter().enumerate() {
            self.open_path_member(t.path.clone(), t.member.clone());
            let Some(d) = self.docs.get_mut(self.active) else {
                continue;
            };
            d.pinned |= pinned;
            if i == s.active {
                active = Some(d.id);
            }
            if d.is_ready() {
                let len = d.buf.len();
                d.set_caret(t.caret.min(len), false);
                d.view.top = t.top.min(len);
                d.view.wrap = t.wrap;
                d.set_bookmarks(t.bookmarks, t.notes);
                d.pending_filter = filter;
            } else {
                d.restore = Some(Restore {
                    caret: t.caret,
                    top: t.top,
                    wrap: t.wrap,
                    bookmarks: t.bookmarks,
                    notes: t.notes,
                    filter,
                    ..Default::default()
                });
            }
        }
        let current = self.docs.get(self.active).map(|d| d.id);
        self.docs.sort_by_key(|d| !d.pinned);
        if let Some(i) = active
            .or(current)
            .and_then(|id| self.docs.iter().position(|d| d.id == id))
        {
            self.active = i;
        }
        self.persist_state();
    }

    /// Runs the filters of tabs restored from a session once they have opened.
    pub(super) fn run_pending_filters(&mut self) {
        let Some(i) = self
            .docs
            .iter()
            .position(|d| d.pending_filter.is_some() && d.is_ready())
        else {
            return;
        };
        let Some(f) = self.docs[i].pending_filter.take() else {
            return;
        };
        let active = self.active;
        self.active = i;
        let codec = self.docs[i].buf.codec;
        let terms: Vec<_> = f
            .terms
            .iter()
            .filter_map(|(q, negated)| {
                verilume::search::Matcher::new(q, codec).ok().map(|m| {
                    super::filter_panel::FilterTerm {
                        query: q.clone(),
                        negated: *negated,
                        matcher: std::sync::Arc::new(m),
                    }
                })
            })
            .collect();
        let query = match f.levels {
            Some(lv) => verilume::loglevel::query(lv),
            None => Some(f.query),
        };
        if let Some(query) = query {
            if let Ok(m) = verilume::search::Matcher::new(&query, codec) {
                let spec = self.with_context(verilume::filter::FilterSpec {
                    invert: f.invert && f.levels.is_none(),
                    ..Default::default()
                });
                self.run_filter_req(
                    super::filter_panel::FilterRequest {
                        query,
                        m: std::sync::Arc::new(m),
                        spec,
                        levels: f.levels,
                        follow: None,
                        terms,
                        json: None,
                    },
                    None,
                );
            }
        }
        self.active = active;
    }

    pub(crate) fn delete_session(&mut self, name: &str) {
        if let Some(p) = file_for(name) {
            let _ = std::fs::remove_file(p);
        }
    }

    /// Writes this session to `path`. The text is what a named session keeps; the difference is who
    /// owns the file: the project's folder does, so the work travels with the data and can be
    /// versioned beside it.
    pub(crate) fn save_workspace(&self, path: &Path) -> Result<(), String> {
        let text = serialize(&self.current_session());
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
        if let Some(dir) = dir {
            std::fs::create_dir_all(dir).map_err(|e| super::friendly_io(&e, dir))?;
        }
        extras::write_atomic(path, text.as_bytes()).map_err(|e| super::friendly_io(&e, path))
    }

    /// Binds the window to a session file, which the title bar names and Update writes to.
    pub(crate) fn attach_workspace(&mut self, path: &Path) {
        let p = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        self.workspace = Some(p.clone());
        self.workspace_recent.retain(|r| !super::same_path(r, &p));
        self.workspace_recent.insert(0, p);
        self.workspace_recent.truncate(extras::WORKSPACE_RECENT_MAX);
        self.persist_state();
    }

    /// Stops working on a project file. The open files stay open: what goes is the name in the title
    /// bar and the file that Update writes to, which is what a person means by "not this project".
    pub(crate) fn detach_workspace(&mut self) {
        self.workspace = None;
        self.persist_state();
    }

    /// Opens a project file: its files at their places with their choices, its folder in the side
    /// bar and its highlights, and the window works on that file from then on.
    pub(crate) fn open_workspace(&mut self, path: &Path) {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                self.error = Some(super::friendly_io(&e, path));
                return;
            }
        };
        // The first line says what the file is, by the same word the command line reads (see
        // [`is_project_file`]). Without it a file of another program that happens to be named like a
        // session would be read as a list of files to open, and what it holds is nobody's guess.
        if !is_session_text(&text) {
            self.error = Some(tr("That file is not a Verilume session file.").into());
            return;
        }
        self.apply_session(parse(&text));
        self.attach_workspace(path);
        self.notify(
            trf("Opened the project “{name}”.", &[("name", &stem(path))]),
            None,
        );
    }

    /// Writes what stands open now back to the project's file.
    pub(crate) fn update_workspace(&mut self) {
        let Some(path) = self.workspace.clone() else {
            return;
        };
        if let Err(e) = self.save_workspace(&path) {
            self.error = Some(e);
            return;
        }
        self.notify(trf("Updated “{name}”.", &[("name", &stem(&path))]), None);
    }

    /// The dialog for a project file to open, stopped means nothing picked.
    fn pick_project_file(&self) -> Option<PathBuf> {
        let mut dlg = super::native_dialog::file()
            .set_title(tr("Open a project"))
            .add_filter(tr("Verilume project"), &[EXTENSION]);
        if let Some(dir) = self.folder.root.clone() {
            dlg = dlg.set_directory(dir);
        }
        dlg.pick_file()
    }

    /// The dialog for where to keep this session, named for the folder it works on.
    fn pick_project_place(&self) -> Option<PathBuf> {
        let name = self
            .folder
            .root
            .as_deref()
            .and_then(|r| r.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| tr("session").into());
        let mut dlg = super::native_dialog::file()
            .set_title(tr("Keep this session in a file"))
            .set_file_name(format!("{}.{EXTENSION}", safe_name(&name)))
            .add_filter(tr("Verilume project"), &[EXTENSION]);
        let dir = self.workspace.clone().or_else(|| self.folder.root.clone());
        if let Some(dir) = dir {
            dlg = dlg.set_directory(dir);
        }
        dlg.save_file()
    }

    /// File → Sessions: save the current one, open or delete saved ones, and keep one in a file
    /// beside the folder it works on.
    pub(super) fn sessions_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(280.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.sessions.name).desired_width(170.0).hint_text(tr("Name")));
            if ui.add_enabled(!self.sessions.name.trim().is_empty(), egui::Button::new(tr("Save session"))).on_hover_text(tr("Saves the open files with their positions, bookmarks, pins and filters, and the highlights")).clicked() {
                let name = std::mem::take(&mut self.sessions.name);
                match self.save_session(&name) {
                    Ok(_) => self.notify(trf("Saved the session “{name}”.", &[("name", &name)]), None),
                    Err(e) => self.error = Some(e),
                }
            }
        });
        let names = list();
        if !names.is_empty() {
            ui.separator();
        }
        let (mut open, mut delete) = (None, None);
        for n in names {
            ui.horizontal(|ui| {
                if ui.button(&n).clicked() {
                    open = Some(n.clone());
                }
                if ui.small_button("×").on_hover_text(tr("Delete")).clicked() {
                    delete = Some(n.clone());
                }
            });
        }
        // A session of the window's own, kept where the work is rather than in Verilume's folder.
        ui.separator();
        let (mut opened, mut kept) = (None, None);
        ui.horizontal(|ui| {
            if ui
                .button(tr("Open a project file…"))
                .on_hover_text(tr(
                    "Opens the files, the folder and the choices a project file kept",
                ))
                .clicked()
            {
                opened = self.pick_project_file();
            }
            if ui
                .button(tr("Keep in a file…"))
                .on_hover_text(tr(
                    "Writes this session to a file of a folder, which the project then carries",
                ))
                .clicked()
            {
                kept = self.pick_project_place();
            }
        });
        let (mut update, mut forget) = (false, false);
        if let Some(p) = self.workspace.clone() {
            ui.horizontal(|ui| {
                ui.label(trf("On “{name}”", &[("name", &stem(&p))]));
                if ui
                    .small_button(tr("Update"))
                    .on_hover_text(trf(
                        "Writes what is open now to {file}",
                        &[("file", &p.display().to_string())],
                    ))
                    .clicked()
                {
                    update = true;
                }
                if ui
                    .small_button(tr("Forget"))
                    .on_hover_text(tr(
                        "Stops naming the window for this file; the files stay open",
                    ))
                    .clicked()
                {
                    forget = true;
                }
            });
        }
        // Files a person worked on that are where they left them: a project file that has gone
        // cannot be opened, so it is not offered as a way to get there.
        let recent = self.workspace_recent.clone();
        for p in recent.iter().take(RECENT_SHOWN) {
            if self
                .workspace
                .as_ref()
                .is_some_and(|w| super::same_path(w, p))
                || !p.exists()
            {
                continue;
            }
            if ui
                .button(stem(p))
                .on_hover_text(p.display().to_string())
                .clicked()
            {
                opened = Some(p.clone());
            }
        }
        if forget {
            self.detach_workspace();
        }
        if let Some(p) = opened {
            ui.close();
            self.open_workspace(&p);
        }
        if let Some(p) = kept {
            ui.close();
            match self.save_workspace(&p) {
                Ok(()) => {
                    self.attach_workspace(&p);
                    self.notify(trf("Kept in “{name}”.", &[("name", &stem(&p))]), None);
                }
                Err(e) => self.error = Some(e),
            }
        }
        if update {
            self.update_workspace();
        }
        if let Some(n) = open {
            ui.close();
            self.open_session(&n);
        }
        if let Some(n) = delete {
            self.delete_session(&n);
        }
    }

    /// Edit → Copy file:line: "C:\logs\app.log:1234" for the caret's line.
    pub(crate) fn copy_file_line(&mut self, ctx: &egui::Context) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        let Some(p) = d
            .unpacked_from
            .as_deref()
            .or(d.path.as_deref())
            .filter(|_| !d.temporary || d.unpacked_from.is_some())
        else {
            self.notify(tr("Save the document first: it has no file.").into(), None);
            return;
        };
        let (line, exact) = d.buf.line_of(d.view.caret);
        let text = format!("{}:{}", file::display_path(p), line + 1);
        ctx.copy_text(text.clone());
        let note = if exact {
            trf("Copied {text}", &[("text", &text)])
        } else {
            trf(
                "Copied {text} (the line number is an estimate until indexing ends)",
                &[("text", &text)],
            )
        };
        self.notify(note, None);
    }
}

/// Whether `p` is inside the sessions folder.
#[cfg(test)]
fn in_sessions_dir(p: &Path) -> bool {
    sessions_dir().is_some_and(|d| p.starts_with(d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use verilume::loglevel::Level;

    #[test]
    fn round_trip() {
        let s = Session {
            tabs: vec![
                (
                    TabState {
                        path: PathBuf::from(r"C:\logs\a|b.log"),
                        member: None,
                        caret: 10,
                        top: 5,
                        wrap: true,
                        bookmarks: vec![1, 2],
                        notes: vec![(2, "slow = cause?".into())],
                    },
                    true,
                    Some(SavedFilter {
                        query: Query {
                            pattern: "ERROR|WARN".into(),
                            regex: true,
                            case_sensitive: true,
                            whole_word: false,
                            dot_all: false,
                        },
                        invert: true,
                        levels: None,
                        terms: vec![
                            (
                                Query {
                                    pattern: "db|x".into(),
                                    regex: false,
                                    case_sensitive: true,
                                    whole_word: true,
                                    dot_all: false,
                                },
                                true,
                            ),
                            (
                                Query {
                                    pattern: "user=1".into(),
                                    ..Query::default()
                                },
                                false,
                            ),
                        ],
                    }),
                ),
                (
                    TabState {
                        path: PathBuf::from("/var/log/x.log"),
                        member: Some("x/y.log".into()),
                        caret: 0,
                        top: 0,
                        wrap: false,
                        bookmarks: vec![],
                        notes: vec![],
                    },
                    false,
                    Some(SavedFilter {
                        query: Query::default(),
                        invert: false,
                        levels: Some(Levels::only(Level::Error).toggled(Level::Warn)),
                        terms: Vec::new(),
                    }),
                ),
            ],
            active: 1,
            opts: vec![extras::FileOpts {
                path: PathBuf::from(r"C:\logs\a|b.log"),
                enc: Some(verilume::encoding::Encoding::Utf16Be),
                wrap: true,
                ..Default::default()
            }],
            marks: vec![Mark {
                query: Query {
                    pattern: "id=\\d+".into(),
                    regex: true,
                    ..Default::default()
                },
                color: 2,
                enabled: true,
            }],
            folder: None,
        };
        let back = parse(&serialize(&s));
        assert_eq!(back.tabs.len(), 2);
        assert_eq!(back.tabs[0].0.path, s.tabs[0].0.path);
        assert_eq!((back.tabs[0].1, back.tabs[1].1), (true, false));
        assert_eq!(back.tabs[0].2, s.tabs[0].2);
        assert_eq!(back.tabs[0].0.notes, s.tabs[0].0.notes);
        assert!(back.tabs[1].0.notes.is_empty());
        assert_eq!(
            back.tabs[1].2.as_ref().and_then(|f| f.levels),
            Some(Levels::only(Level::Error).toggled(Level::Warn))
        );
        assert_eq!((back.active, back.marks.clone()), (1, s.marks.clone()));
        assert_eq!(back.opts, s.opts);
        // A session of files only says nothing about the side bar, so none of its lines appear.
        assert_eq!(back.folder, None);
        assert!(!serialize(&s).contains("folder="));
    }

    #[test]
    fn folder_round_trip() {
        let root = PathBuf::from(r"D:\projects\app|x");
        let s = Session {
            folder: Some(FolderView {
                path: root.clone(),
                visible: false,
                // Unsorted, because the tree holds them in a hash set, and one outside the root,
                // which belongs to no folder the file describes.
                expanded: vec![
                    root.join("src"),
                    PathBuf::from("/elsewhere/deep"),
                    root.join("logs|old"),
                ],
                order: Order {
                    sort: Sort::Size,
                    desc: true,
                },
            }),
            ..Default::default()
        };
        let text = serialize(&s);
        assert!(text.starts_with(HEADER), "{text:?}");
        let back = parse(&text).folder.clone().expect("a folder");
        assert_eq!(back.path, root);
        assert!(!back.visible);
        assert_eq!(
            back.expanded,
            vec![root.join("logs|old"), root.join("src")],
            "kept in order, with the foreign path dropped"
        );
        assert_eq!((back.order.sort, back.order.desc), (Sort::Size, true));

        // The defaults are left out, so an unchanged folder reads back as the tree's own defaults.
        let plain = Session {
            folder: Some(FolderView {
                path: root.clone(),
                visible: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        let text = serialize(&plain);
        assert!(!text.contains("folder_sort=") && !text.contains("folder_desc="));
        let back = parse(&text).folder.expect("a folder");
        assert_eq!((back.visible, back.expanded.is_empty()), (true, true));
        assert_eq!(back.order, Order::default());

        // Lines about a folder that came before the folder itself have nothing to attach to.
        let cut = "folder_expand=x\nfolder_open=1\nfolder=/tmp/a\n";
        let back = parse(cut).folder.expect("a folder");
        assert_eq!((back.visible, back.expanded.is_empty()), (true, true));
    }

    #[test]
    fn names_become_safe_file_names() {
        let Some(p) = file_for("Incident: 2026/10/28") else {
            return;
        };
        assert_eq!(
            p.file_name().unwrap().to_string_lossy(),
            "Incident_ 2026_10_28.session"
        );
        assert!(file_for(" .. ").is_none());
        assert!(in_sessions_dir(&p));
    }

    #[test]
    fn a_project_file_is_known_by_its_first_line() {
        let dir = tempfile::tempdir().unwrap();
        let made = serialize(&Session {
            folder: Some(FolderView {
                path: PathBuf::from("/tmp/a"),
                ..Default::default()
            }),
            ..Default::default()
        });
        let work = dir.path().join("work.session");
        std::fs::write(&work, &made).unwrap();
        assert!(is_project_file(&work), "what this writes, it reads back");

        let other = dir.path().join("notes.txt");
        for (text, want) in [
            // The word alone is not the line: what follows it has to be the ending.
            ("# Verilume session 2\n", false),
            // A file of ours with Windows line endings, which is what a versioned project comes back
            // as when it is checked out on that system.
            (&*made.replace('\n', "\r\n"), true),
            ("", false),
            ("# Verilume sessio", false),
            ("nothing at all\n", false),
            // A name that begins with the header is still one of these; the lines after it may be none.
            ("# Verilume session", true),
            // Projects saved before the header changed still open.
            ("# BigText session\ntab=0|0|0||a.log\n", true),
        ] {
            std::fs::write(&other, text).unwrap();
            assert_eq!(is_project_file(&other), want, "{text:?}");
        }
        // Bytes that are no text at all, and a file that is not there.
        std::fs::write(&other, [0xff, 0xfe, 0x00, 0x01]).unwrap();
        assert!(!is_project_file(&other));
        assert!(!is_project_file(&dir.path().join("gone.session")));
    }
}
