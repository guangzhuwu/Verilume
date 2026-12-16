# Vendored crates

## winit 0.30.13 (`vendor/winit`)

The published [winit 0.30.13](https://crates.io/crates/winit/0.30.13) (upstream commit
`e9809ef`, see `winit/.cargo_vcs_info.json`) with two macOS fixes, used through
`[patch.crates-io]` in the root `Cargo.toml`. Licence: Apache-2.0 (`winit/LICENSE`).

### Why

**Punctuation from a Chinese or Japanese input method.** On macOS, input methods such as Sogou and
WeChat insert some text without composing it first: in Chinese mode the `.` key inserts `。`,
Shift+1 inserts `！`, and so on
([#37](https://github.com/Erkinbek/bigtext/issues/37)). winit 0.30.13 accepts text from the input
method (`insertText:`) only while there is marked text, so it dropped `。` and passed the key
itself on: BigText got `.`. This is winit's
[#3925](https://github.com/rust-windowing/winit/issues/3925). Its fix
([#4651](https://github.com/rust-windowing/winit/pull/4651)) is only in winit 0.31; the backport
to 0.30 ([#4650](https://github.com/rust-windowing/winit/pull/4650)) is not merged, and egui
0.36 to 0.38 use winit 0.30.

**The files the system asks the application to open.** A double-click in Finder, "Open With" and a
drag onto the Dock icon are an Apple Event that AppKit delivers to the application's delegate as
`application:openURLs:`. winit 0.30.13 has no such method and no event for it, so the files reach
nothing and the system reports that BigText "cannot open files of this type". Its documentation
says an application needing such events should install its own delegate, which does not work here:
`EventLoop::new` names `WinitApplicationDelegate` as the delegate unconditionally
(`platform_impl/macos/event_loop.rs`), and `ApplicationDelegate::get` panics when the delegate is
not the one winit registered. Nor can the event be taken from `NSAppleEventManager` — registering
a handler for `core`/`odoc` there never fires, because AppKit answers it itself through the
delegate. The only place left is winit's own delegate, so the hook lives there.

### What differs from the published crate

`winit/src/platform_impl/macos/view.rs` (the input method fix), three files for the opened
documents, and two feature lines of `winit/Cargo.toml`; every change in `view.rs` is marked
`BigText (#37)`.

1. From winit PR #4650: `setMarkedText:` sets `pending_commit`, and `insertText:` commits when it
   is set, even if the input method cleared its marked text first.
   `validAttributesForMarkedText` returns the underline and clause-segment attributes, because
   some input methods (LogInput) do not compose when the list is empty. That needs the
   `NSAttributedString` feature of `objc2-app-kit`, one of the two lines added to `Cargo.toml`.
2. Ours: inside `keyDown:`, text from `insertText:` that ends no composition is committed when it
   differs from the key's own characters (`。` for `.`), or when the state is already
   `Committed` (an earlier commit by the same key, or a candidate clicked with the mouse just
   before it; with change 1 alone, that text was lost). `keyDown:` then sends no key event for
   that key, as for every commit. Text equal to the
   key's characters (plain typing, a Russian layout) stays a key event, as before; winit's
   maintainers rejected fixes that turned all typing into commits. If the input method was
   still marked disabled, `Ime::Enabled` is sent first.
3. Ours, for the opened documents: `application:openURLs:` is added to `WinitApplicationDelegate`
   (`platform_impl/macos/app_state.rs`), which reads paths out of the URLs and hands them to the
   handler of a process-wide slot; `platform::macos::set_open_documents_handler` fills that slot,
   re-exported through `platform_impl/macos/mod.rs`. That needs the `NSURL` feature of
   `objc2-foundation`, the other line. The handler is a plain `fn(Vec<PathBuf>)` rather than an
   `Event::Opened` on purpose: documents are the application's business, not the windowing layer's,
   and eframe owns the winit event loop, so an event would arrive nowhere an application could read
   it.

Windows and Linux code is unchanged.

### When to drop it

When eframe moves to a winit with the fix (0.31 or a 0.30.x release with #4650): remove
`vendor/winit` and the `[patch.crates-io]` section, run `cargo update -p winit`, and check that
Sogou or WeChat punctuation still works on macOS (#37). Until then, a winit update in
`Cargo.lock` needs this copy updated by hand: copy the new release here and make the same
changes.

The opened documents can go the same way, or as soon as winit has its own way of reporting them;
then `src/open_docs.rs` reads that instead of `set_open_documents_handler`. Dropping only this
part keeps the `view.rs` fix and needs the `NSURL` feature line removed as well.

`[patch]` applies to this repository's builds (the release files, Scoop, Homebrew). A
`cargo install bigtext` from crates.io builds with the published winit and does not get them.
