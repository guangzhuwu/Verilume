//! Keymap profiles: the whole set of keys a person can switch to at once, so the gestures they
//! already learned in another editor are the gestures they get here.
//!
//! A profile is a table, and the risk in a table is the quiet kind: a name that matches no command,
//! a key two commands both answer, a chord the text view eats before the command ever runs. So the
//! table is read the same way the session file reads a binding (`key_from_string`), what could not
//! be honoured comes back as commands rather than as prose, and the reference page prints the same
//! numbers the window does.

use std::collections::HashMap;

use egui::KeyboardShortcut;

use super::commands::{key_from_string, key_to_string, Cmd, Keymap};

/// One line of a profile: a command, the IDEA action whose key it borrows, and the keys it answers,
/// in the wire form `key_from_string` reads — once for Windows and Linux and once for macOS. An
/// empty string means the keymap gives that action no keys on that platform, which is a different
/// thing from giving it the same keys on both.
pub struct Bind {
    pub cmd: &'static str,
    /// The name JetBrains gives the action, which is how a person looks for it in IDEA's own docs.
    pub idea: &'static str,
    pub win: &'static str,
    pub mac: &'static str,
}

/// An action of the keymap a profile comes from that Verilume cannot put on a key, with the reason
/// the reference page prints: `none` for a command Verilume has no equivalent of, `fixed` for one
/// whose keys the text view answers itself, `taken` for a chord a Verilume gesture already holds.
pub struct Skip {
    pub action: &'static str,
    pub why: &'static str,
}

/// A keymap a person can choose.
pub struct Profile<'a> {
    /// Kept in the session state, so it survives the display name changing.
    pub id: &'a str,
    /// The name of the product the keys come from, which is not translated.
    pub name: &'a str,
    pub binds: &'a [Bind],
    pub skips: &'a [Skip],
}

/// What applying a profile did. Commands and counts, so the window can word them in any language
/// and a test can read them without one.
#[derive(Debug, Default)]
pub struct Report {
    /// Commands the profile put on a key.
    pub mapped: usize,
    /// Commands that keep no key because the profile gave theirs to something else.
    pub displaced: Vec<Cmd>,
    /// Lines that named a command, a key or a gesture we could not use. The name is owned because a
    /// file's lines arrive as text the program read, not as words the program was written with.
    pub rejected: Vec<(String, &'static str)>,
}

/// The chords the text view, the tab strip and the completion list answer before any command is
/// asked. A profile may not put a command on one of these: the key would reach the text first and
/// the command would never run, which reads as a binding that was lost rather than one refused.
pub const RESERVED: &[&str] = &[
    "ctrl+Left",
    "ctrl+Right",
    "ctrl+Home",
    "ctrl+End",
    "ctrl+Backspace",
    "ctrl+Delete",
    "ctrl+shift+Left",
    "ctrl+shift+Right",
    "alt+shift+Up",
    "alt+shift+Down",
    "alt+shift+Left",
    "alt+shift+Right",
    "rawctrl+Up",
    "rawctrl+Down",
    "rawctrl+Escape",
];

/// Verilume's own keys: the profile that binds nothing, which is what "no borrowed keymap" means.
pub const VERILUME: Profile = Profile {
    id: "verilume",
    name: "Verilume",
    binds: &[],
    skips: &[],
};

/// The IntelliJ IDEA keymap, as near as an editor comes to an IDE's: the editing, selection, find,
/// navigate and window keys of its default keymap, on both platforms. What it cannot do is in
/// `skips`, named, because an IDE's keys are also about the things Verilume is not.
pub const IDEA: Profile = Profile {
    id: "idea",
    name: "IntelliJ IDEA",
    binds: IDEA_BINDS,
    skips: IDEA_SKIPS,
};

/// IDEA's own keys onto Verilume's commands, read from JetBrains' predefined-keymap pages.
///
/// A line appears here only when the IDEA action has a Verilume command that does the same thing,
/// so the key lands on the nearest real behaviour rather than on whatever slot was free. Keys in
/// the `ctrl+` form are the platform's command key (⌘ on macOS, Ctrl elsewhere) and keys in the
/// `rawctrl+` form are the Control key itself, which is the difference IDEA keeps on macOS.
const IDEA_BINDS: &[Bind] = &[
    // Find and replace.
    Bind {
        cmd: "find",
        idea: "Find",
        win: "ctrl+F",
        mac: "ctrl+F",
    },
    Bind {
        cmd: "replace",
        idea: "Replace",
        win: "ctrl+R",
        mac: "ctrl+R",
    },
    Bind {
        cmd: "find_in_files",
        idea: "Find in Files",
        win: "ctrl+shift+F",
        mac: "ctrl+shift+F",
    },
    Bind {
        cmd: "replace_in_files",
        idea: "Replace in Files",
        win: "ctrl+shift+R",
        mac: "ctrl+shift+R",
    },
    Bind {
        cmd: "find_next",
        idea: "Find Next",
        win: "F3",
        mac: "ctrl+G",
    },
    Bind {
        cmd: "find_prev",
        idea: "Find Previous",
        win: "shift+F3",
        mac: "ctrl+shift+G",
    },
    Bind {
        cmd: "palette",
        idea: "Find Action",
        win: "ctrl+shift+A",
        mac: "ctrl+shift+A",
    },
    // Navigate. IDEA's Go to Symbol is on the second-stroke family on Windows, on Cmd+Alt+O on
    // macOS.
    Bind {
        cmd: "goto_line",
        idea: "Go to Line or Column",
        win: "ctrl+G",
        mac: "ctrl+L",
    },
    Bind {
        cmd: "goto_file",
        idea: "Go to File",
        win: "ctrl+shift+N",
        mac: "ctrl+shift+O",
    },
    Bind {
        cmd: "goto_symbol",
        idea: "Go to Symbol",
        win: "ctrl+alt+shift+N",
        mac: "ctrl+alt+O",
    },
    Bind {
        cmd: "nav_back",
        idea: "Back",
        win: "ctrl+alt+Left",
        mac: "ctrl+OpenBracket",
    },
    Bind {
        cmd: "nav_forward",
        idea: "Forward",
        win: "ctrl+alt+Right",
        mac: "ctrl+CloseBracket",
    },
    Bind {
        cmd: "next_level",
        idea: "Next Highlighted Error",
        win: "F2",
        mac: "F2",
    },
    Bind {
        cmd: "prev_level",
        idea: "Previous Highlighted Error",
        win: "shift+F2",
        mac: "shift+F2",
    },
    Bind {
        cmd: "next_diff",
        idea: "Next Difference",
        win: "F7",
        mac: "F7",
    },
    Bind {
        cmd: "prev_diff",
        idea: "Previous Difference",
        win: "shift+F7",
        mac: "shift+F7",
    },
    Bind {
        cmd: "toggle_bookmark",
        idea: "Toggle Bookmark",
        win: "ctrl+F11",
        mac: "F3",
    },
    Bind {
        cmd: "bookmarks",
        idea: "Show All Bookmarks",
        win: "shift+F11",
        mac: "ctrl+F3",
    },
    // Editing. The keys that type nothing are left to the text view, where IDEA's are too.
    Bind {
        cmd: "duplicate_line",
        idea: "Duplicate Line or Selection",
        win: "ctrl+D",
        mac: "ctrl+D",
    },
    Bind {
        cmd: "add_next_occurrence",
        idea: "Add Selection for Next Occurrence",
        win: "alt+J",
        mac: "rawctrl+G",
    },
    Bind {
        cmd: "select_all_occurrences",
        idea: "Select All Occurrences",
        win: "ctrl+alt+shift+J",
        mac: "ctrl+rawctrl+G",
    },
    Bind {
        cmd: "split_into_lines",
        idea: "Add Caret to Each Line in Selection",
        win: "alt+shift+G",
        mac: "alt+shift+G",
    },
    Bind {
        cmd: "text.mergelines",
        idea: "Join Lines",
        win: "ctrl+shift+J",
        mac: "ctrl+shift+J",
    },
    Bind {
        cmd: "text.togglecase",
        idea: "Toggle Case",
        win: "ctrl+shift+U",
        mac: "ctrl+shift+U",
    },
    Bind {
        cmd: "toggle_comment",
        idea: "Comment with Line Comment",
        win: "ctrl+Slash",
        mac: "ctrl+Slash",
    },
    Bind {
        cmd: "insert_line_below",
        idea: "Smart Line Split",
        win: "ctrl+Enter",
        mac: "ctrl+Enter",
    },
    Bind {
        cmd: "insert_line_above",
        idea: "Start New Line Before Current",
        win: "ctrl+alt+Enter",
        mac: "ctrl+alt+Enter",
    },
    Bind {
        cmd: "match_bracket",
        idea: "Move Caret to Matching Brace",
        win: "ctrl+shift+M",
        mac: "rawctrl+M",
    },
    Bind {
        cmd: "affix_lines",
        idea: "Surround With",
        win: "ctrl+alt+T",
        mac: "ctrl+alt+T",
    },
    Bind {
        cmd: "paste_history",
        idea: "Paste from History",
        win: "ctrl+shift+V",
        mac: "ctrl+shift+V",
    },
    Bind {
        cmd: "copy_file_line",
        idea: "Copy Paths",
        win: "ctrl+shift+C",
        mac: "ctrl+shift+C",
    },
    Bind {
        cmd: "complete",
        idea: "Code Completion",
        win: "ctrl+Space",
        mac: "rawctrl+Space",
    },
    // Tabs, windows and the outer frame.
    Bind {
        cmd: "close_tab",
        idea: "Close Content",
        win: "ctrl+F4",
        mac: "ctrl+W",
    },
    Bind {
        cmd: "next_tab",
        idea: "Select Next Tab",
        win: "alt+Right",
        mac: "ctrl+shift+CloseBracket",
    },
    Bind {
        cmd: "prev_tab",
        idea: "Select Previous Tab",
        win: "alt+Left",
        mac: "ctrl+shift+OpenBracket",
    },
    Bind {
        cmd: "json_structure",
        idea: "File Structure",
        win: "ctrl+F12",
        mac: "ctrl+F12",
    },
    Bind {
        cmd: "open_terminal",
        idea: "Terminal",
        win: "alt+F12",
        mac: "alt+F12",
    },
    Bind {
        cmd: "sidebar",
        idea: "Hide All Tool Windows",
        win: "ctrl+shift+F12",
        mac: "ctrl+shift+F12",
    },
    Bind {
        cmd: "zoom_in",
        idea: "Increase Font Size",
        win: "alt+shift+Period",
        mac: "rawctrl+shift+Period",
    },
    Bind {
        cmd: "zoom_out",
        idea: "Decrease Font Size",
        win: "alt+shift+Comma",
        mac: "rawctrl+shift+Comma",
    },
    Bind {
        cmd: "save",
        idea: "Save All",
        win: "ctrl+S",
        mac: "ctrl+S",
    },
    Bind {
        cmd: "fullscreen",
        idea: "Toggle Full Screen",
        win: "",
        mac: "ctrl+rawctrl+F",
    },
    // Verilume's own gestures, moved so that nothing is left without a key. IDEA takes F2,
    // Ctrl+Shift+F, Ctrl+Shift+R, Ctrl+Shift+U and Ctrl+Alt+T, and in the macOS column also
    // Ctrl+Shift+O and Ctrl+Shift+G. A command whose key was taken would otherwise answer to
    // nothing, and a switch that quietly stranded part of the log toolset in the palette is worse
    // than a switch nobody takes, so each one moves by one rule: keep the letter and add Alt.
    // Bookmark walking stays with the F2 it came from and takes Alt on it.
    Bind {
        cmd: "next_bookmark",
        idea: "",
        win: "alt+F2",
        mac: "alt+F2",
    },
    Bind {
        cmd: "prev_bookmark",
        idea: "",
        win: "alt+shift+F2",
        mac: "alt+shift+F2",
    },
    Bind {
        cmd: "filter",
        idea: "",
        win: "ctrl+alt+shift+F",
        mac: "ctrl+alt+shift+F",
    },
    Bind {
        cmd: "run_command",
        idea: "",
        win: "ctrl+alt+shift+R",
        mac: "ctrl+alt+shift+R",
    },
    Bind {
        cmd: "open_remote",
        idea: "",
        win: "ctrl+alt+shift+U",
        mac: "ctrl+alt+shift+U",
    },
    Bind {
        cmd: "time_all_tabs",
        idea: "",
        win: "ctrl+alt+shift+T",
        mac: "ctrl+alt+shift+T",
    },
    // Ctrl+Shift+M is IDEA's brace match on Windows and free on macOS, so only one column moves.
    Bind {
        cmd: "insert_time",
        idea: "",
        win: "ctrl+alt+shift+M",
        mac: "",
    },
    Bind {
        cmd: "open_folder",
        idea: "",
        win: "",
        mac: "ctrl+alt+shift+O",
    },
    Bind {
        cmd: "goto_offset",
        idea: "",
        win: "",
        mac: "ctrl+alt+shift+G",
    },
];

/// What IDEA has a key for and Verilume has no answer to, in IDEA's own words. The window counts
/// these and the reference page lists them, because a keymap that said nothing about the gap would
/// leave a person pressing a key that does nothing and wondering which of the two was broken.
const IDEA_SKIPS: &[Skip] = &[
    Skip {
        action: "Undo",
        why: "fixed",
    },
    Skip {
        action: "Redo",
        why: "fixed",
    },
    Skip {
        action: "Cut",
        why: "fixed",
    },
    Skip {
        action: "Copy",
        why: "fixed",
    },
    Skip {
        action: "Paste",
        why: "fixed",
    },
    Skip {
        action: "Select All",
        why: "fixed",
    },
    Skip {
        action: "Delete Line",
        why: "fixed",
    },
    Skip {
        action: "Indent Selection",
        why: "taken",
    },
    Skip {
        action: "Unindent Line or Selection",
        why: "taken",
    },
    Skip {
        action: "Start New Line",
        why: "taken",
    },
    Skip {
        action: "Move Line Up / Down",
        why: "taken",
    },
    Skip {
        action: "Move Caret to Previous / Next Word",
        why: "taken",
    },
    Skip {
        action: "Move Caret to Line Start / End",
        why: "taken",
    },
    Skip {
        action: "Hide Active Tool Window",
        why: "taken",
    },
    Skip {
        action: "Switcher",
        why: "taken",
    },
    Skip {
        action: "Search Everywhere",
        why: "gesture",
    },
    Skip {
        action: "Run Anything",
        why: "gesture",
    },
    Skip {
        action: "Add / Remove Caret",
        why: "gesture",
    },
    Skip {
        action: "Clone Caret Above / Below",
        why: "gesture",
    },
    Skip {
        action: "Create Rectangular Selection",
        why: "gesture",
    },
    Skip {
        action: "Extend Selection",
        why: "none",
    },
    Skip {
        action: "Shrink Selection",
        why: "none",
    },
    Skip {
        action: "Toggle Column Selection Mode",
        why: "none",
    },
    Skip {
        action: "Deselect Last Occurrence",
        why: "none",
    },
    Skip {
        action: "Paste as Plain Text",
        why: "none",
    },
    Skip {
        action: "Copy Reference",
        why: "none",
    },
    Skip {
        action: "Comment with Block Comment",
        why: "none",
    },
    Skip {
        action: "Auto-Indent Lines",
        why: "none",
    },
    Skip {
        action: "Reformat Code",
        why: "none",
    },
    Skip {
        action: "Optimize Imports",
        why: "none",
    },
    Skip {
        action: "Complete Current Statement",
        why: "none",
    },
    Skip {
        action: "Insert Live Template",
        why: "none",
    },
    Skip {
        action: "Surround with Live Template",
        why: "none",
    },
    Skip {
        action: "Scratch File",
        why: "none",
    },
    Skip {
        action: "Show Intention Actions",
        why: "none",
    },
    Skip {
        action: "Quick Documentation",
        why: "none",
    },
    Skip {
        action: "View External Documentation",
        why: "none",
    },
    Skip {
        action: "Error Description",
        why: "none",
    },
    Skip {
        action: "Parameter Info",
        why: "none",
    },
    Skip {
        action: "Quick Definition",
        why: "none",
    },
    Skip {
        action: "Generate",
        why: "none",
    },
    Skip {
        action: "Override Methods",
        why: "none",
    },
    Skip {
        action: "Implement Methods",
        why: "none",
    },
    Skip {
        action: "Run",
        why: "none",
    },
    Skip {
        action: "Debug",
        why: "none",
    },
    Skip {
        action: "Step Over / Into / Out",
        why: "none",
    },
    Skip {
        action: "Evaluate Expression",
        why: "none",
    },
    Skip {
        action: "Find Usages",
        why: "none",
    },
    Skip {
        action: "Find Usages in File",
        why: "none",
    },
    Skip {
        action: "Highlight Usages in File",
        why: "none",
    },
    Skip {
        action: "Show Usages",
        why: "none",
    },
    Skip {
        action: "Find Word Under Caret",
        why: "none",
    },
    Skip {
        action: "Go to Declaration or Usages",
        why: "none",
    },
    Skip {
        action: "Go to Implementation(s)",
        why: "none",
    },
    Skip {
        action: "Go to Type Declaration",
        why: "none",
    },
    Skip {
        action: "Go to Super Method",
        why: "none",
    },
    Skip {
        action: "Go to Test",
        why: "none",
    },
    Skip {
        action: "Go to Class",
        why: "none",
    },
    Skip {
        action: "Next Method / Previous Method",
        why: "none",
    },
    Skip {
        action: "Last Edit Location",
        why: "none",
    },
    Skip {
        action: "Recent Files",
        why: "none",
    },
    Skip {
        action: "Recent Changed Files",
        why: "none",
    },
    Skip {
        action: "Select In",
        why: "none",
    },
    Skip {
        action: "Show Navigation Bar",
        why: "none",
    },
    Skip {
        action: "Rename",
        why: "none",
    },
    Skip {
        action: "Refactor This",
        why: "none",
    },
    Skip {
        action: "Extract Method / Variable / Constant",
        why: "none",
    },
    Skip {
        action: "Inline",
        why: "none",
    },
    Skip {
        action: "Change Signature",
        why: "none",
    },
    Skip {
        action: "Safe Delete",
        why: "none",
    },
    Skip {
        action: "Commit",
        why: "none",
    },
    Skip {
        action: "Update Project",
        why: "none",
    },
    Skip {
        action: "Push",
        why: "none",
    },
    Skip {
        action: "Revert Changes",
        why: "none",
    },
    Skip {
        action: "Show Diff",
        why: "none",
    },
    Skip {
        action: "VCS Operations Popup",
        why: "none",
    },
    Skip {
        action: "Next / Previous Change",
        why: "none",
    },
    Skip {
        action: "Synchronize",
        why: "none",
    },
    Skip {
        action: "Show Settings",
        why: "none",
    },
    // The keys IDEA gives to its own side panels: Verilume has one list of tabs, and it is on these
    // keys already, so IDEA's digits would move a person off a tab onto nothing.
    Skip {
        action: "Project Tool Window and tool windows 0 to 9",
        why: "same",
    },
    Skip {
        action: "Close Active Tab",
        why: "same",
    },
];

pub const PROFILES: &[&Profile] = &[&IDEA, &VERILUME];

/// The keys of a profile for the platform this binary runs on.
pub fn keys_of(b: &Bind) -> Option<&'static str> {
    keys_of_on(b, cfg!(target_os = "macos"))
}

/// The keys one line of a profile gives on a named platform, which lets a test and the reference
/// page read both columns on either machine. Chords are written with the platform's command key, so
/// a profile's Windows column and a command's default can be compared on a Mac without pretending.
pub fn keys_of_on(b: &Bind, on_mac: bool) -> Option<&'static str> {
    let key = if on_mac { b.mac } else { b.win };
    (!key.is_empty()).then_some(key)
}

/// The keymap of a first start: IDEA's keys, because the people who pick Verilume up already type
/// ⌘F, ⌘⇧F and ⌘D for a reason, and a borrowed set they read here costs them nothing to learn. It
/// is a diff over the built-in keys rather than a new table, so every command Verilume has keeps
/// working, and the Shortcuts window can hand the old set back with one choice.
pub fn first_run() -> Keymap {
    apply(&Keymap::default(), &IDEA).0
}

/// The profile a session name asks for; a name from a newer version is no keymap at all.
pub fn profile(id: &str) -> &'static Profile<'static> {
    PROFILES
        .iter()
        .copied()
        .find(|p| p.id == id)
        .unwrap_or(&VERILUME)
}

/// The bindings a profile asks for: its own keys, nothing on a chord a Verilume gesture already
/// holds, and no key left on a command whose own default the profile just handed elsewhere. The
/// macros a person kept are left alone, since commands are matched before macros either way.
pub fn apply(base: &Keymap, p: &Profile) -> (Keymap, Report) {
    apply_on(base, p, cfg!(target_os = "macos"))
}

/// What one line of a keymap asks of one platform, in the form the shared guards read: `None` means
/// the line says nothing about that platform, `Some("none")` that the command should hold no key,
/// and any other string is the chord to answer. A built-in table writes an empty cell as "nothing
/// here"; a file can also say "take the key away", which is the difference a borrowed map needs.
pub struct Want<'a> {
    pub cmd: &'a str,
    pub win: Option<&'a str>,
    pub mac: Option<&'a str>,
}

impl Bind {
    /// The line as the guards want it, where an empty cell asks for nothing on that platform.
    pub fn want(&self) -> Want<'_> {
        Want {
            cmd: self.cmd,
            win: (!self.win.is_empty()).then_some(self.win),
            mac: (!self.mac.is_empty()).then_some(self.mac),
        }
    }
}

/// The same switch read for one named platform, which is how the reference page can print what a
/// Windows user and a macOS user each give up from one machine.
pub fn apply_on(base: &Keymap, p: &Profile, on_mac: bool) -> (Keymap, Report) {
    let wants: Vec<Want> = p.binds.iter().map(Bind::want).collect();
    bind_wants(base, &wants, on_mac)
}

/// The guards every keymap shares, whether the lines came from this table or from a file: an
/// unknown command, a key no chord can hold, a chord the text view eats first, and two commands
/// wanting one key are each refused by name, because a keymap that quietly drops a line reads as a
/// bug.
pub fn bind_wants(base: &Keymap, wants: &[Want<'_>], on_mac: bool) -> (Keymap, Report) {
    let mut out = Keymap {
        changed: HashMap::new(),
        macros: base.macros.clone(),
    };
    let mut rep = Report::default();
    let mut taken_by: HashMap<KeyboardShortcut, String> = HashMap::new();
    for w in wants {
        let Some(text) = (if on_mac { w.mac } else { w.win }) else {
            continue;
        };
        if text.is_empty() {
            rep.rejected.push((w.cmd.into(), "unreadable"));
            continue;
        }
        let Some(cmd) = Cmd::from_id(w.cmd) else {
            rep.rejected.push((w.cmd.into(), "none"));
            continue;
        };
        if cmd.fixed_key() {
            rep.rejected.push((w.cmd.into(), "fixed"));
            continue;
        }
        let Some(key) = key_from_string(text) else {
            rep.rejected.push((w.cmd.into(), "unreadable"));
            continue;
        };
        let Some(k) = key else {
            out.changed.insert(cmd, None);
            continue;
        };
        if RESERVED.contains(&text) || taken_by.contains_key(&k) {
            rep.rejected.push((w.cmd.into(), "taken"));
            continue;
        }
        taken_by.insert(k, w.cmd.into());
        out.changed.insert(cmd, Some(k));
        rep.mapped += 1;
    }
    for cmd in Cmd::all() {
        if cmd.fixed_key() || out.changed.contains_key(&cmd) {
            continue;
        }
        let Some(def) = cmd.default_key() else {
            continue;
        };
        if taken_by.contains_key(&def) {
            out.changed.insert(cmd, None);
            rep.displaced.push(cmd);
        }
    }
    (out, rep)
}

/// The keymap as the shape a profile is compared against: every command that answers a key, with
/// the key it answers. Fixed keys are left out, because no profile can move them and they would
/// make two identical keymaps read as different the moment a command gains one.
fn shape(map: &Keymap) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = map
        .bound()
        .into_iter()
        .map(|(c, k)| (c.id().to_string(), key_to_string(Some(k))))
        .collect();
    out.sort();
    out
}

/// Which profile a keymap came from, read from the keys themselves rather than from a stored name.
/// `None` means a person has edited a binding since switching, which is the honest answer: the
/// borrowed keys are no longer the borrowed keys, and the window says custom instead of claiming a
/// set that has drifted.
pub fn matching(map: &Keymap) -> Option<&'static Profile<'static>> {
    let now = shape(map);
    PROFILES
        .iter()
        .copied()
        .find(|p| shape(&apply(&Keymap::default(), p).0) == now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    fn bind(cmd: &'static str, win: &'static str, mac: &'static str) -> Bind {
        Bind {
            cmd,
            idea: "",
            win,
            mac,
        }
    }

    fn probe(binds: &[Bind]) -> Profile<'_> {
        Profile {
            id: "probe",
            name: "Probe",
            binds,
            skips: &[],
        }
    }

    /// Refusals as plain words, so a test can name them without owning strings.
    fn refused(rep: &Report) -> Vec<(&str, &str)> {
        rep.rejected
            .iter()
            .map(|(cmd, why)| (cmd.as_str(), *why))
            .collect()
    }

    /// The text a binding is kept as, which is how the reference page names a key too.
    fn keys(k: Option<KeyboardShortcut>) -> Option<String> {
        k.map(|k| key_to_string(Some(k)))
    }

    #[test]
    fn a_profile_moves_a_key_onto_the_command_it_asks_for() {
        let (map, rep) = apply(
            &Keymap::default(),
            &probe(&[bind("duplicate_line", "ctrl+D", "ctrl+D")]),
        );
        assert_eq!(rep.mapped, 1, "{rep:?}");
        assert_eq!(keys(map.get(Cmd::DuplicateLine)).as_deref(), Some("ctrl+D"));
        // Ctrl+D was "add next occurrence", which now answers nothing until it is bound again.
        assert_eq!(map.get(Cmd::AddNextOccurrence), None);
        assert_eq!(rep.displaced, vec![Cmd::AddNextOccurrence]);
    }

    #[test]
    fn a_profile_leaves_no_key_answered_twice() {
        for p in PROFILES {
            let (map, rep) = apply(&Keymap::default(), p);
            assert!(
                rep.rejected.iter().all(|(_, why)| *why == "none"),
                "{}: {rep:?}",
                p.name
            );
            let mut seen: HashMap<String, Cmd> = HashMap::new();
            let mut all: Vec<(String, Cmd)> = map
                .bound()
                .into_iter()
                .map(|(c, k)| (keys(Some(k)).unwrap(), c))
                .collect();
            // The keys the text view answers itself are not in `bound`, and they answer all the
            // same.
            for c in Cmd::ALL.iter().filter(|c| c.fixed_key()) {
                if let Some(k) = c.default_key() {
                    all.push((keys(Some(k)).unwrap(), *c));
                }
            }
            for (text, cmd) in all {
                if let Some(other) = seen.insert(text.clone(), cmd) {
                    panic!("{}: {text} answers both {other:?} and {cmd:?}", p.name);
                }
            }
        }
    }

    #[test]
    fn a_key_a_gesture_holds_is_refused_and_said() {
        // Ctrl+Shift+Left is how the text view grows a selection by word. A command on that key
        // would never run, so the profile says so instead of pretending it bound.
        let (map, rep) = apply(
            &Keymap::default(),
            &probe(&[bind("find", "ctrl+shift+Left", "ctrl+shift+Left")]),
        );
        assert_eq!(rep.mapped, 0);
        assert_eq!(refused(&rep), vec![("find", "taken")]);
        assert_eq!(keys(map.get(Cmd::Find)).as_deref(), Some("ctrl+F"));
    }

    #[test]
    fn a_fixed_key_is_refused_and_keeps_its_own() {
        let (map, rep) = apply(
            &Keymap::default(),
            &probe(&[bind("redo", "ctrl+Y", "ctrl+Y")]),
        );
        assert_eq!(refused(&rep), vec![("redo", "fixed")]);
        assert_eq!(keys(map.get(Cmd::Redo)).as_deref(), Some("ctrl+Y"));
    }

    #[test]
    fn a_line_naming_no_command_is_said_not_applied() {
        let (map, rep) = apply(
            &Keymap::default(),
            &probe(&[bind(
                "rename_symbol",
                "ctrl+alt+shift+R",
                "ctrl+alt+shift+R",
            )]),
        );
        assert_eq!(refused(&rep), vec![("rename_symbol", "none")]);
        assert!(map.changed.is_empty());
    }

    #[test]
    fn a_platform_that_binds_nothing_there_leaves_the_default_alone() {
        let (map, rep) = apply(&Keymap::default(), &probe(&[bind("find", "ctrl+F", "")]));
        if cfg!(target_os = "macos") {
            assert_eq!(rep.mapped, 0, "the line has no keys on macOS");
            assert_eq!(keys(map.get(Cmd::Find)).as_deref(), Some("ctrl+F"));
        } else {
            assert_eq!(rep.mapped, 1);
        }
    }

    #[test]
    fn the_verilume_profile_binds_nothing_and_so_undoes_a_switch() {
        let mut start = Keymap::default();
        let k = KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::F);
        start.changed.insert(Cmd::Find, Some(k));
        let (map, rep) = apply(&start, &VERILUME);
        assert!(map.changed.is_empty(), "{:?}", map.changed);
        assert_eq!(rep.mapped, 0);
        assert_eq!(keys(map.get(Cmd::Find)).as_deref(), Some("ctrl+F"));
    }

    #[test]
    fn a_switch_keeps_the_macros_a_person_kept() {
        let mut start = Keymap::default();
        let k = KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::F13);
        start.macros.insert("tidy".into(), k);
        let (map, _) = apply(
            &start,
            &probe(&[bind("duplicate_line", "ctrl+D", "ctrl+D")]),
        );
        assert_eq!(map.macro_owner(k), Some("tidy".into()));
    }

    #[test]
    fn every_shipped_line_names_a_command_and_a_chord_that_reads_back() {
        for p in PROFILES {
            for b in p.binds {
                let cmd = Cmd::from_id(b.cmd)
                    .unwrap_or_else(|| panic!("{}: {} is not a command", p.name, b.cmd));
                assert!(!cmd.fixed_key(), "{}: {} cannot be rebound", p.name, b.cmd);
                for text in [b.win, b.mac] {
                    if text.is_empty() {
                        continue;
                    }
                    let k = key_from_string(text)
                        .unwrap_or_else(|| panic!("{}: {text} is unreadable", p.name))
                        .unwrap_or_else(|| panic!("{}: {text} unbinds", p.name));
                    assert_eq!(key_to_string(Some(k)), text, "{}: {}", p.name, b.cmd);
                    assert!(
                        !RESERVED.contains(&text),
                        "{}: {text} is a gesture, not a key",
                        p.name
                    );
                }
            }
        }
    }

    #[test]
    fn a_shipped_line_that_cannot_bind_is_one_the_profile_said() {
        // A line refusing to bind is a claim about the app, so it has to be one of the stated
        // reasons.
        for p in PROFILES {
            let (_, rep) = apply(&Keymap::default(), p);
            let reasons = refused(&rep);
            for (cmd, why) in reasons {
                assert!(
                    matches!(why, "none" | "fixed" | "taken" | "unreadable"),
                    "{}: {cmd} refused for an unexpected reason",
                    p.name
                );
                assert!(
                    p.skips.iter().any(|s| s.action == cmd),
                    "{}: {cmd} was refused and the profile does not say why",
                    p.name
                );
            }
        }
    }

    #[test]
    fn the_shipped_profiles_are_unique_and_the_default_is_last_of_them() {
        let mut ids: Vec<&str> = PROFILES.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), PROFILES.len(), "two profiles share an id");
        ids.sort_unstable();
        assert_eq!(
            ids,
            PROFILES.iter().map(|p| p.id).collect::<Vec<_>>(),
            "PROFILES is not sorted"
        );
        assert_eq!(
            profile("nope").id,
            "verilume",
            "an unknown keymap is no keymap"
        );
        assert_eq!(profile("idea").id, "idea");
    }

    #[test]
    fn the_idea_profile_covers_the_keys_an_editor_person_lives_on() {
        // The point of the borrowed keymap is these keys. If one goes missing, the table slipped.
        let want = [
            "find",
            "replace",
            "find_in_files",
            "goto_line",
            "goto_symbol",
            "goto_file",
            "duplicate_line",
            "toggle_comment",
            "paste_history",
            "toggle_bookmark",
            "nav_back",
            "close_tab",
            "open_terminal",
        ];
        for id in want {
            assert!(
                IDEA.binds.iter().any(|b| b.cmd == id),
                "the IDEA keymap lost {id}"
            );
        }
        assert!(
            IDEA.binds.len() > 40,
            "the IDEA table is thin: {}",
            IDEA.binds.len()
        );
        assert!(
            !IDEA.skips.is_empty(),
            "an IDE keymap always outgrows an editor"
        );
    }

    #[test]
    fn an_idea_key_verilume_cannot_use_is_named_with_a_reason() {
        // The refusals are the honest half of the table: a person who presses IDEA's key and gets
        // nothing should find the reason written down, not have to guess which of the two is
        // broken.
        let want = [
            ("Move Line Up / Down", "taken"),
            ("Delete Line", "fixed"),
            ("Reformat Code", "none"),
            ("Search Everywhere", "gesture"),
            ("Project Tool Window and tool windows 0 to 9", "same"),
        ];
        for (action, why) in want {
            let said = IDEA
                .skips
                .iter()
                .find(|s| s.action == action)
                .unwrap_or_else(|| panic!("the IDEA keymap is silent about {action}"));
            assert_eq!(said.why, why, "{action}");
        }
        for s in IDEA.skips.iter().chain(VERILUME.skips.iter()) {
            assert!(
                matches!(s.why, "none" | "fixed" | "taken" | "gesture" | "same"),
                "{} is refused for a reason the window cannot word",
                s.action
            );
        }
    }

    #[test]
    fn the_default_keymap_reads_as_the_profile_that_binds_nothing() {
        assert_eq!(matching(&Keymap::default()).map(|p| p.id), Some("verilume"));
    }

    #[test]
    fn an_applied_profile_reads_back_as_itself() {
        for p in PROFILES {
            let (map, _) = apply(&Keymap::default(), p);
            assert_eq!(matching(&map).map(|q| q.id), Some(p.id), "{}", p.name);
        }
    }

    #[test]
    fn a_hand_edited_key_stops_claiming_a_profile() {
        // The dropdown reads the keymap rather than a stored id, so a binding changed by hand is
        // shown as custom instead of a borrowed set that is no longer true.
        let (mut map, _) = apply(&Keymap::default(), &IDEA);
        let k = KeyboardShortcut::new(egui::Modifiers::ALT, egui::Key::J);
        map.changed.insert(Cmd::Find, Some(k));
        assert!(matching(&map).is_none());
    }

    #[test]
    fn a_first_start_answers_the_intellij_keys_of_both_platforms() {
        // The shipped default is read once per platform, so a test on a Mac has to ask for the
        // Windows column deliberately or half the table ships unproven.
        for on_mac in [false, true] {
            let (map, rep) = apply_on(&Keymap::default(), &IDEA, on_mac);
            assert!(rep.rejected.is_empty(), "{on_mac}: {:?}", rep.rejected);
            let mut bound: HashMap<String, String> = HashMap::new();
            for (cmd, k) in map.bound() {
                bound.insert(key_to_string(Some(k)), cmd.id().to_string());
            }
            for b in IDEA.binds {
                let Some(text) = keys_of_on(b, on_mac) else {
                    continue;
                };
                assert_eq!(
                    bound.get(text).map(String::as_str),
                    Some(b.cmd),
                    "{text} answers something else on {}",
                    if on_mac { "macOS" } else { "Windows" }
                );
            }
        }
        assert_eq!(
            matching(&first_run()).map(|p| p.id),
            Some("idea"),
            "a first start does not read as the keymap it was built from"
        );
    }

    /// The commands the IDEA profile gives a fresh key instead of an IDEA one. IDEA has no action
    /// to copy for them, or the borrowed chord was the command's own and IDEA needs that key
    /// elsewhere, so these lines exist to keep every Verilume gesture reachable after a switch. The
    /// shortcuts window shows no borrowed action for them, and the reference page lists them under
    /// their own heading.
    const IDEA_REHOMED: &[&str] = &[
        "next_bookmark",
        "prev_bookmark",
        "filter",
        "run_command",
        "open_remote",
        "time_all_tabs",
        "insert_time",
        "open_folder",
        "goto_offset",
    ];

    #[test]
    fn a_borrowed_key_says_which_action_it_came_from() {
        // Someone reading the window wants the name their old editor gives the action, and the
        // reference page prints the same column, so a line without it is a line nobody can find —
        // except the lines below, which borrow nothing and so have no IDEA name to give.
        for p in PROFILES {
            for b in p.binds {
                assert_eq!(
                    b.idea.is_empty(),
                    IDEA_REHOMED.contains(&b.cmd),
                    "{} binds {} with idea \"{}\", which does not match what the profile claims",
                    p.name,
                    b.cmd,
                    b.idea,
                );
            }
        }
    }

    /// The commands a switch to IDEA leaves without a key, which the reference page would list by
    /// name and key. It has to stay empty, and this is the test that keeps it that way.
    fn given_up(on_mac: bool) -> Vec<String> {
        let (_, rep) = apply_on(&Keymap::default(), &IDEA, on_mac);
        rep.displaced
            .iter()
            .map(|c| format!("{} ({})", c.label(), key_to_string(c.default_key())))
            .collect()
    }

    #[test]
    fn a_fuller_chord_is_answered_before_the_key_it_covers() {
        // egui matches a shortcut even with an extra modifier held, and the first command whose
        // chord matches takes the key. IDEA's macOS column is where that bites: Ctrl+G adds the
        // next occurrence and Ctrl+Cmd+G selects all of them, so the plain chord, matched first,
        // would eat the fuller one. Both shipped maps are read, because a person gets either. The
        // order is `Keymap::bound`'s to get right, and a tie there is settled by command
        // declaration order, which is why this checks the two chords rather than the sort.
        let bits = |m: Modifiers| m.shift as u8 + m.alt as u8 + m.ctrl as u8 + m.command as u8;
        for on_mac in [true, false] {
            for p in [&IDEA, &VERILUME] {
                let (map, _) = apply_on(&Keymap::default(), p, on_mac);
                let bound = map.bound();
                for (i, (a, ka)) in bound.iter().enumerate() {
                    for (b, kb) in bound.iter().skip(i + 1) {
                        if ka.logical_key == kb.logical_key
                            && ka.modifiers.matches_logically(kb.modifiers)
                        {
                            assert!(
                                bits(ka.modifiers) >= bits(kb.modifiers),
                                "{} answers the keys of {} in the {} map and is matched first",
                                a.id(),
                                b.id(),
                                p.name,
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_shortcut_switch_needs_takes_nothing_away() {
        // IDEA wants F2, Ctrl+Shift+F, Ctrl+Shift+R, Ctrl+Shift+U and Ctrl+Alt+T, and on macOS also
        // Ctrl+Shift+O and Ctrl+Shift+G. Every Verilume command that lived on one of those keys
        // moves to another rather than losing its key, because a switch that stranded a command in
        // the palette is a switch a person stops using the first time they reach for it and nothing
        // happens. The table has grown since these lists were first written, so the guard is the
        // count rather than the names: nothing may be left with no key, on either platform.
        assert_eq!(
            given_up(false),
            Vec::<String>::new(),
            "a Windows switch is keyless"
        );
        assert_eq!(
            given_up(true),
            Vec::<String>::new(),
            "a macOS switch is keyless"
        );
    }

    #[test]
    fn a_shipped_profile_binds_each_key_once_on_both_platforms() {
        // `bound` only knows the platform the test runs on, and the two columns of a line are
        // different keys. A clash that lives only in the other column still ships broken.
        for p in PROFILES {
            for on_mac in [false, true] {
                let mut seen: HashMap<&str, &str> = HashMap::new();
                for b in p.binds {
                    let text = if on_mac { b.mac } else { b.win };
                    if text.is_empty() {
                        continue;
                    }
                    if let Some(other) = seen.insert(text, b.cmd) {
                        panic!("{} binds {text} to both {other} and {}", p.name, b.cmd);
                    }
                }
            }
        }
    }
}
