//! File → Open folder…: the folder's files as a tree in a side bar on the left, as in Sublime
//! Text. A folder is read only when it is expanded, and on a worker, so a folder of a million
//! files or a slow network drive never stalls the window; only the rows on screen are drawn.
//! A click opens a file (or the tab it is already open in). The open folder, whether the side
//! bar shows and the expanded folders are kept with the session; expanded folders are read again
//! when Verilume comes back to the front.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use verilume::file::display_path;
use verilume::jobs::{self, human_bytes, Waker};

use super::i18n::{tr, trf};
use super::shell::ShellAction;
use super::toolbar::icons::regular as icon;
use super::VerilumeApp;
use crate::menus;

/// Names never shown: version control and system clutter, as Sublime Text hides them.
const HIDDEN: &[&str] = &[
    ".git",
    ".svn",
    ".hg",
    "CVS",
    ".DS_Store",
    "Thumbs.db",
    "desktop.ini",
];
/// Expanded folders remembered at most.
pub const EXPANDED_MAX: usize = 200;
/// Indent of each level of the tree, in points.
const INDENT: f32 = 14.0;
/// A folder with more files than this is ordered again on a worker when the sort changes, not in
/// the frame that changes it.
const RESORT_MAX: usize = 20_000;

/// A file or folder in a listed folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    pub size: u64,
    /// When it changed last; the epoch for an entry whose data could not be read.
    pub modified: std::time::SystemTime,
}

/// A folder read, with the order its entries are in — a listing read under another order is not
/// the listing the side bar shows, and [`FolderUi::reorder`] is what makes it so.
enum Listing {
    Ready(Vec<Entry>, Order),
    Failed(String),
}

/// One row of the tree as drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Entry {
        depth: u16,
        entry: Entry,
        open: bool,
    },
    /// A folder being read.
    Loading(u16),
    /// A folder that could not be read.
    Failed(u16, String),
    Empty(u16),
}

/// What a listing job brings back: the folder, its entries, and the order they were read in.
type Listed = (PathBuf, Result<Vec<Entry>, String>, Order);

pub struct FolderUi {
    pub root: Option<PathBuf>,
    /// The side bar shows (the folder stays open when it is hidden).
    pub visible: bool,
    /// Expanded folders; the root always is.
    pub expanded: HashSet<PathBuf>,
    /// Shows only names with this text (in the folders read so far).
    pub filter: String,
    /// How the files of a folder are ordered.
    pub order: Order,
    listings: HashMap<PathBuf, Listing>,
    /// Folders being read.
    pending: HashSet<PathBuf>,
    rows: Vec<Row>,
    dirty: bool,
    tx: Sender<Listed>,
    rx: Receiver<Listed>,
    /// The window had the focus last frame (coming back reads the folders again).
    was_focused: bool,
    /// Where each row was drawn last frame (the self-test clicks them).
    pub drawn: Vec<(PathBuf, egui::Rect)>,
    /// The rows a person chose. Cut, Copy, Paste and Duplicate work on all of them at once, and a
    /// drag carries them together.
    pub selected: Vec<PathBuf>,
    /// The row a plain click chose last: Shift+click takes everything between it and there.
    anchor: Option<PathBuf>,
    /// The paths a drag is carrying, from the frame it started in until the pointer is let go.
    drag: Option<Vec<PathBuf>>,
}

impl Default for FolderUi {
    fn default() -> Self {
        let (tx, rx) = channel();
        FolderUi {
            root: None,
            visible: false,
            expanded: HashSet::new(),
            filter: String::new(),
            order: Order::default(),
            listings: HashMap::new(),
            pending: HashSet::new(),
            rows: Vec::new(),
            dirty: true,
            tx,
            rx,
            was_focused: true,
            drawn: Vec::new(),
            selected: Vec::new(),
            anchor: None,
            drag: None,
        }
    }
}

/// Orders names as people do: folders first, then ignoring case, with numbers by value
/// (`file2` before `file10`).
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        s.push(c);
                    }
                    s
                };
                let (n, m) = (take(&mut x), take(&mut y));
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// How the side bar orders the files of a folder, as Finder's sort menu does. Folders always come
/// first, so the order of the tree's branches does not change with the key.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sort {
    #[default]
    Name,
    /// By extension, so the same kind of file groups together.
    Kind,
    Size,
    /// When it changed last.
    Date,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Name, Sort::Kind, Sort::Size, Sort::Date];

    /// The menu label.
    pub fn label(self) -> &'static str {
        match self {
            Sort::Name => tr("Name"),
            Sort::Kind => tr("Kind"),
            Sort::Size => tr("Size"),
            Sort::Date => tr("Date"),
        }
    }

    /// The id in the saved session.
    pub fn id(self) -> &'static str {
        match self {
            Sort::Name => "name",
            Sort::Kind => "kind",
            Sort::Size => "size",
            Sort::Date => "date",
        }
    }

    pub fn from_id(s: &str) -> Option<Sort> {
        Sort::ALL.into_iter().find(|k| k.id() == s)
    }
}

/// The extension that is a file's kind, without the dot (a name that has none is one kind of its own).
pub(crate) fn ext(name: &str) -> &str {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
}

/// Kinds in order, lower-cased one letter at a time as `natural` does, so that sorting a folder of
/// a hundred thousand files allocates nothing.
fn cmp_ext(a: &str, b: &str) -> Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

/// A key and its direction, the way the side bar's menu states it: one value, so that a folder
/// read can say the order its entries came back in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Order {
    pub sort: Sort,
    pub desc: bool,
}

/// Orders a folder's entries by `order`, names breaking ties so that entries of one value
/// (folders, files of one size) keep their place.
pub fn sort_entries(v: &mut [Entry], order: Order) {
    let Order { sort, desc } = order;
    v.sort_by(|a, b| {
        let order = match sort {
            Sort::Name => Ordering::Equal,
            Sort::Kind => cmp_ext(ext(&a.name), ext(&b.name)),
            Sort::Size => a.size.cmp(&b.size),
            Sort::Date => a.modified.cmp(&b.modified),
        }
        .then_with(|| natural(&a.name, &b.name));
        let order = if desc { order.reverse() } else { order };
        b.dir.cmp(&a.dir).then(order)
    });
}

/// The files and folders in `dir`, in `order`.
pub fn list_dir(dir: &Path, order: Order) -> Result<Vec<Entry>, String> {
    let rd = std::fs::read_dir(dir).map_err(|e| super::friendly_io(&e, dir))?;
    let mut v = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if HIDDEN.contains(&name.as_str()) {
            continue;
        }
        let path = e.path();
        // A link counts as what it points to.
        let meta = match e.file_type() {
            Ok(t) if t.is_symlink() => std::fs::metadata(&path).or_else(|_| e.metadata()),
            _ => e.metadata(),
        };
        let (dir, size, modified) = meta
            .map(|m| {
                (
                    m.is_dir(),
                    if m.is_dir() { 0 } else { m.len() },
                    m.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH),
                )
            })
            .unwrap_or((false, 0, std::time::SystemTime::UNIX_EPOCH));
        v.push(Entry {
            name,
            path,
            dir,
            size,
            modified,
        });
    }
    sort_entries(&mut v, order);
    Ok(v)
}

impl FolderUi {
    /// Reads `dir` on a worker (the old listing stays shown until the new one comes).
    fn request(&mut self, dir: PathBuf, waker: &Waker) {
        if !self.pending.insert(dir.clone()) {
            return;
        }
        self.dirty = true;
        let (tx, waker) = (self.tx.clone(), waker.clone());
        let order = self.order;
        jobs::spawn("list-folder", move || {
            let r = list_dir(&dir, order);
            let _ = tx.send((dir, r, order));
            waker();
        });
    }

    /// Brings `dir`'s entries into the order the side bar is in. Ordering them is cheap enough to
    /// do in the frame for the sizes a side bar holds; a folder of more than RESORT_MAX files is
    /// listed again on a worker instead, so that a million-file folder cannot stall the frame —
    /// its old rows stay shown until the new order comes.
    fn reorder(&mut self, dir: &Path, waker: &Waker) {
        let order = self.order;
        // The listing is rewritten here rather than in the caller, which is what keeps its order
        // and its entries from parting ways; the borrow ends before a worker is handed the folder.
        let again = match self.listings.get_mut(dir) {
            Some(Listing::Ready(v, at)) if *at != order => {
                if v.len() > RESORT_MAX {
                    true
                } else {
                    sort_entries(v, order);
                    *at = order;
                    self.dirty = true;
                    false
                }
            }
            _ => false,
        };
        if again {
            self.request(dir.to_path_buf(), waker);
        }
    }

    /// Sets the order of the files and says whether it changed: every folder read so far is
    /// brought into it, and one too big to order in a frame is listed again.
    pub fn set_order(&mut self, order: Order, waker: &Waker) -> bool {
        if order == self.order {
            return false;
        }
        self.order = order;
        let dirs: Vec<PathBuf> = self.listings.keys().cloned().collect();
        for dir in dirs {
            self.reorder(&dir, waker);
        }
        true
    }

    /// Takes the folders the workers have read, which were read in the order wanted when their
    /// job started — the side bar's order may have changed since.
    fn poll(&mut self, waker: &Waker) {
        while let Ok((dir, r, at)) = self.rx.try_recv() {
            self.pending.remove(&dir);
            self.dirty = true;
            self.listings.insert(
                dir.clone(),
                r.map_or_else(Listing::Failed, |v| Listing::Ready(v, at)),
            );
            self.reorder(&dir, waker);
        }
    }

    /// The rows to draw (rebuilt only when something changed).
    pub fn rows(&mut self) -> &[Row] {
        if self.dirty {
            self.dirty = false;
            self.rows.clear();
            if let Some(root) = &self.root {
                let filter = self.filter.trim().to_lowercase();
                add_children(
                    &self.listings,
                    &self.expanded,
                    root,
                    0,
                    &filter,
                    &mut self.rows,
                );
            }
        }
        &self.rows
    }

    /// True while some folder is being read.
    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The expanded folders to remember: inside the open folder, the root left out.
    pub fn expanded_to_keep(&self) -> Vec<PathBuf> {
        let Some(root) = &self.root else {
            return Vec::new();
        };
        let mut v: Vec<PathBuf> = self
            .expanded
            .iter()
            .filter(|p| *p != root && p.starts_with(root))
            .cloned()
            .collect();
        v.sort();
        v.truncate(EXPANDED_MAX);
        v
    }

    /// Chooses rows, as a click in the side bar does. `rows` is the whole tree as it is drawn, which
    /// is the order a person extends a choice through — not the order of the choice itself, which
    /// stays the order the rows were taken in.
    pub fn pick(&mut self, path: &Path, how: How, rows: &[Row]) {
        let p = path.to_path_buf();
        match how {
            How::One => {
                self.selected = vec![p.clone()];
                self.anchor = Some(p);
            }
            How::Add => {
                match self.selected.iter().position(|q| super::same_path(q, &p)) {
                    Some(i) => {
                        self.selected.remove(i);
                    }
                    None => self.selected.push(p.clone()),
                }
                self.anchor = Some(p);
            }
            How::Range => {
                let (Some(from), Some(to)) = (
                    self.anchor.as_deref().and_then(|q| row_at(rows, q)),
                    row_at(rows, &p),
                ) else {
                    self.pick(&p, How::One, rows);
                    return;
                };
                let (lo, hi) = (from.min(to), from.max(to));
                self.selected = rows[lo..=hi]
                    .iter()
                    .filter_map(|r| row_path(r).map(PathBuf::from))
                    .collect();
            }
        }
    }

    /// Forgets the chosen rows (a folder closed, or opened again somewhere else).
    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.drag = None;
    }
}

/// How a click in the side bar changes which rows are chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    /// This row alone.
    One,
    /// This row added to the choice, or taken out of it.
    Add,
    /// Everything between the anchor and this row.
    Range,
}

/// The file or folder a row names.
fn row_path(row: &Row) -> Option<&Path> {
    match row {
        Row::Entry { entry, .. } => Some(&entry.path),
        _ => None,
    }
}

/// Which row of the tree names `path`, if the tree shows it at all.
fn row_at(rows: &[Row], path: &Path) -> Option<usize> {
    rows.iter()
        .position(|r| row_path(r).is_some_and(|q| super::same_path(q, path)))
}

/// The rows of `dir`'s files at `depth`, and of its expanded folders below each. With a filter,
/// only matching names and the folders that lead to them; returns whether anything matched.
fn add_children(
    listings: &HashMap<PathBuf, Listing>,
    expanded: &HashSet<PathBuf>,
    dir: &Path,
    depth: u16,
    filter: &str,
    out: &mut Vec<Row>,
) -> bool {
    let entries = match listings.get(dir) {
        None => {
            if filter.is_empty() {
                out.push(Row::Loading(depth));
            }
            return false;
        }
        Some(Listing::Failed(e)) => {
            out.push(Row::Failed(depth, e.clone()));
            return false;
        }
        Some(Listing::Ready(v, _)) => v,
    };
    if entries.is_empty() && filter.is_empty() {
        out.push(Row::Empty(depth));
    }
    let mut any = false;
    for e in entries {
        let hit = filter.is_empty() || e.name.to_lowercase().contains(filter);
        if !e.dir {
            if hit {
                out.push(Row::Entry {
                    depth,
                    entry: e.clone(),
                    open: false,
                });
                any = true;
            }
            continue;
        }
        let at = out.len();
        let open = expanded.contains(&e.path);
        out.push(Row::Entry {
            depth,
            entry: e.clone(),
            open,
        });
        // A filter looks into every folder read so far, open or not.
        let below = (open || (!filter.is_empty() && listings.contains_key(&e.path)))
            && add_children(listings, expanded, &e.path, depth + 1, filter, out);
        if !filter.is_empty() {
            if below {
                if let Some(Row::Entry { open, .. }) = out.get_mut(at) {
                    *open = true;
                }
            } else if !hit {
                out.truncate(at);
                continue;
            }
        }
        any = true;
    }
    any
}

/// What a click in the side bar asks for.
enum Act {
    Toggle(PathBuf),
    Open(PathBuf),
    Shell(PathBuf, ShellAction),
    CopyPath(PathBuf),
    FindIn(PathBuf),
    ReplaceIn(PathBuf),
    /// The other half of a folder comparison: this folder goes in as the first one.
    CompareFolders(PathBuf),
    /// This folder is the one to walk for names that hold the same bytes.
    Dupes(PathBuf),
    /// Rename these names by one rule: the whole choice, taken when the menu was on more than one row.
    RenameAll(Vec<PathBuf>),
    Refresh,
    CollapseAll,
    /// Orders the files.
    Order(Order),
    Hide,
    Close,
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
    Trash(PathBuf),
    /// Cut / Copy: the side bar's own clipboard, of one row or of the whole choice.
    Cut(Vec<PathBuf>),
    Copy(Vec<PathBuf>),
    Duplicate(Vec<PathBuf>),
    PasteInto(PathBuf),
    /// A drag let go over a folder, which takes the rows there — or copies them, with Alt held.
    MoveTo(Vec<PathBuf>, PathBuf),
    CopyTo(Vec<PathBuf>, PathBuf),
}

impl VerilumeApp {
    /// File → Open folder…
    pub(crate) fn open_folder_dialog(&mut self) {
        let mut dlg = crate::app::native_dialog::file().set_title(tr("Open folder"));
        if let Some(dir) = self.folder.root.as_deref().or_else(|| {
            self.docs
                .get(self.active)
                .and_then(|d| d.path.as_deref())
                .and_then(Path::parent)
        }) {
            dlg = dlg.set_directory(dir);
        }
        if let Some(dir) = dlg.pick_folder() {
            self.open_folder(dir);
        }
    }

    /// Shows `dir` in the side bar.
    pub(crate) fn open_folder(&mut self, dir: PathBuf) {
        let root = std::path::absolute(&dir).unwrap_or(dir);
        let f = &mut self.folder;
        if f.root.as_deref() != Some(root.as_path()) {
            f.listings.clear();
            f.expanded.clear();
            f.filter.clear();
            f.root = Some(root.clone());
            f.clear_selection();
        }
        f.visible = true;
        f.expanded.insert(root.clone());
        f.dirty = true;
        f.request(root.clone(), &self.waker);
        self.announce(opened_text(&root));
        self.persist_state();
    }

    /// Puts back the folder of the last session, in the order it was left in.
    pub(crate) fn restore_folder(
        &mut self,
        root: PathBuf,
        visible: bool,
        expanded: Vec<PathBuf>,
        order: Order,
    ) {
        let f = &mut self.folder;
        f.root = Some(root.clone());
        f.visible = visible;
        f.order = order;
        f.expanded = expanded
            .into_iter()
            .filter(|p| p.starts_with(&root))
            .take(EXPANDED_MAX)
            .collect();
        f.expanded.insert(root);
        let dirs: Vec<PathBuf> = f.expanded.iter().cloned().collect();
        for d in dirs {
            self.folder.request(d, &self.waker);
        }
    }

    /// File → Close folder.
    pub(crate) fn close_folder(&mut self) {
        let f = &mut self.folder;
        f.root = None;
        f.visible = false;
        f.listings.clear();
        f.expanded.clear();
        f.filter.clear();
        f.clear_selection();
        f.dirty = true;
        self.persist_state();
    }

    /// View → Side bar.
    pub(crate) fn toggle_sidebar(&mut self) {
        if self.folder.root.is_none() {
            self.open_folder_dialog();
            return;
        }
        self.folder.visible = !self.folder.visible;
        self.persist_state();
    }

    /// Reads every expanded folder again.
    pub(crate) fn refresh_folder(&mut self) {
        if let Some(root) = self.folder.root.clone() {
            self.file_index.refresh(&root, self.waker.clone(), true);
        }
        let dirs: Vec<PathBuf> = self.folder.expanded.iter().cloned().collect();
        for d in dirs {
            self.folder.request(d, &self.waker);
        }
    }

    /// Takes finished listings; reads the folders again when the window comes back to the front.
    pub(super) fn folder_tick(&mut self, ctx: &egui::Context) {
        self.folder.poll(&self.waker);
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.folder.was_focused && self.folder.root.is_some() {
            self.refresh_folder();
        }
        self.folder.was_focused = focused;
    }

    pub(super) fn folder_panel(&mut self, ui: &mut egui::Ui) {
        let Some(root) = self.folder.root.clone() else {
            return;
        };
        let mut act = None;
        // What the clipboard holds and whether a paste is running decide which menu items mean
        // anything this frame.
        let clip = self
            .file_ops
            .clip
            .as_ref()
            .map(|c| (c.paths.clone(), c.cut));
        let busy = self.file_ops.busy.is_some() || self.file_ops.trashing > 0;
        // The chosen rows and the drag in flight are worked on through the frame and written back at
        // its end: the rows themselves are borrowed out of the side bar to be drawn.
        let chosen = std::mem::take(&mut self.folder.selected);
        let mut drag = self.folder.drag.take();
        // The folders a drag could be let go on, with where each one was drawn: the answer comes
        // after the loop, when the last frame's places are all known.
        let mut drops: Vec<(PathBuf, egui::Rect)> = Vec::new();
        let mut pick: Option<(PathBuf, How)> = None;
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| display_path(&root));
        let mut drawn = Vec::new();
        super::fonts::note_ui(ui, &name);
        ui.horizontal(|ui| {
            let head = ui
                .add(
                    egui::Label::new(egui::RichText::new(&name).strong())
                        .truncate()
                        .sense(egui::Sense::click()),
                )
                .on_hover_text(display_path(&root));
            menus::context(&head, |ui| {
                folder_menu(
                    ui,
                    &root,
                    true,
                    std::slice::from_ref(&root),
                    &clip,
                    busy,
                    &mut act,
                )
            });
            // The folder itself is a place a drag can be let go on, as every folder row is.
            drops.push((root.clone(), head.rect));
            drawn.push((root.clone(), head.rect));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("×")
                    .on_hover_text(tr("Hide the side bar"))
                    .clicked()
                {
                    act = Some(Act::Hide);
                }
                if ui
                    .small_button("⟳")
                    .on_hover_text(tr("Read the folders again"))
                    .clicked()
                {
                    act = Some(Act::Refresh);
                }
                if ui
                    .small_button("⊟")
                    .on_hover_text(tr("Collapse all folders"))
                    .clicked()
                {
                    act = Some(Act::CollapseAll);
                }
                let glyph = if self.folder.order.desc {
                    icon::SORT_DESCENDING
                } else {
                    icon::SORT_ASCENDING
                };
                ui.menu_button(glyph, |ui| {
                    for s in Sort::ALL {
                        if ui.radio(self.folder.order.sort == s, s.label()).clicked() {
                            act = Some(Act::Order(Order {
                                sort: s,
                                ..self.folder.order
                            }));
                            ui.close();
                        }
                    }
                    ui.separator();
                    let mut rev = self.folder.order.desc;
                    if ui.checkbox(&mut rev, tr("Reverse order")).changed() {
                        act = Some(Act::Order(Order {
                            desc: rev,
                            ..self.folder.order
                        }));
                    }
                })
                .response
                .on_hover_text(tr("Sort the files"));
                if self.folder.busy() {
                    ui.spinner();
                }
            });
        });
        let filter = ui.add(
            egui::TextEdit::singleline(&mut self.folder.filter)
                .hint_text(tr("Filter names"))
                .desired_width(f32::INFINITY),
        );
        if filter.changed() {
            self.folder.dirty = true;
        }
        ui.separator();
        let active = self
            .docs
            .get(self.active)
            .and_then(|d| d.unpacked_from.clone().or_else(|| d.path.clone()));
        let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
        // The icons asked for until now get their turn in the frame, read for the square they are
        // drawn in.
        let side = (super::file_icons::BOX * ui.ctx().pixels_per_point()).round() as u32;
        self.icons.pump(ui.ctx(), side);
        // Borrowed out for the frame (a folder may have hundreds of thousands of rows).
        self.folder.rows();
        let rows = std::mem::take(&mut self.folder.rows);
        let icons = &mut self.icons;
        if rows.is_empty() && !self.folder.filter.trim().is_empty() {
            ui.weak(tr("No names match the filter in the folders read so far."));
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, row_h, rows.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for row in &rows[range] {
                    let depth = match row {
                        Row::Entry { depth, .. }
                        | Row::Loading(depth)
                        | Row::Failed(depth, _)
                        | Row::Empty(depth) => *depth,
                    };
                    ui.horizontal(|ui| {
                        ui.add_space(depth as f32 * INDENT);
                        match row {
                            Row::Entry { entry, open, .. } => {
                                super::fonts::note_ui(ui, &entry.name);
                                // A folder's triangle (drawn: the fonts lack ▾), pointing down when open.
                                let (icon, icon_r) = ui.allocate_exact_size(
                                    egui::vec2(INDENT, row_h),
                                    egui::Sense::click(),
                                );
                                if entry.dir {
                                    let c = icon.center();
                                    let s = 3.5;
                                    let points = if *open {
                                        vec![
                                            c + egui::vec2(-s, -s * 0.6),
                                            c + egui::vec2(s, -s * 0.6),
                                            c + egui::vec2(0.0, s * 0.8),
                                        ]
                                    } else {
                                        vec![
                                            c + egui::vec2(-s * 0.6, -s),
                                            c + egui::vec2(s * 0.8, 0.0),
                                            c + egui::vec2(-s * 0.6, s),
                                        ]
                                    };
                                    ui.painter().add(egui::Shape::convex_polygon(
                                        points,
                                        ui.visuals().weak_text_color(),
                                        egui::Stroke::NONE,
                                    ));
                                    if icon_r.clicked() {
                                        act = Some(Act::Toggle(entry.path.clone()));
                                    }
                                }
                                // The system's icon of the file's kind, where the platform has them.
                                let slot = ui.allocate_exact_size(
                                    egui::vec2(super::file_icons::BOX, row_h),
                                    egui::Sense::hover(),
                                );
                                if let Some(t) = icons.row(ui, entry.dir, &entry.name, &entry.path)
                                {
                                    let edge = super::file_icons::BOX.min(row_h - 2.0);
                                    let r = egui::Rect::from_center_size(
                                        slot.0.center(),
                                        egui::vec2(edge, edge),
                                    );
                                    ui.painter().image(
                                        t.id(),
                                        r,
                                        egui::Rect::from_min_max(
                                            egui::pos2(0.0, 0.0),
                                            egui::pos2(1.0, 1.0),
                                        ),
                                        egui::Color32::WHITE,
                                    );
                                }
                                let width = ui.available_width();
                                let in_sel =
                                    chosen.iter().any(|q| super::same_path(q, &entry.path));
                                // The file this tab is showing keeps its mark; so does every row
                                // the person chose, which is what a paste will take.
                                let on_tab = !entry.dir
                                    && active
                                        .as_deref()
                                        .is_some_and(|a| super::same_path(a, &entry.path));
                                let b =
                                    egui::Button::selectable(in_sel || on_tab, entry.name.as_str())
                                        .truncate()
                                        .min_size(egui::vec2(width, row_h));
                                // The size on the right (and, for a folder, nothing: the name stays on the left).
                                let b = b.shortcut_text(if entry.dir {
                                    String::new()
                                } else {
                                    human_bytes(entry.size)
                                });
                                let r = ui.add(b).on_hover_text(display_path(&entry.path));
                                // The same rectangle asked for a drag as well, so that a row can be
                                // both clicked and carried.
                                let d = ui.interact(r.rect, r.id, egui::Sense::DRAG);
                                let (cmd, shift) =
                                    ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                                if d.drag_started() {
                                    // A row outside the choice is chosen by the drag that takes it,
                                    // as it is before a paste; the rows already chosen ride along.
                                    if in_sel {
                                        drag = Some(chosen.clone());
                                    } else {
                                        pick = Some((entry.path.clone(), How::One));
                                        drag = Some(vec![entry.path.clone()]);
                                    }
                                }
                                if entry.dir {
                                    drops.push((entry.path.clone(), r.rect));
                                }
                                if r.clicked() && drag.is_none() {
                                    if cmd {
                                        pick = Some((entry.path.clone(), How::Add));
                                    } else if shift {
                                        pick = Some((entry.path.clone(), How::Range));
                                    } else {
                                        pick = Some((entry.path.clone(), How::One));
                                        act = Some(if entry.dir {
                                            Act::Toggle(entry.path.clone())
                                        } else {
                                            Act::Open(entry.path.clone())
                                        });
                                    }
                                }
                                // A right-click on one of the chosen rows keeps the choice, which is
                                // what the menu then works on; anywhere else it chooses that row.
                                if r.secondary_clicked() && !in_sel {
                                    pick = Some((entry.path.clone(), How::One));
                                }
                                let paths: Vec<PathBuf> = if in_sel && chosen.len() > 1 {
                                    chosen.clone()
                                } else {
                                    vec![entry.path.clone()]
                                };
                                let at = entry.path.clone();
                                menus::context(&r, |ui| {
                                    if entry.dir {
                                        folder_menu(ui, &at, false, &paths, &clip, busy, &mut act);
                                    } else {
                                        file_menu(ui, &at, &paths, &clip, busy, &mut act);
                                    }
                                });
                                drawn.push((entry.path.clone(), r.rect));
                            }
                            Row::Loading(_) | Row::Empty(_) | Row::Failed(..) => {
                                ui.add_space(INDENT + super::file_icons::BOX);
                                let (text, color) = match row {
                                    Row::Loading(_) => {
                                        (tr("Reading…").to_string(), ui.visuals().weak_text_color())
                                    }
                                    Row::Empty(_) => {
                                        (tr("(empty)").to_string(), ui.visuals().weak_text_color())
                                    }
                                    Row::Failed(_, e) => (e.clone(), ui.visuals().error_fg_color),
                                    _ => unreachable!(),
                                };
                                let r = ui.allocate_ui_with_layout(
                                    egui::vec2(ui.available_width(), row_h),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&text).color(color),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                                r.response.on_hover_text(text);
                            }
                        }
                    });
                }
            });
        self.folder.rows = rows;
        // The folder the pointer is over is where a drag goes, whether the button is still down or
        // came up this frame. Asking the rows themselves would miss the release: egui reports a
        // release as stopped rather than dragged, so the folder under the pointer would go unnoticed
        // exactly in the frame the answer is needed.
        let (held, alt, at) =
            ui.input(|i| (i.pointer.any_down(), i.modifiers.alt, i.pointer.hover_pos()));
        let over = drag.as_ref().and_then(|_| {
            at.and_then(|p| {
                drops
                    .iter()
                    .rev()
                    .find(|(_, r)| r.contains(p))
                    .map(|(d, r)| (d.clone(), *r))
            })
        });
        if let Some((_, r)) = &over {
            ui.painter().rect_stroke(
                r.shrink(1.0),
                4.0,
                egui::Stroke::new(1.5, ui.visuals().selection.stroke.color),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(paths) = drag.take() {
            if held {
                drag = Some(paths);
            } else if let Some((dir, _)) = &over {
                // A folder cannot go into itself; everything else the drag carries can. The engine
                // refuses the rest, such as a folder into one of its own folders.
                let into: Vec<PathBuf> = paths
                    .iter()
                    .filter(|p| !super::same_path(p, dir))
                    .cloned()
                    .collect();
                if !into.is_empty() {
                    act = Some(if alt {
                        Act::CopyTo(into, dir.clone())
                    } else {
                        Act::MoveTo(into, dir.clone())
                    });
                }
            }
        }
        if drag.is_some() {
            ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Grabbing);
        }
        self.folder.drag = drag;
        self.folder.selected = chosen;
        if let Some((p, how)) = pick {
            // The rows are borrowed back out for the choice, which reaches for the ones beside it.
            let rows = std::mem::take(&mut self.folder.rows);
            self.folder.pick(&p, how, &rows);
            self.folder.rows = rows;
        }
        self.folder.drawn = drawn;
        match act {
            Some(Act::Toggle(dir)) => {
                let f = &mut self.folder;
                if !f.expanded.remove(&dir) {
                    f.expanded.insert(dir.clone());
                    if !f.listings.contains_key(&dir) {
                        f.request(dir, &self.waker);
                    }
                }
                f.dirty = true;
                self.persist_state();
            }
            Some(Act::Open(p)) => self.open_path(p),
            Some(Act::Shell(p, a)) => self.shell_file(&p, a),
            Some(Act::CopyPath(p)) => {
                ui.ctx().copy_text(display_path(&p));
                self.notify(tr("Copied.").into(), None);
            }
            Some(Act::FindIn(dir)) => {
                self.files.dir = display_path(&dir);
                self.open_find_in_files();
            }
            Some(Act::ReplaceIn(dir)) => {
                self.repl.dir = display_path(&dir);
                self.open_replace_in_files();
            }
            Some(Act::CompareFolders(dir)) => {
                self.cmp.a = display_path(&dir);
                self.open_folder_compare();
            }
            Some(Act::Dupes(dir)) => {
                self.dupes.dir = display_path(&dir);
                self.open_duplicates();
            }
            Some(Act::RenameAll(paths)) => self.open_rename_all(paths),
            Some(Act::Refresh) => self.refresh_folder(),
            Some(Act::CollapseAll) => {
                let f = &mut self.folder;
                f.expanded.retain(|p| Some(p) == f.root.as_ref());
                f.dirty = true;
                self.persist_state();
            }
            Some(Act::Order(order)) => {
                if self.folder.set_order(order, &self.waker) {
                    self.persist_state();
                }
            }
            Some(Act::Hide) => {
                self.folder.visible = false;
                self.persist_state();
            }
            Some(Act::Close) => self.close_folder(),
            Some(Act::NewFile(dir)) => self.ask_name(super::file_ops::NameKind::NewFile, dir),
            Some(Act::NewFolder(dir)) => self.ask_name(super::file_ops::NameKind::NewFolder, dir),
            Some(Act::Rename(p)) => self.ask_name(super::file_ops::NameKind::Rename, p),
            Some(Act::Trash(p)) => self.ask_trash(p),
            Some(Act::Cut(p)) => self.set_clip(p, true),
            Some(Act::Copy(p)) => self.set_clip(p, false),
            Some(Act::Duplicate(p)) => self.duplicate(p),
            Some(Act::PasteInto(d)) => self.paste_files(d),
            Some(Act::MoveTo(p, d)) => self.file_job(super::file_ops::Job::Move, Some(d), p, false),
            Some(Act::CopyTo(p, d)) => self.file_job(super::file_ops::Job::Copy, Some(d), p, false),
            None => {}
        }
    }
}

/// The right-click menu of a folder in the side bar. `paths` are the rows it works on — the whole
/// choice when the folder is part of it — and `dir` is where a paste puts them.
fn folder_menu(
    ui: &mut egui::Ui,
    dir: &Path,
    root: bool,
    paths: &[PathBuf],
    clip: &Option<(Vec<PathBuf>, bool)>,
    busy: bool,
    act: &mut Option<Act>,
) {
    if ui.button(tr("New file…")).clicked() {
        *act = Some(Act::NewFile(dir.to_path_buf()));
    }
    if ui.button(tr("New folder…")).clicked() {
        *act = Some(Act::NewFolder(dir.to_path_buf()));
    }
    ui.separator();
    // Cutting the open folder would move it out from under the side bar that shows it, so the root
    // is only ever offered as something to copy.
    let own: &[PathBuf] = if root { &[] } else { paths };
    clip_items(ui, own, dir, paths, clip, busy, act);
    if !root {
        ui.separator();
        if ui.button(tr("Rename…")).clicked() {
            *act = Some(Act::Rename(dir.to_path_buf()));
        }
        if ui.button(super::file_ops::trash_label()).clicked() {
            *act = Some(Act::Trash(dir.to_path_buf()));
        }
    }
    ui.separator();
    if ui.button(tr("Find in files…")).clicked() {
        *act = Some(Act::FindIn(dir.to_path_buf()));
    }
    if ui.button(tr("Replace in files…")).clicked() {
        *act = Some(Act::ReplaceIn(dir.to_path_buf()));
    }
    if ui.button(tr("Compare folders…")).clicked() {
        *act = Some(Act::CompareFolders(dir.to_path_buf()));
    }
    if ui.button(tr("Find duplicate files here")).clicked() {
        *act = Some(Act::Dupes(dir.to_path_buf()));
    }
    // One name has a Rename… of its own; a rule is only worth a window once there is more than one.
    if paths.len() > 1
        && ui
            .button(tr("Rename these…"))
            .on_hover_text(trf(
                "{n} names are chosen.",
                &[("n", &paths.len().to_string())],
            ))
            .clicked()
    {
        *act = Some(Act::RenameAll(paths.to_vec()));
    }
    if ui.button(tr("Open terminal here")).clicked() {
        *act = Some(Act::Shell(dir.to_path_buf(), ShellAction::Terminal));
    }
    if ui.button(tr("Show in folder")).clicked() {
        *act = Some(Act::Shell(dir.to_path_buf(), ShellAction::Reveal));
    }
    if ui.button(tr("Copy path")).clicked() {
        *act = Some(Act::CopyPath(dir.to_path_buf()));
    }
    ui.separator();
    if ui.button(tr("Read the folders again")).clicked() {
        *act = Some(Act::Refresh);
    }
    if ui.button(tr("Close folder")).clicked() {
        *act = Some(Act::Close);
    }
}

/// Cut, Copy, Duplicate and Paste: what the side bar's own clipboard does. The three take the rows
/// the menu was opened on, which is a whole choice when the row is part of one; Paste puts them
/// into the folder the menu was opened in. A run that has not answered yet disables all four, since
/// two of them rewriting the same listings leave nobody the wiser which folder holds what.
fn clip_items(
    ui: &mut egui::Ui,
    paths: &[PathBuf],
    into: &Path,
    all: &[PathBuf],
    clip: &Option<(Vec<PathBuf>, bool)>,
    busy: bool,
    act: &mut Option<Act>,
) {
    ui.add_enabled_ui(!busy, |ui| {
        if !paths.is_empty() {
            if ui.button(tr("Cut")).clicked() {
                *act = Some(Act::Cut(paths.to_vec()));
                ui.close();
            }
            if ui.button(tr("Copy")).clicked() {
                *act = Some(Act::Copy(paths.to_vec()));
                ui.close();
            }
            if ui.button(tr("Duplicate")).clicked() {
                *act = Some(Act::Duplicate(paths.to_vec()));
                ui.close();
            }
        } else if ui.button(tr("Copy")).clicked() {
            // The open folder itself: only ever something to copy elsewhere.
            *act = Some(Act::Copy(all.to_vec()));
            ui.close();
        }
        if clip.is_some() && ui.button(tr("Paste")).clicked() {
            *act = Some(Act::PasteInto(into.to_path_buf()));
            ui.close();
        }
    });
}

/// The right-click menu of a file in the side bar.
fn file_menu(
    ui: &mut egui::Ui,
    file: &Path,
    paths: &[PathBuf],
    clip: &Option<(Vec<PathBuf>, bool)>,
    busy: bool,
    act: &mut Option<Act>,
) {
    if ui.button(tr("Open")).clicked() {
        *act = Some(Act::Open(file.to_path_buf()));
    }
    if ui.button(tr("Open with the default app")).clicked() {
        *act = Some(Act::Shell(file.to_path_buf(), ShellAction::Default));
    }
    if ui.button(tr("Show in folder")).clicked() {
        *act = Some(Act::Shell(file.to_path_buf(), ShellAction::Reveal));
    }
    if ui.button(tr("Open terminal here")).clicked() {
        *act = Some(Act::Shell(file.to_path_buf(), ShellAction::Terminal));
    }
    if ui.button(tr("Copy path")).clicked() {
        *act = Some(Act::CopyPath(file.to_path_buf()));
    }
    ui.separator();
    // A file has no folder of its own to paste into, so its own is the place.
    let into = file.parent().unwrap_or(file).to_path_buf();
    clip_items(ui, paths, &into, paths, clip, busy, act);
    ui.separator();
    if ui.button(tr("Rename…")).clicked() {
        *act = Some(Act::Rename(file.to_path_buf()));
    }
    if paths.len() > 1
        && ui
            .button(tr("Rename these…"))
            .on_hover_text(trf(
                "{n} names are chosen.",
                &[("n", &paths.len().to_string())],
            ))
            .clicked()
    {
        *act = Some(Act::RenameAll(paths.to_vec()));
    }
    if ui.button(super::file_ops::trash_label()).clicked() {
        *act = Some(Act::Trash(file.to_path_buf()));
    }
}

/// "Opened folder {name}" for screen readers and the log.
pub(crate) fn opened_text(root: &Path) -> String {
    trf("Opened folder {name}", &[("name", &display_path(root))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec![
            "file10.log",
            "File2.log",
            "file1.log",
            "a",
            "B",
            "file02.log",
        ];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(
            v,
            [
                "a",
                "B",
                "file1.log",
                "File2.log",
                "file02.log",
                "file10.log"
            ]
        );
    }

    #[test]
    fn sort_keys() {
        let e = |name: &str, dir: bool, size: u64, days: u64| Entry {
            name: name.into(),
            path: PathBuf::from(name),
            dir,
            size,
            modified: std::time::UNIX_EPOCH + std::time::Duration::from_secs(days * 86_400),
        };
        fn names(v: &[Entry]) -> Vec<&str> {
            v.iter().map(|e| e.name.as_str()).collect()
        }
        let mut v = vec![
            e("notes.txt", false, 30, 5),
            e("src", true, 0, 1),
            e("a.log", false, 100, 9),
            e("big.tar.gz", false, 7, 2),
            e("LICENSE", false, 1_000, 3),
        ];
        // Folders stay on top of every order, and names order the entries of one value.
        sort_entries(
            &mut v,
            Order {
                sort: Sort::Name,
                desc: false,
            },
        );
        assert_eq!(
            names(&v),
            ["src", "a.log", "big.tar.gz", "LICENSE", "notes.txt"]
        );
        sort_entries(
            &mut v,
            Order {
                sort: Sort::Name,
                desc: true,
            },
        );
        assert_eq!(
            names(&v),
            ["src", "notes.txt", "LICENSE", "big.tar.gz", "a.log"]
        );
        // The kind is what comes after the last dot; a name without one is a kind of its own.
        sort_entries(
            &mut v,
            Order {
                sort: Sort::Kind,
                desc: false,
            },
        );
        assert_eq!(
            names(&v),
            ["src", "LICENSE", "big.tar.gz", "a.log", "notes.txt"]
        );
        sort_entries(
            &mut v,
            Order {
                sort: Sort::Size,
                desc: false,
            },
        );
        assert_eq!(
            names(&v),
            ["src", "big.tar.gz", "notes.txt", "a.log", "LICENSE"]
        );
        sort_entries(
            &mut v,
            Order {
                sort: Sort::Date,
                desc: true,
            },
        );
        assert_eq!(
            names(&v),
            ["src", "a.log", "notes.txt", "LICENSE", "big.tar.gz"]
        );
    }

    #[test]
    fn listing_and_rows() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::create_dir_all(p.join("sub").join("deep")).unwrap();
        std::fs::create_dir(p.join(".git")).unwrap();
        std::fs::write(p.join("b.log"), "12345").unwrap();
        std::fs::write(p.join("a10.txt"), "").unwrap();
        std::fs::write(p.join("a9.txt"), "").unwrap();
        std::fs::write(p.join("sub").join("x.log"), "x").unwrap();
        let top = list_dir(p, Order::default()).unwrap();
        let names: Vec<&str> = top.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["sub", "a9.txt", "a10.txt", "b.log"]);
        assert_eq!((top[0].dir, top[3].size), (true, 5));
        assert!(list_dir(&p.join("missing"), Order::default()).is_err());

        let mut f = FolderUi {
            root: Some(p.to_path_buf()),
            ..Default::default()
        };
        f.expanded.insert(p.to_path_buf());
        assert_eq!(f.rows(), [Row::Loading(0)]);
        f.listings
            .insert(p.to_path_buf(), Listing::Ready(top, Order::default()));
        f.dirty = true;
        assert_eq!(f.rows().len(), 4);
        // Expanding a folder shows "Reading…" under it until it is read.
        f.expanded.insert(p.join("sub"));
        f.dirty = true;
        assert_eq!(f.rows()[1], Row::Loading(1));
        f.listings.insert(
            p.join("sub"),
            Listing::Ready(
                list_dir(&p.join("sub"), Order::default()).unwrap(),
                Order::default(),
            ),
        );
        f.dirty = true;
        let rows = f.rows().to_vec();
        let shown: Vec<(u16, &str)> = rows
            .iter()
            .filter_map(|r| {
                if let Row::Entry { depth, entry, .. } = r {
                    Some((*depth, entry.name.as_str()))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(
            shown,
            [
                (0, "sub"),
                (1, "deep"),
                (1, "x.log"),
                (0, "a9.txt"),
                (0, "a10.txt"),
                (0, "b.log")
            ]
        );
        // A filter keeps the matches and the folders leading to them, open or not.
        f.expanded.remove(&p.join("sub"));
        f.filter = "X.L".into();
        f.dirty = true;
        let rows = f.rows().to_vec();
        assert_eq!(rows.len(), 2);
        assert!(matches!(&rows[0], Row::Entry { entry, open: true, .. } if entry.name == "sub"));
        assert!(matches!(&rows[1], Row::Entry { depth: 1, entry, .. } if entry.name == "x.log"));
        assert_eq!(f.expanded_to_keep(), Vec::<PathBuf>::new());
    }

    /// A folder that was already being read when the order changed answers in the old one, and
    /// arriving late must not put the side bar back: the listing is brought into the order wanted.
    #[test]
    fn a_listing_that_arrives_late_takes_the_current_order() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        std::fs::write(p.join("a.log"), "12345").unwrap();
        std::fs::write(p.join("z.txt"), "1").unwrap();
        let mut f = FolderUi {
            root: Some(p.to_path_buf()),
            order: Order {
                sort: Sort::Size,
                desc: false,
            },
            ..Default::default()
        };
        let _ = f.tx.send((
            p.to_path_buf(),
            list_dir(p, Order::default()),
            Order::default(),
        ));
        f.poll(&jobs::noop_waker());
        let rows = f.rows().to_vec();
        let names: Vec<&str> = rows
            .iter()
            .filter_map(|r| match r {
                Row::Entry { entry, .. } => Some(entry.name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["z.txt", "a.log"], "the smaller file first");
    }
}
