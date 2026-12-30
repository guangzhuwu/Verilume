//! Native clipboard chords as keys. On macOS and Windows the window layer turns Cmd/Ctrl+C, X
//! and V into clipboard events before egui sees a key press, and when the system clipboard has
//! no text a paste leaves only the key's release. This keeps the one copy of that translation
//! shared by the side bar, the command shortcuts, the macro keys and the key capture.

use egui::{Context, Event, Key, Modifiers};

/// State that outlives one frame so a release which belongs to a paste already acted on cannot
/// act a second time.
#[derive(Default)]
pub(crate) struct ClipKeys {
    pending: Vec<Key>,
}

impl ClipKeys {
    /// Drops releases that belong to a clipboard press handled in an earlier frame, and forgets
    /// a pending release once the command key is no longer held.
    pub(crate) fn begin_frame(&mut self, ctx: &Context) {
        if self.pending.is_empty() {
            return;
        }
        let mut pending = std::mem::take(&mut self.pending);
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                let Event::Key {
                    key,
                    pressed: false,
                    ..
                } = event
                else {
                    return true;
                };
                let Some(at) = pending.iter().position(|k| k == key) else {
                    return true;
                };
                pending.remove(at);
                false
            });
        });
        let (mods, focused) = ctx.input(|i| (i.modifiers, i.focused));
        if focused && mods.command {
            self.pending = pending;
        }
    }

    /// Consumes the clipboard press event belonging to `key` when `accept` allows the modifiers
    /// held now. The press is remembered so its release cannot be read as a second press.
    pub(crate) fn take_press(
        &mut self,
        ctx: &Context,
        key: Key,
        accept: impl FnOnce(Modifiers) -> bool,
    ) -> bool {
        let Some(kind) = ClipKind::of(key) else {
            return false;
        };
        let hit = ctx.input_mut(|i| {
            if !accept(i.modifiers) {
                return false;
            }
            let Some(at) = i.events.iter().position(|e| kind.is_event(e)) else {
                return false;
            };
            i.events.remove(at);
            true
        });
        if hit {
            self.note_press(key);
        }
        hit
    }

    /// Whether a paste release stands in for a press whose clipboard was empty or held no text.
    /// A release already belonging to a handled press is swallowed instead.
    pub(crate) fn take_paste_release(
        &mut self,
        ctx: &Context,
        accept: impl Fn(Modifiers) -> bool,
    ) -> bool {
        if self.pending.contains(&Key::V) {
            let swallowed = ctx.input_mut(|i| {
                let Some(at) = i.events.iter().position(|e| {
                    matches!(
                        e,
                        Event::Key {
                            key: Key::V,
                            pressed: false,
                            ..
                        }
                    )
                }) else {
                    return false;
                };
                i.events.remove(at);
                true
            });
            if swallowed {
                self.pending.retain(|k| *k != Key::V);
            }
            return false;
        }
        ctx.input_mut(|i| {
            let Some(at) = i.events.iter().position(|e| {
                matches!(
                    e,
                    Event::Key {
                        key: Key::V,
                        pressed: false,
                        modifiers,
                        ..
                    } if accept(*modifiers)
                )
            }) else {
                return false;
            };
            i.events.remove(at);
            true
        })
    }

    /// Marks a press reached through an ordinary key event so its release is not taken for a
    /// paste with an empty clipboard.
    pub(crate) fn note_press(&mut self, key: Key) {
        if !self.pending.contains(&key) {
            self.pending.push(key);
        }
    }

    /// Tries a bound shortcut through the raw keyboard first, then through a native clipboard
    /// press, and for paste through a release when the system clipboard had no text.
    pub(crate) fn take_shortcut(
        &mut self,
        ctx: &Context,
        key: Key,
        modifiers: Modifiers,
        raw: impl FnOnce() -> bool,
    ) -> bool {
        if raw() {
            if matches!(key, Key::C | Key::X | Key::V) {
                self.note_press(key);
            }
            return true;
        }
        if self.take_press(ctx, key, |m| m.matches_logically(modifiers)) {
            return true;
        }
        key == Key::V && self.take_paste_release(ctx, |m| m.matches_logically(modifiers))
    }

    /// The key a clipboard event stands for, for the key capture: Copy is C, Cut is X and Paste
    /// is V. A paste release with no press is the empty-clipboard form of Cmd/Ctrl+V.
    pub(crate) fn captured(&mut self, ctx: &Context) -> Option<(Key, Modifiers)> {
        let hit = ctx.input(|i| {
            if let Some(hit) = i.events.iter().find_map(|e| match e {
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers, false)),
                _ => None,
            }) {
                return Some(hit);
            }
            if let Some(key) = i.events.iter().find_map(ClipKind::key_of_event) {
                return Some((key, i.modifiers, false));
            }
            i.events.iter().find_map(|e| match e {
                Event::Key {
                    key: Key::V,
                    pressed: false,
                    modifiers,
                    ..
                } if modifiers.command => Some((Key::V, *modifiers, true)),
                _ => None,
            })
        });
        let (key, modifiers, from_release) = hit?;
        ctx.input_mut(|i| i.events.clear());
        if !from_release && matches!(key, Key::C | Key::X | Key::V) {
            self.note_press(key);
        }
        Some((key, modifiers))
    }
}

enum ClipKind {
    Copy,
    Cut,
    Paste,
}

impl ClipKind {
    fn of(key: Key) -> Option<Self> {
        match key {
            Key::C => Some(Self::Copy),
            Key::X => Some(Self::Cut),
            Key::V => Some(Self::Paste),
            _ => None,
        }
    }

    fn key_of_event(event: &Event) -> Option<Key> {
        match event {
            Event::Copy => Some(Key::C),
            Event::Cut => Some(Key::X),
            Event::Paste(_) => Some(Key::V),
            _ => None,
        }
    }

    fn is_event(&self, event: &Event) -> bool {
        matches!(
            (self, event),
            (Self::Copy, Event::Copy) | (Self::Cut, Event::Cut) | (Self::Paste, Event::Paste(_))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers};

    fn cmd() -> Modifiers {
        Modifiers {
            command: true,
            mac_cmd: cfg!(target_os = "macos"),
            ..Modifiers::NONE
        }
    }

    fn release(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers,
        }
    }

    fn with(events: Vec<Event>, modifiers: Modifiers) -> Context {
        let ctx = Context::default();
        ctx.input_mut(|i| {
            i.focused = true;
            i.modifiers = modifiers;
            i.events = events;
        });
        ctx
    }

    #[test]
    fn a_clipboard_press_matches_its_key_and_is_consumed_once() {
        let ctx = with(vec![Event::Paste("board".into())], cmd());
        let mut clips = ClipKeys::default();
        assert!(clips.take_press(&ctx, Key::V, |m| m.command && !m.alt));
        assert!(!clips.take_press(&ctx, Key::V, |_| true));
        assert!(ctx.input(|i| i.events.is_empty()));
        let copy = with(vec![Event::Copy, Event::Cut], cmd());
        let mut clips = ClipKeys::default();
        assert!(!clips.take_press(&copy, Key::V, |_| true));
        assert!(clips.take_press(&copy, Key::C, |_| true));
        assert!(clips.take_press(&copy, Key::X, |_| true));
    }

    #[test]
    fn modifiers_tell_plain_and_modified_pastes_apart() {
        let alt = Modifiers { alt: true, ..cmd() };
        let ctx = with(vec![Event::Paste("board".into())], alt);
        let mut clips = ClipKeys::default();
        assert!(!clips.take_press(&ctx, Key::V, |m| m.command && !m.alt));
        assert!(clips.take_press(&ctx, Key::V, |m| m.command && m.alt));
    }

    #[test]
    fn an_empty_clipboard_paste_is_seen_on_release_only() {
        let ctx = with(vec![release(Key::V, cmd())], cmd());
        let mut clips = ClipKeys::default();
        assert!(!clips.take_paste_release(&ctx, |m| m.alt));
        assert!(clips.take_paste_release(&ctx, |m| m.command && !m.alt));
        assert!(ctx.input(|i| i.events.is_empty()));
    }

    #[test]
    fn a_handled_paste_swallows_its_release() {
        let ctx = with(vec![Event::Paste("board".into())], cmd());
        let mut clips = ClipKeys::default();
        assert!(clips.take_press(&ctx, Key::V, |_| true));
        ctx.input_mut(|i| i.events.push(release(Key::V, cmd())));
        assert!(!clips.take_paste_release(&ctx, |_| true));
        assert!(ctx.input(|i| i.events.is_empty()));
    }

    #[test]
    fn a_held_command_key_keeps_a_press_pending_until_its_release() {
        let press = with(vec![Event::Paste("board".into())], cmd());
        let mut clips = ClipKeys::default();
        assert!(clips.take_press(&press, Key::V, |_| true));

        let held = with(vec![], cmd());
        clips.begin_frame(&held);
        assert_eq!(clips.pending, vec![Key::V]);

        let up = with(vec![release(Key::V, cmd())], cmd());
        clips.begin_frame(&up);
        assert!(up.input(|i| i.events.is_empty()));
        assert!(clips.pending.is_empty());
    }

    #[test]
    fn a_release_from_the_previous_frame_is_swallowed_and_stale_state_clears() {
        let ctx = with(vec![], cmd());
        let mut clips = ClipKeys::default();
        clips.note_press(Key::V);
        ctx.input_mut(|i| i.events.push(release(Key::V, cmd())));
        clips.begin_frame(&ctx);
        assert!(ctx.input(|i| i.events.is_empty()));
        assert!(clips.pending.is_empty());

        clips.note_press(Key::V);
        ctx.input_mut(|i| i.modifiers = Modifiers::NONE);
        clips.begin_frame(&ctx);
        assert!(clips.pending.is_empty());
    }
}
