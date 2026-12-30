//! Keys the side bar answers while it holds the keyboard. The chords follow Finder where it has
//! one and IntelliJ IDEA's Project view where it has one (Rename Shift+F6, Move F6, Safe Delete
//! Cmd+Delete, New in This Directory Control+Option+N), with the familiar F2/Return, F5 and
//! Cmd+Shift+N fallbacks where they do not collide. The menus show the first chord of each act on
//! this platform; every other line is an accepted alternative.

use egui::{Context, Key, Modifiers};

use super::clip_keys::ClipKeys;
use super::commands::{key_from_string, key_text_on};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SideAct {
    Open,
    Cut,
    Copy,
    Paste,
    MoveHere,
    Duplicate,
    Trash,
    Rename,
    Move,
    NewFolder,
    NewFolderWith,
    GetInfo,
    SelectAll,
}

struct Line {
    act: SideAct,
    mac: &'static str,
    win: &'static str,
}

const fn line(act: SideAct, mac: &'static str, win: &'static str) -> Line {
    Line { act, mac, win }
}

/// The first line of an act is the chord the menus show; later lines are alternatives.
const LINES: &[Line] = &[
    line(SideAct::Open, "F4", "F4"),
    line(SideAct::Open, "ctrl+Down", "ctrl+Down"),
    line(SideAct::Cut, "ctrl+X", "ctrl+X"),
    line(SideAct::Copy, "ctrl+C", "ctrl+C"),
    line(SideAct::Paste, "ctrl+V", "ctrl+V"),
    line(SideAct::MoveHere, "ctrl+alt+V", "ctrl+alt+V"),
    line(SideAct::Duplicate, "ctrl+D", "ctrl+D"),
    line(SideAct::Duplicate, "F5", "F5"),
    // IDEA Safe Delete is Cmd+Delete / Ctrl+Delete; Finder uses Cmd+Backspace; Delete is common.
    line(SideAct::Trash, "ctrl+Delete", "ctrl+Delete"),
    line(SideAct::Trash, "ctrl+Backspace", "ctrl+Backspace"),
    line(SideAct::Trash, "Delete", "Delete"),
    // IDEA Rename is Shift+F6; F2 and Return are the editor/file-manager habits beside it.
    line(SideAct::Rename, "shift+F6", "shift+F6"),
    line(SideAct::Rename, "F2", "F2"),
    line(SideAct::Rename, "Enter", "Enter"),
    // IDEA Move is F6.
    line(SideAct::Move, "F6", "F6"),
    // Finder New Folder is Cmd+Shift+N; IDEA New in This Directory is Control+Option+N,
    // which is Ctrl+Alt+N where Ctrl is the platform's ordinary control key.
    line(SideAct::NewFolder, "ctrl+shift+N", "ctrl+shift+N"),
    line(SideAct::NewFolder, "rawctrl+alt+N", "ctrl+alt+N"),
    // Finder New Folder with Selection on macOS is Control+Command+N.
    line(SideAct::NewFolderWith, "ctrl+rawctrl+N", "none"),
    line(SideAct::GetInfo, "ctrl+I", "ctrl+I"),
    line(SideAct::SelectAll, "ctrl+A", "ctrl+A"),
];

fn chord_text(l: &Line, on_mac: bool) -> Option<&'static str> {
    let text = if on_mac { l.mac } else { l.win };
    (text != "none").then_some(text)
}

/// Whether the pressed modifiers are exactly what `want` asks for on `on_mac`. egui's own
/// logical match lets Shift and Alt ride along, which would let a plain Delete answer Cmd+Delete
/// and F6 answer Shift+F6; this keeps the two apart.
fn matches_mods(cur: Modifiers, want: Modifiers, on_mac: bool) -> bool {
    if cur.alt != want.alt || cur.shift != want.shift {
        return false;
    }
    if on_mac {
        cur.command == want.command && cur.ctrl == want.ctrl
    } else {
        // On Windows and Linux the Ctrl key sets both `ctrl` and `command`, so a chord naming
        // either the platform key or the physical Control key means the same thing here.
        let cur_ctrl = cur.ctrl || cur.command;
        let want_ctrl = want.command || want.ctrl;
        cur_ctrl == want_ctrl
    }
}

/// The side bar action whose chord was pressed this frame, consuming the key.
pub(crate) fn pressed(ctx: &Context, clips: &mut ClipKeys) -> Option<SideAct> {
    let on_mac = cfg!(target_os = "macos");
    for l in LINES {
        let Some(Some(k)) = chord_text(l, on_mac).and_then(key_from_string) else {
            continue;
        };
        if matches!(k.logical_key, Key::C | Key::X | Key::V)
            && clips.take_press(ctx, k.logical_key, |m| matches_mods(m, k.modifiers, on_mac))
        {
            return Some(l.act);
        }
        if ctx.input(|i| matches_mods(i.modifiers, k.modifiers, on_mac))
            && ctx.input_mut(|i| i.consume_key(k.modifiers, k.logical_key))
        {
            if matches!(k.logical_key, Key::C | Key::X | Key::V) {
                clips.note_press(k.logical_key);
            }
            return Some(l.act);
        }
    }
    for l in LINES {
        if !matches!(l.act, SideAct::Paste | SideAct::MoveHere) {
            continue;
        }
        let Some(Some(k)) = chord_text(l, on_mac).and_then(key_from_string) else {
            continue;
        };
        if clips.take_paste_release(ctx, |m| matches_mods(m, k.modifiers, on_mac)) {
            return Some(l.act);
        }
    }
    None
}

/// The shortcut a menu item shows for `act` on this platform.
pub(crate) fn hint(act: SideAct) -> Option<String> {
    hint_on(act, cfg!(target_os = "macos"))
}

fn hint_on(act: SideAct, on_mac: bool) -> Option<String> {
    LINES.iter().filter(|l| l.act == act).find_map(|l| {
        let text = chord_text(l, on_mac)?;
        match key_from_string(text) {
            Some(Some(k)) => Some(key_text_on(k, on_mac)),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Key;

    fn primary(alt: bool, shift: bool) -> Modifiers {
        if cfg!(target_os = "macos") {
            Modifiers {
                alt,
                ctrl: false,
                shift,
                mac_cmd: true,
                command: true,
            }
        } else {
            Modifiers {
                alt,
                ctrl: true,
                shift,
                mac_cmd: false,
                command: true,
            }
        }
    }

    fn raw_ctrl_alt() -> Modifiers {
        if cfg!(target_os = "macos") {
            Modifiers {
                alt: true,
                ctrl: true,
                shift: false,
                mac_cmd: false,
                command: false,
            }
        } else {
            Modifiers {
                alt: true,
                ctrl: true,
                shift: false,
                mac_cmd: false,
                command: true,
            }
        }
    }

    fn did(ctx: &Context) -> Option<SideAct> {
        let mut clips = ClipKeys::default();
        pressed(ctx, &mut clips)
    }

    fn press(key: Key, modifiers: Modifiers) -> Context {
        let ctx = Context::default();
        ctx.input_mut(|i| {
            i.modifiers = modifiers;
            for pressed in [true, false] {
                i.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                });
            }
        });
        ctx
    }

    #[test]
    fn every_side_bar_line_reads_back_on_both_platforms() {
        for l in LINES {
            for text in [l.mac, l.win] {
                if text == "none" {
                    continue;
                }
                let k = key_from_string(text)
                    .unwrap_or_else(|| panic!("{text} is unreadable"))
                    .unwrap_or_else(|| panic!("{text} unbinds"));
                assert_eq!(crate::app::commands::key_to_string(Some(k)), text);
            }
        }
    }

    #[test]
    fn no_chord_answers_two_actions_on_either_platform() {
        for on_mac in [false, true] {
            let mut seen = std::collections::HashMap::new();
            for l in LINES {
                let Some(Some(k)) = chord_text(l, on_mac).and_then(key_from_string) else {
                    continue;
                };
                let mut m = k.modifiers;
                if !on_mac {
                    // A chord naming raw Control and one naming the platform key are the same
                    // Ctrl key on Windows and Linux.
                    let both = m.ctrl || m.command;
                    m.ctrl = both;
                    m.command = both;
                }
                let id = (m, k.logical_key);
                if let Some(other) = seen.insert(id, l.act) {
                    assert_eq!(
                        other, l.act,
                        "{on_mac}: {:?} answers {other:?} and {:?}",
                        k, l.act
                    );
                }
            }
        }
    }

    #[test]
    fn the_menu_hints_show_the_idea_keys_first() {
        assert_eq!(hint_on(SideAct::Rename, true).as_deref(), Some("Shift+F6"));
        assert_eq!(hint_on(SideAct::Move, true).as_deref(), Some("F6"));
        assert_eq!(hint_on(SideAct::Trash, true).as_deref(), Some("Cmd+Delete"));
        assert_eq!(
            hint_on(SideAct::Trash, false).as_deref(),
            Some("Ctrl+Delete")
        );
        assert_eq!(
            hint_on(SideAct::NewFolder, false).as_deref(),
            Some("Ctrl+Shift+N")
        );
        assert_eq!(hint_on(SideAct::NewFolderWith, false), None);
        let all = [
            SideAct::Open,
            SideAct::Cut,
            SideAct::Copy,
            SideAct::Paste,
            SideAct::MoveHere,
            SideAct::Duplicate,
            SideAct::Trash,
            SideAct::Rename,
            SideAct::Move,
            SideAct::NewFolder,
            SideAct::NewFolderWith,
            SideAct::GetInfo,
            SideAct::SelectAll,
        ];
        for act in all {
            assert!(hint_on(act, true).is_some(), "{act:?} has no mac hint");
            if act != SideAct::NewFolderWith {
                assert!(hint_on(act, false).is_some(), "{act:?} has no win hint");
            }
        }
    }

    #[test]
    fn shift_is_told_apart_from_plain_f6_and_modifiers_on_mac() {
        let f6 = key_from_string("F6").flatten().unwrap();
        let shift_f6 = key_from_string("shift+F6").flatten().unwrap();
        let cmd_delete = key_from_string("ctrl+Delete").flatten().unwrap();
        let delete = key_from_string("Delete").flatten().unwrap();
        assert!(matches_mods(
            Modifiers {
                shift: true,
                ..Modifiers::NONE
            },
            shift_f6.modifiers,
            true
        ));
        assert!(!matches_mods(
            Modifiers {
                shift: true,
                ..Modifiers::NONE
            },
            f6.modifiers,
            true
        ));
        assert!(matches_mods(
            Modifiers {
                mac_cmd: true,
                command: true,
                ..Modifiers::NONE
            },
            cmd_delete.modifiers,
            true
        ));
        assert!(!matches_mods(
            Modifiers {
                mac_cmd: true,
                command: true,
                ..Modifiers::NONE
            },
            delete.modifiers,
            true
        ));
        // On Windows Ctrl sets both flags; a command chord still reads as that one Ctrl key.
        let ctrl_down = Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        };
        assert!(matches_mods(ctrl_down, cmd_delete.modifiers, false));
        assert!(!matches_mods(ctrl_down, delete.modifiers, false));
    }

    #[test]
    fn idea_and_finder_keys_reach_their_side_bar_action() {
        assert_eq!(did(&press(Key::F6, Modifiers::NONE)), Some(SideAct::Move));
        assert_eq!(
            did(&press(Key::F6, Modifiers::SHIFT)),
            Some(SideAct::Rename)
        );
        assert_eq!(did(&press(Key::F2, Modifiers::NONE)), Some(SideAct::Rename));
        assert_eq!(
            did(&press(Key::Enter, Modifiers::NONE)),
            Some(SideAct::Rename)
        );
        assert_eq!(
            did(&press(Key::F5, Modifiers::NONE)),
            Some(SideAct::Duplicate)
        );
        assert_eq!(
            did(&press(Key::Delete, Modifiers::NONE)),
            Some(SideAct::Trash)
        );
        assert_eq!(
            did(&press(Key::Delete, primary(false, false))),
            Some(SideAct::Trash)
        );
        assert_eq!(
            did(&press(Key::Backspace, primary(false, false))),
            Some(SideAct::Trash)
        );
        assert_eq!(did(&press(Key::F4, Modifiers::NONE)), Some(SideAct::Open));
        assert_eq!(
            did(&press(Key::N, primary(false, true))),
            Some(SideAct::NewFolder)
        );
        assert_eq!(
            did(&press(Key::N, raw_ctrl_alt())),
            Some(SideAct::NewFolder)
        );
    }

    fn clipboard(event: egui::Event, modifiers: Modifiers) -> Context {
        let ctx = Context::default();
        ctx.input_mut(|i| {
            i.modifiers = modifiers;
            i.events.push(event);
        });
        ctx
    }

    fn key_release(key: Key, modifiers: Modifiers) -> Context {
        let ctx = Context::default();
        ctx.input_mut(|i| {
            i.modifiers = modifiers;
            i.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            });
        });
        ctx
    }

    #[test]
    fn native_clipboard_chords_reach_cut_copy_paste_and_move_here() {
        let cmd = primary(false, false);
        let cmd_alt = primary(true, false);
        let cmd_shift = primary(false, true);
        assert_eq!(did(&clipboard(egui::Event::Cut, cmd)), Some(SideAct::Cut));
        assert_eq!(did(&clipboard(egui::Event::Copy, cmd)), Some(SideAct::Copy));
        assert_eq!(
            did(&clipboard(egui::Event::Paste("board".into()), cmd)),
            Some(SideAct::Paste)
        );
        assert_eq!(
            did(&clipboard(egui::Event::Paste("board".into()), cmd_alt)),
            Some(SideAct::MoveHere)
        );
        // A Copy event with Shift held is not the side bar's plain Copy chord.
        assert_eq!(did(&clipboard(egui::Event::Copy, cmd_shift)), None);
    }

    #[test]
    fn an_empty_clipboard_paste_still_reaches_paste_and_move_here() {
        assert_eq!(
            did(&key_release(Key::V, primary(false, false))),
            Some(SideAct::Paste)
        );
        assert_eq!(
            did(&key_release(Key::V, primary(true, false))),
            Some(SideAct::MoveHere)
        );
        assert_eq!(did(&key_release(Key::V, primary(false, true))), None);
    }

    #[test]
    fn a_native_paste_swallows_the_release_that_follows_it() {
        let ctx = clipboard(egui::Event::Paste("board".into()), primary(false, false));
        let mut clips = ClipKeys::default();
        assert_eq!(pressed(&ctx, &mut clips), Some(SideAct::Paste));
        ctx.input_mut(|i| {
            i.events.push(egui::Event::Key {
                key: Key::V,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: primary(false, false),
            });
        });
        assert_eq!(pressed(&ctx, &mut clips), None);
        assert!(ctx.input(|i| i.events.is_empty()));
    }
}
