//! Edit → Insert date/time…: the machine's clock written into the text in the shape the person
//! asks for, which is what Notepad++'s date menu, UltraEdit's *Insert Current Date/Time* and
//! EmEditor's insert-date command are for. The codes are the ones of `strftime`, so a format that
//! writes the right string in `date +…` writes it here; the dialog shows what its format stands for
//! as a live sample, and the write — one mark at the caret or the same mark on every line the selection
//! spans — is a single undo step.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use verilume::{sysinfo, timestamp};

use super::document::EditKind;
use super::i18n::{tr, trf};
use super::VerilumeApp;

/// The format the dialog holds when nothing was kept from an earlier one.
pub const DEFAULT_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

/// Formats the dialog offers as buttons, each of them labelled with the sample it writes: the shape
/// a person recognises is easier to pick than the name of a standard they may not know.
pub const PRESETS: [&str; 6] = [
    "%Y-%m-%d %H:%M:%S",
    "%Y-%m-%d",
    "%H:%M:%S",
    "%Y-%m-%dT%H:%M:%S%z",
    "%d %b %Y %H:%M",
    "%b %e %H:%M:%S",
];

/// The codes, beside the field that takes them. English words for what is a table of tokens; the
/// names a person's own language uses belong in the text they write, not here.
pub const CODES: &str = "%Y %y year · %m %b %B month · %d %e day · %a %A weekday · %j day of the \
                         year · %H %M %S time · %I %p 12-hour · %f microseconds · %z zone · %s Unix \
                         seconds · %F %T %R %D ready dates · %n %t %% · anything else stands";

#[derive(Default)]
pub struct InsertTimeUi {
    pub open: bool,
    pub format: String,
    /// UTC rather than the zone this machine is in: a log written in UTC is stamped in UTC.
    pub utc: bool,
    /// The clock on every line the selection touches, rather than once at the caret.
    pub each_line: bool,
    /// At the end of those lines rather than at their start.
    pub at_end: bool,
    /// Lines with nothing but spaces on them are left as they are.
    pub skip_empty: bool,
    focus: bool,
}

/// The clock now, in milliseconds since 1970-01-01 UTC.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// What `format` writes at this instant, on the machine's clock or on UTC.
fn sample(format: &str, utc: bool) -> String {
    let now = now_ms();
    let off = if utc {
        0
    } else {
        sysinfo::local_offset(now / 1000).unwrap_or(0)
    };
    timestamp::wall_text(now, off, format)
}

impl VerilumeApp {
    pub(crate) fn open_insert_time(&mut self) {
        let kept = self.settings.time_format.clone();
        let ui = &mut self.insert_time;
        ui.open = true;
        ui.focus = true;
        // Nothing kept from an earlier dialog: the format the last write used, and the shape every
        // editor of this kind shows when no clock was ever written here.
        if ui.format.trim().is_empty() {
            ui.format = kept;
        }
        if ui.format.trim().is_empty() {
            ui.format = DEFAULT_FORMAT.to_string();
        }
    }

    pub(super) fn insert_time_window(&mut self, ctx: &egui::Context) {
        if !self.insert_time.open {
            return;
        }
        let mut open = true;
        let mut insert = false;
        let editable = self.docs.get(self.active).is_some_and(|d| d.editable());
        let mut format = self.insert_time.format.clone();
        let mut utc = self.insert_time.utc;
        let mut each = self.insert_time.each_line;
        let mut at_end = self.insert_time.at_end;
        let mut skip = self.insert_time.skip_empty;
        egui::Window::new(tr("Insert date/time")).open(&mut open).collapsible(false).default_width(500.0).show(ctx, |ui| {
            ui.label(tr("The clock written into the text with the codes of strftime, over the selection or at the caret, or on every line the selection touches. Enter inserts it and one Ctrl+Z takes it back."));
            ui.add_space(4.0);
            let edit = ui.add(egui::TextEdit::singleline(&mut format).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text(DEFAULT_FORMAT));
            if std::mem::take(&mut self.insert_time.focus) {
                edit.request_focus();
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(tr("Preview"));
                ui.label(
                    egui::RichText::new(sample(if format.is_empty() { DEFAULT_FORMAT } else { &format }, utc))
                        .monospace()
                        .strong(),
                );
            });
            ui.add_space(4.0);
            ui.label(tr("Ready formats"));
            ui.horizontal_wrapped(|ui| {
                for p in PRESETS {
                    if ui.button(sample(p, utc)).clicked() {
                        format = p.to_string();
                    }
                }
            });
            ui.add_space(2.0);
            ui.checkbox(&mut utc, tr("UTC (not this machine's zone)"));
            ui.add_space(2.0);
            // The stamping a person wants when they have selected the lines they looked at, which is
            // what the marks in an EmEditor column and UltraEdit's rectangular paste do for a shape.
            ui.checkbox(&mut each, tr("Every line the selection touches"));
            if each {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut at_end, false, tr("At the line start"));
                    ui.radio_value(&mut at_end, true, tr("At the line end"));
                });
                ui.checkbox(&mut skip, tr("Leave lines with nothing on them"));
            }
            ui.add_space(4.0);
            ui.label(tr("Codes"));
            ui.add(egui::Label::new(egui::RichText::new(CODES).small()).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let can = editable && !sample(&format, utc).is_empty();
                let label = if each {
                    tr("Stamp the lines")
                } else {
                    tr("Insert")
                };
                if ui
                    .add_enabled(can, egui::Button::new(label))
                    .on_disabled_hover_text(tr("The text cannot be written in this document."))
                    .clicked()
                {
                    insert = true;
                }
            });
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                insert = true;
            }
        });
        self.insert_time.format = format;
        self.insert_time.utc = utc;
        self.insert_time.each_line = each;
        self.insert_time.at_end = at_end;
        self.insert_time.skip_empty = skip;
        if insert {
            self.write_time();
        } else if !open {
            self.insert_time.open = false;
        }
        // The sample is a clock: it moves while the window stands open.
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    /// Writes the format's own text over the selection, or at the caret, or on every line the
    /// selection touches — always as one undo step — and takes the dialog away the way an OK button
    /// does. A write that cannot be made leaves the dialog standing with the reason in the panel.
    pub(crate) fn write_time(&mut self) {
        let (format, utc, each, at_end, skip) = (
            self.insert_time.format.clone(),
            self.insert_time.utc,
            self.insert_time.each_line,
            self.insert_time.at_end,
            self.insert_time.skip_empty,
        );
        let text = sample(&format, utc);
        if text.is_empty() {
            return;
        }
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        if !d.editable() {
            return;
        }
        let stamped = if each {
            match d.stamp_lines(&text, at_end, skip) {
                Ok(n) => Some(n),
                Err(why) => {
                    self.error = Some(tr(why).into());
                    return;
                }
            }
        } else {
            let bytes = d.buf.codec.encode(&text);
            let (s, e) = d.selection();
            d.edit(s..e, &bytes, EditKind::Other);
            None
        };
        self.insert_time.open = false;
        self.settings.time_format = format;
        self.persist_state();
        self.announce(match stamped {
            Some(n) => trf("Stamped {n} lines", &[("n", &n.to_string())]),
            None => trf("Inserted {text}", &[("text", &text)]),
        });
    }
}
