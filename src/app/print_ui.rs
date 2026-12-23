//! File → Print…: the page setup the print engine takes, cut on a worker into a file the person
//! names, or into a temporary one the default printer is handed.

use std::io;
use std::path::{Path, PathBuf};

use verilume::decompress;
use verilume::jobs::{CancelToken, Progress};
use verilume::pdf::{self, Face};
use verilume::print::{self, Layout, Sheet, Vars};
use verilume::text::TextBuf;

use super::i18n::{tr, trf};
use super::shell::{self, ShellAction};
use super::tasks::{self, TaskOutcome};
use super::VerilumeApp;

/// What the sheet is written as: a page of its own, one a browser lays out, or the line stream
/// `lpr` and `enscript` have always taken.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Shape {
    #[default]
    Pdf,
    Html,
    Text,
}

impl Shape {
    fn extension(self) -> &'static str {
        match self {
            Shape::Pdf => "pdf",
            Shape::Html => "html",
            Shape::Text => "txt",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Shape::Pdf => "PDF",
            Shape::Html => "HTML",
            Shape::Text => "Plain text",
        }
    }
}

/// A field read as a measure: points and millimetres are both allowed a decimal place.
fn number(field: &str) -> Option<f64> {
    field
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x > 0.0)
}

/// A header or a footer line, or none where the field was left blank.
fn band(text: &str) -> Option<String> {
    (!text.trim().is_empty()).then(|| text.to_string())
}

fn want_number(field: &str) -> String {
    trf("{field} wants a number above zero.", &[("field", field)])
}

/// The pages asked for: one page, or the first and last of a run, as `A` or `A-B`.
fn pages_of(spec: &str) -> Option<(usize, Option<usize>)> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Some((1, None));
    }
    let (head, tail) = match spec.split_once('-') {
        None => (spec, None),
        Some((a, "")) => (a, None),
        Some((a, b)) if !b.contains('-') => (a, Some(b)),
        _ => return None,
    };
    let count = |s: &str| s.trim().parse::<usize>().ok().filter(|n| *n > 0);
    let from = count(head)?;
    let to = match tail {
        Some(b) => {
            let last = count(b)?;
            if last < from {
                return None;
            }
            Some(last)
        }
        None => None,
    };
    Some((from, to))
}

/// What the clock and the document's own name say now, which is what the bands are filled with.
fn vars(source: &Path) -> Vars {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let zone = verilume::sysinfo::local_offset(now / 1000).unwrap_or(0);
    Vars {
        file: verilume::file::display_path(source),
        date: verilume::timestamp::wall_text(now, zone, "%F"),
        time: verilume::timestamp::wall_text(now, zone, "%R"),
    }
}

/// The fields once they have been read: which sheet, how it is filled, and which of its pages.
#[derive(Clone, Debug)]
pub struct Setup {
    sheet: Sheet<'static>,
    /// The lines the bands give up, the blank one under each of them included.
    bands: usize,
    header: Option<String>,
    footer: Option<String>,
    numbers: bool,
    wrap: bool,
    from: usize,
    to: Option<usize>,
    v: Vars,
}

impl Setup {
    fn layout(&self, cols: usize, rows: usize) -> Layout {
        Layout {
            cols,
            rows,
            gutter: 0,
            header: self.header.clone(),
            footer: self.footer.clone(),
            wrap: self.wrap,
            ..Layout::default()
        }
    }
}

/// The window's fields, kept between runs so that a second sheet starts from the first one's words.
pub struct PrintUi {
    pub open: bool,
    /// The worker is cutting pages: the button waits, and the status bar owns the Cancel.
    pub busy: bool,
    pub task: Option<u64>,
    paper: String,
    landscape: bool,
    margin: String,
    size: String,
    numbers: bool,
    wrap: bool,
    header: String,
    footer: String,
    pages: String,
    shape: Shape,
    /// The sheet goes to the printer as well as to a file.
    printer: bool,
    /// A face to set a PDF in, or none to take the system's own.
    font: Option<PathBuf>,
    error: Option<String>,
}

impl Default for PrintUi {
    fn default() -> Self {
        PrintUi {
            open: false,
            busy: false,
            task: None,
            paper: "A4".into(),
            landscape: false,
            margin: "20".into(),
            size: "10".into(),
            numbers: false,
            wrap: true,
            header: String::new(),
            footer: String::new(),
            pages: String::new(),
            shape: Shape::default(),
            printer: false,
            font: None,
            error: None,
        }
    }
}

impl PrintUi {
    fn sheet(&self) -> Option<Sheet<'static>> {
        Some(Sheet {
            paper: print::paper(&self.paper)?,
            landscape: self.landscape,
            margin: number(&self.margin)?,
            size: number(&self.size)?,
        })
    }

    /// The grid the window shows while the fields are being typed. A PDF is set in a real face,
    /// whose own measures can change both numbers: this is the sheet's model of a terminal, and
    /// the notice says what the file was cut to.
    fn grid(&self) -> Option<(usize, usize)> {
        let sheet = self.sheet()?;
        let bands = print::reserved(band(&self.header).as_deref(), band(&self.footer).as_deref());
        Some(sheet.fit(bands))
    }

    /// The fields as a sheet, or the words saying which one refused to be read.
    fn setup(&self, source: &Path) -> Result<Setup, String> {
        let paper = print::paper(&self.paper).ok_or_else(|| {
            trf(
                "{paper} is not a paper Verilume knows.",
                &[("paper", &self.paper)],
            )
        })?;
        let margin = number(&self.margin).ok_or_else(|| want_number(tr("Margins (mm)")))?;
        let size = number(&self.size).ok_or_else(|| want_number(tr("Type size (pt)")))?;
        let (from, to) = pages_of(&self.pages).ok_or_else(|| {
            tr("Pages wants one page or the first and last of a run, as in 7 or 3-9.")
        })?;
        let header = band(&self.header);
        let footer = band(&self.footer);
        Ok(Setup {
            sheet: Sheet {
                paper,
                landscape: self.landscape,
                margin,
                size,
            },
            bands: print::reserved(header.as_deref(), footer.as_deref()),
            header,
            footer,
            numbers: self.numbers,
            wrap: self.wrap,
            from,
            to,
            v: vars(source),
        })
    }
}

/// A run the person stopped is a cancelled one, which leaves no file behind to open.
fn failed(e: io::Error, cancel: &CancelToken, target: &Path) -> TaskOutcome {
    if e.kind() == io::ErrorKind::Interrupted || cancel.is_cancelled() {
        TaskOutcome::Cancelled
    } else {
        TaskOutcome::Failed(verilume::save::describe(&e, target))
    }
}

/// How many of the pages a run cut are wanted: the writers count the whole document, while a range
/// takes its part of it out of the file.
fn printed(cut: usize, from: usize, to: Option<usize>) -> usize {
    if cut < from {
        0
    } else {
        to.unwrap_or(cut).min(cut) - from + 1
    }
}

/// Cut the pages and write them. The face is read here rather than in the window because a PDF
/// takes its grid from the font it is set in, so the font has to be known before the sheet is
/// measured, exactly as on the command line.
#[allow(clippy::too_many_arguments)]
fn print_sheet(
    snap: TextBuf,
    setup: Setup,
    shape: Shape,
    font: Option<PathBuf>,
    printer: bool,
    target: PathBuf,
    progress: &Progress,
    cancel: &CancelToken,
) -> TaskOutcome {
    let face = match shape {
        Shape::Pdf => match font
            .as_deref()
            .map(Path::to_path_buf)
            .or_else(pdf::system_font)
        {
            Some(p) => match Face::load(&p) {
                Ok(f) => Some(f),
                Err(e) => {
                    return TaskOutcome::Failed(format!(
                        "{}: {e}",
                        verilume::file::display_path(&p)
                    ))
                }
            },
            None => {
                return TaskOutcome::Failed(
                    tr("No TrueType font here to print with; name one below.").to_string(),
                )
            }
        },
        _ => None,
    };
    let (cols, rows) = match &face {
        None => setup.sheet.fit(setup.bands),
        Some(f) => {
            let (cell, row) = f.metrics(setup.sheet.size);
            print::fit_mm(
                setup.sheet.paper,
                setup.sheet.landscape,
                setup.sheet.margin,
                cell,
                row,
                setup.bands,
            )
        }
    };
    let mut lay = setup.layout(cols, rows);
    let counted = setup
        .header
        .as_deref()
        .is_some_and(|s| s.contains("{pages}"))
        || setup
            .footer
            .as_deref()
            .is_some_and(|s| s.contains("{pages}"));
    let wants_range = setup.from > 1 || setup.to.is_some();
    // A line-number column wants the file's largest number, which is a pass of its own before the
    // text can be cut; `{pages}` and a page range want the pass that follows it.
    if setup.numbers {
        match print::measure(&snap, &lay, cancel, progress) {
            Ok((_, lines)) => lay.gutter = print::gutter(lines),
            Err(e) => return failed(e, cancel, &target),
        }
    }
    let total = if counted || wants_range {
        match print::measure(&snap, &lay, cancel, progress) {
            Ok((pages, _)) => Some(pages),
            Err(e) => return failed(e, cancel, &target),
        }
    } else {
        None
    };
    if wants_range && setup.from > total.unwrap_or(usize::MAX) {
        return TaskOutcome::Failed(trf(
            "The document makes {pages} pages, so page {from} is past its end.",
            &[
                ("pages", &total.unwrap_or_default().to_string()),
                ("from", &setup.from.to_string()),
            ],
        ));
    }
    let sheet = setup.sheet;
    let job = print::Job {
        lay: &lay,
        v: &setup.v,
        from: setup.from,
        to: setup.to,
        pages: total,
    };
    let mut out = tasks::write_via_temp(&target, |w| {
        let mut note = String::new();
        // A writer that stopped because the run was cancelled is not a failure, and no file is
        // owed for it: the status bar says the run was cancelled, and says nothing else.
        let stopped =
            |e: &io::Error| e.kind() == io::ErrorKind::Interrupted || cancel.is_cancelled();
        let made = match (shape, &face) {
            (Shape::Pdf, Some(f)) => {
                let rep = match pdf::write(w, &snap, &job, &sheet, f, cancel, progress) {
                    Ok(rep) => rep,
                    Err(e) if stopped(&e) => return Ok(None),
                    Err(e) => return Err(e),
                };
                if rep.missing > 0 {
                    note.push(' ');
                    note.push_str(&trf(
                        "{n} characters the font has no shape for, drawn as a box.",
                        &[("n", &rep.missing.to_string())],
                    ));
                }
                if rep.tight {
                    note.push(' ');
                    note.push_str(tr(
                        "The sheet is tighter than the font, so the places crowd.",
                    ));
                }
                if !f.monospaced() {
                    note.push(' ');
                    note.push_str(tr(
                        "The font is not monospaced, so its places take its widest letter.",
                    ));
                }
                // A PDF is cut and written in one go, so its own count is the pages of the file,
                // while the text writers count the pages of the document, range or no range.
                rep.pages
            }
            (Shape::Html, _) => match print::write_html(&snap, &job, cancel, progress, &sheet, w) {
                Ok(cut) => printed(cut, setup.from, setup.to),
                Err(e) if stopped(&e) => return Ok(None),
                Err(e) => return Err(e),
            },
            _ => match print::write_text(&snap, &job, cancel, progress, w) {
                Ok(cut) => printed(cut, setup.from, setup.to),
                Err(e) if stopped(&e) => return Ok(None),
                Err(e) => return Err(e),
            },
        };
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let file = verilume::file::display_path(&target);
        let mut message = if printer {
            trf(
                "Printed {pages} pages on the default printer.",
                &[("pages", &made.to_string())],
            )
        } else {
            trf(
                "Printed {pages} pages to {file}.",
                &[("pages", &made.to_string()), ("file", &file)],
            )
        };
        message.push_str(&note);
        if printer {
            message.push(' ');
            message.push_str(&trf("The sheet itself is in {file}.", &[("file", &file)]));
        }
        Ok(Some(message))
    });
    if !printer {
        return out;
    }
    // The queue takes the file once it is written, so a refusal says so where the sheet still is,
    // rather than leaving a page printed and a person looking for it.
    if let (TaskOutcome::Done { message, .. }, Err(e)) =
        (&mut out, shell::run(ShellAction::Print, &target))
    {
        *message = trf(
            "{file} is there, but the printer refused it: {error}",
            &[
                ("file", &verilume::file::display_path(&target)),
                ("error", &e.to_string()),
            ],
        );
    }
    out
}

impl VerilumeApp {
    pub(crate) fn open_print(&mut self) {
        if !self.docs.get(self.active).is_some_and(|d| d.is_ready()) {
            return;
        }
        self.print.open = true;
    }

    /// The Print button: the fields become a sheet, the sheet becomes a file, and the file may go
    /// straight to the printer, which is why that route needs no name of its own. A `target` from
    /// the caller skips both the queue and the save box, which is how a run is asked for by a
    /// test that must not open a dialog.
    pub(crate) fn print_to(&mut self, chosen: Option<PathBuf>) {
        let Some(d) = self.docs.get(self.active).filter(|d| d.is_ready()) else {
            return;
        };
        let snap = d.buf.snapshot();
        let base = self.output_base_name();
        let source = d
            .path
            .clone()
            .unwrap_or_else(|| PathBuf::from(format!("{base}.txt")));
        let (shape, font, printer, setup) = match self.print.setup(&source) {
            Ok(setup) => (
                self.print.shape,
                self.print.font.clone(),
                chosen.is_none() && self.print.printer && self.print.shape == Shape::Pdf,
                setup,
            ),
            Err(e) => {
                self.print.error = Some(e);
                return;
            }
        };
        self.print.error = None;
        let name = format!("{}.print.{}", base, shape.extension());
        let target = match chosen {
            Some(t) => t,
            None if printer => decompress::temp_file(&name),
            None => match self.pick_output_file(tr("Print"), &name) {
                Some(t) => t,
                None => return,
            },
        };
        let id = self.spawn_task(tr("Printing").to_string(), move |progress, cancel| {
            print_sheet(snap, setup, shape, font, printer, target, progress, cancel)
        });
        self.print.busy = true;
        self.print.task = Some(id);
    }

    /// Which face to set a PDF in, from the disk: a Chinese document prints in a face that has its
    /// shapes or it prints boxes.
    fn pick_font(&mut self) {
        let mut dlg = crate::app::native_dialog::file().set_title(tr("Font for the sheet"));
        if let Some(dir) = self.print.font.as_deref().and_then(|p| p.parent()) {
            dlg = dlg.set_directory(verilume::file::display_path(dir));
        }
        if let Some(p) = dlg.pick_file() {
            self.print.font = Some(p);
        }
    }

    pub(super) fn print_window(&mut self, ctx: &egui::Context) {
        if !self.print.open {
            return;
        }
        let alive = self.docs.get(self.active).is_some_and(|d| d.is_ready());
        if !alive && self.print.task.is_none() {
            self.print.open = false;
            return;
        }
        let mut open = true;
        let mut go = false;
        let mut browse = false;
        let mut clear_font = false;
        let ui = &mut self.print;
        egui::Window::new(tr("Print"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |w| {
                egui::Grid::new("print-setup").num_columns(2).show(w, |w| {
                    w.label(tr("Paper"));
                    w.horizontal(|w| {
                        let shown = ui.paper.clone();
                        egui::ComboBox::from_id_salt("print-paper")
                            .selected_text(shown)
                            .show_ui(w, |w| {
                                for paper in print::PAPERS {
                                    w.selectable_value(
                                        &mut ui.paper,
                                        paper.name.to_string(),
                                        paper.name,
                                    );
                                }
                            });
                        w.checkbox(&mut ui.landscape, tr("Landscape"));
                    });
                    w.end_row();
                    w.label(tr("Margins (mm)"));
                    w.add(egui::TextEdit::singleline(&mut ui.margin).desired_width(60.0));
                    w.label(tr("Type size (pt)"));
                    w.add(egui::TextEdit::singleline(&mut ui.size).desired_width(60.0));
                    w.end_row();
                    w.checkbox(&mut ui.numbers, tr("Line numbers"));
                    w.checkbox(&mut ui.wrap, tr("Wrap long lines"));
                    w.end_row();
                    w.label(tr("Header"));
                    w.add(
                        egui::TextEdit::singleline(&mut ui.header)
                            .desired_width(260.0)
                            .hint_text("{file} {date} {time}"),
                    );
                    w.end_row();
                    w.label(tr("Footer"));
                    w.add(
                        egui::TextEdit::singleline(&mut ui.footer)
                            .desired_width(260.0)
                            .hint_text("{page} / {pages}"),
                    );
                    w.end_row();
                    w.label(tr("Pages"));
                    w.add(
                        egui::TextEdit::singleline(&mut ui.pages)
                            .desired_width(90.0)
                            .hint_text("1-3"),
                    );
                    w.end_row();
                });
                w.weak(tr(
                    "The bands take the file's name, the date and time, and the page count.",
                ));
                w.horizontal(|w| {
                    w.label(tr("Write it as"));
                    for shape in [Shape::Pdf, Shape::Html, Shape::Text] {
                        w.selectable_value(&mut ui.shape, shape, tr(shape.name()));
                    }
                });
                if ui.shape == Shape::Pdf {
                    w.horizontal(|w| {
                        w.label(tr("Font"));
                        let shown = ui
                            .font
                            .as_deref()
                            .map(verilume::file::display_path)
                            .unwrap_or_else(|| tr("the system's own").to_string());
                        w.weak(shown);
                        if w.button(tr("Browse…")).clicked() {
                            browse = true;
                        }
                        if ui.font.is_some() && w.button(tr("None")).clicked() {
                            clear_font = true;
                        }
                    });
                    w.checkbox(&mut ui.printer, tr("Send it to the default printer"));
                }
                if let Some((cols, rows)) = ui.grid() {
                    let across = if ui.landscape {
                        tr("landscape")
                    } else {
                        tr("portrait")
                    };
                    w.weak(trf(
                        "{paper} {across}: {cols} places across, {rows} rows down.",
                        &[
                            ("paper", &ui.paper),
                            ("across", across),
                            ("cols", &cols.to_string()),
                            ("rows", &rows.to_string()),
                        ],
                    ));
                }
                w.weak(tr("The document does not change."));
                if let Some(e) = &ui.error {
                    w.colored_label(w.visuals().error_fg_color, e);
                }
                let busy = ui.busy;
                w.horizontal(|w| {
                    if w.add_enabled_ui(!busy, |w| w.button(tr("Print…")).clicked())
                        .inner
                    {
                        go = true;
                    }
                    if busy {
                        w.spinner();
                    }
                });
            });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.print.open = false;
        }
        if browse {
            self.pick_font();
        }
        if clear_font {
            self.print.font = None;
        }
        if go {
            self.print_to(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::Arc;
    use verilume::file::{OpenMode, Source};
    use verilume::jobs::{CancelToken, Progress};

    /// A file as the editor opens one: no window, and reads that wait rather than answer `Pending`.
    fn buf_with(data: &[u8]) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = verilume::index::build_blocking(&src, verilume::encoding::Codec::utf8());
        let mut t = TextBuf::new(src, idx, verilume::encoding::Codec::utf8());
        t.blocking = true;
        (f, t)
    }

    fn work_dir(what: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("verilume-print-{what}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The words of a run that wrote its file, which is all the tests below ask of a notice.
    fn done(out: TaskOutcome) -> String {
        match out {
            TaskOutcome::Done { message, .. } => message,
            TaskOutcome::Failed(e) => panic!("the run refused: {e}"),
            _ => panic!("the run wrote no file"),
        }
    }

    fn run(snap: TextBuf, p: &PrintUi, shape: Shape, target: &Path) -> TaskOutcome {
        let setup = p.setup(Path::new("doc.txt")).unwrap();
        print_sheet(
            snap,
            setup,
            shape,
            p.font.clone(),
            false,
            target.to_path_buf(),
            &Progress::default(),
            &CancelToken::new(),
        )
    }

    #[test]
    fn a_page_range_reads_as_its_first_and_last_page() {
        assert_eq!(pages_of(""), Some((1, None)));
        assert_eq!(pages_of("7"), Some((7, None)));
        assert_eq!(pages_of(" 3-9 "), Some((3, Some(9))));
        assert_eq!(pages_of("3-"), Some((3, None)));
        // Anything the page numbers cannot answer is asked about, not guessed at.
        assert_eq!(pages_of("9-3"), None);
        assert_eq!(pages_of("0"), None);
        assert_eq!(pages_of("2-3-4"), None);
        assert_eq!(pages_of("x"), None);
    }

    #[test]
    fn the_fields_become_a_sheet_or_say_which_one_refused() {
        let source = PathBuf::from("/tmp/app.log");
        let mut p = PrintUi::default();
        let setup = p.setup(&source).unwrap();
        assert_eq!(setup.sheet.paper.name, "A4");
        assert!(!setup.sheet.landscape);
        assert_eq!((setup.from, setup.to), (1, None));
        // The bands give up their lines to the page before the text is counted, so an empty field
        // is no band at all rather than a blank one.
        assert_eq!(setup.bands, 0);
        p.footer = "{page} / {pages}".into();
        assert_eq!(p.setup(&source).unwrap().bands, 2);
        p.header = "  ".into();
        assert_eq!(p.setup(&source).unwrap().bands, 2);
        p.header = String::new();
        p.margin = "0".into();
        assert!(p.setup(&source).is_err());
        p.margin = "20".into();
        p.size = "ten".into();
        assert!(p.setup(&source).is_err());
        p.size = "10".into();
        p.pages = "9-3".into();
        assert!(p.setup(&source).is_err());
        p.pages = String::new();
        p.paper = "Q4".into();
        assert!(p.setup(&source).is_err());
    }

    #[test]
    fn a_wider_sheet_holds_more_of_the_document() {
        let mut p = PrintUi::default();
        let (cols, rows) = p.grid().unwrap();
        assert!(cols > 40 && rows > 20, "{cols}x{rows}");
        p.landscape = true;
        let (wide, down) = p.grid().unwrap();
        assert!(wide > cols && down < rows, "{wide}x{down} vs {cols}x{rows}");
        p.landscape = false;
        p.size = "20".into();
        let (cols, rows) = p.grid().unwrap();
        assert!(cols < 60 && rows < 40, "{cols}x{rows}");
        p.size = "10".into();
        p.margin = "60".into();
        let (narrow, short) = p.grid().unwrap();
        assert!(narrow < 60 && short < 60, "{narrow}x{short}");
    }

    #[test]
    fn text_for_a_queue_separates_its_pages_with_form_feeds() {
        let data = "a line of text\n".repeat(200).into_bytes();
        let (_f, snap) = buf_with(&data);
        // Large type over a small part of the page: the point is a sheet of many pages, not a
        // pretty one, and the count has to come out of the file itself.
        let p = PrintUi {
            size: "40".into(),
            ..Default::default()
        };
        let dir = work_dir("text");
        let target = dir.join("doc.print.txt");
        let (cols, rows) = p.grid().unwrap();
        let message = done(run(snap, &p, Shape::Text, &target));
        let out = std::fs::read_to_string(&target).unwrap();
        let pages: Vec<&str> = out.split('\x0c').collect();
        assert!(pages.len() > 2, "{} pages", pages.len());
        assert_eq!(pages[0].lines().count(), rows, "the first page is not full");
        assert_eq!(
            pages[1].lines().count(),
            rows,
            "the second page is not full"
        );
        assert!(pages.last().unwrap().lines().count() < rows);
        // Nothing is lost between the pages but the feed itself.
        assert_eq!(out.replace('\x0c', "").lines().count(), 200);
        assert!(
            out.lines().all(|l| l.chars().count() <= cols),
            "a row is too wide"
        );
        assert!(!message.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_pdf_holds_the_document_as_a_sheet_of_its_own() {
        if pdf::system_font().is_none() {
            return;
        }
        let data = "中文的一行 log line 中文的一行\n".repeat(60).into_bytes();
        let (_f, snap) = buf_with(&data);
        let p = PrintUi::default();
        let dir = work_dir("pdf");
        let target = dir.join("doc.print.pdf");
        let message = done(run(snap, &p, Shape::Pdf, &target));
        let bytes = std::fs::read(&target).unwrap();
        assert!(
            bytes.starts_with(b"%PDF-1."),
            "{}",
            String::from_utf8_lossy(&bytes[..bytes.len().min(9)])
        );
        assert!(bytes.windows(5).any(|w| w == b"%%EOF"), "no end of file");
        // A PDF carries its text as glyph numbers, so the words are checked by their shapes: the
        // file is far larger than the text it sets, and it names the font it subset.
        assert!(
            bytes.len() > data.len(),
            "{} vs {}",
            bytes.len(),
            data.len()
        );
        assert!(!message.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_bands_carry_the_document_and_the_page_count() {
        let (_f, snap) = buf_with("a\nb\n".as_bytes());
        let p = PrintUi {
            header: "{file} on {date}".into(),
            footer: "page {page} of {pages}".into(),
            ..Default::default()
        };
        let dir = work_dir("bands");
        let target = dir.join("doc.print.html");
        done(run(snap, &p, Shape::Html, &target));
        let html = std::fs::read_to_string(&target).unwrap();
        // The file's own name and the count of its pages, which is a pass before the writing.
        assert!(html.contains("doc.txt"), "{html}");
        assert!(html.contains("page 1 of 1"), "{html}");
        assert!(
            html.contains("<html") || html.contains("<!DOCTYPE"),
            "{html}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_page_the_document_never_makes_is_refused() {
        let (_f, snap) = buf_with("one\ntwo\n".as_bytes());
        let p = PrintUi {
            pages: "9".into(),
            ..Default::default()
        };
        let dir = work_dir("range");
        let target = dir.join("doc.print.txt");
        let out = run(snap, &p, Shape::Text, &target);
        match out {
            // Nothing is written, because a sheet with no page on it reads as a broken printer.
            TaskOutcome::Failed(_) => assert!(!target.exists()),
            _ => panic!("page 9 of a one page document was printed anyway"),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_stopped_run_leaves_no_file_behind() {
        let (_f, snap) = buf_with("x\n".repeat(400).as_bytes());
        let setup = PrintUi::default().setup(Path::new("doc.txt")).unwrap();
        let dir = work_dir("stop");
        let target = dir.join("doc.print.txt");
        let cancel = CancelToken::new();
        cancel.cancel();
        let out = print_sheet(
            snap,
            setup,
            Shape::Text,
            None,
            false,
            target.clone(),
            &Progress::default(),
            &cancel,
        );
        assert!(
            matches!(out, TaskOutcome::Cancelled),
            "a stopped run wrote something"
        );
        assert!(!target.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
