// ! Keymaps that live as files, so a set of keys outlives the window it was set in: one JSON
// document ! per keymap in the keymaps folder, where a person can put a copy, take one to another
// machine, or ! write one from scratch. ! ! A file is a *diff*, not a whole table. It names a
// parent — Verilume's own keys or a borrowed map — ! and then only the lines it changes, so a
// command added later still arrives with its own key. Each ! line says what it wants per platform:
// a field left out inherits the parent's key, `"none"` takes the ! key away, and anything else is
// the chord, spelled exactly as the session file spells it. The lines ! then run through the same
// guards a built-in table does ([`super::keymaps::bind_wants`]), which is ! what makes an imported
// file no freer to break the editor than a shipped one. ! ! Nothing here is translated: a file's
// problems come back as data, and the window words them.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::commands::{key_from_string, key_to_string, Cmd, Keymap};
use super::keymaps::{bind_wants, profile, Bind, Report, Want, PROFILES};

/// One command's keys in a file. An empty field is a mistake rather than a meaning: "none" is what
/// takes a key away, and leaving a field out is what changes nothing there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The command, spelled as the session file and the reference page spell it.
    pub cmd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub win: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac: Option<String>,
}

/// A keymap file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Doc {
    /// What the dropdown calls this keymap. Not translated, because it is a name a person typed.
    pub name: String,
    /// The keys this file starts from: a built-in profile.
    #[serde(default = "default_parent")]
    pub parent: String,
    /// The lines it changes, in the order it wants them asked.
    #[serde(default)]
    pub keys: Vec<Entry>,
}

/// A file that names no parent starts from Verilume's own keys.
fn default_parent() -> String {
    super::keymaps::VERILUME.id.to_string()
}

/// Why a file cannot be used, as data, so the window can word it in any language.
#[derive(Debug, PartialEq)]
pub enum Problem {
    /// The document is not JSON, or not this shape. The text is serde_json's own, which names the
    /// place in the file and is clearer left as it is.
    Json(String),
    /// A file has to say what it is called.
    NoName,
    /// The parent is not one of the maps Verilume ships.
    UnknownParent(String),
    /// One command appears on two lines, which could only mean the last one.
    Twice(String),
    /// The command is not one Verilume has.
    UnknownCmd(String),
    /// The chord cannot be read, with the chord that failed.
    Unreadable(String, String),
    /// A file has to change at least one key, or it is the parent under another name.
    Empty,
}

/// Read a keymap from text, checking everything that can be checked before it is applied.
pub fn parse(text: &str) -> Result<Doc, Vec<Problem>> {
    let doc: Doc = match serde_json::from_str(text) {
        Ok(d) => d,
        Err(e) => return Err(vec![Problem::Json(e.to_string())]),
    };
    let mut bad = check(&doc);
    if doc.keys.is_empty() {
        bad.push(Problem::Empty);
    }
    if bad.is_empty() {
        Ok(doc)
    } else {
        Err(bad)
    }
}

/// Everything wrong with a file, without stopping at the first thing. A hand-written file usually
/// has one mistake, and a person should see it rather than find it on the third try.
pub fn check(doc: &Doc) -> Vec<Problem> {
    let mut out = Vec::new();
    if doc.name.trim().is_empty() {
        out.push(Problem::NoName);
    }
    if !PROFILES.iter().any(|p| p.id == doc.parent) {
        out.push(Problem::UnknownParent(doc.parent.clone()));
    }
    let mut seen: Vec<&str> = Vec::new();
    for e in &doc.keys {
        if seen.contains(&e.cmd.as_str()) {
            out.push(Problem::Twice(e.cmd.clone()));
            continue;
        }
        seen.push(e.cmd.as_str());
        if Cmd::from_id(&e.cmd).is_none() {
            out.push(Problem::UnknownCmd(e.cmd.clone()));
            continue;
        }
        for chord in [e.win.as_deref(), e.mac.as_deref()].into_iter().flatten() {
            if chord.is_empty() || key_from_string(chord).is_none() {
                out.push(Problem::Unreadable(e.cmd.clone(), chord.to_string()));
            }
        }
    }
    out
}

/// The file's lines with the parent's keys filled in, one per command the file mentions. Commands
/// it says nothing about keep the parent's line as it is, which is why a diff is enough.
pub fn merged(doc: &Doc) -> Vec<Want<'_>> {
    let parent = profile(&doc.parent);
    let mut out: Vec<Want> = parent.binds.iter().map(Bind::want).collect();
    for e in &doc.keys {
        let win = e.win.as_deref();
        let mac = e.mac.as_deref();
        match out.iter_mut().find(|w| w.cmd == e.cmd) {
            Some(w) => {
                w.win = win.or(w.win);
                w.mac = mac.or(w.mac);
            }
            None => out.push(Want {
                cmd: e.cmd.as_str(),
                win,
                mac,
            }),
        }
    }
    out
}

/// Apply a file to a keymap on one platform, with the same refusals a built-in profile gets.
pub fn apply_file(base: &Keymap, doc: &Doc, on_mac: bool) -> (Keymap, Report) {
    bind_wants(base, &merged(doc), on_mac)
}

impl Doc {
    /// A file that describes the keys a keymap answers right now, against Verilume's own. Only the
    /// platform it was written on can be read out of a live keymap, and the file says so by naming
    /// one column; the other inherits the parent when the file is used on that platform.
    pub fn current(name: &str, map: &Keymap, on_mac: bool) -> Doc {
        let mut keys = Vec::new();
        for cmd in Cmd::all() {
            let Some(asked) = map.changed.get(&cmd) else {
                continue;
            };
            let chord = match asked {
                Some(k) => key_to_string(Some(*k)),
                None => "none".to_string(),
            };
            keys.push(Entry {
                cmd: cmd.id().to_string(),
                win: (!on_mac).then(|| chord.clone()),
                mac: on_mac.then(|| chord.clone()),
            });
        }
        Doc {
            name: name.to_string(),
            parent: super::keymaps::VERILUME.id.to_string(),
            keys,
        }
    }

    /// The document as a person would keep it: two spaces, and the keys of each command on one
    /// line.
    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// The name a keymap file is kept under, from the name it calls itself: lowercase, with runs of
/// anything that cannot be in a file name made into one dash. Slugs, not paths, so a name read from
/// a file cannot point outside the folder it came from.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        return "keymap".to_string();
    }
    out = out.chars().take(48).collect();
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// The folder keymap files live in, beside the recovery and session folders.
pub fn dir() -> Option<PathBuf> {
    if let Some(d) = verilume::env_var("KEYMAP_DIR") {
        return Some(PathBuf::from(d));
    }
    Some(super::extras::state_file()?.parent()?.join("keymaps"))
}

/// A file found in that folder, with whatever it turned out to be. A broken file is listed rather
/// than hidden: the person put it there, and silence about it reads as the program losing their
/// work.
pub struct Found {
    pub path: PathBuf,
    pub doc: Result<Doc, Vec<Problem>>,
}

/// The keymaps on disk, by file name. A folder that is not there is no keymaps at all, not an
/// error.
pub fn list() -> Vec<Found> {
    let Some(dir) = dir() else { return Vec::new() };
    let Ok(read) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".json") {
            continue;
        }
        out.push(Found {
            doc: read_file(&path),
            path,
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The files as dropdown entries: where the file is, and the name it asked for. A file that cannot
/// be read still shows, under its own name on disk, because hiding it would leave a person
/// wondering where their file went; picking it says what is wrong.
pub fn labels() -> Vec<(String, String)> {
    list()
        .into_iter()
        .map(|f| {
            let name = f
                .doc
                .as_ref()
                .ok()
                .map(|d| d.name.clone())
                .or_else(|| {
                    f.path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(|s| format!("{s} ?"))
                })
                .unwrap_or_default();
            (f.path.display().to_string(), name)
        })
        .collect()
}

/// Read and check one file. Text that is not valid UTF-8 loses its odd characters rather than the
/// keymap, the same tolerance the state file uses.
pub fn read_file(path: &Path) -> Result<Doc, Vec<Problem>> {
    match std::fs::read(path) {
        Ok(bytes) => parse(&String::from_utf8_lossy(&bytes)),
        Err(e) => Err(vec![Problem::Json(e.to_string())]),
    }
}

/// Write a keymap into the folder, named for what it calls itself, and say where it went. An
/// existing file of that name is written again: the person asked for this keymap by name, and the
/// window says so.
pub fn write(doc: &Doc) -> Option<PathBuf> {
    let dir = dir()?;
    if std::fs::create_dir_all(&dir).is_err() {
        return None;
    }
    let path = dir.join(format!("{}.json", slug(&doc.name)));
    std::fs::write(&path, doc.text()).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::commands::key_from_string;

    fn bind(cmd: &str, win: &str, mac: &str) -> Entry {
        Entry {
            cmd: cmd.to_string(),
            win: (!win.is_empty()).then(|| win.to_string()),
            mac: (!mac.is_empty()).then(|| mac.to_string()),
        }
    }

    fn doc(parent: &str, keys: Vec<Entry>) -> Doc {
        Doc {
            name: "Mine".to_string(),
            parent: parent.to_string(),
            keys,
        }
    }

    /// The chord a keymap answers, spelled the way a file spells it.
    fn answers(map: &Keymap, cmd: &str) -> String {
        Cmd::from_id(cmd)
            .and_then(|c| map.get(c))
            .map(|k| key_to_string(Some(k)))
            .unwrap_or_else(|| "none".to_string())
    }

    #[test]
    fn a_file_binds_the_chords_it_names() {
        let d = doc("verilume", vec![bind("find", "ctrl+alt+F", "ctrl+alt+F")]);
        let (map, rep) = apply_file(&Keymap::default(), &d, false);
        assert_eq!(rep.mapped, 1, "{rep:?}");
        assert!(rep.rejected.is_empty(), "{:?}", rep.rejected);
        assert_eq!(answers(&map, "find"), "ctrl+alt+F");
    }

    #[test]
    fn a_line_about_one_platform_leaves_the_other_alone() {
        // The whole point of two columns: a Windows-only tweak cannot silently move the Mac key,
        // and a file written on one machine still says nothing about the other.
        let d = doc("idea", vec![bind("find", "ctrl+alt+F", "")]);
        let (win, _) = apply_file(&Keymap::default(), &d, false);
        let (mac, _) = apply_file(&Keymap::default(), &d, true);
        assert_eq!(answers(&win, "find"), "ctrl+alt+F");
        assert_eq!(answers(&mac, "find"), "ctrl+F", "the parent's Mac key");
    }

    #[test]
    fn a_file_can_take_a_key_away() {
        // "none" takes a key away, which is not the same act as giving one: a file that only
        // unbinds has mapped nothing, and the report a person reads counts the keys the editor
        // answers now.
        let d = doc(
            "verilume",
            vec![
                bind("duplicate_line", "none", ""),
                bind("find", "", "ctrl+D"),
            ],
        );
        let (map, rep) = apply_file(&Keymap::default(), &d, false);
        assert_eq!(rep.mapped, 0, "unbinding is not binding: {rep:?}");
        assert_eq!(answers(&map, "duplicate_line"), "none");
        // The second line says nothing about Windows, so the default key stands there.
        assert_eq!(answers(&map, "find"), "ctrl+F");
        let (mac, _) = apply_file(&Keymap::default(), &d, true);
        assert_eq!(answers(&mac, "duplicate_line"), "ctrl+shift+D");
        assert_eq!(answers(&mac, "find"), "ctrl+D");
    }

    #[test]
    fn a_file_sits_on_top_of_a_borrowed_map() {
        // Parent "idea" means the imported file is IDEA plus these lines, which is how a person
        // keeps two of their own changes without losing the forty-odd keys they came for.
        let d = doc("idea", vec![bind("find_in_files", "ctrl+shift+G", "")]);
        let (map, _) = apply_file(&Keymap::default(), &d, false);
        assert_eq!(answers(&map, "find_in_files"), "ctrl+shift+G");
        assert_eq!(answers(&map, "duplicate_line"), "ctrl+D", "IDEA's key");
    }

    #[test]
    fn a_file_cannot_ask_for_a_key_the_editor_needs() {
        // The same guards the shipped tables obey: Ctrl+Left moves a word in the text view before
        // any command is asked, so a file that binds it would look applied and never fire.
        let d = doc("verilume", vec![bind("find", "ctrl+Left", "ctrl+Left")]);
        let (map, rep) = apply_file(&Keymap::default(), &d, false);
        assert_eq!(rep.mapped, 0);
        assert_eq!(answers(&map, "find"), "ctrl+F", "the old key stands");
    }

    #[test]
    fn a_file_cannot_move_a_key_that_has_no_choice() {
        let d = doc("verilume", vec![bind("undo", "ctrl+Y", "ctrl+Y")]);
        let (_, rep) = apply_file(&Keymap::default(), &d, false);
        assert_eq!(rep.rejected[0].1, "fixed");
    }

    #[test]
    fn two_lines_wanting_one_key_leave_the_second_refused() {
        let d = doc(
            "verilume",
            vec![
                bind("find", "ctrl+alt+F", ""),
                bind("replace", "ctrl+alt+F", ""),
            ],
        );
        let (_, rep) = apply_file(&Keymap::default(), &d, false);
        assert_eq!(rep.mapped, 1);
        assert_eq!(rep.rejected, vec![("replace".to_string(), "taken")]);
    }

    #[test]
    fn a_file_naming_a_command_that_does_not_exist_is_refused() {
        let d = doc("verilume", vec![bind("refactor_rename", "ctrl+alt+T", "")]);
        assert_eq!(
            parse(&d.text()),
            Err(vec![Problem::UnknownCmd("refactor_rename".into())])
        );
    }

    #[test]
    fn a_file_naming_a_parent_that_does_not_exist_is_refused() {
        let d = doc("sublime", vec![bind("find", "ctrl+alt+F", "")]);
        assert_eq!(
            parse(&d.text()),
            Err(vec![Problem::UnknownParent("sublime".into())])
        );
    }

    #[test]
    fn a_file_that_names_one_command_twice_is_refused() {
        let d = doc(
            "verilume",
            vec![
                bind("find", "ctrl+alt+F", ""),
                bind("find", "ctrl+alt+G", ""),
            ],
        );
        assert_eq!(parse(&d.text()), Err(vec![Problem::Twice("find".into())]));
    }

    #[test]
    fn a_file_with_a_chord_that_cannot_be_read_is_refused() {
        let d = doc("verilume", vec![bind("find", "ctrl+FNORD", "ctrl+alt+F")]);
        assert_eq!(
            parse(&d.text()),
            Err(vec![Problem::Unreadable(
                "find".into(),
                "ctrl+FNORD".into()
            )])
        );
    }

    #[test]
    fn an_empty_chord_is_refused_rather_than_read_as_a_key_removal() {
        // "none" removes a key and leaving the field out changes nothing, so an empty string, which
        // would mean either, has to be an error the person sees.
        let d = Doc {
            name: "Mine".to_string(),
            parent: "verilume".to_string(),
            keys: vec![Entry {
                cmd: "find".to_string(),
                win: Some(String::new()),
                mac: None,
            }],
        };
        assert_eq!(
            check(&d),
            vec![Problem::Unreadable("find".into(), String::new())]
        );
    }

    #[test]
    fn a_file_that_changes_nothing_is_refused() {
        let d = doc("idea", vec![]);
        assert_eq!(parse(&d.text()), Err(vec![Problem::Empty]));
    }

    #[test]
    fn a_file_with_no_name_is_refused() {
        let mut d = doc("verilume", vec![bind("find", "ctrl+alt+F", "")]);
        d.name = "  ".to_string();
        assert_eq!(check(&d), vec![Problem::NoName]);
    }

    #[test]
    fn a_file_with_a_field_we_do_not_know_is_refused() {
        // A typo like "bindings" for "keys" would otherwise read as a keymap that changes nothing.
        let bad = r#"{"name":"Mine","parent":"verilume","bindings":[{"cmd":"find"}]}"#;
        let got = parse(bad).err();
        assert!(
            matches!(got, Some(ref p) if matches!(&p[0], Problem::Json(_))),
            "{got:?}"
        );
    }

    #[test]
    fn text_that_is_not_a_keymap_is_refused() {
        assert!(matches!(
            parse("not json at all").err(),
            Some(p) if matches!(p[0], Problem::Json(_))
        ));
    }

    #[test]
    fn a_file_round_trips_through_the_text_it_writes() {
        let d = doc(
            "idea",
            vec![
                bind("find", "ctrl+alt+F", "ctrl+alt+F"),
                bind("close_tab", "none", "none"),
            ],
        );
        assert_eq!(parse(&d.text()).unwrap(), d);
    }

    #[test]
    fn a_keymap_writes_out_as_a_file_that_answers_the_same_keys() {
        // Export has to be readable by the import, on the platform it was written on, and only
        // there: a live keymap knows the keys it answers, not what it would answer elsewhere.
        let map = super::super::keymaps::first_run();
        // Only the platform this runs on can be read out of a live keymap, so that is the one
        // column a file carries; the other inherits the parent when it is used elsewhere.
        let on_mac = cfg!(target_os = "macos");
        {
            let d = Doc::current("My work", &map, on_mac);
            assert_eq!(d.parent, "verilume");
            assert!(!d.keys.is_empty());
            let parsed = parse(&d.text()).expect("an exported file reads back");
            let (again, rep) = apply_file(&Keymap::default(), &parsed, on_mac);
            assert!(rep.rejected.is_empty(), "{:?}", rep.rejected);
            let want = map.bound().into_iter().filter(|(c, _)| !c.fixed_key());
            for (cmd, k) in want {
                assert_eq!(
                    answers(&again, &cmd.id()),
                    key_to_string(Some(k)),
                    "{} moved on export and import",
                    cmd.label()
                );
            }
        }
    }

    #[test]
    fn a_file_names_only_the_keys_that_differ_from_the_default() {
        // The diff stays a diff: an untouched keymap exports nothing, and one borrowed key exports
        // one line.
        assert!(Doc::current("Empty", &Keymap::default(), false)
            .keys
            .is_empty());
        let mut map = Keymap::default();
        map.changed
            .insert(Cmd::Find, key_from_string("ctrl+alt+F").unwrap());
        let d = Doc::current("One", &map, false);
        assert_eq!(d.keys.len(), 1);
        assert_eq!(d.keys[0].cmd, "find");
        assert_eq!(d.keys[0].win.as_deref(), Some("ctrl+alt+F"));
        assert_eq!(d.keys[0].mac, None);
    }

    #[test]
    fn a_name_becomes_a_file_name_that_cannot_escape_its_folder() {
        assert_eq!(slug("IntelliJ IDEA"), "intellij-idea");
        assert_eq!(slug("  My / Work  "), "my-work");
        assert_eq!(slug("../../evil"), "evil");
        assert_eq!(
            slug("超大文件"),
            "超大文件",
            "a name in any script is a file name"
        );
        assert_eq!(slug("😀"), "keymap");
        assert_eq!(slug(&"x".repeat(90)).len(), 48);
    }

    #[test]
    fn a_keymap_folder_that_is_not_there_lists_nothing() {
        // A person who never imported a keymap has no folder, which is not a failure to report.
        std::env::set_var(
            "VERILUME_KEYMAP_DIR",
            "/definitely/not/here/verilume-keymaps",
        );
        assert!(list().is_empty());
        std::env::remove_var("VERILUME_KEYMAP_DIR");
    }
}
