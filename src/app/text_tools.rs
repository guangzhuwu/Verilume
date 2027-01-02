//! Edit → Text: sorting, de-duplicating, case, trimming, indentation and JSON formatting of
//! the selection (or of a small whole document), as one undoable edit; decoding and encoding
//! (Base64, URL, hex, HTML, JSON strings) of the selection or the word at the caret, with a
//! result that is not text for this document shown in a window instead.

use std::ops::Range;

use verilume::jobs::{self, human_bytes};
use verilume::textops::{self, Op};

use super::document::EditKind;
use super::i18n::{tr, trf};
use super::{Msg, VerilumeApp};
use crate::menus;

/// Text operations work in memory on at most this much text.
pub const TEXT_OP_MAX: u64 = 64 * 1024 * 1024;

/// What a text job was asked to do: one of the operations the menus and macros name, a sort by the
/// column a dialog collected, or the affixes another dialog collected. All of them read the text,
/// change it and come back with bytes, so they share the worker, the one undo step and the notice
/// that follows. What a dialog was told travels with the job rather than living in the menu item,
/// which is why a job is cloned where an operation is copied.
#[derive(Clone)]
pub enum Job {
    Op(Op),
    Column(verilume::extsort::SortSpec),
    Affix(verilume::textops::AffixSpec),
}

impl Job {
    /// What it is called, for the status line and the notice.
    pub fn name(&self) -> &'static str {
        match self {
            Job::Op(op) => op.name(),
            Job::Column(_) => "Sort by column",
            Job::Affix(_) => "Prefix and suffix",
        }
    }

    /// The rule a sort through temporary runs would use, which is what a document too big for memory
    /// gets: the operations that order lines, and the column the dialog collected. `None` for a
    /// change that can be made a piece at a time instead.
    pub fn sort_spec(&self) -> Option<verilume::extsort::SortSpec> {
        use verilume::extsort::{SortMode, SortSpec};
        match self {
            Job::Column(spec) => Some(*spec),
            Job::Op(Op::SortAsc) => Some(SortSpec::default()),
            Job::Op(Op::SortDesc) => Some(SortSpec {
                reverse: true,
                ..SortSpec::default()
            }),
            Job::Op(Op::SortNumeric) => Some(SortSpec {
                numeric: true,
                ..SortSpec::default()
            }),
            Job::Op(Op::SortLenAsc) => Some(SortSpec {
                length: true,
                ..SortSpec::default()
            }),
            Job::Op(Op::SortLenDesc) => Some(SortSpec {
                length: true,
                reverse: true,
                ..SortSpec::default()
            }),
            Job::Op(Op::Unique) => Some(SortSpec {
                mode: SortMode::Unique,
                ..SortSpec::default()
            }),
            _ => None,
        }
    }

    /// The outcome of running it on `text`, which the worker reads in the document's own encoding.
    fn run(
        &self,
        text: &str,
        codec: verilume::encoding::Codec,
        crlf: bool,
        original: &[u8],
    ) -> Result<Outcome, String> {
        let out = match self {
            Job::Op(op) if op.is_codec_op() => return judge(*op, text, codec, crlf, original),
            Job::Op(op) => textops::apply(*op, text, verilume::text::rows::TAB_WIDTH)?,
            // The sorting engine's own comparison, so that a selection and a file of any size, which
            // goes through temporary runs, give the same order.
            Job::Column(spec) => textops::sort_lines_by(text, spec),
            Job::Affix(spec) => textops::affix_lines(text, spec),
        };
        Ok(if out == text {
            Outcome::Unchanged
        } else {
            Outcome::Replace(codec.encode(&out))
        })
    }
}

/// What a text operation came to.
#[derive(Debug)]
pub enum Outcome {
    Replace(Vec<u8>),
    Unchanged,
    /// Shown rather than put in the document: a JWT, bytes that are not text, or characters
    /// the document's encoding lacks.
    Show {
        text: String,
        bytes: Vec<u8>,
        binary: bool,
    },
}

pub struct TextOpDone {
    pub doc: u64,
    pub version: u64,
    /// What was asked of the worker.
    pub ask: Job,
    pub range: Range<u64>,
    /// Which sending of `text_op` this answers, so that a play of a macro knows the step it waits for
    /// came back rather than some other answer.
    pub job: u64,
    pub result: Result<Outcome, String>,
}

/// A decoded result in a window (Copy, Open in a new tab).
pub struct TextResult {
    /// What was done to it, for the title.
    pub name: &'static str,
    pub text: String,
    pub bytes: Vec<u8>,
    pub binary: bool,
}

/// Shown at most, of a long result.
const SHOW_MAX: usize = 256 * 1024;

/// Lines of 16 bytes: offset, hex, and the printable ones.
fn hex_dump(b: &[u8]) -> String {
    let mut out = String::new();
    for (i, row) in b.chunks(16).enumerate() {
        if out.len() > SHOW_MAX {
            break;
        }
        let hex: Vec<String> = row.iter().map(|x| format!("{x:02x}")).collect();
        let text: String = row
            .iter()
            .map(|&x| {
                if x.is_ascii_graphic() || x == b' ' {
                    x as char
                } else {
                    '.'
                }
            })
            .collect();
        out.push_str(&format!("{:08x}  {:<48}  {text}\n", i * 16, hex.join(" ")));
    }
    out
}

/// A codec operation's result, judged: put back as text when it is clean text the document's
/// encoding can hold, shown otherwise.
fn judge(
    op: Op,
    text: &str,
    codec: verilume::encoding::Codec,
    crlf: bool,
    original: &[u8],
) -> Result<Outcome, String> {
    if op == Op::B64Decode {
        if let Some(j) = verilume::codec::jwt(text) {
            return Ok(Outcome::Show {
                bytes: j.clone().into_bytes(),
                text: j,
                binary: false,
            });
        }
    }
    let out = textops::codec_apply(op, text)?;
    match String::from_utf8(out) {
        Ok(s)
            if s.chars()
                .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t')) =>
        {
            // The document's own line breaks.
            let s = if crlf {
                s.replace("\r\n", "\n").replace('\n', "\r\n")
            } else {
                s
            };
            let enc = codec.encode(&s);
            if codec.decode_lossy(&enc) != s {
                return Ok(Outcome::Show {
                    bytes: s.clone().into_bytes(),
                    text: s,
                    binary: false,
                });
            }
            Ok(if enc == original {
                Outcome::Unchanged
            } else {
                Outcome::Replace(enc)
            })
        }
        Ok(s) => Ok(Outcome::Show {
            text: hex_dump(s.as_bytes()),
            bytes: s.into_bytes(),
            binary: true,
        }),
        Err(e) => {
            let b = e.into_bytes();
            match page_text(&codec, &b) {
                Some(s) => Ok(Outcome::Show {
                    text: s,
                    bytes: b,
                    binary: false,
                }),
                None => Ok(Outcome::Show {
                    text: hex_dump(&b),
                    bytes: b,
                    binary: true,
                }),
            }
        }
    }
}

/// Bytes that are not UTF-8 as the document's own code page reads them, when it reads every one of
/// them as ordinary text. A payload that Base64 decoding or inflating produced for a Shift-JIS
/// document is text the person asked to see, and a hex dump of it answers nothing. `None` keeps the
/// hex dump, which is the honest answer for bytes that are not text in this page either.
fn page_text(codec: &verilume::encoding::Codec, b: &[u8]) -> Option<String> {
    if codec.enc == verilume::encoding::Encoding::Utf8 || codec.undecoded(b) != 0 {
        return None;
    }
    let s = codec.decode_lossy(b);
    let readable = !s.is_empty()
        && s.chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'));
    readable.then_some(s)
}

impl VerilumeApp {
    pub(crate) fn text_op(&mut self, op: Op) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if !d.editable() {
            self.error = Some(tr("The document is read-only (Edit → Read-only).").into());
            return;
        }
        let (s, e) = d.selection();
        if op == Op::CountDuplicates {
            self.count_duplicates();
            return;
        }
        if op == Op::CountWords {
            self.count_words();
            return;
        }
        let range = match (s == e, op.is_codec_op()) {
            (false, _) => s..e,
            (true, false) => d.min_caret()..d.buf.len(),
            // Decoding takes the word at the caret, not the whole document.
            (true, true) => match d.token_at_caret() {
                Some(r) => r,
                None => {
                    self.notify(
                        tr("Select the text, or put the caret on the word to change.").into(),
                        None,
                    );
                    return;
                }
            },
        };
        self.change_text(Job::Op(op), range);
    }

    /// Runs `ask` over `range`: on a worker as one undoable edit when the text fits in memory, and
    /// through the file on disk when it does not, which is the only way a document of any size can be
    /// sorted at all. The dialog's column rule arrives here as [`Job::Column`], so the two paths that
    /// an operation from the menu takes are the paths a sort by column takes too.
    pub(crate) fn change_text(&mut self, ask: Job, range: Range<u64>) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if range.end - range.start > TEXT_OP_MAX {
            let whole = range.start <= d.min_caret() && range.end == d.buf.len();
            // A whole document of a file is what temporary runs can sort; a selection is not.
            let spec = if whole && d.path.is_some() {
                ask.sort_spec()
            } else {
                None
            };
            if let Some(spec) = spec {
                // Sorted on disk through temporary runs.
                let what = match ask {
                    Job::Column(_) if spec.mode == verilume::extsort::SortMode::Unique => {
                        tr("The lines are ordered by the column you named and repeats of a value drop out")
                    }
                    Job::Column(_) => tr("The lines are ordered by the column you named"),
                    Job::Op(Op::Unique) => tr("The lines are sorted and each kept once"),
                    _ => tr("The lines are sorted"),
                };
                let message = format!(
                    "{}{}",
                    trf("{what} through temporary files ({size}); the result atomically replaces “{file}” and undo will not be available.", &[("what", what), ("size", &human_bytes(range.end - range.start)), ("file", &d.title)]),
                    if d.is_modified() { tr(" Your unsaved edits are included.") } else { "" }
                );
                let eol =
                    d.buf
                        .codec
                        .encode(if d.line_ending == verilume::encoding::LineEnding::CrLf {
                            "\r\n"
                        } else if d.buf.codec.nl == verilume::encoding::NlByte::Cr {
                            "\r"
                        } else {
                            "\n"
                        });
                let doc = d.id;
                self.confirm = Some(super::Confirm {
                    title: tr(ask.name()).into(),
                    message,
                    action: super::ConfirmAction::SortOnDisk { doc, spec, eol },
                    checkbox: Some((tr("Keep a backup (.bak)").into(), true)),
                });
                return;
            }
            let too_big = trf("Sorting a selection works on up to {size}; with nothing selected the whole document is sorted on disk.", &[("size", &human_bytes(TEXT_OP_MAX))]);
            match ask {
                // A sort cannot be made a piece at a time: the last line can belong first.
                Job::Column(_) => self.error = Some(too_big),
                Job::Affix(_) if d.path.is_none() => {
                    self.error = Some(trf(
                        "Text over {size} is changed on disk: save the document to a file first.",
                        &[("size", &human_bytes(TEXT_OP_MAX))],
                    ))
                }
                Job::Affix(spec) => {
                    // Too much text to dress in memory: the worker writes what the preview of
                    // the dialog showed, into a new file that replaces this one.
                    let message = format!(
                        "{}{}",
                        trf(
                            "{op} on {size}: the result is written to a new file that atomically replaces “{file}”; undo will not be available.",
                            &[("op", tr("Prefix and suffix")), ("size", &human_bytes(range.end - range.start)), ("file", &d.title)]
                        ),
                        if d.is_modified() { tr(" Your unsaved edits are included.") } else { "" }
                    );
                    let doc = d.id;
                    self.confirm = Some(super::Confirm {
                        title: tr("Prefix and suffix").into(),
                        message,
                        action: super::ConfirmAction::AffixOnDisk { doc, spec, range },
                        checkbox: Some((tr("Keep a backup (.bak)").into(), true)),
                    });
                }
                Job::Op(op) if !op.streams() => self.error = Some(too_big),
                Job::Op(_) if d.path.is_none() => {
                    self.error = Some(trf(
                        "Text over {size} is changed on disk: save the document to a file first.",
                        &[("size", &human_bytes(TEXT_OP_MAX))],
                    ));
                }
                Job::Op(op) => {
                    // Too large to change in memory: written to a new file that replaces this one.
                    let message = format!(
                        "{}{}",
                        trf(
                            "{op} on {size}: the result is written to a new file that atomically replaces “{file}”; undo will not be available.",
                            &[("op", tr(ask.name())), ("size", &human_bytes(range.end - range.start)), ("file", &d.title)]
                        ),
                        if d.is_modified() { tr(" Your unsaved edits are included.") } else { "" }
                    );
                    let doc = d.id;
                    self.confirm = Some(super::Confirm {
                        title: tr(ask.name()).into(),
                        message,
                        action: super::ConfirmAction::TextOpOnDisk { doc, op, range },
                        checkbox: Some((tr("Keep a backup (.bak)").into(), true)),
                    });
                }
            }
            return;
        }
        let (snap, doc, version) = (d.buf.snapshot(), d.id, d.version);
        let crlf = d.line_ending == verilume::encoding::LineEnding::CrLf;
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        self.text_job += 1;
        let job = self.text_job;
        self.search.status = trf("{op}…", &[("op", tr(ask.name()))]);
        jobs::spawn("text-op", move || {
            let result = (|| {
                let bytes = snap
                    .read(range.clone())
                    .ok_or_else(|| tr("Could not read the text.").to_string())?;
                let text = snap.codec.decode_lossy(&bytes);
                if snap.codec.encode(&text) != *bytes {
                    return Err(trf("The text contains bytes that are not valid {enc}; the operation would change them.", &[("enc", snap.codec.enc.name())]));
                }
                ask.run(&text, snap.codec, crlf, &bytes)
            })();
            let _ = tx.send(Msg::TextOp(Box::new(TextOpDone {
                doc,
                version,
                ask,
                range,
                job,
                result,
            })));
            waker();
        });
    }

    pub(super) fn on_text_op(&mut self, r: TextOpDone) {
        // Marked before anything else, so that a play waiting on this answer sees it even when the
        // document it was run on is gone.
        self.text_landed = self.text_landed.max(r.job);
        self.search.status.clear();
        let Some(d) = self.docs.iter_mut().find(|d| d.id == r.doc) else {
            return;
        };
        match r.result {
            _ if d.version != r.version => {
                self.error = Some(
                    tr("The document changed while the operation ran; nothing was changed.").into(),
                )
            }
            Ok(Outcome::Replace(bytes)) => {
                let start = r.range.start;
                d.edit(r.range, &bytes, EditKind::Other);
                d.select(start, start + bytes.len() as u64);
                self.notify(
                    trf(
                        "{op}: done (Ctrl+Z undoes it).",
                        &[("op", tr(r.ask.name()))],
                    ),
                    None,
                );
            }
            Ok(Outcome::Unchanged) => self.notify(
                trf("{op}: nothing to change.", &[("op", tr(r.ask.name()))]),
                None,
            ),
            Ok(Outcome::Show {
                text,
                bytes,
                binary,
            }) => {
                self.text_result = Some(TextResult {
                    name: r.ask.name(),
                    text,
                    bytes,
                    binary,
                })
            }
            Err(e) => self.error = Some(e),
        }
    }

    pub(super) fn text_menu(&mut self, ui: &mut egui::Ui) {
        let editable = self.docs.get(self.active).is_some_and(|d| d.editable());
        ui.add_enabled_ui(editable, |ui| {
            menus::button(ui, tr("Text"), |ui| {
                ui.weak(tr(
                    "On the selection, or the whole document; above 64 MB rewritten on disk",
                ));
                let mut last_line_op = true;
                for op in Op::ALL {
                    if op.is_line_op() != last_line_op
                        || op == Op::JsonPretty
                        || op == Op::B64Decode
                    {
                        ui.separator();
                    }
                    last_line_op = op.is_line_op();
                    if ui.button(tr(op.name())).clicked() {
                        self.text_op(op);
                        ui.close();
                    }
                    // Sorting by one field of the line belongs beside the sorts of the whole line:
                    // it is the same engine asked about a column instead of the first byte.
                    if op == Op::CountDuplicates && ui.button(tr("Sort by column…")).clicked() {
                        self.open_sort_column();
                        ui.close();
                    }
                    // The other edit a dialog collects its text in sits with the line changes
                    // rather than being named by an operation of its own.
                    if op == Op::FillNumbers && ui.button(tr("Prefix and suffix…")).clicked() {
                        self.open_affix_lines();
                        ui.close();
                    }
                }
            });
        });
    }
}

impl VerilumeApp {
    pub(super) fn text_result_window(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.text_result else { return };
        let mut open = true;
        let (mut copy, mut new_tab) = (false, false);
        egui::Window::new(trf("{op}: the result", &[("op", tr(r.name))]))
            .open(&mut open)
            .default_size([560.0, 360.0])
            .show(ctx, |ui| {
                if r.binary {
                    ui.weak(trf(
                        "{n} bytes that are not text, shown in hex.",
                        &[("n", &r.bytes.len().to_string())],
                    ));
                } else {
                    ui.weak(tr("Shown here rather than put in the document."));
                }
                let mut cut = r.text.len().min(SHOW_MAX);
                while !r.text.is_char_boundary(cut) {
                    cut -= 1;
                }
                let mut shown: &str = &r.text[..cut];
                egui::ScrollArea::both().max_height(300.0).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut shown)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
                if shown.len() < r.text.len() {
                    ui.weak(trf(
                        "Only the first {size} are shown.",
                        &[("size", &human_bytes(SHOW_MAX as u64))],
                    ));
                }
                ui.horizontal(|ui| {
                    copy = ui.button(tr("Copy")).clicked();
                    new_tab = ui.button(tr("Open in a new tab")).clicked();
                });
            });
        if copy {
            // What is on screen is what is copied: the bytes of a legacy page would reach the
            // clipboard as replacement marks if they were read as UTF-8 here.
            ctx.copy_text(r.text.clone());
        }
        if new_tab {
            if let Some(r) = self.text_result.take() {
                self.new_doc();
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.edit(0..0, &r.bytes, EditKind::Other);
                    d.hex = r.binary;
                }
            }
            return;
        }
        if !open {
            self.text_result = None;
        }
    }
}

impl VerilumeApp {
    /// Edit → Text → Count duplicate lines…: each line once with its count, most frequent first,
    /// as a new table (any size).
    pub(crate) fn count_duplicates(&mut self) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if !d.is_ready() {
            return;
        }
        let (snap, title) = (
            d.buf.snapshot(),
            trf("Line counts of {name}", &[("name", &d.title)]),
        );
        let target = verilume::decompress::temp_file("line-counts.csv");
        self.spawn_task(
            tr("Counting duplicate lines").into(),
            move |progress, cancel| {
                let res = (|| {
                    if let Some(dir) = target.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    let mut w = verilume::decompress::create_guarded(&target, 8 << 20)?;
                    let spec = verilume::extsort::SortSpec {
                        mode: verilume::extsort::SortMode::Count,
                        counts_csv: true,
                        ..Default::default()
                    };
                    let n = verilume::extsort::sort_to(
                        &snap,
                        spec,
                        b"\n",
                        &mut w,
                        cancel,
                        Some(progress),
                    )?;
                    std::io::Write::flush(&mut w)?;
                    Ok::<_, std::io::Error>(n)
                })();
                match res {
                    Ok(Some(n)) => {
                        super::tasks::TaskOutcome::TempTable(Box::new(super::tasks::TempTable {
                            path: target,
                            title,
                            message: trf(
                                "{n} different lines, most frequent first.",
                                &[("n", &super::filter_panel::fmt_count(n))],
                            ),
                        }))
                    }
                    Ok(None) => {
                        verilume::decompress::remove_temp(&target);
                        super::tasks::TaskOutcome::Cancelled
                    }
                    Err(e) => {
                        verilume::decompress::remove_temp(&target);
                        super::tasks::TaskOutcome::Failed(e.to_string())
                    }
                }
            },
        );
    }

    /// Word counts: each word of the document with how often it appears, most frequent first, in
    /// a new table. The same engine that counts lines counts the words, once they are written out
    /// one to a line, so a document of any size is answered at once.
    pub(crate) fn count_words(&mut self) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if !d.is_ready() {
            return;
        }
        let (snap, title) = (
            d.buf.snapshot(),
            trf("Word counts of {name}", &[("name", &d.title)]),
        );
        let words = verilume::decompress::temp_file("words.txt");
        let target = verilume::decompress::temp_file("word-counts.csv");
        self.spawn_task(tr("Counting words").into(), move |progress, cancel| {
            use std::io::Write;
            let res = (|| -> std::io::Result<Option<u64>> {
                if let Some(dir) = words.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                if let Some(dir) = target.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                progress.set_total(snap.len());
                // Whole lines are what a window is cut at, and a word cannot cross one, so no
                // window splits a word.
                let codec = snap.codec;
                let unit = codec.unit();
                let mut out = verilume::decompress::create_guarded(&words, 8 << 20)?;
                let mut pos = 0u64;
                while pos < snap.len() {
                    if cancel.is_cancelled() {
                        return Ok(None);
                    }
                    let end = (pos + (1 << 20)).min(snap.len());
                    let bytes = snap
                        .read(pos..end)
                        .ok_or_else(|| std::io::Error::other(tr("Could not read the document.")))?;
                    let cut = if end == snap.len() {
                        bytes.len()
                    } else {
                        match codec.rfind_nl(&bytes, pos) {
                            Some(i) => i + unit,
                            None => {
                                return Err(std::io::Error::new(
                                    std::io::ErrorKind::InvalidData,
                                    "One line is longer than a megabyte.",
                                ));
                            }
                        }
                    };
                    for w in verilume::textops::words_of(&codec.decode_lossy(&bytes[..cut])) {
                        writeln!(out, "{w}")?;
                    }
                    pos += cut as u64;
                    progress.set_done(pos);
                }
                out.flush()?;
                drop(out);
                // The words file is now the document, and the counting is the engine's.
                let src = std::sync::Arc::new(verilume::file::Source::open(
                    &words,
                    verilume::file::OpenMode::Auto,
                )?);
                let len = src.len();
                let buf = verilume::text::TextBuf::new(
                    src,
                    verilume::index::LineIndex::new(len),
                    verilume::encoding::Codec::utf8(),
                );
                let snap = buf.snapshot();
                progress.set_done(0);
                let mut w = verilume::decompress::create_guarded(&target, 8 << 20)?;
                let spec = verilume::extsort::SortSpec {
                    mode: verilume::extsort::SortMode::Count,
                    counts_csv: true,
                    count_label: Some("word"),
                    ..Default::default()
                };
                let n =
                    verilume::extsort::sort_to(&snap, spec, b"\n", &mut w, cancel, Some(progress))?;
                w.flush()?;
                drop(w);
                std::fs::remove_file(&words).ok();
                Ok(n)
            })();
            match res {
                Ok(Some(n)) => {
                    super::tasks::TaskOutcome::TempTable(Box::new(super::tasks::TempTable {
                        path: target,
                        title,
                        message: trf(
                            "{n} different words, most frequent first.",
                            &[("n", &super::filter_panel::fmt_count(n))],
                        ),
                    }))
                }
                Ok(None) => {
                    verilume::decompress::remove_temp(&target);
                    verilume::decompress::remove_temp(&words);
                    super::tasks::TaskOutcome::Cancelled
                }
                Err(e) => {
                    verilume::decompress::remove_temp(&target);
                    verilume::decompress::remove_temp(&words);
                    super::tasks::TaskOutcome::Failed(e.to_string())
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_result_is_shown_without_cutting_a_character() {
        // Byte SHOW_MAX falls inside a character of an all-multi-byte result; the window must
        // back up to the previous boundary before slicing rather than slicing first.
        let text = "中".repeat(SHOW_MAX / 3 + 2);
        assert!(text.len() > SHOW_MAX);
        let mut app = crate::app::test_app();
        app.text_result = Some(TextResult {
            name: "Count duplicate lines",
            text,
            bytes: Vec::new(),
            binary: false,
        });
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |ctx| app.text_result_window(ctx))
            .textures_delta
            .clear();
    }

    #[test]
    fn a_dialogs_rule_travels_with_the_job() {
        // Not the menu item: what the person typed comes back with the job, is named in the notice,
        // is applied by the worker, and never reaches the sorter on disk.
        let ask = Job::Affix(textops::AffixSpec {
            before: "\"".into(),
            after: "\",".into(),
            every: 1,
            start: 1,
        });
        assert_eq!(ask.name(), "Prefix and suffix");
        assert!(ask.sort_spec().is_none());
        let out = ask
            .run(
                "a\nb\n",
                verilume::encoding::Codec::utf8(),
                false,
                b"a\nb\n",
            )
            .unwrap();
        match out {
            Outcome::Replace(bytes) => assert_eq!(bytes, b"\"a\",\n\"b\",\n"),
            _ => panic!("the affixes were not written back"),
        }
    }

    #[test]
    fn length_ops_order_on_disk_through_the_engine_rule() {
        // The two length orders reach the temporary runs with the length key on and the flip
        // carried by the same spec the merge reads; orders that cannot be sorted stay None.
        let asc = Job::Op(Op::SortLenAsc).sort_spec().unwrap();
        assert!(asc.length && !asc.reverse && !asc.numeric && !asc.natural);
        let desc = Job::Op(Op::SortLenDesc).sort_spec().unwrap();
        assert!(desc.length && desc.reverse);
        assert!(Job::Op(Op::Reverse).sort_spec().is_none());
    }

    #[test]
    fn a_legacy_pages_payload_is_shown_as_text_not_as_hex() {
        // "k/qWe4zq" is Base64 of 日本語 in Shift-JIS (93 fa 96 7b 8c ea), which is not UTF-8. A
        // document that reads itself as Shift-JIS reads its decoded payload the same way, second
        // byte `{` included - that byte is a trail here, not a brace.
        let sjis = verilume::encoding::Codec::new(
            verilume::encoding::Encoding::ShiftJis,
            verilume::encoding::NlByte::Lf,
            0,
        );
        let out = Job::Op(Op::B64Decode)
            .run("k/qWe4zq", sjis, false, b"k/qWe4zq")
            .unwrap();
        match out {
            Outcome::Show {
                text,
                bytes,
                binary,
            } => {
                assert_eq!(text, "日本語");
                assert!(!binary, "shown as hex: {text:?}");
                assert_eq!(bytes, [0x93, 0xFA, 0x96, 0x7B, 0x8C, 0xEA]);
            }
            _ => panic!("the payload was written back: {out:?}"),
        }
        // Bytes the page cannot read stay a hex dump: no characters are invented for them.
        let out = Job::Op(Op::B64Decode)
            .run("/w==", sjis, false, b"/w==")
            .unwrap();
        match out {
            Outcome::Show { text, binary, .. } => {
                assert!(binary, "invented text: {text:?}");
                assert!(text.starts_with("00000000"), "{text:?}");
            }
            _ => panic!("shown as text after all: {out:?}"),
        }
    }
}
