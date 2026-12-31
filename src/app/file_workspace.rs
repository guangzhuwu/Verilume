//! View → File workspace: two folders side by side, the navigation shell around the editor.
//! Each pane reads its folder on a worker (the latest navigation wins), paints only the rows on
//! screen, and hands a double-clicked file to the editor as a document tab. The listing, order
//! and selection come from the side bar's own primitives, so the two views read folders alike.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::{Key, KeyboardShortcut, Modifiers};
use verilume::file::display_path;
use verilume::jobs::{self, human_bytes, Waker};

use super::file_ops::{under, Job};
use super::folder_tree::{list_dir, sort_entries, Entry, How, Order, Sort};
use super::i18n::{tr, trf};
use super::keynav::RowReveal;
use super::toolbar::icons::regular as icon;
use super::VerilumeApp;

/// A folder with more files than this is ordered again on a worker when the sort changes, not in
/// the frame that changes it (the side bar's own threshold).
const RESORT_MAX: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn other(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// What a pane's workers bring back.
enum PaneMsg {
    Listed {
        serial: u64,
        dir: PathBuf,
        rows: Result<Vec<Entry>, String>,
        order: Order,
    },
    /// Names for a tab completion, already narrowed to the typed prefix.
    Names {
        serial: u64,
        input: String,
        names: Vec<(String, bool)>,
    },
}

/// What a click on the tab strip asked for.
enum TabAct {
    Switch(usize),
    Close(usize),
    New,
    Split,
    Pick,
}

/// One folder browser: its current folder, the listing read on a worker, the choice, the path
/// bar and filter, and the back/forward trail. It owns no file-job logic.
pub struct FilePane {
    pub cwd: PathBuf,
    pub order: Order,
    pub filter: String,
    pub path_text: String,
    pub selected: Vec<PathBuf>,
    anchor: Option<PathBuf>,
    /// The row the arrow keys stand on, an index into the shown listing.
    pub caret: Option<usize>,
    rows: Vec<Entry>,
    shown: Vec<Entry>,
    dirty: bool,
    pub reading: bool,
    pub error: Option<String>,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    /// The pane's own folder tabs; the current one always names cwd.
    pub tabs: Vec<PathBuf>,
    pub tab: usize,
    /// Monotonic navigation id: a listing read under an older one is not the folder shown.
    serial: u64,
    comp_serial: u64,
    tx: Sender<PaneMsg>,
    rx: Receiver<PaneMsg>,
    reveal: RowReveal,
    /// Where each row was drawn last frame (the self-test clicks them).
    pub drawn: Vec<(PathBuf, egui::Rect)>,
    /// Where the Open folder… button drew last frame (the self-test asserts it is offered).
    pub pick_rect: Option<egui::Rect>,
}

impl FilePane {
    pub fn new(cwd: PathBuf) -> Self {
        let (tx, rx) = channel();
        let path_text = display_path(&cwd);
        let tabs = vec![cwd.clone()];
        FilePane {
            cwd,
            order: Order::default(),
            filter: String::new(),
            path_text,
            selected: Vec::new(),
            anchor: None,
            caret: None,
            rows: Vec::new(),
            shown: Vec::new(),
            dirty: true,
            reading: false,
            error: None,
            back: Vec::new(),
            forward: Vec::new(),
            tabs,
            tab: 0,
            serial: 0,
            comp_serial: 0,
            tx,
            rx,
            reveal: Default::default(),
            drawn: Vec::new(),
            pick_rect: None,
        }
    }

    /// Reads the current folder on a worker; the old rows stay shown until the new ones come.
    fn request(&mut self, waker: &Waker) {
        // Every folder change funnels through here, so the current tab always names cwd.
        self.tabs[self.tab] = self.cwd.clone();
        self.serial += 1;
        self.reading = true;
        self.error = None;
        let (tx, waker) = (self.tx.clone(), waker.clone());
        let (dir, order, serial) = (self.cwd.clone(), self.order, self.serial);
        jobs::spawn("list-workspace", move || {
            let rows = list_dir(&dir, order);
            let _ = tx.send(PaneMsg::Listed {
                serial,
                dir,
                rows,
                order,
            });
            waker();
        });
    }

    /// Goes to a folder, remembering the one left for Back. The same folder is read again.
    pub fn navigate(&mut self, dir: PathBuf, waker: &Waker) {
        if dir != self.cwd {
            self.back.push(std::mem::replace(&mut self.cwd, dir));
            self.forward.clear();
        }
        self.selected.clear();
        self.anchor = None;
        self.caret = None;
        self.path_text = display_path(&self.cwd);
        self.request(waker);
    }

    pub fn refresh(&mut self, waker: &Waker) {
        self.request(waker);
    }

    pub fn go_back(&mut self, waker: &Waker) {
        if let Some(dir) = self.back.pop() {
            self.forward.push(std::mem::replace(&mut self.cwd, dir));
            self.after_jump(waker);
        }
    }

    pub fn go_forward(&mut self, waker: &Waker) {
        if let Some(dir) = self.forward.pop() {
            self.back.push(std::mem::replace(&mut self.cwd, dir));
            self.after_jump(waker);
        }
    }

    pub fn go_up(&mut self, waker: &Waker) {
        if let Some(dir) = self.cwd.parent() {
            let dir = dir.to_path_buf();
            self.forward.push(std::mem::replace(&mut self.cwd, dir));
            self.after_jump(waker);
        }
    }

    fn after_jump(&mut self, waker: &Waker) {
        self.selected.clear();
        self.anchor = None;
        self.caret = None;
        self.path_text = display_path(&self.cwd);
        self.request(waker);
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Opens a folder as a new tab and stands on it; the tab's history starts fresh.
    pub fn open_tab(&mut self, dir: PathBuf, waker: &Waker) {
        self.tabs.push(dir);
        self.switch_tab(self.tabs.len() - 1, waker);
    }

    pub fn switch_tab(&mut self, i: usize, waker: &Waker) {
        if i >= self.tabs.len() {
            return;
        }
        self.tab = i;
        let dir = self.tabs[i].clone();
        self.navigate(dir, waker);
        self.back.clear();
        self.forward.clear();
    }

    /// Closes a tab; the last one stays. Closing the current tab stands on its neighbour.
    pub fn close_tab(&mut self, i: usize, waker: &Waker) {
        if i >= self.tabs.len() || self.tabs.len() == 1 {
            return;
        }
        self.tabs.remove(i);
        if self.tab == i {
            let next = i.min(self.tabs.len() - 1);
            self.switch_tab(next, waker);
        } else if self.tab > i {
            self.tab -= 1;
        }
    }

    /// Sets the order; a listing too big to order in a frame is read again on a worker.
    pub fn set_order(&mut self, order: Order, waker: &Waker) {
        if order == self.order {
            return;
        }
        self.order = order;
        if self.rows.len() > RESORT_MAX {
            self.request(waker);
        } else {
            sort_entries(&mut self.rows, order);
            self.dirty = true;
        }
    }

    /// Takes what the workers brought back. A listing read under an older navigation is dropped;
    /// a completion lands only while the path bar still holds the text it was asked for.
    pub fn poll(&mut self, waker: &Waker) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                PaneMsg::Listed {
                    serial,
                    dir,
                    rows,
                    order,
                } => {
                    if serial != self.serial || dir != self.cwd {
                        continue;
                    }
                    self.reading = false;
                    match rows {
                        Ok(mut v) => {
                            if order != self.order {
                                if v.len() > RESORT_MAX {
                                    self.rows = v;
                                    self.dirty = true;
                                    self.request(waker);
                                    continue;
                                }
                                sort_entries(&mut v, self.order);
                            }
                            self.rows = v;
                            self.error = None;
                        }
                        Err(e) => {
                            self.rows.clear();
                            self.error = Some(e);
                        }
                    }
                    self.dirty = true;
                }
                PaneMsg::Names {
                    serial,
                    input,
                    names,
                } => {
                    if serial == self.comp_serial && self.path_text == input {
                        self.complete(&names);
                    }
                }
            }
        }
    }

    /// The rows to draw: the listing narrowed by the filter, rebuilt only when something changed.
    pub fn shown(&mut self) -> &[Entry] {
        self.rebuild();
        &self.shown
    }

    fn rebuild(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.shown.clear();
        for e in &self.rows {
            if filter_matches(&e.name, &self.filter) {
                self.shown.push(e.clone());
            }
        }
        self.selected
            .retain(|p| self.shown.iter().any(|e| super::same_path(&e.path, p)));
        if self.caret.is_some_and(|c| c >= self.shown.len()) {
            self.caret = None;
        }
    }

    /// Chooses rows as the side bar does: one, added to the choice, or the span from the anchor.
    pub fn pick(&mut self, path: &Path, how: How) {
        self.rebuild();
        let p = path.to_path_buf();
        let at = |q: &Path| self.shown.iter().position(|e| super::same_path(&e.path, q));
        match how {
            How::One => {
                self.caret = at(&p);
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
                self.caret = at(&p);
                self.anchor = Some(p);
            }
            How::Range => {
                let (Some(from), Some(to)) = (self.anchor.as_deref().and_then(at), at(&p)) else {
                    self.pick(&p, How::One);
                    return;
                };
                let (lo, hi) = (from.min(to), from.max(to));
                self.selected = self.shown[lo..=hi].iter().map(|e| e.path.clone()).collect();
                self.caret = Some(to);
            }
        }
    }

    pub fn select_all(&mut self) {
        self.rebuild();
        self.anchor = self.shown.first().map(|e| e.path.clone());
        self.selected = self.shown.iter().map(|e| e.path.clone()).collect();
        self.caret = if self.shown.is_empty() { None } else { Some(0) };
    }

    /// Moves the arrow-key row, growing the choice from the anchor with Shift held.
    pub fn move_caret(&mut self, delta: isize, extend: bool) {
        self.rebuild();
        let n = self.shown.len();
        if n == 0 {
            return;
        }
        let cur = self.caret.unwrap_or(0);
        let next = (cur as isize + delta).clamp(0, n as isize - 1) as usize;
        let p = self.shown[next].path.clone();
        self.pick(&p, if extend { How::Range } else { How::One });
    }

    /// The first or last row (Home / End).
    pub fn caret_edge(&mut self, end: bool) {
        self.rebuild();
        let n = self.shown.len();
        if n == 0 {
            return;
        }
        let p = self.shown[if end { n - 1 } else { 0 }].path.clone();
        self.pick(&p, How::One);
    }

    pub fn caret_path(&mut self) -> Option<PathBuf> {
        self.rebuild();
        self.caret
            .and_then(|c| self.shown.get(c))
            .map(|e| e.path.clone())
    }

    /// Asks the worker for the names a tab completion can extend the path bar with.
    pub fn request_completion(&mut self, waker: &Waker) {
        let input = self.path_text.clone();
        let Some(parsed) = parse_path(&input, &self.cwd) else {
            return;
        };
        let (parent, prefix) = if input.ends_with('/') {
            (parsed, String::new())
        } else {
            let parent = parsed.parent().map_or(self.cwd.clone(), Path::to_path_buf);
            let prefix = parsed
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            (parent, prefix)
        };
        self.comp_serial += 1;
        let (tx, waker, serial) = (self.tx.clone(), waker.clone(), self.comp_serial);
        jobs::spawn("complete-workspace", move || {
            let names = list_dir(&parent, Order::default())
                .map(|v| {
                    let head = prefix.to_lowercase();
                    v.into_iter()
                        .filter(|e| e.name.to_lowercase().starts_with(&head))
                        .map(|e| (e.name, e.dir))
                        .collect()
                })
                .unwrap_or_default();
            let _ = tx.send(PaneMsg::Names {
                serial,
                input,
                names,
            });
            waker();
        });
    }

    /// Extends the path bar to the longest common prefix of the names; a lone folder gains a '/'.
    fn complete(&mut self, names: &[(String, bool)]) {
        if names.is_empty() || self.path_text.ends_with('/') {
            return;
        }
        let (head, tail) = match self.path_text.rfind('/') {
            Some(i) => (
                self.path_text[..=i].to_string(),
                self.path_text[i + 1..].to_string(),
            ),
            None => (String::new(), self.path_text.clone()),
        };
        let mut prefix = names[0].0.clone();
        for (n, _) in &names[1..] {
            let nl = n.to_lowercase();
            while !nl.starts_with(&prefix.to_lowercase()) {
                prefix.pop();
            }
        }
        if prefix.len() < tail.len() {
            return;
        }
        let mut next = format!("{head}{prefix}");
        if names.len() == 1 && names[0].1 && !next.ends_with('/') {
            next.push('/');
        }
        self.path_text = next;
    }
}

/// The two panes and which one the keyboard acts on.
pub struct FileWorkspace {
    pub visible: bool,
    pub active: Side,
    pub left: FilePane,
    pub right: FilePane,
}

impl Default for FileWorkspace {
    fn default() -> Self {
        FileWorkspace {
            visible: false,
            active: Side::Left,
            left: FilePane::new(home()),
            right: FilePane::new(home()),
        }
    }
}

impl FileWorkspace {
    pub fn pane(&mut self, side: Side) -> &mut FilePane {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    /// Opens the pane's current folder as a new tab in the other pane; the source stays put.
    pub fn split_tab(&mut self, side: Side, waker: &Waker) {
        let dir = self.pane(side).cwd.clone();
        self.pane(side.other()).open_tab(dir, waker);
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")))
}

fn tab_name(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| display_path(dir))
}

/// The folder a typed path names: `~`, a pasted `file://` url (percent escapes decoded), an
/// absolute path, or one relative to the pane's folder. Empty text names nothing.
pub fn parse_path(input: &str, cwd: &Path) -> Option<PathBuf> {
    let mut s = input.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix("file://") {
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = decode_percent(rest);
        let p = PathBuf::from(decoded);
        return Some(if p.is_absolute() { p } else { cwd.join(p) });
    }
    if s == "~" {
        return Some(home());
    }
    if let Some(rest) = s.strip_prefix("~/") {
        return Some(home().join(rest));
    }
    s = s.trim_end_matches('/');
    if s.is_empty() {
        return Some(PathBuf::from("/"));
    }
    let p = PathBuf::from(s);
    Some(if p.is_absolute() { p } else { cwd.join(p) })
}

fn decode_percent(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether a name passes the pane's filter: a `*`/`?` pattern matches the whole name, plain text
/// is a case-insensitive part of it, and an empty filter passes everything.
pub fn filter_matches(name: &str, filter: &str) -> bool {
    let f = filter.trim().to_lowercase();
    if f.is_empty() {
        return true;
    }
    let n = name.to_lowercase();
    if f.contains('*') || f.contains('?') {
        wild_match(&n, &f)
    } else {
        n.contains(&f)
    }
}

/// Glob match with backtracking on `*`; `?` stands for one character.
fn wild_match(text: &str, pat: &str) -> bool {
    let (t, p): (Vec<char>, Vec<char>) = (text.chars().collect(), pat.chars().collect());
    let (mut ti, mut pi) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

impl VerilumeApp {
    /// View → File workspace: the two panes take the central area; the document tabs stay.
    pub(crate) fn toggle_workspace(&mut self) {
        if self.file_ws.visible {
            self.show_editor();
        } else {
            self.show_files();
        }
    }

    /// The workspace becomes the central view; its panes read their folders. The launch home and
    /// the return from closing the last document both come through here.
    pub(crate) fn show_files(&mut self) {
        self.file_ws.visible = true;
        if let Some(root) = self.folder.root.clone() {
            if self.file_ws.left.cwd != root {
                self.file_ws.left.navigate(root, &self.waker);
            } else {
                self.file_ws.left.refresh(&self.waker);
            }
        } else {
            self.file_ws.left.refresh(&self.waker);
        }
        self.file_ws.right.refresh(&self.waker);
    }

    /// A document becomes the central view: opening a file leaves the browser for the editor.
    pub(crate) fn show_editor(&mut self) {
        self.file_ws.visible = false;
    }

    pub(super) fn workspace_tick(&mut self) {
        // The launch home shows the workspace without a toggle: a pane that has never read its
        // folder does so the first time the workspace is ticked, so the browser is not empty.
        if self.file_ws.visible {
            for side in [Side::Left, Side::Right] {
                let pane = self.file_ws.pane(side);
                if pane.serial == 0 {
                    pane.refresh(&self.waker);
                }
            }
        }
        self.file_ws.left.poll(&self.waker);
        self.file_ws.right.poll(&self.waker);
    }

    /// Whether the workspace is the view the keyboard acts on now.
    pub(super) fn workspace_owns_keyboard(&self, ctx: &egui::Context) -> bool {
        self.file_ws.visible && !super::commands::text_field_focused(ctx) && !ctx.any_popup_open()
    }

    /// The two panes in the central area, split as the side-by-side views are.
    pub(super) fn workspace_panel(&mut self, ui: &mut egui::Ui, focus: bool, modal_open: bool) {
        let full = ui.available_rect_before_wrap();
        let mid = full.center().x.round();
        let left = egui::Rect::from_min_max(full.min, egui::pos2(mid - 2.0, full.bottom()));
        let right = egui::Rect::from_min_max(egui::pos2(mid + 2.0, full.top()), full.max);
        ui.painter().vline(
            mid,
            full.y_range(),
            ui.visuals().widgets.noninteractive.bg_stroke,
        );
        let active_rect = match self.file_ws.active {
            Side::Left => left,
            Side::Right => right,
        };
        ui.painter().rect_stroke(
            active_rect.shrink(1.0),
            0.0,
            egui::Stroke::new(1.0, ui.visuals().selection.stroke.color),
            egui::StrokeKind::Inside,
        );
        for side in [Side::Left, Side::Right] {
            let rect = match side {
                Side::Left => left,
                Side::Right => right,
            };
            let pane_focus = focus && self.file_ws.active == side;
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                self.workspace_pane(ui, side, pane_focus);
            });
        }
        self.workspace_keys(ui, focus, modal_open);
    }

    fn workspace_pane(&mut self, ui: &mut egui::Ui, side: Side, _focus: bool) {
        // A pointer press inside the pane makes it the one the keyboard acts on.
        if ui.input(|i| i.pointer.primary_pressed()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                if ui.max_rect().contains(pos) {
                    self.file_ws.active = side;
                    self.folder.key_focus = false;
                }
            }
        }
        let mut tab_act = None;
        self.file_ws.pane(side).pick_rect = None;
        ui.horizontal(|ui| {
            let pane = self.file_ws.pane(side);
            for i in 0..pane.tabs.len() {
                let full = display_path(&pane.tabs[i]);
                let r = ui
                    .add(egui::Button::selectable(
                        i == pane.tab,
                        tab_name(&pane.tabs[i]),
                    ))
                    .on_hover_text(full);
                if r.clicked() && i != pane.tab {
                    tab_act = Some(TabAct::Switch(i));
                }
                if pane.tabs.len() > 1
                    && ui
                        .small_button("×")
                        .on_hover_text(tr("Close tab"))
                        .clicked()
                {
                    tab_act = Some(TabAct::Close(i));
                }
            }
            if super::theme::icon_button(ui, "+", tr("New tab")).clicked() {
                tab_act = Some(TabAct::New);
            }
            if super::theme::icon_button(ui, "⇉", tr("Split to other pane")).clicked() {
                tab_act = Some(TabAct::Split);
            }
            let pick = super::theme::icon_button(ui, icon::FOLDER_OPEN, tr("Open folder…"));
            pane.pick_rect = Some(pick.rect);
            if pick.clicked() {
                tab_act = Some(TabAct::Pick);
            }
        });
        match tab_act {
            Some(TabAct::Switch(i)) => self.file_ws.pane(side).switch_tab(i, &self.waker),
            Some(TabAct::Close(i)) => self.file_ws.pane(side).close_tab(i, &self.waker),
            Some(TabAct::New) => {
                let dir = self.file_ws.pane(side).cwd.clone();
                self.file_ws.pane(side).open_tab(dir, &self.waker);
            }
            Some(TabAct::Split) => self.file_ws.split_tab(side, &self.waker),
            Some(TabAct::Pick) => {
                let start = self.file_ws.pane(side).cwd.clone();
                let dlg = crate::app::native_dialog::file()
                    .set_title(tr("Open folder"))
                    .set_directory(start);
                if let Some(dir) = dlg.pick_folder() {
                    self.file_ws.pane(side).open_tab(dir, &self.waker);
                }
            }
            None => {}
        }
        let pane = self.file_ws.pane(side);
        let mut transfer = None;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(pane.can_back(), |ui| {
                if super::theme::icon_button(ui, "←", tr("Back")).clicked() {
                    pane.go_back(&self.waker);
                }
            });
            ui.add_enabled_ui(pane.can_forward(), |ui| {
                if super::theme::icon_button(ui, "→", tr("Forward")).clicked() {
                    pane.go_forward(&self.waker);
                }
            });
            if super::theme::icon_button(ui, "↑", tr("Go to the parent folder")).clicked() {
                pane.go_up(&self.waker);
            }
            let can_transfer = !pane.selected.is_empty();
            ui.add_enabled_ui(can_transfer, |ui| {
                if super::theme::icon_button(ui, icon::COPY, tr("Copy to the other pane (F5)"))
                    .clicked()
                {
                    transfer = Some(Job::Copy);
                }
                if super::theme::icon_button(ui, icon::SWAP, tr("Move to the other pane (F6)"))
                    .clicked()
                {
                    transfer = Some(Job::Move);
                }
            });
            let glyph = if pane.order.desc {
                icon::SORT_DESCENDING
            } else {
                icon::SORT_ASCENDING
            };
            ui.menu_button(glyph, |ui| {
                for s in Sort::ALL {
                    if ui.radio(pane.order.sort == s, s.label()).clicked() {
                        pane.set_order(
                            Order {
                                sort: s,
                                ..pane.order
                            },
                            &self.waker,
                        );
                        ui.close();
                    }
                }
                ui.separator();
                let mut rev = pane.order.desc;
                if ui.checkbox(&mut rev, tr("Reverse order")).changed() {
                    pane.set_order(
                        Order {
                            desc: rev,
                            ..pane.order
                        },
                        &self.waker,
                    );
                }
            })
            .response
            .on_hover_text(tr("Sort the files"));
            if pane.reading {
                ui.spinner();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let filter = ui.add(
                    egui::TextEdit::singleline(&mut pane.filter)
                        .id(egui::Id::new(("ws_filter", side.id())))
                        .hint_text(tr("Filter names"))
                        .desired_width(140.0),
                );
                if filter.changed() {
                    pane.dirty = true;
                }
                if filter.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                    pane.filter.clear();
                    pane.dirty = true;
                    ui.memory_mut(|m| m.surrender_focus(filter.id));
                }
            });
        });
        let path_id = egui::Id::new(("ws_path", side.id()));
        let path = ui.add(
            egui::TextEdit::singleline(&mut pane.path_text)
                .id(path_id)
                .hint_text(tr("Path"))
                .desired_width(f32::INFINITY),
        );
        let mut nav = None;
        let mut open = None;
        let mut bad = None;
        if path.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
            pane.request_completion(&self.waker);
        }
        if path.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            pane.path_text = display_path(&pane.cwd);
            ui.memory_mut(|m| m.surrender_focus(path_id));
        }
        if path.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            match parse_path(&pane.path_text, &pane.cwd) {
                Some(p) if p.is_dir() => nav = Some(p),
                Some(p) if p.is_file() => open = Some(p),
                Some(p) => {
                    bad = Some(p);
                    pane.path_text = display_path(&pane.cwd);
                }
                None => pane.path_text = display_path(&pane.cwd),
            }
        }
        ui.separator();
        let row_h = ui.text_style_height(&egui::TextStyle::Body) + 8.0;
        let side_px = (super::file_icons::BOX * ui.ctx().pixels_per_point()).round() as u32;
        self.icons.pump(ui.ctx(), side_px);
        pane.rebuild();
        let cur = pane.caret;
        let mut list = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if let Some(y) = pane.reveal.offset(cur, row_h) {
            list = list.vertical_scroll_offset(y);
        }
        let mut drawn_rows = 0..0;
        let mut drawn = Vec::new();
        let mut pick = None;
        let icons = &mut self.icons;
        let n = pane.shown.len();
        let out = list.show_rows(ui, row_h, n, |ui, range| {
            drawn_rows = range.clone();
            ui.spacing_mut().item_spacing.y = 0.0;
            // The visible slice only: a folder of a million files paints the rows on screen.
            let rows: Vec<Entry> = pane.shown[range].to_vec();
            for e in &rows {
                ui.horizontal(|ui| {
                    super::fonts::note_ui(ui, &e.name);
                    let slot = ui.allocate_exact_size(
                        egui::vec2(super::file_icons::BOX, row_h),
                        egui::Sense::hover(),
                    );
                    if let Some(t) = icons.row(ui, e.dir, &e.name, &e.path) {
                        let edge = super::file_icons::BOX.min(row_h - 2.0);
                        let r =
                            egui::Rect::from_center_size(slot.0.center(), egui::vec2(edge, edge));
                        ui.painter().image(
                            t.id(),
                            r,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    let in_sel = pane.selected.iter().any(|q| super::same_path(q, &e.path));
                    let right = if e.dir {
                        super::archive::date(e.modified)
                    } else {
                        format!(
                            "{}  {}",
                            human_bytes(e.size),
                            super::archive::date(e.modified)
                        )
                    };
                    let b = egui::Button::selectable(in_sel, e.name.as_str())
                        .truncate()
                        .min_size(egui::vec2(ui.available_width(), row_h))
                        .shortcut_text(right);
                    let r = ui.add(b).on_hover_text(display_path(&e.path));
                    let (cmd, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                    if r.clicked() {
                        pick = Some((
                            e.path.clone(),
                            if cmd {
                                How::Add
                            } else if shift {
                                How::Range
                            } else {
                                How::One
                            },
                        ));
                    }
                    if r.double_clicked() {
                        if e.dir {
                            nav = Some(e.path.clone());
                        } else {
                            open = Some(e.path.clone());
                        }
                    }
                    drawn.push((e.path.clone(), r.rect));
                });
            }
        });
        pane.reveal.seen(drawn_rows, out.inner_rect.height());
        pane.drawn = drawn;
        if let Some((p, how)) = pick {
            pane.pick(&p, how);
        }
        if pane.shown().is_empty() {
            if let Some(e) = &pane.error {
                ui.colored_label(ui.visuals().error_fg_color, e.clone());
            } else if pane.reading {
                ui.weak(tr("Reading…"));
            } else if !pane.filter.trim().is_empty() {
                ui.weak(tr("No names match the filter in the folders read so far."));
            } else {
                ui.weak(tr("(empty)"));
            }
        }
        if let Some(p) = bad {
            self.notify(
                trf("{file} was not found.", &[("file", &display_path(&p))]),
                None,
            );
        }
        if let Some(job) = transfer {
            self.workspace_transfer(job);
        }
        if let Some(p) = nav {
            self.file_ws.pane(side).navigate(p, &self.waker);
        }
        if let Some(p) = open {
            self.open_path(p);
        }
    }

    /// The keys of the active pane: arrows move the row, Enter opens, Backspace goes up,
    /// Option+Tab hops to the other pane. A text field with the keyboard keeps every key.
    fn workspace_keys(&mut self, ui: &mut egui::Ui, focus: bool, modal_open: bool) {
        let ctx = ui.ctx().clone();
        if !focus || modal_open || !self.workspace_owns_keyboard(&ctx) {
            return;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::ALT, Key::Tab))) {
            self.file_ws.active = self.file_ws.active.other();
        }
        let side = self.file_ws.active;
        let pane = self.file_ws.pane(side);
        let mut open = None;
        let mut up = false;
        let mut transfer = None;
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::F5) {
                transfer = Some(Job::Copy);
            }
            if i.consume_key(Modifiers::NONE, Key::F6) {
                transfer = Some(Job::Move);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                pane.move_caret(-1, false);
            } else if i.consume_key(Modifiers::SHIFT, Key::ArrowUp) {
                pane.move_caret(-1, true);
            } else if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                pane.move_caret(1, false);
            } else if i.consume_key(Modifiers::SHIFT, Key::ArrowDown) {
                pane.move_caret(1, true);
            } else if i.consume_key(Modifiers::NONE, Key::Home) {
                pane.caret_edge(false);
            } else if i.consume_key(Modifiers::NONE, Key::End) {
                pane.caret_edge(true);
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                open = pane.caret_path();
            }
            if i.consume_key(Modifiers::NONE, Key::Backspace) {
                up = true;
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                pane.filter.clear();
                pane.dirty = true;
                pane.selected.clear();
                pane.anchor = None;
            }
            let cmd = if cfg!(target_os = "macos") {
                Modifiers::COMMAND
            } else {
                Modifiers::CTRL
            };
            if i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::A)) {
                pane.select_all();
            }
        });
        if up {
            self.file_ws.pane(side).go_up(&self.waker);
        }
        if let Some(job) = transfer {
            self.workspace_transfer(job);
        }
        if let Some(p) = open {
            if p.is_dir() {
                self.file_ws.pane(side).navigate(p, &self.waker);
            } else {
                self.open_path(p);
            }
        }
    }
}

impl VerilumeApp {
    /// F5 / F6: the active pane's choice goes into the other pane's folder through the same plan,
    /// conflict ask and worker the side bar's paste uses.
    fn workspace_transfer(&mut self, job: Job) {
        if self.file_ops.trashing > 0 {
            self.notify(
                tr("Wait for the current file operation to finish.").into(),
                None,
            );
            return;
        }
        let side = self.file_ws.active;
        let paths = self.file_ws.pane(side).selected.clone();
        if paths.is_empty() {
            return;
        }
        let dest = self.file_ws.pane(side.other()).cwd.clone();
        self.file_job(job, Some(dest), paths, false);
    }

    /// Reads the panes a landed file job made stale; a pane inside a moved folder follows it.
    pub(crate) fn refresh_workspace(
        &mut self,
        parents: &[PathBuf],
        dir: Option<&Path>,
        pairs: &[(PathBuf, PathBuf)],
    ) {
        if !self.file_ws.visible {
            return;
        }
        let moved = verilume::rename::Carried::new(pairs);
        for side in [Side::Left, Side::Right] {
            let pane = self.file_ws.pane(side);
            if moved.reaches(&pane.cwd) {
                pane.cwd = moved.follow(&pane.cwd);
                pane.path_text = display_path(&pane.cwd);
                pane.selected.clear();
                pane.refresh(&self.waker);
                continue;
            }
            let stale = parents
                .iter()
                .map(PathBuf::as_path)
                .chain(dir)
                .any(|p| super::same_path(&pane.cwd, p))
                || pairs
                    .iter()
                    .any(|(f, t)| under(&pane.cwd, f) || under(&pane.cwd, t));
            if stale {
                pane.refresh(&self.waker);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use verilume::jobs::noop_waker;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("verilume-ws-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn wait_read(pane: &mut FilePane) {
        let w = noop_waker();
        for _ in 0..400 {
            pane.poll(&w);
            if !pane.reading {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the listing never came back");
    }

    fn entry(name: &str, dir: bool) -> Entry {
        Entry {
            name: name.into(),
            path: PathBuf::from(format!("/x/{name}")),
            dir,
            size: 1,
            modified: std::time::UNIX_EPOCH,
        }
    }

    #[test]
    fn paths_typed_pasted_and_relative() {
        let cwd = Path::new("/work");
        assert_eq!(parse_path("/a/b", cwd), Some(PathBuf::from("/a/b")));
        assert_eq!(parse_path("sub", cwd), Some(PathBuf::from("/work/sub")));
        assert_eq!(parse_path("  ", cwd), None);
        assert_eq!(parse_path("~/x", cwd), Some(home().join("x")));
        assert_eq!(parse_path("~", cwd), Some(home()));
        assert_eq!(
            parse_path("file:///a%20b/c", cwd),
            Some(PathBuf::from("/a b/c"))
        );
        assert_eq!(
            parse_path("file://localhost/tmp", cwd),
            Some(PathBuf::from("/tmp"))
        );
    }

    #[test]
    fn filters_substring_and_pattern() {
        assert!(filter_matches("Readme.MD", ""));
        assert!(filter_matches("Readme.MD", "read"));
        assert!(filter_matches("Readme.MD", "*.md"));
        assert!(!filter_matches("Readme.txt", "*.md"));
        assert!(filter_matches("ab.txt", "a?.txt"));
        assert!(!filter_matches("abc.txt", "a?.txt"));
        assert!(filter_matches("a.md", "*"));
        assert!(!filter_matches("a.md", "*.md*."));
    }

    #[test]
    fn listing_read_on_worker_and_shown() {
        let d = tmp("read");
        std::fs::write(d.join("a.txt"), "a").unwrap();
        std::fs::write(d.join("b.md"), "b").unwrap();
        std::fs::create_dir(d.join("sub")).unwrap();
        let mut pane = FilePane::new(d.clone());
        pane.refresh(&noop_waker());
        wait_read(&mut pane);
        assert_eq!(pane.shown().len(), 3);
        pane.filter = "*.md".into();
        pane.dirty = true;
        assert_eq!(pane.shown().len(), 1);
        assert_eq!(pane.shown()[0].name, "b.md");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_superseded_listing_is_dropped() {
        let mut pane = FilePane::new(PathBuf::from("/x"));
        pane.serial = 7;
        pane.cwd = PathBuf::from("/x");
        let old = PaneMsg::Listed {
            serial: 6,
            dir: PathBuf::from("/x"),
            rows: Ok(vec![entry("old", false)]),
            order: Order::default(),
        };
        pane.tx.send(old).unwrap();
        pane.poll(&noop_waker());
        assert!(pane.shown().is_empty());
        let now = PaneMsg::Listed {
            serial: 7,
            dir: PathBuf::from("/x"),
            rows: Ok(vec![entry("new", false)]),
            order: Order::default(),
        };
        pane.tx.send(now).unwrap();
        pane.poll(&noop_waker());
        assert_eq!(pane.shown()[0].name, "new");
    }

    #[test]
    fn selection_one_add_and_range() {
        let mut pane = FilePane::new(PathBuf::from("/x"));
        pane.rows = vec![entry("a", false), entry("b", false), entry("c", false)];
        pane.dirty = true;
        pane.pick(Path::new("/x/a"), How::One);
        pane.pick(Path::new("/x/c"), How::Range);
        assert_eq!(pane.selected.len(), 3);
        pane.pick(Path::new("/x/b"), How::Add);
        assert_eq!(pane.selected.len(), 2);
        pane.pick(Path::new("/x/b"), How::One);
        assert_eq!(pane.selected, vec![PathBuf::from("/x/b")]);
        pane.select_all();
        assert_eq!(pane.selected.len(), 3);
    }

    #[test]
    fn history_back_forward_and_up() {
        let root = tmp("hist");
        let sub = root.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let mut pane = FilePane::new(root.clone());
        let w = noop_waker();
        pane.navigate(sub.clone(), &w);
        wait_read(&mut pane);
        assert!(pane.can_back());
        pane.go_up(&w);
        wait_read(&mut pane);
        assert_eq!(pane.cwd, root);
        assert!(pane.can_forward());
        pane.go_forward(&w);
        wait_read(&mut pane);
        assert_eq!(pane.cwd, sub);
        pane.go_back(&w);
        wait_read(&mut pane);
        assert_eq!(pane.cwd, root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn completion_extends_to_the_common_prefix() {
        let mut pane = FilePane::new(PathBuf::from("/usr"));
        pane.path_text = "/usr/lo".into();
        pane.complete(&[("local".into(), true), ("lookup".into(), false)]);
        assert_eq!(pane.path_text, "/usr/lo");
        pane.complete(&[("local".into(), true)]);
        assert_eq!(pane.path_text, "/usr/local/");
        pane.path_text = "/usr/z".into();
        pane.complete(&[]);
        assert_eq!(pane.path_text, "/usr/z");
    }

    #[test]
    fn order_change_sorts_the_listing() {
        let mut pane = FilePane::new(PathBuf::from("/x"));
        pane.rows = vec![entry("b", false), entry("a", false)];
        pane.dirty = true;
        pane.set_order(
            Order {
                sort: Sort::Name,
                desc: true,
            },
            &noop_waker(),
        );
        assert_eq!(pane.shown()[0].name, "b");
    }

    #[test]
    fn tabs_open_switch_close_and_follow_navigation() {
        let root = tmp("tabs");
        let a = root.join("a");
        let b = root.join("b");
        let sub = a.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir(&b).unwrap();
        let w = noop_waker();
        let mut pane = FilePane::new(a.clone());
        pane.open_tab(b.clone(), &w);
        wait_read(&mut pane);
        assert_eq!(pane.tabs, vec![a.clone(), b.clone()]);
        assert_eq!(pane.tab, 1);
        assert_eq!(pane.cwd, b);
        assert!(!pane.can_back());
        pane.switch_tab(0, &w);
        wait_read(&mut pane);
        assert_eq!(pane.cwd, a);
        pane.navigate(sub.clone(), &w);
        wait_read(&mut pane);
        assert_eq!(pane.tabs[0], sub);
        pane.close_tab(1, &w);
        assert_eq!(pane.tabs, vec![sub.clone()]);
        assert_eq!(pane.tab, 0);
        pane.close_tab(0, &w);
        assert_eq!(pane.tabs.len(), 1);
        pane.open_tab(b.clone(), &w);
        wait_read(&mut pane);
        pane.close_tab(1, &w);
        wait_read(&mut pane);
        assert_eq!(pane.tab, 0);
        assert_eq!(pane.cwd, sub);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn splitting_a_tab_opens_the_folder_in_the_other_pane() {
        let root = tmp("split");
        let a = root.join("a");
        let b = root.join("b");
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let mut ws = FileWorkspace {
            visible: true,
            active: Side::Left,
            left: FilePane::new(a.clone()),
            right: FilePane::new(b.clone()),
        };
        ws.split_tab(Side::Left, &noop_waker());
        wait_read(&mut ws.right);
        assert_eq!(ws.right.cwd, a);
        assert_eq!(ws.right.tabs, vec![b.clone(), a.clone()]);
        assert_eq!(ws.right.tab, 1);
        assert_eq!(ws.left.cwd, a);
        assert_eq!(ws.left.tabs, vec![a]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
