# Verilume features

Everything Verilume does, in detail. The [README](README.md) has the overview, the downloads and a
comparison with other editors; [USAGE.md](USAGE.md) has the command line, `verilume-cli` and the
keyboard shortcuts.

A duration or a throughput quoted below is one observation from the version that
wrote it. The numbers a machine re-judges on every recorded run are the keys in
[BENCHMARKS.md](BENCHMARKS.md#what-the-committed-gate-holds-0270-macos-arm64) and `bench/gate/`.

- **Open anything**: File → Open, drag & drop, command line (`verilume file.txt`), Windows
  "Open with" (registered by the installer), multiple tabs. A closed tab's file stays on a
  stack, and **File → Reopen closed tab** (Alt+Shift+T) takes the tabs back newest-first;
  paths deleted or open again are stepped over.
- **Never reads the whole file**: the visible text comes from a small cache of memory-mapped
  views on Windows and of 64 KB blocks read on demand on Linux and macOS (there another
  program may truncate an open file, which would crash a process reading it through a
  mapping); background work streams with positional reads. On Windows, network, removable and
  optical drives (or an mmap failure) fall back to buffered chunked reads served from a cache by
  a loader thread, so a slow drive can never stall the UI; on Linux and macOS so do network
  mounts (NFS, SMB, sshfs and other FUSE mounts, WSL2's Windows drives), known by their file
  system type.
- **Sparse, incremental line index**: one `u64` per 64 KB, built in the background from the top.
  Go to line and the scrollbar work immediately (estimated positions, shown with `~`, refined
  when the index catches up).
- **Line counts kept between runs**: the count of newlines per 64 KB of a file of 8 MB or more is
  remembered after it has been taken once, so opening that file again answers its line numbers,
  Go to Line and the status bar total before a byte of it is counted (the reopen EmEditor is
  quoted for). A saved count is trusted only while the file still holds the bytes it was taken of
  and is read by the same rule for lines; anything else is counted again as though new. The
  folder holds counts and a fingerprint, never text, and keeps a hundred files at most.
- **Compressed files** (`.gz`, `.zst`, `.xz`, `.bz2`, also multi-member/multi-frame as log
  rotators write them): unpacked once, streaming, into a temporary copy that opens as soon as
  its first megabyte is there; the rest appears as it is unpacked (progress and Cancel in the
  status bar, which keeps what is unpacked). The copy is read-only; Save becomes Save As. It
  is deleted when the tab closes, and the session remembers the compressed file.
  Before unpacking (and before a save) Verilume compares the size with the free space and asks
  first when it would not fit; **Help → Unpacked copies folder…** puts the copies on another drive.
- **Archives** (`.zip`, `.tar`, `.tar.gz` / `.tgz`, `.tar.zst`, `.tar.xz`, `.tar.bz2`): a picker
  lists the files with their sizes and dates (filter, arrows, Enter), and the one picked opens
  as `bundle.zip › app.log`; a compressed file inside (`app.log.gz`) is unpacked too. An archive
  with one file opens straight away, and the session remembers which file was open.
- **Compressed output**: Save lines…, Export lines…, Save selection as…, the table and diff
  exports write `.gz`, `.zst`, `.xz` or `.bz2` when the name ends so (streaming, with progress
  and Cancel); Split file… can compress its parts; on the command line `-o out.gz` and
  `split --gz`.
- **Encodings**: BOM, UTF-8, UTF-16 LE/BE (with or without BOM), heuristic Windows-1251 /
  Windows-1252 / ISO-8859-1; File → Reopen with encoding. Invalid bytes show as U+FFFD, control
  characters and NUL as dim placeholders. **File → Save with encoding** writes a copy in
  UTF-8 (with or without BOM), UTF-16 LE/BE, Windows-1251/1252 or ISO-8859-1, streaming
  (with the line-ending conversion if one is chosen); characters the target cannot represent
  become `?` and are counted in the message. Binary-looking files open as text with a one-click
  **hex view**; **File → Open in another way → Open in hex view…** (or `verilume --hex FILE`)
  opens a file straight in it. The hex view selects bytes (Shift+arrows, Shift+click, drag, Ctrl+A)
  and copies them as hex pairs with Ctrl+C (up to 1 MB), or the caret's offset from the right-click
  menu. **It edits them
  too**: type two hex digits over a byte, which arrive together — the first one waits on the row as
  `F?` until its pair comes, so a byte is never left half written. Click the letters column instead
  and the keys mean the character itself, one byte at a time. A paste writes a run of bytes, read
  back from hex pairs (or from the characters, in the letters column) and cut short at the end of
  the file with a word about what did not fit. Each byte is one undo step and `Ctrl+Z` gives it
  back. `+` and `-` step the byte under the caret up and down, wrapped the way a byte wraps, and the
  caret stays on it so a held key walks the value rather than the file. The right-click menu adds
  **Add one to the byte**, **Take one off the byte** and **Fill the selection with** the caret's byte
  — the run of padding and the block to clear — held to the same 1 MB a copy is held to, and counted
  in the notice it leaves. Only the bytes change, never the length, so a file of any size keeps its
  place around the byte being written. A comparison window, a read-only file and a file still loading
  all refuse the keys and say which of the three it is.
- **Line endings**: LF / CRLF / CR / Mixed detection in the status bar, optional conversion on
  save. In a file of LF line breaks a lone CR (a progress bar's "back to the start of the
  line") is not a line break, as in `wc -l` and `less`, and conversions keep it; **Lone CR
  characters become line breaks too** (shown for a Mixed file) makes the conversion to LF or
  CRLF turn them into line breaks as well, when saved in the same encoding.
- **Status bar you can click**: Ln/Col goes to a line, the offset to a byte offset, the encoding
  reopens in another one, the line ending picks the one to save with, READ-ONLY turns it off (a file
  the system itself marks read-only is still left alone when writing, until the mark is cleared);
  hovering READ-ONLY says which boundary holds the tab read-only — a Parquet or Arrow row copy, an
  unpacked or downloaded temporary copy, a remote file, a read-only file on disk, a merged log or a
  copy still being unpacked — and a copy boundary says nothing is written back to its source; a copy
  still being unpacked or a merged log keeps the field a fact rather than a switch;
  right-click the bar (or …) to choose its fields, kept with the settings.
- **Huge lines**: a single 2 GB line, minified JSON, base64 — lines longer than 64 KB are
  soft-broken (`↪` in the gutter) so every row computation is bounded; horizontal
  virtualization renders only the visible slice.
- **Search** (Ctrl+F): plain text or regex (linear-time `regex-automata`), case sensitive,
  whole word, multiline (dot matches newline), search in the selected block — with that toggle on,
  Find next / previous, Find All, Replace All and the match counter all work inside the block that
  was selected, which is what UltraEdit's *Find in selection* and EmEditor's block-limited search do.
  **Every tab** asks the panel's Replace All of every tab that takes edits — read-only tabs, tabs
  still loading and tabs mid-save are passed over, each changed tab keeps its own undo step, and the
  closing notice counts matches and tabs separately, the way UltraEdit's *Replace in all open
  documents* and EmEditor's replace across all views do.
  Streams over the mmap on a
  worker with a live counter and cancel; F3 / Shift+F3 work before any full search finishes;
  "Find All" results in a virtualized list (capped at 1,000,000 with a "more exist" note), with
  **Top values…** (the different matched texts or a capture group counted, most frequent first,
  like `grep -o | sort | uniq -c`), **Matches ▾** (only the matched texts or a group, one per
  line) and **Matching lines ▾**, each with Save to a file…, Copy and Open in a new tab (an
  editable document of any size, like `grep -o … > new file`);
  matches highlighted in the viewport only. Non-UTF-8 files are searched by transcoding the
  pattern (literal) or decoding windows (regex) with exact byte mapping. Matches spanning
  chunk or piece boundaries are found.
- **Filter view** (Ctrl+Shift+F, or **Filter** in the search bar): only the lines with a match
  — or, with **!**, the lines without one — in a virtualized list under the text, like `grep`
  over the whole file. **±N** in its header adds N dimmed lines before and after each match
  (`grep -C`), and **Whole entry** keeps a log entry together: the stack trace under an ERROR
  line, or the entry's first line above a match inside a trace. The **Narrow** row adds
  conditions on top (`timeout`, then without `healthcheck`), shown as chips that can be removed;
  narrowing a finished filter reads only its lines. Click a line to jump to it.
  **Save lines…** streams every kept line to a new file (no limit); **Copy lines** puts them on
  the clipboard (up to 100 MB). Find All results offer both in their **Matching lines ▾** menu.
  **Delete these** / **Keep only these** change the document itself (drop every DEBUG line,
  keep only the errors): one undo step up to 50,000 runs of lines, beyond that rewritten on disk
  like Replace All, with an optional `.bak`.
- **Highlights** (View → Marks → Highlights…, or **Mark** in the search bar): patterns painted in their
  own colours in every document — `ERROR` in red, a request id in blue — kept across sessions.
  Selecting a word (double click) also highlights its other occurrences on screen.
- **Scrollbar marks**: Find All matches, filter lines, bookmarks and the differences from
  File → Comparison → Compare with… are marked on the vertical scrollbar, so you see where they cluster in a 50 GB
  file at a glance. The search and filter lanes count what falls in each pixel and are shaded by
  it: a pixel that holds a thousand matches is painted stronger than one that holds a single
  match, on the scale of how many times rather than of what they add up to, so a search that hits
  everywhere still shows where it hits *most*. The marks are painted over the thumb and the span is
  drawn back as an outline over them, so the part of the file you are looking at stays visible in a
  bar whose every pixel the search has lit; a file that fits the window has no span of its own to
  show and gets no line.
  A press within 6 pixels of a mark goes to that mark rather than to the pixels it was made on, and
  a pointer that comes to rest there says what the row holds: how many of each kind fell on it and
  the line the first of them sits on. A press on the thumb still just drags the thumb, however many
  marks are under it.
  Once the file's times have been read — Search → Find time gaps… does it, and nothing else has to
  stay open — the two kinds of *time* join the same bar, because "nothing happened here for four
  minutes" is as much news as a match: the silence is a cold seam across the pixel its line stalled
  on, and a storm, which is ten timestamped lines within a second of one another, is a translucent
  band over every pixel its events cover. Neither takes a press away from a mark of the other kinds
  on the same row, since a seam between two lines is not what a person means when they aim at the
  bar: a press over a stalled stretch that also holds a match goes to the match. The read-out of a
  hover says what the row measured — how long the silence ran, how many events the storm counted —
  and the marks are the file's own, so they stay on the bar after the list is closed.
- **Logs in step**: **Search → Go to this time in all tabs** (Ctrl+Alt+T) moves every other open
  log to the caret line's time (marked ◆; UTC offsets are converted when both logs give them), and
  **View → Window → Link scrolling with ▸** shows two logs side by side, the second following the first
  by time (with a skew in the status bar), line number or position in the file.
- **Go to time** (Ctrl+Shift+T): type `14:32:05` or `2024-05-01 14:32:05` to jump to the first
  log line at or after that time. A binary search over byte offsets reads only a few hundred
  KB, so it is instant even before indexing finishes. Recognises ISO 8601, `DD.MM.YYYY`,
  `MM/DD/YYYY`, Apache `[01/May/2024:14:32:05`, syslog `May  1 14:32:05` and bare times, with
  milliseconds. When a selection spans timestamped lines, the status bar shows the time
  between its first and last line (**Δt**).
- **Find window or compact bar**: the search is a window like EmEditor's, with the fields one
  under another, named checkboxes and a column of buttons (Ctrl+F: find, Ctrl+H: with the
  replace field), in a window of its own that can go past Verilume's edges; **View → Compact
  find bar** shows it as one row over the text instead.
- **Search history**: the ▾ button next to the find field, or Up/Down inside it, brings back
  recent patterns (kept across sessions).
- **Ctrl+F** puts selected text (one line, up to 256 bytes) into the find field and selects
  what the field holds, so typing a new pattern replaces the old one. **Esc** in the find or
  replace field closes the find bar and keeps the selection; in the text, an Esc with no
  selection or extra cursors to drop closes it.
- **Match counter**: next to the find field, "3 of 1,204" — how many matches the whole file has
  and which one Find next / previous selected ("? of 1,204" when the selection is not one of
  them). Find next starts the count on a worker (about as fast as Find All, cancelled by a new
  pattern or an edit); typing starts nothing. A checkpoint every 4,096 matches (and every 4 MB)
  lets a match be numbered by searching at most that much. Complete Find All results give the
  numbers with no count. With the selected-block toggle on, the total is the matches of that block and
  the tooltip says so; the block is the one that was selected, not the match the last step left, so
  counting and stepping agree. Files read over SSH or the web are not counted.
- **Replace** (Ctrl+H): replace current / replace all with `$1`, `${name}`, `\n`, `\t`, and the case
  markers `\u` and `\l` for the next character written, `\U` and `\L` up to `\E` for the rest —
  `$2 \u$1` swaps two names and raises the initial of each, and `\U$1\E` uppercases a group and
  leaves what you typed after it alone. A reference runs to the longest run of letters, digits and
  underscores, so `${1}a` is the group `1` with an `a` beside it where `$1a` names a group `1a`.
  The same markers work in Replace in files, Replace in this column and `verilume-cli replace -E`.
  Only a regex search reads them: asked of a plain-text search they are the text that was typed,
  so a replacement of `C:\Users` writes the folder rather than the case of what follows it.
  **Keep case** beside the replacement box asks instead that each writing wear the case of the
  text it answered, so a sweep that ignores case over `THE`, `The` and `the` gives `THEIR`, `Their`
  and `their` rather than three of one shape. The shape is read from the match — every letter up,
  every letter down, or the first up and the rest down — and a match with no letters, or whose
  letters do not agree, is written as the replacement was typed. A case marker outranks the shape
  for the characters it spoke of, so both can be asked of one replacement. The same option sits in
  Replace in files and the pair list window, and is `verilume-cli replace -k`.
  Up to 50,000 matches are applied as one undoable piece-table edit; beyond that the result is
  streamed to a temp file and swapped in atomically (optional `.bak`), with bounded memory and
  progress/cancel. Preview of the first 200 replacements.
- **Replace from a pair list** (the window at **Search → Replace with a list of pairs…**, and
  `verilume-cli replace --pairs LIST FILE` for a file, `--pairs LIST -r DIR --in-place` for a
  folder): a line per pair — find and write apart by a tab or by `=>`, `#` for a
  note, an empty line skipped — with all of the lines searched in one pass, so the file is written
  once for the whole list instead of once per pair. Two lines reaching the same place are settled by
  the order of the list, and a match no line can write keeps the bytes the file has. The list is
  read in its own encoding; `-E`, `-w` and `-i` ask of every line at once, and with `-E` each line's
  writing names its own groups.
- **Editing**: piece table over the mmap + add buffer; insert/delete, cut/copy/paste (copies
  above 100 MB ask first and run on a worker), undo/redo, also past a save (up to 256 MB of
  deleted text), multi-line selection, duplicate line (zero-copy), delete line, auto-indent,
  large-file-safe Select All.
- **Copy as Markdown / HTML** (Edit → Copy as): the selection as a fenced code block with its
  language and a `file:line` caption, or as HTML in the theme's syntax colours (with the plain
  text beside it) for mail, wikis and documents.
- **Paste from history** (Edit, Ctrl+Shift+V): the last 30 texts copied in Verilume (up to 1 MB
  each), to paste again with ↑ ↓ and Enter; kept across restarts only when you tick it.
- **Registers** (Edit → Registers…, Ctrl+Alt+V): eight numbered slots a selection is put in and
  taken out of again, which is how one field travels from a file to another while the copy ring
  forgets it. **Copy** keeps the file as it was, **Append** adds a second selection to what the slot
  holds, **Cut** keeps the text and takes it out, **Swap** gives the slot the selection and writes
  the slot's former text over it as one undoable edit, and **Paste** puts it back at the caret;
  ↑ ↓ choose the slot, Enter pastes. Kept across restarts only when you tick it.
- **Show in folder**, **Open terminal here** and **Open with the default app** (**File → File in
  the system** and a tab's right-click menu; for an unpacked copy, the compressed file it came
  from); the notice
  after a save or an export has a Show in folder link, and an exported `.xlsx` opens in the
  spreadsheet app.
- **One window**: opening a file while Verilume runs (`verilume app.log:120`, Explorer's Open
  with, a grep result) opens it as a tab of the running window, at its line, and brings that
  window to
  the front; `--new-window` starts another one. (On macOS only terminal launches are handed
  over.)
- **The window's place is kept**: Verilume opens where it was closed, at the same size and
  maximized if it was. A place on no screen any more (a monitor unplugged) gives the usual place;
  on Wayland only the size and the maximized state come back, and a `--new-window` window keeps
  the size but is placed by the system.
- **Recovery journal**: a couple of seconds after a pause in editing, the edits of a modified
  document (its piece list and the bytes typed — a few KB for a thousand edits to a 50 GB file)
  are written next to the settings; after a crash or a power cut the next start offers
  Restore / Save text as… / Discard, once the file on disk is checked to be unchanged
  (File → Save options → Keep a recovery journal of unsaved edits; the journal holds typed text in plain form).
- **Crash-safe save**: stream to a temp file in the same folder → fsync → atomic replace
  (`ReplaceFileW` on Windows, keeps attributes/ACLs). Any failure leaves the original intact,
  and a file reached through a symbolic link is written where the link leads, so the link stays a
  link;
  "file in use" / permission errors produce clear messages. Save As, optional `.bak` backup
  (File → Save options → Keep backup), unsaved-changes prompts. Closing the window during a save waits for a
  clean cancel or for the atomic swap to finish.
- **Status bar**: line and column of the caret, byte offset, the number of lines (exact once
  indexing has finished, `~` before), and for a selection its lines, characters (up to 4 MB)
  and bytes, the time it spans in a log (Δt) and the width of a block selection.
- **Screen readers**: menus, dialogs, the search bar and lists go to screen readers through
  AccessKit; the text view is a multi-line text field with the rows on screen, the caret, the
  selection and "Ln N, Col M", and finished work (file opened, saved, matches found) is announced.
- **Themes**: View → Appearance → Theme offers **Same as the system** (the default until a theme is chosen:
  dark or light as Windows, macOS or the Linux desktop is set, also when that changes on Windows
  and macOS; light when the system does not say), Dark, Light, High contrast dark and High
  contrast light, and
  **Colour-blind-safe colours** (the Okabe-Ito palette) for everything Verilume paints itself:
  syntax and log levels, highlights, merged logs, scrollbar marks, search hits, the histogram and
  the status bar. **View → Appearance → Interface scale** (100–200 %) enlarges menus and dialogs, leaving the
  text at its own size.
- **Menus**: File, Edit, Search, View, AI and Help hang from the menu bar, and one taller than the
  room the window leaves under the bar scrolls within that room instead of sliding up over the bar
  and losing its bottom rows, so the whole of a long menu is reachable in a short window. A group
  inside a menu and a right-click menu scroll on their own, so a long recent-files or patterns list
  stays reachable while the menu that holds it keeps its place; Tab moves through the rows and the
  one in focus is scrolled into view.
- **Full screen and zen mode**: F11 for full screen; View → Window → Zen mode (Ctrl+Shift+F11) hides the
  menu, tab, level and status bars (the menu comes back at the top edge, Esc leaves); View → Line
  numbers turns the gutter off in the text and table views; View → Column ruler shows a scale of
  columns above the text (a tick per column, numbers every 10, counted from 0) with the caret's
  column marked, scrolling with the text and following tabs, wide characters and wrapped rows.
- **Toolbar** (View → Toolbars → Toolbar, off by default): icon buttons under the menu for new, open, save,
  cut, copy, paste, undo, redo, find (previous, next, replace, go to line), find in files, filter,
  word wrap, font, line numbers, column ruler, spaces and tabs, line breaks, table, hex and split
  views, read-only, follow and the command palette. Toggles show pressed while on, Save is grey
  until there is an edit, and the buttons that do not fit the window go into a » menu. Edit →
  Cut, Copy and Paste are in the menu too.
- **CSV toolbar** (under the tab bar: always over a table, over text with View → Toolbars → CSV toolbar):
  Text, then Comma, Semicolon, Tab, Pipe and Custom (your own character, chosen with ▾) split
  the document into columns as a table without changing the file; Columns ▾ has the selected
  column's commands (sort, statistics, chart, filters, group, pivot, compare, rename, move,
  export, delete) with Show all hidden and Clear selection; buttons for checking rows, sorting
  by the selected column, removing and counting duplicate lines, joining tables, exporting the
  selected columns or the table as JSON / Markdown / Excel, line numbers, the column ruler, and
  the Header menu.
- **Other**: line numbers, zoom (Ctrl+wheel), word wrap (off by default; View → Wrap at the window
  width or a column, View → Ruler at column), light/dark theme,
  read-only toggle (auto for read-only files), external change detection with Reload (the bytes are
  witnessed, not just the size and date, so an edit that kept both is still noticed), and a
  **File → Properties…** (Ctrl+I): size, backing, encoding, origin, and from one background pass
  the exact line count, line breaks by kind, the longest line, NUL and non-UTF-8 bytes (with Go
  to), the first and last time, and on request the SHA-256 (`verilume-cli stats` prints them too).
  **follow (tail) mode** for growing logs that resumes indexing where it stopped. Like
  `tail -F` it survives log rotation: when the file is truncated (copytruncate) or renamed away
  and created again, it goes on in the new file, with a button to open the rotated one
  (`app.log.1`); the status bar shows FOLLOW ×n.
- **Alerts on new lines** (View → Follow file → Alerts on new lines…): patterns for a followed tab — text or
  regex, with case and whole-word options, and a menu of recent ones. Each complete line added
  from then on that matches one is listed (a click goes to it), counted on the tab (🔔3 while you
  are elsewhere) and in the status bar, and announced with a **system notification** (Windows'
  notification area — a click brings Verilume to that line; Linux `notify-send` or the
  notification service; macOS Notification Center) and a **sound**, at most one every ten
  seconds with the lines in between counted in; the taskbar button flashes when Verilume is in the
  background. Notifications can be kept to when Verilume is in the background. Works for every
  kind of following: growing files, pipes, `tail -F` over SSH and container logs. Only the added
  bytes are read; the lines already there and a line still being written do not alert.
  **Smart alerts** in the same window say what no pattern can: **more than N error lines in M
  minutes** (ERROR, FATAL and CRITICAL lines and a web log's 5xx responses, by the lines' own
  times; once, and again only after the errors fell to half), **a message pattern the log has
  not had before** (compared with the patterns of the last 32 MB before the alerts started, so
  numbers, IDs and times make nothing new; by default only warning and error lines), and **a
  request that takes longer than N seconds** (web logs with request times). **Mute** for 15
  minutes, an hour or until resumed: the lines are still listed and counted, not announced.
  A day of an ordinary log with random errors gives no false signal (a test checks it).
- **Selecting lines with the mouse**: a click on a line number selects the line, a drag over the
  line numbers (or on into the text) selects whole lines, and Shift+click selects from the
  anchor's line to that one. A press in the narrow gap before the text puts the caret at the
  line's start, so a selection from a line's first character is easy to begin.
- **Column (block) selection**: Alt+drag, or Shift+Alt+arrows (Home/End, PageUp/PageDown; with
  Ctrl too), selects a rectangle. Copy copies it line by line; typing, Backspace, Delete and Tab
  change every row at once (one undo step); pasting as many lines as the block has rows puts one
  on each row. **Edit → Column editor…** fills the column with a number sequence (start, step,
  zero padding, hex) or the same text, on the block's rows or down to the end of the file as a
  rewrite on disk. Works without word wrap, up to 10,000 rows in the editor.
- **Text operations** (Edit → Text) on the selection, or on the whole document up to 64 MB:
  sort lines (A→Z, Z→A, by leading number, by character count either way, or by one
  column through **Sort by column…**), the same text at the start and the end of the lines, on every
  nth of them from the line you name (EditPad Pro's prefix/suffix and UltraEdit's string every nth
  line, through **Prefix and suffix…**), reverse,
  remove duplicate lines, renumber the first number of each line as a series rising from the
  first line's own, drop blank lines, merge all the lines into one with a single space for
  every break (the
  way to unwrap a PDF's paragraph), UPPER, lower and toggled case, trim trailing whitespace,
  tabs ↔ spaces, and JSON pretty-print / minify (token by
  token: key order, numbers and escapes stay as written; JSON Lines stay one value per line).
  Runs on a worker and is one undo step. Above 64 MB, case, renumbering, dropping blank
  lines, merging, trimming, tabs and JSON formatting stream through the whole file instead
  and replace it on disk (optional `.bak`); the same code runs as
  `verilume-cli transform --op` with one of upper, lower, title, numbers, noblanks,
  merge, trim, tabs or untabs, and `format --json`.
- **Sorting files of any size**: with nothing selected, Sort lines and Remove duplicate lines on a
  document over 64 MB sort it through temporary runs and a k-way merge and replace it on disk;
  **Count duplicate lines…** opens each line with its count, most frequent first, as a table.
  **Count words…** writes the document's words out one to a line, folded to lowercase so
  `And` counts with `and`, and hands them to the same engine: the table names each word
  with its count, most frequent first.
  `verilume-cli sort [-r] [-n] [-i] [-u] [--natural] [--length] [-k FIELD [-t SEP]]` and
  `uniq [-c]` and `words` — each word with its count — do the same. **-k** orders
  each line by one column instead of by its first byte, which is the whole point of sorting a log or a
  `df`-style listing: fields count from 1, they are cut at **-t** (a single character, `tab` for a tab,
  and blanks otherwise, where a run of spaces or tabs separates one field from the next), `-n` reads the
  column for a number so ten comes after three, and a line without that column stands at the end of the
  run whichever way it goes. **--natural** reads every run of digits inside the text as the number it
  is written with — the one order under which a version listing comes out `v1.2.9`, `v1.2.10`, `v1.10.0` and a
  `part-2` stays before its `part-10`, the plain spelling of one number before the padded one — and it asks
  the same of the named column and of the whole line that settles the ties. With **-u** too the lines repeat *that column's value* rather than their
  whole bytes — one line per id out of a file of events — and two lines without the column never absorb
  each other. In the window the same rule is **Edit → Text → Sort by column…**: the
  column is counted from 1 and the separator is clicked (`,` `;` ⇥ `|` ␣) or typed, the **Smart order, 1.2.9
  before 1.2.10** tick brings that reading into the dialog and its preview, and a twelve-line
  before-and-after preview of the order it will write, and a whole document too big for memory is
  sorted through temporary runs on disk behind the same question the whole-line sorts ask. When a
  preview shows only its first lines or cuts a long line for the display, it says so under the
  columns; the change itself still covers the whole selection and keeps long lines whole.
- **Run a command on the text** (Edit → Run command on selection…, Ctrl+Shift+R): `sort | uniq
  -c`, `jq .` or `python fix.py` gets the selection or the document on its standard input, and
  its output replaces the selection (one undo step), opens in a new tab or only its exit code is
  shown; both stream through pipes and a temporary file, with Cancel in the status bar. The shell
  is cmd, Git Bash or WSL on Windows. Saved commands become **Edit → External tools** with
  `{file}`, `{dir}`, `{line}`, `{col}` and `{selection}` filled in (`code -g "{file}:{line}"`).
- **Decode and encode** (Edit → Text): Base64 (either alphabet; a JWT shows its header and payload),
  URL `%xx`, hex, HTML entities and JSON string escapes, on the selection or the word at the
  caret. A result that is not text for the document (bytes, characters its encoding lacks) opens
  in a window with Copy and Open in a new tab instead of replacing anything.
- **Keyboard macros** (**F9** to record, **F10** to play, or **Edit → Macros**): F9 gathers the text
  commands run from there — the operations of Edit → Text, Select all, Duplicate line, Move line
  up and down, Insert line above and below, Delete line, Toggle comment, Add next occurrence — and
  no others, because a macro that reopened a dialog would
  stop at it and wait for an answer nobody means to give it. The submenu counts the plays, up to
  a thousand, and one Ctrl+Z takes a whole run back rather than only its last step. The steps run
  one after another, each after the answer before it came back, so a macro of two text operations
  really does both to the text as it stands rather than both to the text as it was. **Save macro**
  keeps the steps under a name; a kept macro plays once, whatever the count says, and is replaced or
  forgotten by its name. The macros are kept with the session and ride along in the portable
  settings, so another machine plays the same run. **Bind a key** in the row of a kept macro (or in
  its row of **Help → Keyboard shortcuts**) gives it a key of its own: a function key, or a key with
  Ctrl or Alt, so that typing still types; the key moves off whatever command or macro had it, with
  a message naming it, and `Backspace` at the prompt leaves the macro unbound. **Play on every tab**
  runs the recorded steps on each tab that takes edits, in the order of the tab bar, then returns to
  the tab you were on — the same cleanup on this log file, the next one and the one after it. The play
  count is per tab and each tab's run is one undo step of its own, so Ctrl+Z takes back one tab without
  touching the others; a tab that cannot take it is passed over and counted in the message at the end.
- **Complete word** (**Ctrl+Space**, or **Edit → Complete word**): the rest of the word at the caret,
  taken from the words this file already holds — what UltraEdit and EmEditor offer for a name written
  the same way in a dozen lines. The list is the distinct words of the file, most used first, with the
  long runs of digits and hashes left out because they are data rather than vocabulary. **↑ ↓** choose
  a row, **Tab**, **Enter** or a click takes it, **Esc** leaves the word as you typed it. The words are
  read on a worker off a snapshot of the buffer, so asking for a completion in a 400 MB log costs no
  frame, and the letters you type while the popup stands only narrow the list rather than reading the
  file again. Three numbers bound what it can know, and the popup says so when one of them
  bites: the words are read from the first 16 MB of the file, the list holds the 20,000 most used of
  them, and 120 rows is as many as it shows at once. Only the letters the word is missing are
  written, as one
  undo step of its own, so one Ctrl+Z takes the completion back and leaves what you typed standing.
- **Insert date/time** (**Ctrl+Shift+M**, or **Edit → Insert date/time…**): the machine's clock written
  into the text in the shape you ask for, which is what the date menu of Notepad++, *Insert Current
  Date/Time* of UltraEdit and the insert-date command of EmEditor are for. The shape is given with the
  codes of `strftime`, so a format that writes the right string in `date +…` writes it here, and the
  dialog shows what yours writes as a sample that ticks while it stands open. Six ready formats are
  offered as the strings they produce rather than as names, and **UTC** stamps the clock logs are kept in
  instead of this machine's zone. The text goes over the selection or at the caret as one undo step, so
  one Ctrl+Z takes it back. A code outside the list stands for itself, which is what lets `100%` through
  unchanged, and the zone of a local stamp comes from the system's own idea of the instant being stamped:
  a half-hour zone and a date inside daylight saving both come out as the machine has them, without a
  time zone database shipped with the program. The last format is kept with your settings.
  **Every line the selection touches** stamps the whole block instead, at the start or the end of each of
  its lines and in one undo step for all of them, with the lines that hold nothing but spaces left as they
  are if you ask; a block too large, a line whose bytes the document's encoding cannot hold, and a block of
  nothing but blanks are each refused with the reason said in the error panel instead of written into the
  text, and every line keeps the break it arrived with.
- **Font** (View → Appearance → Font…): the monospaced fonts installed on the system (Consolas, Cascadia,
  JetBrains Mono, DejaVu Sans Mono, Menlo, …) or any `.ttf`/`.otf`/`.ttc` file, with a preview
  and a warning for fonts that are not monospaced; the built-in font stays as the fallback
  for missing characters. Kept across sessions.
- **Every script on the cell grid**: Chinese, Japanese and Korean characters and most emoji take
  two columns, accents and other combining marks none, as in terminals; a letter with its
  marks, a Hindi syllable or an emoji sequence is drawn as one, and every character fills its
  own cells, so the caret, the selection and the columns stay in step whatever the font.
  Characters the built-in fonts lack (Arabic, Hebrew, Hindi, Thai, Korean, Japanese,
  Vietnamese, Ethiopic, Tibetan, symbols…) get a system font that has them (Segoe UI, Nirmala
  UI, Leelawadee UI, Malgun Gothic, Yu Gothic, Noto…), found on a worker the first time such a
  character is on screen, so starting up reads no big font files. The caret steps over a
  letter's marks with it, and an input method's candidate window opens at the caret, with the
  text being composed shown there.
- **Right-to-left text in reading order**: a line with Arabic or Hebrew is laid out by the
  Unicode Bidirectional Algorithm (UAX #9), each line on its own, its direction taken from its
  first letter: right-to-left words read right to left, numbers and Latin words inside them
  keep their own order, and Arabic letters are joined. The caret is drawn where the letters
  show, a click lands between the letters under the pointer, and a selection that crosses the
  edge of a right-to-left run shows as the pieces it covers. Table cells are laid out the same
  way, and a cell that starts in Arabic or Hebrew is aligned right. Rows without right-to-left
  letters cost nothing more: their bytes are only scanned for them (about 35 ns for a log
  line); a row with them takes about 7 µs for 120 characters. Explicit direction controls
  (U+202A–U+202E, U+2066–U+2069) are not applied, so they cannot rearrange code the way the
  "Trojan Source" attack does. **View → Marks → Right-to-left text in reading order** turns it off (the
  stored order, as before); kept across sessions.
- **Interface languages**: English, Russian, Uzbek, Simplified Chinese, Spanish, Brazilian
  Portuguese, German, Turkish and Traditional Chinese (Taiwan) (View → Appearance → Language), kept across
  sessions; a first start speaks the system's language when it is one of them (`zh-TW`,
  `zh-HK`, `zh-MO` and `zh-Hant` pick Traditional Chinese). In Chinese a system font with its
  characters (Microsoft YaHei, or Microsoft JhengHei for Traditional, PingFang, Noto Sans CJK…)
  is added behind the built-in fonts.
  A unit test checks that every interface text has all eight translations with the same
  placeholders. Error details that come from the operating system stay in English.
- **Command palette** (Ctrl+Shift+P): type a few letters of any command (menus, views, text
  operations) and press Enter. **Help → Keyboard shortcuts** lists every command with its key;
  click a key and press a new one to change it (a key taken from another command is moved,
  with a note). Changes are kept across sessions.
- **Bookmarks** (Ctrl+F2, F2 / Shift+F2) that stay on their lines while you edit, undo and redo.
  **Edit → Note on this line…** (Ctrl+Shift+F2) bookmarks the line and puts a note on it; the
  note shows over the line numbers (a bookmark with a note has a flag). **Edit → Bookmarks…**
  lists the bookmarked lines with their notes and text: a click goes to a line, the notes are
  edited in place, and **Copy as Markdown** / **Save as Markdown…** hand the findings on — a
  heading per bookmark with its line number and note, and the line in a code block. The notes
  are kept with the session (and named sessions), and **AI → Incident report from bookmarks**
  reads them too. Over a selection, Ctrl+F2 marks every line the block touches, which is how the
  run of interest in a log gets its marks with one press. The marks also work as whole lines:
  **Edit → Bookmarks → Copy bookmarked lines** puts them on the clipboard in the order the file has
  them, **Extract bookmarked lines to a new document** opens them in a tab of their own and leaves
  the file as it was, and **Delete bookmarked lines** / **Delete lines without a bookmark** cut the
  file the other way round as one batch, so one Ctrl+Z brings it back whole and the marks and notes
  move onto the lines that stay.
- **Investigation cases** (File → Investigation case…): the lines of an incident from several
  files (local, web, S3, SSH, inside an archive or a compressed file) in one `.verilume-case` file
  to keep or hand on. **Edit → Add line to case** (Ctrl+Alt+F2) adds the caret's line or the
  selected lines, and the Bookmarks window adds a file's bookmarks with their notes. The case
  keeps each file's path (also relative to the case, so a folder moved to another computer still
  works), size, time and a hash of its start, and for each piece of evidence its place, line
  number, the line's timestamp and zone (and UTC), a hash, a short excerpt and a note — never the
  files themselves, and no passwords or signed parameters of an address. **Check** tells which
  files grew, changed or were replaced and which lines are still in place; **Find moved lines**
  finds a line again after lines were written above it. A click on a line opens its file with
  the lines selected; the case sorts by time and is copied as Markdown or saved as a report pair:
  Markdown for people and JSON for scripts, with every value read from the case passed through
  the sharing redactor first and each source's path, relative path, archive member and line
  repeated in the JSON so a script follows the same references. The command line writes the same
  pair with `case CASE report --report OUT`.
  Opening a `.verilume-case` (File → Open, the command line, drag and drop) shows it in the
  window and opens nothing else, and the case has paths and excerpts in it: look before sharing.
- **Split view** (Ctrl+\\): two panes over one document with independent scrolling.
- **Syntax highlighting** for logs, JSON (with `//` and `/* */` comments too), XML/HTML, CSV/TSV, SQL, INI/TOML, YAML (keys, anchors,
  tags, block scalars), CSS/SCSS/Less, Markdown (headings, emphasis, links, fenced code),
  Dockerfiles and Makefiles (their commands as shell), and for
  code in Python, JavaScript, TypeScript, Java, Kotlin, Swift, Dart, C#, C/C++, Go, Rust, PHP, Ruby, Lua,
  PowerShell and shell scripts
  (Bash; a script without an extension is known by its `#!` line): keywords, strings, numbers,
  comments, types, function calls, constants, variables, annotations, decorators, attributes,
  macros, lifetimes, regular expressions, heredocs and preprocessor lines (and the HTML around
  PHP's `<?php … ?>`) — computed only for the visible slice of the
  visible rows; View → Appearance → Highlight as overrides the extension. Comments, strings and tags that
  span lines are followed: each row starts in the state the row above left (remembered while
  you scroll), and after a jump the 64 KB above the screen are read to find it, starting at a
  line that begins a declaration.
- **ANSI colours** (View → Appearance → ANSI colours): a log a program coloured as it wrote it reads the way
  its author saw it — the failed line red, the passed one green, a 256-colour field standing on
  the yellow it asked for. The escape sequences themselves stay on the screen, dimmed: a row whose
  letters vanished where a code had been would no longer line up with the column ruler, a
  selection or the matches beside it. The standard sixteen colours follow **colour-blind-safe
  colours** and the high-contrast themes; a 256-colour or truecolour line was chosen by the
  program that wrote it and is shown as written. Bold lifts the eight dim names to their bright
  pair, and faint, italic, underline, strike, inverse and hidden are drawn as asked. A row starts
  in no colour at all, so a line that forgot to switch itself off does not paint the rest of the
  file, and a row scrolled sideways still carries the colour its own line began with. The other
  answer is **Edit → Convert the selection → Strip ANSI escapes** (and
  `verilume-cli transform --op ansi FILE`): the codes go, the words and the line breaks stay, and
  one undo brings the colours back.
- **Code looks like it does in a code editor**: One Dark colours (One Light on the light theme)
  on a softer background, slightly taller rows, the caret's line number lit, and thin indent
  guides at each level instead of whitespace marks (the step — 2 or 4 spaces, or tabs — is
  guessed from the start of the file; blank lines carry the guides of the lines around them).
  Show spaces and tabs is switched for code apart from other text, so logs can keep showing it.
  **View → Appearance → Theme → Code colours** picks the palette of code apart from the interface's theme:
  One Dark / One Light (following the theme), Monokai, GitHub Dark, GitHub Light, Solarized Dark
  or Solarized Light — background, text, line numbers, caret and every kind of token; Copy as
  HTML uses it too. The high-contrast themes and colour-blind-safe colours keep their own.
- **CSV / TSV table view**: `.csv` and `.tsv` files open as a table (View → View mode → Table view or
  Ctrl+T switches any file between table and text). The delimiter (comma, semicolon, tab, pipe)
  is detected from the first records and can be changed in the CSV toolbar; quoted fields follow
  RFC 4180, and a record whose quoted fields hold line breaks is one row (the gutter shows the
  line it starts on). A background pass (about 1 GB a second, one byte of memory per 64 KB)
  finds where such records start, so this works from any point of a huge file; until it has
  read that far, rows there are lines. The first row is a pinned header, numbers align right, columns fit their content
  (drag a header border to resize, double-click it to fit again). Like the text view it reads
  only the rows on screen, so a 10 GB CSV scrolls as fast as a small one. Click a cell to put
  the caret there. **Enter or a double click edits the cell in place** (typing over it replaces
  its value; Ctrl+T shows the cell in the text view): Enter saves and goes down, Tab / Shift+Tab save
  and go right / left, Escape cancels, a click elsewhere saves. Each saved cell is one undoable
  edit; a quoted field stays quoted, and a value that needs quotes gets them. A value with line
  breaks opens in the text view. The arrow keys, Home / End,
  PageUp / PageDown and Ctrl+Home / Ctrl+End move the caret from cell to cell and the table
  follows it (up and down keep the column through shorter rows); with Ctrl the arrows scroll
  without moving it. Find next, Go to line and Find All results bring the cell with the caret
  into view, sideways too.
- **Markdown preview**: a `.md`, `.markdown`, `.mdown`, `.mdwn` or `.mkd` file (and any file shown as
  Markdown) turns into the document its markup describes — **View → Markdown preview** (`Ctrl+Alt+P`)
  for the pane alone, **View → Markdown preview beside the text** (`Ctrl+Alt+M`) for the source and its
  rendering side by side at one place in the file. While such a file is in front, **Edit**,
  **Split** and **Preview** stand between two lines at the right of the top bar — in the toolbar
  when it is shown, otherwise on the menu bar row beside the menus — with the view in force
  pressed: a click sets that view, and clicking the one already in force changes nothing. The text
  view is a command of its own (**View → View mode → Markdown source**), the two chords
  keep flipping their view on and off, a file that is not Markdown has no control, and a
  window too narrow for the segments shows a compact **Edit ▾** / **Split ▾** / **Preview ▾** menu
  listing the three views with the view in force marked. Headings are set larger and bolder by
  their level, the first two underlined with a hairline, and the words stop at a comfortable
  measure rather than running the width of the pane. `**strong**` and `*emphasis*` are drawn by
  bundled bold and italic faces rather than a stroke laid over the regular one, and `~~struck~~`
  is drawn with a line through its words. `` `code` `` takes the monospaced face on a quiet chip
  of its own, and a fenced block, opened with backticks or with tildes, is one framed background
  whose fences are hidden and whose words are coloured by the language it names, read on a
  background thread. `[label](url)` shows its label in the link colour, lists hang a real bullet
  or keep their own number, `- [x]` becomes a checked box, quotations are set a shade quieter
  behind a bar, and a line of `---`, `***` or `___` is drawn as one rule however long its marks
  are. A table's columns are shared by every row and measured on its words, a square-script
  letter counting as two, its header underlined and its cells aligned as the dashes under them
  ask.
  What a block is made of is hung in its indent instead of standing in its words, so a click on a
  word puts the caret at the byte that word was written at, in a column as in prose. The pane's own
  scroll bar lands on a block rather than in the middle of a sentence. An address is the exception a
  person expects: its label takes the hand cursor, its address shows while the pointer stands on it,
  and a click hands `http`, `https` and `mailto` to the system, while a scheme that would run
  something or read a file rather than show a page keeps the caret. A web address written on its own
  is a link without brackets, and so is one written `www.host/path`, which keeps the `www.` in its
  words and takes `https://` on the click. An email address is a link too, in brackets as
  `<name@host>` or standing alone in its sentence, and it opens a letter under `mailto:`. Inside a
  fence the markup is the text: a `#` there stays a `#`.
  An image has no picture to show in a pane of text, so it leaves the words written for it,
  standing over the bytes they were marked across and reaching the picture's address when clicked;
  an image nobody wrote words for is read out by its own address instead. HTML is shown as it
  was written. The blocks are read on a background thread and stream in, so a file of any size is open
  and readable before its last line was counted, and only the two hundred lines the page holds are laid
  out a frame — a rendering of a huge file costs the same frame as one of a small one, and the pane
  says what part of the file it has read while it is still reading. A file being edited has its blocks
  counted again about half a second after the typing stops, and turning the view off and back on
  re-reads nothing. A find lights its match on the rendering as it does on the source: the chosen
  words are tinted behind, and the markup they were written across takes no mark, because nothing of
  it stands on the page. A search that counted its hits lights them on the rendering's scroll bar
  as it lights the source's, since both put the file's bytes along their length in one step;
  the hits outlive the find's field, because they belong to the search rather than to the box.
  A press on that strip answers a lit row the way the source's bar answers one: coming down near a
  mark takes the block that mark opens rather than the bytes lying between two marks. A
  pointer come to rest on a row is told what the row holds and which line the mark sits on. Escape
  in a rendering closes the find's field as it does in the source, and the page keeps the keyboard
  after a press out on the strip, so its keys go on answering it. And neither a page, a bar press
  nor `End` leaves the rendering blank: come to rest past the last line it has words on and it
  stands back at its last block, which is the deepest place it has anything to draw.
- **Delete CSV columns**: click column headers to select them (Ctrl+click adds, Shift+click
  selects a range), then **Delete columns** (or the Delete key) removes them and their values
  from every row, after a confirmation that names them. Files up to 64 MB change as one undoable
  edit (Ctrl+Z); larger files are rewritten on disk like Replace All (temp file, atomic swap,
  optional `.bak`) in one streaming pass with bounded memory.
- **Share safely** (**File → Export**): the selection, or the whole document, with secrets and
  personal data hidden before it goes into an issue or a ticket: tokens (Bearer, Basic, JWT, and
  GitHub tokens, AWS access key ids, Slack tokens, Stripe secret keys and Google API keys even
  with no name in front), Authorization, API key and Cookie headers, secrets in URLs (`?token=`, `&sig=`), named
  secrets (`password=`, `"secret": "…"`; the name stays), e-mail addresses, and on request IP
  addresses and your own regular expressions (the first group, or the match). Each value
  becomes a label like `<email-3f9a2c>`: the same for the same value within one export, so
  lines can still be followed, and made from a hash with a random salt, so it cannot be turned
  back. A preview shows the first lines exactly as they will be written, with how many values
  of each kind were hidden; then **Copy** (up to 4 MB) or **Save as…** (any size, streamed with
  progress). The rules find common secrets, not every one: look at the preview before you
  share (`verilume-cli redact`).
- **Export and split** (**File → Export**): **Export lines…** writes a line range (say
  100,000–200,000) to a new file, **Save selection as…** writes the selection, and **Split file…**
  cuts the
  document into `name.part001.ext`, `name.part002.ext`, … of a given size in MB or number of
  lines, always at line breaks (UTF-16 parts each get the byte order mark); a CSV shown as a
  table is cut only between records, and its number of lines counts records; **Repeat the
  header row in every part** (on by default for a table with a header) starts each part with
  the column names, as Excel needs. All of them
  stream on a worker with progress and Cancel in the status bar.
- **CSV column tools** (right-click a column header in the table view): sort rows ascending or
  descending (numbers numerically, text ignoring case, empty values last, header kept; files
  up to 1 GB), **Statistics…** (rows, empty, distinct values, numeric sum/mean/min/max and the
  most frequent values, in one streaming pass), **Filter rows by this column** (the filter
  then only counts matches inside that field), **Rename…**, **Move left/right**, and **Export**
  the column or the selected columns to a new CSV. Like Delete columns, changes to files up
  to 64 MB are one undo step; larger files are rewritten on disk (temp file, atomic swap,
  optional `.bak`).
- **Compare files** (File → Comparison → Compare with…): streaming line diff of two huge files with bounded
  memory; identical stretches are skipped at memory speed (1 GB vs 1 GB with two changed lines:
  0.6 s, ~2 MB of memory). Click a difference to jump there in either file; F7 / Shift+F7 step
  through them; **Compare with tab ▸** picks another open file; Swap A↔B turns it round.
  It can ignore white space, case, timestamps and a mask regex (`verilume diff -w -i -t --mask`).
  Unsaved edits are compared too; **Compare with the saved file** shows what you changed
  before Ctrl+S, **Compare with the backup (.bak)** what the last save changed.
  **View → Window → Compare side by side** shows the other file beside the document: removed lines red
  with −, added green with +, the changed part of a changed line brighter, and the two panes
  scroll together (the pane under the pointer leads). Where a changed line's pair agrees on a word
  standing between its changes, that brighter part is the runs of words that moved rather than the
  stretch between them; a line nothing parts between its changes, or one whose words cost more than
  a frame is paid to line up, keeps the stretch it drew.
  **Save as .diff…** in the compare panel writes a standard unified diff (3 lines of context,
  streamed, any size); **File → Audit & Repair → Apply patch…** applies a .diff/.patch to the
  document as one undo step, finding a hunk up to 4,096 lines away when it matches only one place
  there and listing the hunks it could not place.
- **Which words moved** (`verilume-cli diff A B --words`, or `--word-diff`): a changed line is
  marked word by word — `The [-quick-]{+slow+} brown fox` — with the words the pair shares left
  plain, so a reader sees what moved instead of the whole of both lines. A script written with no
  space between its words has nothing to split on, so its characters are the words and a Chinese
  line changes one character at a time. The lines of a hunk pair from its start and the longer side
  keeps its extra lines as a change of their own, which is what stops a mark crossing a line break;
  a side that ends in mid-line and a hunk past a megabyte fall back to the plain `-` and `+`. The
  changed lines carry no `-` and `+` at the start, so nothing applies such a hunk back. The panes of
  a side-by-side comparison paint the same runs, within the smaller budget a frame is paid for.
- **Compare two texts** (File → Comparison → Compare two texts…, also on the toolbar and the start screen):
  two sides to paste or type a text into, or to open a file on each. A paste or a file that
  fills the second side starts the comparison: side A opens as a tab with B beside it, as
  above. Pasted texts are temporary files, deleted on exit. File → Comparison → Compare with… with no file
  open opens it too.
- **Compare binary files** (File → Comparison → Compare binary files…): two files compared byte by byte at
  the same offsets, as `cmp` does, of any size. They open side by side in the hex view and
  scroll together; the bytes that differ are marked on both sides and on the scroll bar, and
  F7 / Shift+F7 go through the differences. A panel below lists them (offset, length, the first
  bytes of A and of B) with how many places and bytes differ and whether the sizes do. Bytes that
  differ fewer than 8 equal bytes apart are one difference, and a longer file's tail is one.
  Archives and compressed files are compared as they are on disk, not unpacked. The Compare two
  texts window switches to it when a file opened on a side looks binary, and File → Compare
  with… does it for a file in the hex view. `verilume-cli diff-bytes A B [-l]`.
- **Compare folders** (File → Comparison → Compare folders…, `Ctrl+Alt+D`, or **Compare folders…** on a folder
  in the side bar): two folders, and the list of names they do not agree about — different bytes,
  only in the first, only in the second, a folder where the other has a file, and names neither
  side could answer for. Names that match are counted and never listed, and a folder one side holds
  alone is one row saying how many files and bytes it holds, so a `node_modules` left out of a
  release is a row rather than a screenful. Sizes answer before bytes: a pair that disagrees on
  length is settled without reading it, and **Sizes only** settles everything that way, so two huge
  folders answer in seconds having read nothing. A file-name mask, hidden names and the case of
  names widen or narrow what is paired; the walk is a task in the status bar with its count and
  Cancel, and a run that stopped for its row limit, its depth limit or its Cancel says which.
  Click a row to open the pair
  in the comparison above (bytes when the files hold no text); **Copy across** puts one name the
  other folder lacks where it belongs, and says so instead of making a second file if the target
  appeared in the meantime.
  `verilume-cli diff-dir A B` walks the same two folders for a script, with the same mask,
  hidden and case rules, and answers by the exit code: 0 when they agree, 1 when they do not, so a
  build step can
  ask whether a tree drifted. `--by size` is **Sizes only**, and `--csv` gives one row per name as
  `kind,path,size_a,size_b,files,bytes` — a folder leaves both size cells empty and the last two columns
  are what its subtree costs.
- **Find duplicate files** (File → Audit & Repair → Find duplicate files…, `Ctrl+Alt+U`, or
  **Find duplicate files here** on a folder in the side bar): one folder and the names inside it
  that hold the same bytes, the groups that waste most first, each saying what giving the copies up
  frees. The listing answers
  what it can: a size that occurs once belongs to a file that is never read, and names whose size
  repeats are settled by their front page before the rest of any of them is looked at, so the run
  costs the copies instead of the folder. The last word is a full SHA-256 of the bytes, so a group is
  a group of copies and not of files that merely begin alike. Two names of one file (a hard link) are
  grouped but priced at *nothing to gain*, since freeing one frees no disk; a link to a file is read
  as that file and a link to a folder is not climbed. Empty files wait to be asked for, and a size
  floor (`4 KB`, `10 MB`) with file-name masks narrows the list to the copies worth the trip. Nothing
  is written by the walk: click a name to open it, **Compare with the first** to see two of them side
  by side, **Copy the list** for the digest, size and whole path of every name, and **Move to the
  Recycle Bin** (the Trash on macOS and Linux, after asking) to free a copy and leave the bytes under
  the name the group keeps. A run that reached its group limit, its depth limit or its Cancel says
  which, and keeps the groups it had already found. A scope planned from chosen workspace
  rows replaces the folder walk: it compares exactly that list, ignores walk-only hidden and name
  filters, and names a chosen entry that is missing or is not a file rather than counting it as
  read.
  `verilume-cli dupes DIR` walks the same folder for a script, with the same floor and masks,
  and says on stderr what it could not see; `--csv` gives one row per name with the group's
  digest and size and a `keep` column, which is the row a sweep leaves alone.
- **Rename files** (File → File in the system → Rename files…, `Ctrl+Alt+R`, or **Rename these…** on a choice of rows in
  the side bar): one rule over the chosen names, with every old name and its new one in the list before
  anything is written. Take out and Put in (with **Pattern** for a regular expression, `$1`…`$99` for
  its groups and `$$` for a dollar sign), Before and After, **Whole name** to include what follows the
  last dot, **Number them** with a start, a step and a digit count and `{n}` to put the number where
  the rule wants it, and **Letters** for the case of the name. A row that cannot be written stays out
  of the run and says why: two names wanting one place, a name the folder holds for something the
  batch does not give up, a rule that wrote a path instead of a name, a pattern that cannot be read, or
  a swap of two names — refused rather than carried out through a temporary name. The run goes in the
  order that makes each name free before it is claimed, so a batch that renames a folder and a file
  inside it arrives with both names, and a tab open on one of them comes back at the place the file
  now has. A name the system refuses stops the run, which then says how many were written; the preview
  itself writes nothing. The folders are walked on a worker, so a rule typed over twenty thousand
  names keeps showing the list the rule before made for the moment that walk takes — some 40 ms of a
  worker's time, while the frames of the typing pay only for the names the window shows. A row too
  wide for the window is cut and said whole where the pointer rests on it, so a name is never hidden
  by the cut. The window says it is reading the list, and Apply waits it out rather than writing a
  batch nobody has seen. A tick beside a row takes that one file out of the run by hand, which
  is how three wrong names among two thousand are answered without losing the batch: the tick is
  held by the name the file has, so it stands where it was put across every rule tried and across
  the run that renamed the folder it sits in, and the count under the buttons keeps the omissions a
  hand chose apart from the names the folder refused. **File → File in the system → Undo the last
  rename** walks the batch back: the names a run wrote are kept, each with the name the file stood
  under before, so the undo reaches a folder renamed a minute ago and a window closed since. Its
  moves go in the reverse order, so a file inside a folder the
  batch renamed comes out of it before the folder does, and the tabs and the folder view are carried the
  way the run carried them. The batch comes back whole or not at all: a name that moved on its own
  meanwhile, or one something else has claimed, stops the undo with the file named and nothing written,
  because renaming over what stands there is a second way to lose a name. A run that stopped partway is
  undoable up to where it stopped, and a refusal keeps the batch for a second try once the way is clear.
  There is no key for it and it is not part of Ctrl+Z: a document undo cannot reach the names a folder
  holds, and half of a two-thousand-file batch going back on an accidental keystroke is worse than none
  going back. `verilume-cli rename` is the same one rule for a script — `--take-out` and
  `--put-in`, `--prefix`, `--suffix`, `--case`, `--number START[,STEP[,WIDTH]]`, over the names given or
  every file of `-r DIR` that fits `--names` — and it answers with the plan, reasons and all, until
  `--apply` is what says write; `--csv` gives one row per name as `path,new,why`.
- **Workspace / Corpus index, refresh, comparison and parallel search** (CLI):
  `verilume-cli workspace index DIR --out INDEX` writes a persistent JSON Lines manifest of a folder with
  many small files — a header record naming the root, then `{path, size, mtime}` records in deterministic
  order, with `mtime_ns` too when the filesystem reports a nanosecond, up to 1,000,000 files by default.
  Hidden folders are skipped unless `--hidden`; `--names` and `--except` use the same masks as `grep -r`;
  the manifest is written atomically, skips `.verilume.tmp` files and never indexes the destination manifest
  itself. By default a directory link is not walked and a file link is listed only when it resolves
  inside the folder; a link that leads outside is skipped. `--follow-links` walks directory links
  inside the folder, skips loops, and refuses a directory link that leads outside.
  `verilume-cli workspace refresh INDEX [--root DIR] [--names LIST] [--except LIST] [--hidden]
  [--max N] [--limit N] [--follow-links] [--json]` updates a manifest in place and prints the paths
  that moved — `added`,
  `removed`, `changed`, with the rest counted `same` — building the new manifest beside the old one and
  replacing it only once complete, so a cancelled or failing run leaves the original as it was; a folder the
  manifest no longer finds is an error unless `--root` names where it moved. A manifest written with
  `--follow-links` keeps following on later refreshes. `verilume-cli workspace diff
  A B` compares two manifests (what B added, dropped and saw change since A) and `workspace diff INDEX`
  checks one manifest against its folder, where a path with no file there is `missing`; both are read-only,
  open no file, and print the same counts and `rows`. For both commands exit code 0 means the sides agree,
  1 means they do not, 2 an error, and `--json` gives the counts with a `rows` array of
  `{path, status, from, to}`. `verilume-cli workspace search INDEX PATTERN [-i] [-w] [-E] [--jobs N] [--limit N]
  [--max-file SIZE] [--json]` searches the manifest's files with a fixed worker pool (default available
  CPUs, at most 16), prints results in manifest order as `file:line:text` or `{file, line, offset, text}`
  records, and reports missing, binary, unreadable, over-limit and changed-since-index files on stderr;
  exit code 0 means a match, 1 no match, 2 an error. Search is a read-only live scan; a
  manifest-scoped cache was measured at 0.38× the live scan on 8,000 small files and was not
  shipped (`BENCHMARKS.md`). `verilume-cli workspace stats INDEX [--json]`
  reports file count, bytes and the extension breakdown. A manifest whose walk was cut by `--max`
  ends with a `trailer` record naming where it stopped (the format is version 4 for that reason),
  `stats`, `diff` and `audit` report the number as `partial` in JSON and say "the index stopped at a
  --max of N" on stderr, so a capped index of a large folder never reads as the whole folder. An
  older build refuses a version 4 manifest by version rather than reporting it as complete.
  `verilume-cli workspace audit INDEX [--ledger LEDGER]... [--schema] [--shape REF] [--chat]
  [--limit N] [--max N] [--jobs N] [--quiet] [--json]` opens every file the manifest names and
  prints one row per file
  saying what is wrong in it (`findings`, `changed`, `missing`, `unreadable`, `skipped` and
  `skipped_binary`), with the details kept as short descriptions and each finding row naming the
  line its first complaint sits on as `first_line` and in the exported report; the counts cover
  every file and the printed rows stop at `--limit`. `--ledger` (repeatable) checks each readable
  file against the newest round that repair ledger records without writing anything: drift, a lost
  record and an undone file become findings naming the key, field and expected value, `--json` adds
  `ledgers` and a per-row `ledger` object, and the report notices name the ledgers checked.
  `--schema` and `--shape REF` are opt-in read-only checks for JSON and JSON Lines files: schema
  drift names fields missing from some records, fields holding more than one kind of value and
  close names that read as each other misspelled; a shape reference names fields only in the
  reference, only in the file, changed in kind or held by every record on one side only. `--chat`
  checks each JSON Lines record as a chat conversation (roles and content, tool calls, ShareGPT
  `conversations`, legacy `prompt`/`completion`) while JSON documents keep the document checker.
  `--json` adds `schema`, `shape` and `chat`, and a reference with no JSON records is refused. It
  shares one per-file measuring with `search`,
  so a search and an audit
  cannot disagree about a changed or a binary file, and only the extensions with a checker (csv, tsv, psv,
  json, jsonl, ndjson) are opened, so a clean row is a checked file. Exit code 0 when nothing needs a
  person, 1 when a file has findings, changed, missing or unreadable, 2 for an error. The existing
  `replace -r`, `diff-dir`, `dupes`
  and `rename -r` tools cover batch operations over the same folders. The **File → Audit & Repair
  → Workspace / Corpus manifest…** window reads one manifest and lists every path it names, with
  the same status word the CLI comparison prints (`same`, `changed`, `added`, `removed`, `missing`,
  `unreadable`), plus counts that cover every file while the list stays bounded at 2,000 rows.
  **Refresh** in the same window rewrites the manifest in place from the folder it names,
  atomically through the same temp path the CLI uses, and then lists only the paths that moved;
  **Diff…** picks a second manifest and compares
  it with the one in the field, writing neither file, so the pair reads the same way and in the same
  direction as the CLI's `workspace diff A B`. The virtualized list carries status, path, extension,
  size and modified time; a click chooses a row, a command-click adds it to the choice and a
  shift-click takes the run from the last one touched, while a double-click or Enter opens the file
  the row names and the right-click menu opens it, shows it in its folder or copies its path.
  A row of search controls in the same window runs `workspace::search` on a worker with match case,
  whole word, regular expression, file-name and except masks; hits are grouped under each file and
  a click opens that file at the matched line in the main editor, while the summary names files
  searched and those changed, missing, unreadable, binary or over the size cap, and a cancelled
  run keeps the hits it found.
  **Open selection**, **Search selection** and **Replace selection** then show the plan
  before it runs: how many files, how many bytes together, the first names, and for an open plan how
  many rows the 50-tab cap leaves out. **Apply** opens them through the same entry a tab and a drag
  use; a search plan hands the same list to Find in Files as its whole scope, so no folder is walked
  and the pattern is typed once there; a replace plan hands it to Replace in files, which counts the
  matches of every file it was handed before one byte changes and writes only on **Replace in these
  files** — the plan writes nothing itself, and giving up the choice gives up the count made
  from it. **Find duplicates in selection** plans the same way and, on **Apply**, hands the chosen
  files to Find duplicate files as its whole scope: no folder is walked, the hidden and name filters
  are not asked twice, and the comparison reads only the chosen bytes and shows what repeats without
  writing any of them. **Repair selection** plans the same way and, on **Apply**, opens Repair
  records with the chosen files already chosen: one patch list and one set of rules are previewed
  file by file, one repair run counts every file before it writes, and one shared ledger beside the
  first file undoes or replays the files the run changed.
  **Discard** keeps the choice. Above the rows the window prints the total bytes, the extension
  breakdown and when the manifest was written, and a filter row narrows the list by path or name,
  extension, minimum and maximum bytes and status word; **Clear filter** brings the whole list back.
  A shift-click takes only the visible rows between the two, while chosen rows hidden by the filter
  stay in the choice and the selection note says how many are hidden. The window's open state,
  manifest and filters are saved with the session and restored on the next launch. When
  the manifest itself is not there the window says so and offers to index a folder in its place,
  writing a fresh manifest beside the folder through the same atomic path. **Audit workspace** and
  **Audit selection** open the files on a worker, with a bar that fills as each file is answered,
  and list each one under the status word the CLI prints for the same condition. The chips above
  the list group the answer into the files that need a look, then one group per status, and a click
  on a line opens that file through the manifest's own root, at the line its first finding sits on
  when the checker gave one, with the same line in the row and the Markdown and JSON exports. A run
  holds 50,000 rows and counts the
  index past them, so the header says how many files were never opened rather than implying they
  passed; a run cut short keeps the rows it finished and says so in the Markdown and JSON exports,
  which go through the same temp path and space guard a save uses. **JSON schema findings** and
  **Use shape reference…** with **Clear** apply the same opt-in schema drift and shape checks to
  the window's audit, show them above the rows, and carry `schema` and `shape` in the exported
  JSON and Markdown. **Status:** this is the
  shipped CLI MVP of Workspace / Corpus mode plus the GUI browse, refresh, second-manifest diff,
  row-open and planned batch actions, which reach opening, searching, replacing, repairing records
  and duplicate comparison, and the audit of a whole manifest or of a chosen set of rows.
- **Lines only in this file…** (Search): the lines of one open file that occur nowhere in another,
  whatever their order, listed below the text with jumps, Save lines… and Copy lines; ignore
  timestamps and mask ids to compare two runs of a job. Works on files of any size (the other
  file's line hashes spill to disk past 25 million). `verilume only-in A B -t --mask RE`.
- **Log tools**: a **level bar** above logs (ERROR / WARN / INFO / DEBUG lines in the filter view,
  F8 / Shift+F8 to the next / previous error); **Search → Time histogram** (Ctrl+Shift+H), a bar
  chart of lines and errors per second, minute, hour or day, click a bar to go there;
  **File → Convert data → Merge logs by time…**, several logs in timestamp order with each line labelled in its
  file's colour. Timestamps: ISO 8601 with time zones, Unix seconds / milliseconds, syslog,
  Apache, Java and .NET formats with AM/PM; hovering a Unix time shows it as a date.
- **Follow an id**: request, trace, span and session ids on the caret's line (`request_id=…`,
  `"traceId": "…"`, bare UUIDs) show as chips in the status bar; a click or Ctrl+Shift+I filters
  the file to that id's whole log entries and shows when it was first and last seen, how long it
  took and how many errors it had. **Search → Id patterns…** edits the keys.
- **Trace waterfall** (Search → Trace waterfall…): the distributed traces of an OpenTelemetry
  export (OTLP JSON, as the collector's file exporter writes it), a Jaeger or Zipkin JSON export,
  or JSON log lines that carry a trace id, a span id and a duration or an end time. The traces
  are listed slowest first (or by errors, spans, start time; filtered by id, span name or
  service), and the chosen one is drawn as a waterfall: each span under its parent with a bar
  for when it ran, coloured by service and red for errors, spans whose parent is not in the
  file marked. ▸ folds a span's children; a click goes to the span's record (its id selected
  when a line holds many spans); **Filter the log to this trace** follows its id. The trace on
  the caret's line is chosen when the window opens. A 400 MB export of a million spans is read
  in about a second; `verilume-cli traces FILE [TRACE_ID]` lists the traces as CSV or prints one
  as a text waterfall. Plain text logs are not guessed at: a line without a duration and a
  parent span id says nothing about which call made which.
- **Log fields** (View, Ctrl+Shift+L): the caret's JSON Lines or logfmt (`key=value`) line as a
  key → value table that follows the caret (nested objects as `user.id`, escaped stack traces
  shown as lines). Each field can filter the file to its value or away from it, highlight it,
  or **count its values** over the whole file into a table (lines, share, first and last time).
- **Time range**: the search bar's **Time** button sets "from 14:30 to 14:35" (or ±30 s / ±5 min
  around the caret's line); Filter, Find All and the level bar then read only those lines, found
  with two binary searches instead of a full pass.
- **Message patterns** (Search → Message patterns…): the log's lines grouped by template —
  timestamps dropped, numbers, hex ids, UUIDs, IPs and paths replaced by `<n>`, `<hex>`,
  `<uuid>`, `<ip>`, `<path>` — with counts and levels, most lines first (the noise) or rarest
  first (the anomalies); a click shows only that template's lines.
- **Compare logs, before and after** (Search → Compare logs (before / after)…): two open logs,
  or two time ranges of one (before and after a deploy: `14:00`–`14:30` against `14:30`–`15:00`),
  side by side. A summary gives the lines, the time span and the number of message patterns on
  each side, and for web server logs the requests, the 4xx and 5xx rates and the p50, p95 and
  p99 request times; then every message pattern with its lines and share on both sides and the
  change in percentage points, biggest changes first, or only the patterns new in B or gone
  from A. A side without data for a number shows N/A, never 0. A click on a pattern shows its
  first line; **Copy as Markdown** / **Save as Markdown…** give the report
  (`verilume-cli compare-logs BEFORE AFTER`, or one log with `--a-to 14:30 --b-from 14:30`).
- **Web server and syslog formats**: nginx and Apache access logs (the common and combined
  formats, also with a virtual host first or more fields after them; a number of seconds there,
  as nginx's `$request_time`, is the request time), AWS Application and Classic Load Balancer
  logs, IIS logs (W3C extended: the `#Fields:` lines name the columns, also when they change in
  the middle of a file) and syslog (RFC 3164, also with RFC 3339 times as rsyslog writes them,
  and RFC 5424) are recognised from their first lines. **File → Convert data → Open log as table** splits such
  a log into a table with a column per field — method, URL, status, user agent, AWS's
  processing times, syslog's facility and severity — with access log times as ISO 8601, ready
  for sorting, statistics and pivots (`verilume-cli convert FILE --to csv`).
- **Log formats of your own** (File → Convert data → Log formats…): a regular expression with a named group per
  column, such as `(?P<time>\S+ \S+) \[(?P<thread>[^\]]+)\] (?P<level>\w+)\s+(?P<msg>.*)` for an
  application's log. The window tries the pattern on the open log as it is typed — the mistake
  in it, the columns, how many of the first lines match and the first rows split into the
  columns — and keeps the formats with the settings (Help → Export settings takes them along).
  A log whose first lines mostly match a saved format, and that is in none of the known formats,
  opens as a table with Open log as table, its columns serve field queries
  (`.level = ERROR and .logger = com.shop.Pay`), and `verilume-cli convert` and `query` read it
  the same way.
- **Web log report** (Search → Web log report…): one pass over an nginx / Apache, AWS load
  balancer or IIS log gives the requests by status code, the **top URLs** (requests, share, 4xx,
  5xx, bytes sent, mean and longest time), the **requests and 5xx errors per minute** with a
  chart, and the **1,000 slowest requests** with their times and clients. A URL filters the
  file to its requests, a minute or a slow request goes to its line, and each report opens as a
  table or is saved as CSV. A 1 GB log takes under 2 seconds (`verilume-cli report FILE`, or
  `--urls`, `--minutes`, `--slow` for one report as CSV).
- **Time gaps** (Search → Find time gaps…): every place where the next timestamp is at least N
  seconds later — or earlier, when the clock went back — largest first; click one to go there.
  The status bar shows **Δ** since the previous timestamped line for the caret's line. The same pass
  keeps their opposite, the **bursts**: runs of ten or more timestamped lines within a second of one
  another, which is one storm of events rather than a hundred rows to read. Both kinds are drawn on
  the scrollbar, as the **Scrollbar marks** entry describes. The list itself answers to the same
  scan: **Quiet** keeps it on the silences, **Burst** turns it to the storms, and neither needs a
  second pass over the file. A line with no timestamp of its own, like a stack trace, falls inside
  the burst above it without being counted as one of its events.
- **Find in files** (Search, Ctrl+Alt+F): the pattern in every `*.log` (or any pattern) file of a
  folder and its sub-folders, listed as `file:line`; click to open the file there. **Except** keeps
  names out of the walk in the same spelling — `node_modules; *.min.js` — and a folder named there is
  not entered at all. The results say how many names were left out, and a rule that left out nothing is
  named on a line of its own, because a folder whose name was typed one letter wrong looks exactly like
  a folder that was searched. **Open tabs only** searches the files already open instead of a folder —
  the sweep for "it is in one of these files on my screen" — through the same list and the same jumps;
  a tab with no file behind it is not searched, and clearing the tick returns the folder walk with the
  pattern kept. **Search → Find in open tabs** opens the dialog with the tick already on, or starts the
  sweep at once when the panel already holds a pattern. A workspace plan can arrive with its own
  list of files: the dialog then names how many it was given, searches exactly those and no folder,
  and offers one button back to the folder walk, because a scope a person cannot see is a result
  that misleads. The line under the count says which of the three scopes ran, so a folder the
  field still holds cannot take credit for hits it was never asked about.
- **Replace in files** (Search, Ctrl+Alt+H): the pattern and its replacement over every file of a
  folder whose name fits and which no **Except** rule holds back, or over a list of files handed
  over from the workspace window, where the list is the whole scope and no name rule is asked
  twice. *Preview* counts the matches and
  lists the files, because the work of a sweep is deciding what it lists: take a file out of the list
  and it keeps its bytes, its date and
  its owner, and a file open here with changes you have not saved is locked out — its text on disk is
  not the text you are looking at, and its own Save would write over the sweep. *Replace in these
  files* then swaps in each one through a temporary file and one rename, so a run that stops halfway
  leaves every file either as it was or as the run made it; each keeps its own encoding and the
  permissions it had — a sweep of a folder of private exports does not come back a folder anyone on
  the machine can read — and its old text goes to `<file>.bak` beside it unless that is unchecked.
  Files it will not write are named and passed over rather than guessed at: one that is not text, an
  archive such as a rotated `.gz`, one its owner marked read-only, and one another program changed
  while the run worked — a sweep of a thousand logs takes minutes, and a log is being written. Tabs of
  the files it changed are read again, so the text on screen is what the sweep wrote and not what it
  replaced.
- **Replace with a list of pairs** (Search → Replace with a list of pairs…): the whole correction
  list in front of you rather than the two fields of the search panel, a pair a line with a tab or
  `=>` between its halves and `#` notes and blank gaps left out — the same list
  `verilume-cli replace --pairs` reads, so a list written for a script runs here as it stands. The
  document is walked once for all of the lines, which is what a list of a hundred spellings wants:
  a pass each would read a 400 MB file a hundred times, and text one line wrote would be searched
  again by the lines after it. A plain line finds the text it was typed as — `(a)` asks for the
  three characters rather than for the letter `a` wherever it stands — and *The finding is a
  pattern* lets a line carry a pattern whose groups its own writing names with `${1}`. The list is
  read as it is edited, so the line that has no separator is named before the file is asked
  anything. *Count the matches* answers on a worker with *Stop* beside it and keeps to the version
  of the text it was made on; *Replace all* writes the way Replace All writes, as one undoable edit
  up to 50,000 replacements and the atomic on-disk rewrite beyond that, so one Ctrl+Z takes the
  whole list back.
- **Replacements kept undoable** (File → Save options → *Replacements kept undoable*, 1,000 to
  1,000,000 with 50,000 to begin with): the ceiling over the undoable path is a setting rather than
  a fixed 50,000, so a machine short of memory lowers it and a correction worth the undo stack
  raises it. Replace All, a list of pairs and Delete lines each measure themselves against it, and
  each answers with the number its own walk was measured against: a change made while a worker is
  running does not rewrite the offer its confirm window already makes. The number is kept in
  `state.txt` and travels with the exported settings.
- **Replace in files from a script** (`verilume-cli replace PATTERN REPLACEMENT -r DIR --in-place
  [--names '*.log;*.gz'] [--except 'vendor; *.bak'] [--bak] [--force]`): the same engine with the same
  passes reported per file, in prose or as `--json` records, and `--bak` copies that the next run passes
  over instead of spending the way back.
- **Saved searches** (★ in the search bar): a pattern with its options, `!` and column under a
  name, applied as a filter with one click.
- **Brackets and quotes pair themselves in code** (and JSON): `(`, `[`, `{`, `"`, `'` and, where
  they are strings, backticks get their partner after the caret when nothing but space or a
  closing character follows; a selection is wrapped instead; typing the closing one over its
  partner steps over it; Backspace between an empty pair removes both; Enter between `{}`,
  `[]` or `()` puts the closing one on its own line below an indented empty one, and after an
  opening bracket or a Python `:` the new line is indented one step more. A quote does not pair
  after a letter (`don't`), and a Rust `'` never does (lifetimes).
- **Toggle comment** (Edit → Toggle comment, Ctrl+/): the selected lines, or the caret's, get
  the language's line comment (`//`, `#`, `--`) at their common indentation, or lose it when
  they all have it; blank lines are left alone. XML and HTML get `<!-- … -->` around the lines.
  One undo step; the caret moves with the text.
- **Insert line above / below** (**Edit → Insert line above / Insert line below**,
  **Ctrl+Shift+Enter / Ctrl+Enter**): an empty line beside the caret's, carrying that line's own
  leading spaces and tabs, with the caret left on it past the indent so typing starts there —
  VS Code's keys. One press is one undo step, and a bare last line ends the file bare after the
  new line rather than borrowing a break that is not there.
- **Hash of selection** (**Edit → Hash of selection…**): the SHA-224 through SHA-512 digests of
  the selected bytes in lowercase hex, a line and a copy button each — what the digest commands
  under UltraEdit's Advanced and EmEditor's Convert menus are for, so a checksum read out is
  compared by looking. The digests are taken when the dialog opens; past 256 MB the banner sends
  you to **File → Properties…**, where the whole file's SHA-256 computes in the background.
  MD5 and SHA-1 are absent on purpose: their collisions are already built. Whole files run
  headless as `verilume-cli hash FILE... [--algo sha256|all]`, printed as shasum prints them.
- **Right-click menus**: in the text, the clipboard commands, highlighting and filtering by the
  selection or the word at the caret, and submenus for the text tools, bookmarks and folding; on
  the line numbers, whole lines (cut, copy, delete, duplicate) and bookmarks. A click outside the
  selection moves the caret there. In the table, a cell's value to copy or filter by, and on a
  row number the whole record.
- **Multiple cursors**: Ctrl+D adds the next occurrence of the selection, Alt+F3 selects all
  of them, Ctrl+Alt+Up/Down add a cursor on the line above or below, Alt+Shift+I splits the
  selection into lines, Ctrl+click and Alt+click add a cursor; typing, paste, Backspace,
  Delete, Enter and Tab change the text at all of them, and the arrows (by words with Ctrl)
  move them all.
- **Matching brackets and tags** highlighted next to the caret; Ctrl+] jumps to the partner.
  **View → Marks → Show spaces and tabs** shows them as `·` and `→` (on or off for code and for other
  text separately); **View → Marks → Show line breaks and end of file** marks LF / CRLF / CR as `↓` / `↵` /
  `←` and the end of the file as `[EOF]`.
- **JSON and XML**: **View → View mode → Structure** (Ctrl+Shift+J), an outline opened node by node (fine for a
  root array of millions of items, or an XML element tree), jumping to a path like `$.items[1234].id`
  (or `/catalog/item[1234]/price`) and copying the
  path at the caret; **View → View mode → Open JSON Lines as table**.
- **Folding**: View → View mode → Folding ▸ Fold (Ctrl+Shift+{) folds the object, array or XML element at
  the caret into one row with a "… 1,234 lines …" chip (a click opens it again); Fold all at
  level 1 or 2 folds a JSON document's values at that depth. The ranges are found in the
  background, so folding the root of a multi-GB array does not block.
- **JSON path in the status bar**: `$ › items › [1234] › city` for the value at the caret, live
  as it moves; a part jumps to that parent, a right-click copies the path. Deep in multi-GB files
  it is found from checkpoints one background pass records every 8 MB.
- **Field queries** (the search bar's **{}**): one query for every structured log, in the filter
  view — JSON Lines by their keys (`.level == "error" and .duration > 500`, `.user.id = 42`),
  logfmt (`key=value`) lines the same way, and web server and syslog logs by their columns
  (`.status >= 500 and .method = POST`). Conditions: `==`, `!=`, `<`, `>`, `<=`, `>=` (as numbers
  when both sides are numbers, as times when the value is a time: one without a date compares
  with the time of day, so `.time >= 10:00 and .time < 11:00` is an hour), `in (a, b, "c d")`,
  `contains`, `~` (a regular expression), `exists` and `missing`, joined with `and`, `or`,
  `not` and parentheses (`and` binds tighter). A mistake is shown with the character it is at
  (`verilume-cli query FILE -q …`, also as `jsonl`).
- **SQL dump tables** (File → Convert data → SQL dump tables…): a mysqldump (MySQL, MariaDB), a pg_dump in
  plain format or an SQLite `.dump`, read in one pass (about 1 GB a second): its tables with
  their rows (INSERT rows or COPY lines) and sizes, in the dump's order or largest first. A
  click goes to a table's CREATE TABLE. **Save this table as…** (or several checked tables as
  one file) writes everything of those tables — DROP and CREATE, the rows, the keys and indexes,
  the triggers, and for PostgreSQL the sequences they own and the foreign keys added after the
  data — with the dump's opening and closing settings and what it defines before its tables
  (a trigger's function, a column's type), so the file restores on its own; or opens it in a
  tab. **Split into a file per table…** writes files that restore the whole dump in the order of
  their names: `NAME.0-before-tables.sql`, `NAME.1-TABLE.sql` per table,
  `NAME.2-after-tables.sql` (views, routines, events, foreign keys). Strings, quoted names,
  comments, MySQL's `/*!…*/` and `DELIMITER`, PostgreSQL's dollar quotes and COPY blocks are
  understood, so a `;` in a string ends nothing (`verilume-cli sqldump`).
  **A table's rows** (right-click a table): its INSERT values or COPY lines split into columns
  named by its CREATE TABLE (or the INSERT's or COPY's column list; `column_1`… when the dump
  names none), with strings unescaped and NULL kept apart. **Show its rows** puts the first 100
  in a grid under the list; **Open its rows as a table** opens them all as a CSV table; **Save
  its rows as CSV… / JSON Lines…** writes them (NULL empty in CSV, `null` in JSON, numbers of
  number columns as numbers), about 120 MB of dump a second. Nothing is executed
  (`verilume-cli sqldump FILE rows TABLE [--format jsonl] [--limit N]`).
- **Parquet and Arrow files**: a Parquet file (`PAR1` at both ends), an Arrow IPC file (Feather
  v2, `ARROW1`) or an Arrow IPC stream (`.arrows`, `.arrow`, `.feather`, `.ipc`) opens as a table
  of its rows: they are written as CSV into a temporary copy (like an unpacked file) that opens
  once its first megabyte is there, the rest appearing as it is read, with progress and Cancel.
  The copy is read-only, its banner and the READ-ONLY tooltip say nothing is written back to the
  Parquet or Arrow file, the info window says it reads only the footer, and the session remembers
  the file.
  Values are written the way Arrow formats them: times in their own zone
  (`2026-12-08T15:00:00+05:00`, `…Z` for UTC), decimals exact, binary as hex, lists, structs
  and maps as text (`[1, 2]`, `{x: 1, y: a}`), NaN and infinities as words (null in JSON Lines,
  which has no such numbers), nulls empty. Every Parquet codec (Snappy, gzip, Brotli, LZ4,
  Zstandard), data pages v1 and v2, dictionaries, and compressed Arrow buffers (LZ4, Zstandard)
  are read. **File → Parquet / Arrow file info…** reads only the footer: the rows, row groups
  and size; each top-level column with its Arrow type, nulls and min / max (from the statistics
  of every row group, where the file has them); how Parquet stores each leaf column
  (`tags.list.element`: physical and logical type, compression, compressed and uncompressed
  size, nulls); the row groups (an Arrow file's record batches) with their rows and sizes; the
  key-value metadata (such as pandas' and `ARROW:schema`) and the schema as Parquet prints it,
  all copyable as text. The checked columns open in a new tab as a table (only those columns
  are read) or as JSON Lines, nested values kept as JSON objects and arrays; such a tab is not
  reopened by the session. Rows are read a row group at a time, in batches of up to 8,192 rows,
  so memory stays flat: a 100 MB file of 10 million rows becomes 1.3 GB of CSV in about 7
  seconds with about 35 MB of memory. A damaged or truncated file is an error that says so,
  never a crash (`verilume-cli parquet FILE [--json]`, `--rows`, `--jsonl`, `--columns A,B`,
  `--head N`, `-o OUT`). Parquet and Arrow support is the `parquet` Cargo feature, on by
  default; a build without it says so when such a file opens.
- **A SQLite database read as it is stored** (`verilume-cli sqlite FILE [info | tables | rows
  TABLE]`): the file's own bytes, with no SQL run and no SQLite library linked in. `info` says the
  page size, the reserved space, the encoding, how many pages the database has and what its schema
  holds; `tables` writes every table, index, view and trigger as CSV with its root page, its own
  columns and its CREATE statement; `rows TABLE` writes that table's rows as CSV with a header,
  NULL empty, or as JSON Lines with `--format jsonl`, `--limit N` stopping at N rows. Column names
  come from the CREATE TABLE rather than from a guess, so a table made by one CREATE and widened by
  `ALTER TABLE ... ADD COLUMN` still reads with its later columns named. A record holding fewer
  values than the table has columns takes its defaults, and a blob comes back as hex because a blob
  has no text to show. Overflow pages are followed, so a value longer than a page arrives whole,
  and an interior page is walked in the file's own key order, so 400 rows come out as 400 rows in
  order rather than in the order their pages were written. Pointer map pages, which an auto-vacuum
  database inserts, are counted out of the way, and the lock-byte page past a gigabyte is not a
  page of data either. A file that lies about itself — a page count running past its bytes, a
  header naming a page size it does not have, a b-tree returning to a page it already read — is
  refused with what was found rather than looping or reading past the end of a map. A WITHOUT ROWID
  table, an index and a view have no rows to browse, which is said as the reason and not as a
  failure. A `-wal` file beside the database is read along with it, because a database that is open
  somewhere else lags behind its own log: the rows, and often the whole schema, are in the log
  alone, so a reader of the file sees an empty database. Only the frames a transaction finished are
  used, since a frame names the size of the database it leaves and the ones that name no size belong
  to a transaction that never ended, and the walk stops at a frame whose salts name an earlier round
  of the log rather than this one; `info` says how many frames rewrote how many pages and how many
  were left out. A log that is not one, or one written for pages of another size, is named with that
  reason and the file is read alone. Exit code 1 when a table has no rows.
- **The same database in a window** (File → SQLite database…, on a tab whose file is one): what its
  header says, then every table, index, view and trigger with the columns its CREATE TABLE declares
  and the page its b-tree starts at, a log beside the file counted into both. A click shows an
  object's statement; right-click a table for its first 100 rows in a grid, for all of its rows as a
  table of its own, or to save them as CSV or JSON Lines. A WITHOUT ROWID table, an index and a view
  stay in the list with the reason they have no rows, their row actions greyed rather than hidden;
  the window says it parses the database pages and writes nothing back to the file, and a grid that
  shows only the first 100 rows says so, with the rest one click or one save away.
- **Convert**: a JSON array to JSON Lines and back, and logfmt (`key=value`) logs to a table
  (File → Convert data → Open log as table, `verilume-cli convert`).
- **Check JSON** (Search): strict checking of a JSON document or of JSON Lines line by line, with
  the problems listed and clickable (`verilume-cli validate`). A **Chat records** box checks each
  JSON Lines record as a conversation: `messages` with known roles and well-formed content, array
  content parts, assistant `tool_calls` and `tool_call_id`, ShareGPT `conversations`, or the legacy
  `prompt`/`completion` pair, and `verilume-cli validate FILE --chat` does the same from the
  console. **Save fixed copy…** writes a JSON Lines document with its usual syntax dirt repaired
  line by line: comments (`//`, `#`, `--`, full-width `＃` and `/* ... */`; a `//`
  that begins a double-slash path such as `//server/share` or `//cdn.example.com/app.js`
  stays in the value), trailing commas
  (before a closing bracket
  or after a value), repeated commas outside
  strings, runs of trailing semicolons after a value, semicolons inside objects and arrays
  written as commas or dropped before a closing bracket, a leading comma or semicolon at the
  start of an object or array dropped, missing commas
  between members or elements, missing colons or `=` / `=>` separators after keys, missing
  closing braces, brackets or parentheses at the end of a line when the rest reads as JSON,
  and bare identifier values (including letters from other scripts, hyphens, apostrophes
  between letters, dots, `@` and `+`, unquoted shell commands with flags, paths, quoted
  arguments (single-quoted shell tokens kept single-quoted, including options after a colon
  such as `git log --pretty=format:'%h %s'` or with a space `cmd --opt: 'a b'`, and option
  or assignment colons before another token such as `awk -F: -v x=1 '{print $1}'` and
  `awk -F, -v OFS=: '{print $1}'`, IPv6 addresses such as `ping -c 1 ::1` and
  `echo 2001:db8::1`, colon-bearing shell words such as `echo foo:bar`,
  `docker pull nginx:latest`, `git show HEAD:file.txt` and
  `cp //server/share/file /tmp/`, trailing and separating `--` in commands
  (`ls --`, `git log --`, `ls -- "file"`, `ls -- /tmp`, `tar -- directory`,
  `./deploy.sh -- prod`, `ls --, "ok": true`; a single plain word such as
  `hello -- comment` still sheds its comment), spaced colon phrases such as
  `echo key: value` and `echo note: check logs` (an unquoted word followed
  by a colon, space and word stays in the command, while a quoted key or a
  `true` value after the colon still starts a member), letter-prefixed options such as
  `awk -F',' '{print $1}' file` and `grep -F'foo bar' file`, escaped apostrophes
  such as `echo 'it'\''s'`, ANSI-C quoted words such as `echo $'it\'s'` (also inside
  expansions: `echo $(printf $'it\'s')`, `echo ${A:-$'it\'s'}`, and after a colon:
  `cmd --opt:$'a b'` or with a space `cmd --opt: $'a b'`), and attached quotes such as
  `echo foo"bar"` and `echo foo'bar'`), double-quoted shell
  arguments with command substitutions or parameter expansions (`cd "$(dirname "$0")"`,
  `echo "${HOME:-"fallback"}"`), shell globs (`ls *.log`,
  `cat file?.txt`, `ls [ab]*.log`), shell conditionals and test brackets
  (`if [ -f a ]; then echo yes; fi`, `while [ -f a ]; do rm a; done`,
  `[ -f a ] && echo yes`, `[[ $x == a* ]]`,
  `[[ $path =~ ^/usr/(bin|sbin) ]]`), negated shell commands (`! grep -q foo file`,
  `! [ -f a ]`, `! pwd`, `! true`), shell `case` statements
  (`case "$x" in a) echo a;; b) echo b;; esac`), brace placeholders
  (`find . -exec rm {} \;`), brace groups and function bodies
  (`function foo { echo hi; }`, `foo () { echo hi; }`,
  `foo() ( echo hi )`, `{ echo a; echo b; }`), array assignments
  (`array=(a b c)`, `arr+=(more)`), brace expansions
  (`echo {a,b,c}`, `mkdir -p /data/{raw,processed}`, `echo {1..5}`), semicolons after
  brace and parameter expansions (`for i in {1..5}; do echo $i; done`, `echo ${HOME}; echo x`),
  comma-bearing shell words and assignments (`echo a,b`, `cp a,b c`,
  `IFS=, read -ra parts <<< "$line"`, `export IFS=,`), delimiter option
  arguments (`cut -d, -f1 file`, `cut -d: -f1 file`),
  semicolon chains into test commands
  (`echo a; [ -f b ]`), chained literal commands (`true && echo ok`),
  pipes, redirects (`echo hi > out.txt`, `cat < in.txt`),
  `;` / `&&` / `||` command chains, `--` separators,
  compact shell operators without spaces (`a&&b`, `foo||bar`, `echo a&&echo b`,
  `true||false`), parenthesized subshell commands (`(cd /tmp && ls)`, including after `&&`,
  `||`, `;` and `|`), arithmetic commands (`((i++))`, `((count++)) && echo ok`), C-style
  for loops (`for ((i=0; i<10; i++)); do echo $i; done`, including empty
  headers such as `for ((;;)); do break; done`), dot and colon
  builtins (`. env.sh`, `while :; do sleep 1; done`, `: > out.txt`), command
  substitutions (`$(date)`), backtick command substitutions
  (``echo `date` ``), shell assignments (`x=$(date)`, `PATH=$(pwd)/bin:$PATH`,
  `FOO='a b'`), quoted shell assignment chains (`FOO="a b"; echo "$FOO"`,
  `x="a b"; y="c d"; echo "$y"`), backslash-escaped shell tokens (`echo a\;b`,
  `echo C:\\temp\\file`), parameter expansions (`${HOME}/bin`) and process substitutions
  (`<(sort a)`)
  (`kill -9 1234`, `echo a; echo b`, `find . -name '*.log'`, `git status --short`,
  `git checkout -- file.txt`, `curl -s https://example.com`,
  `FOO=bar npm test`), and
  unquoted dates and times, including a date and time split by a space (`2024-01-01 12:30`,
  `01/02/2024 12:30`), slash- or dot-separated dates (`02.01.2024`, `2024.01.02`),
  month-name dates (`2 Jan 2024`, `Jan 2, 2024`, `2 Jan 2024 12:30`), times with a
  spaced AM/PM marker
  (`12:30 PM`, `9:00 a.m.`, `12:30 PM EST`) and a spaced upper-case zone (`12:30 UTC`),
  UUIDs, URLs (including protocol-relative
  `//cdn.example.com/app.js`), local file
  paths (absolute, relative, home `~/`, double-slash `//server/share` and Windows drive
  paths, with backslashes escaped), percentages (`50%`, `50 %`, `-3.5%`, `20% off` and
  `10% per year`), `host:port` endpoints such as
  `api.example.com/v1/users` and `localhost:8080/health`, durations (`12ms`, `1.5s`,
  `350µs`), spaced durations (`5 minutes`, `2 days ago`), numeric-led prose phrases
  (`10 out of 10`, `2 slices of bread`, `3 retries remaining`, `1 in 10`, `3 times faster`),
  byte sizes
  (`10KB`, `1.5MB`, `2GiB`, `512B`), spaced units (`30 °C`, `60 mph`, `10 KB`,
  `50 Mbps`, `60 km/h`, `5 m/s`, `10 MB/s`), measurement units such as
  temperatures (`30°C`, `-5°C`, `98.6°F`, `90°`, `30℃`, `98.6℉`), mass and length (`10kg`,
  `5cm`, `10km`), speed (`60mph`), power and voltage (`100W`, `5V`), frequency (`60Hz`),
  pressure (`101kPa`) and data rates (`50Mbps`), dimensions such as `1920x1080` and
  `3840×2160`, currency amounts such as `€20`, `$19.99`, `-$5`, `$1,299.99`, `100USD`,
  `USD 100`, `99¢` and `25gbp`, phone numbers such as `+1-555-123-4567`,
  `(555) 123-4567` and `555-123-4567`, and HTTP status phrases such as
  `200 OK` and `404 Not Found`, bracketed IPv6 endpoints such as `[::1]`, `[::1]:8080`
  and `[::1]:8080/health`, query-like values containing `=` such as `a=b&c=d` and `page=2`,
  colon messages such as `ERROR: failed` and `note: check logs`, marker-bearing values such
  as `C#`, `F#`, `foo#bar` and `foo//bar` (a `#`, `＃` or `//` attached to a word stays in
  it; an attached `/*` leaves the line unreported), slash-bearing values such as `1/2`,
  `text/plain`, `Mozilla/5.0` and `foo/bar` (a token with a slash, not ending in it and
  without a colon, and full `Mozilla/5.0 (...)` user-agent strings with balanced
  parentheses and semicolons kept), hash values such as `#urgent`, `#123`, `#ff00aa` and
  `＃tag` (a `#`
  or `＃` directly before a word or digit after a colon, or after `[`, `(` or a comma inside
  an array or tuple, stays in the value; other `#` and `＃` markers start comments),
  words ending in `!` or `?` such as
  `done!` and `retry?`, and IPv4, MAC or IPv6 network addresses)
  inside objects or arrays, including runs of words separated by spaces or tabs in an object
  value written as one quoted string with tabs escaped
  when the rest of the line is
  plain JSON,
  Python `True`/`False`/`None` and tuple literals (`()` and `(1, 2)` as arrays, `(1,)` as a
  one-element array, `(1)` unwrapped), JavaScript `undefined`, SQL uppercase `TRUE`/`FALSE`/
  `NULL`, Ruby `nil` and symbols (`:ok`, `:"in progress"`), `NaN` (also signed), lowercase
  `nan`/`inf` and infinities, loose numbers (`+1`, `.5`, `1.` and `1.e2` normalized to plain
  JSON), all with optional spaces after a leading sign or a full-width `＋`/`－` sign, integer
  parts with leading zeros
  (`007` written as `7`), radix integers (`0x1F`,
  `0b101`, `0o17` up to 128 bits written in decimal), digit
  separators (`1_000`, `0xFF_FF` written without underscores), numeric type suffixes
  (`1.5f`, `2D`, `3L`, `10u`, `4m`, `5n`, Rust widths `2u32`/`2.0f64`, C forms `10UL`/`3LL`
  written without the suffix), single-quoted
  strings, Python-prefixed strings (`b`, `u`, `f`, `r`, `rb`/`br`, `fr`/`rf`; raw strings keep
  backslashes literal), backtick template strings (written as JSON strings), smart-quoted
  strings (`“…”` / `‘…’`), full-width commas, colons, semicolons, equals signs, braces,
  brackets, parentheses and quotation marks outside strings (`，`, `：`, `；`, `＝`, `｛`, `｝`,
  `［`, `］`, `（`, `）` written as ASCII, `＂…＂` and `＇…＇` as JSON string delimiters),
  full-width digits, plus,
  minus and decimal point (`０`–`９`, `＋`, `－`, `．` written
  as ASCII), horizontal Unicode spaces (`U+00A0`, `U+1680`, `U+2000`–`U+200A`, `U+202F`,
  `U+205F`, `U+3000` written as ASCII spaces),
  unescaped double quotes inside double-quoted strings, unescaped apostrophes between letters
  inside single-quoted strings, objects whose bare keys are identifiers, numbers or
  signed numbers (letters from other scripts, hyphens, dots, `@` and `+` allowed) or runs of
  words separated by spaces or tabs before a colon, raw control
  characters, `\'`, `\xHH`, `\UXXXXXXXX` and `\u{...}` escapes, unknown escapes keeping their
  backslash, and per-line byte order marks (also after leading spaces or tabs), while valid and
  blank lines
  are copied byte for byte, comment-only lines are removed, and an unfixable line stays as it was; `verilume-cli jsonl-fix FILE...
  [-o OUT | --in-place [--bak] [--force] | --dry-run] [--json]` does the same in the console,
  with `--unwrap` also turning a JSON string that wraps a single-line object or array back into
  that value, and
  reports the fixes and lines still invalid on stderr, and exits 1 when any line remains
  invalid. Writing in
  place goes through a temporary copy and refuses a read-only file or one another program changed
  during the run unless `--force` is given (`--bak` keeps the old copy). `--dry-run` reports the
  same counts and lists without writing anything, over one file or a whole folder. A batch of
  `FILE`s or a folder (`-r DIR` with optional `--names` and `--except`) is repaired in place in
  one run; `--dry-run` previews the batch without touching a file; Verilume's own work files
  (`.verilume.tmp`, `.bigtext.tmp`, `.bak.tmp`, `.bak`) are skipped, a file that fails is
  reported while the rest continue, each changed or still-invalid file is named, and a closing
  totals line counts files and fixes; exit code 2 means a file failed. With `--quarantine BAD` on
  one file repaired to `-o OUT` or `--in-place`, lines that stay invalid are written to `BAD` as
  JSON Lines records of `line`, `at`, `message` and `text` and left out of the repaired output, so
  the clean part is usable while the bad lines stay auditable with their source position; a clean
  file still writes an empty sidecar, a batch or `--dry-run` refuses the switch, the sidecar refuses
  a read-only file, and the exit code is 0 when every invalid line was quarantined. In a batch
  with `--in-place`, `--quarantine-dir DIR` writes one `<file name>.bad.jsonl` sidecar per file
  into `DIR`, replacing stale sidecars (a clean file gets an empty one), skips `DIR` when a
  recursive run discovers files, and refuses duplicate file names, a sidecar that would land on an
  input, `--quarantine` or `--dry-run`. `--json` adds `quarantine` and `quarantined` to the
  record. **`--ledger FILE`** records every in-place repair in a portable line-fix journal at
  `FILE`, appending one entry per changed file before its target is replaced; it needs
  `--in-place` and refuses `--dry-run`. Each entry stores the target path relative to the journal,
  before and after SHA-256 digests and only the changed byte ranges, so a journal stays small for
  large files, and a quarantine sidecar written with the repair is named in the entry with its
  own digest. The journal may not be a file being repaired, and a recursive batch leaves the
  journal itself out of its scan. **`--revert JOURNAL`** restores the files recorded in a journal
  in reverse order, checking each target's digest before writing and refusing an entry whose
  target has changed since the repair; a sidecar it wrote is removed when it is still as written
  and kept when another program changed it, and a refused target keeps its sidecar. It accepts
  only `--dry-run` (which reports what would be restored and writes nothing) and `--json`,
  refusing target files, repair flags, recursion, names, quarantine and output options. It reads
  journals from `jsonl-fix`, `csv-fix` and the repair workshop window, so entries of both formats
  can share one journal; each restoration appends an undo record, so a second `--revert` reports
  entries as already undone and exits 0. The exit code is 0 when every entry was restored or
  already undone, and 2 when an entry is refused or the journal cannot be read. `--json` writes
  the same counts as one record per file and, for a batch, a closing total record on stdout, and
  goes with `--dry-run`, `-o OUT` or `--in-place`.
  `verilume-cli validate FILE...` or `validate -r DIR [--names PAT] [--except PAT]` checks a batch
  the same way: every file is checked as the kind it looks like (CSV / TSV, JSON or JSON Lines,
  with `--chat` for chat records), each problem carries its file name in front, a file that cannot
  be read is reported while the rest continue, work files are skipped, and closing counts on
  stderr say how many files were clean, had problems, were skipped or failed along with the total
  problems listed; exit code 2 means a file failed.
- **CSV / TSV quote repair**: `verilume-cli csv-fix FILE... [-o OUT | --in-place [--bak] [--force] |
  --dry-run] [--json]` streams a CSV / TSV file and rewrites only the fields whose quote syntax
  the format cannot read back: a quote inside an unquoted field, text after a field's closing
  quote and a quoted field left open at the end of the file; every other byte, line endings,
  the file's encoding and other fields are copied as they are. A record whose field count differs
  from the table's is counted and listed, not rewritten, and `--quarantine BAD` moves those records
  to an auditable JSON Lines sidecar naming `line`, `at`, `got`, `want`, `message` and `text`, so
  the repaired file is clean while the bad records stay inspectable; in a batch with `--in-place`,
  `--quarantine-dir DIR` gives every file its own `<file name>.bad.jsonl` sidecar under the same
  rules as `jsonl-fix`. `--delimiter`, `--quote`,
  `--skip`, `--header` and `--no-header` describe the table, and `--dry-run`, guarded `--in-place`
  (`--bak`, `--force`), batches (`FILE...` or `-r DIR` with `--names` and `--except`) and `--json`
  records with a closing total follow `jsonl-fix`; exit code 0 means every record has the table's
  field count afterwards or every differing record was quarantined, 1 means any still differs and
  2 an error or a failed file. **Save fixed
  copy…** in **Check rows…** writes the same repaired copy from the window for the CSV / TSV
  document being checked, refusing to overwrite a file that is open. `--ledger FILE` records
  in-place repairs in the same line-fix journal as `jsonl-fix`, and `--revert JOURNAL` restores
  files recorded by either command or the repair workshop window under the same rules; for
  example, `csv-fix data/dirty.csv --in-place --ledger fix.jsonl` adds to the journal
  `jsonl-fix` writes, and `csv-fix --revert fix.jsonl` restores both formats.
- **File → JSON/CSV repair workshop…** is the same repair engine behind one window for folders
  and chosen files: it discovers JSON Lines and CSV/TSV targets, leaving out Verilume's own work
  files, the journal and the quarantine folder, and **Include subfolders**, **Names** and **Except**
  narrow the walk. **Scan** lists the targets and what was skipped, **Preview** reports every file
  and its repairs without writing anything, **Apply** repairs the files through temporary copies and
  requires a **Journal** path, and **Undo** restores the files recorded in that journal.
  **Quarantine folder** writes each file's bad lines or records to a sidecar under that folder,
  keeping the target's relative layout, and the window carries the console's other options:
  **Unwrap JSON strings**, **Keep backup (.bak)**, **Overwrite existing files and sidecars**,
  **Skip lines before the table**, **Quote**, **Delimiter character** and **Header**. Per-file rows
  show **Changed**, **Would change**, **Clean**, **Refused** or **Cancelled** with record and repair
  counts, and totals count files and records; a refused or cancelled row keeps zero counts.
  Background jobs show progress and **Cancel**, and a run cut short keeps the rows it completed
  instead of reporting the whole folder as done. **Save report…** writes the newest preview, apply
  or undo result as a redacted Markdown and JSON pair, with per-file inputs, reasons and quarantine
  outcomes, and an undo row reports **Restored**, **Already restored**, **Would restore**,
  **Refused** or **Blocked** beside the sidecar's outcome. The window's interface text is
  translated into every shipped language.
- **Evaluation-set near-duplicate and leakage check**: `verilume-cli eval-check EVAL`
  checks JSON Lines evaluation records for near-duplicates, and `--against TRAIN` names the
  evaluation records that also appear in a training file. The text is read from `messages`,
  `conversations`, `prompt`/`completion`, `instruction`/`input` or a common field such as `text`,
  `question` or `input`, with `--field PATH` for another field (dotted for nested values); records
  are streamed through a MinHash sketch and banded-LSH index rather than held in memory. Each pair
  is reported with both lines, offsets and an estimated similarity at or above `--threshold` (0.8,
  from 0 to 1); `--top N` cuts the text list (10) while `--json` writes a record per pair and a
  closing total. `--keep OUT` writes the evaluation file again with matched records left out and
  every other line copied byte for byte; a record is compared only with earlier kept records (or
  with the training records under `--against`), and the report names the lines kept and records
  dropped. `--keep-train OUT`, which needs `--against TRAIN`, does the symmetric job on the training
  side: it indexes `EVAL`, streams `TRAIN`, writes the training file without the records that match
  `EVAL`, copies every other line byte for byte, and counts the training lines kept and records
  dropped. It exits 1 when any pair is found and 2 when no record held text to compare.
  Several `EVAL` files, or every file `-r DIR` reaches (limited by `--names`, cleared by
  `--except`), are checked in one run: each file's report is printed in turn, work files are
  skipped, a file that cannot be read is named while the rest continue, and closing counts on
  stderr give the files and total matches, and `--json` closes the batch with a
  `{"status":"total",...}` record of the same counts and matches. `--keep`, `--keep-train` and
  `-o` write one file and are refused for a batch; the exit code is 2 when a file failed.
- **Repair records in bulk**: `verilume-cli repair TARGET --patches PATCH --in-place --key id`
  writes corrected records back into a JSON Lines file by key. Each line of the patch replaces
  only the fields it names in the record it names, so key order, escapes, numbers, the other
  fields, the lines that are not records and the file's own line breaks stay byte for byte. A field
  a patch adds joins at the end in the record's own spacing, which is read from that record's last
  member rather than assumed, so a file written with room after its commas and colons is still one
  after a round — and an undo takes the added member and its separator out, leaving those bytes
  behind as it found them. A key two records share, a patch that disagrees with itself and a record
  that names a field twice are
  left alone, counted, and said in the line that counts the run. The result is read back and checked
  before the file is swapped, a file
  the system marks read-only is not swapped at all unless `--force` says so,
  `--ledger FILE` records every change so `--revert LEDGER` puts the old values back and `--replay
  LEDGER` puts the values its rounds left back on, `--dry-run`
  reports without writing, and running a repair again changes nothing. The report names the shape a
  round moved too: the fields it put into records that never held them, and the ones an undo took
  out again, each with the records it happened in. `--json` says them as `added_fields` and
  `removed_fields`, and marks every change `added` so a field the record lacked is not read as one
  that held `null`. The keys a run could not find and the fields it refused are named twenty deep
  and then counted, because a round written against the wrong file has a line for every record; each
  of them names the file and line that asked for that field, which with merged rounds is the round
  that spoke of it and not the one where the record was first named — a patch file, or the ledger an
  undo was read out of — so the stale round of six is the one a campaign reopens.
  A records file kept packed — **`.jsonl.gz`, `.zst`, `.xz`, `.bz2`** — is repaired where it stands:
  the run reads the records through the container and swaps back a file packed the same way, so an
  archive costs a campaign no unpack step and `--bak` of one is the packed file as it was. A patch
  file packed the same way is read for its corrections, an output whose name promises no container
  unpacks the records on the way out, and the container is taken from the bytes rather than the name,
  so a repair of records never repacks a plain file that happens to carry a `.gz` ending. A ledger
  takes its rounds by appending, so `--ledger` refuses a packed name; `ledger --merge
  -o campaign.jsonl.gz` writes a whole file, which `--revert` then reads like a plain ledger.
  The rounds of a campaign can also be named at once: **`--patches` repeated for each patch file**
  merges them into one set of corrections before the records file is read, so five rounds cost one
  pass over a large file instead of five, and two patches that say different things about one field
  of one record are refused with both files and both lines named instead of settled by the order
  they were read in. The refusal reports the whole set rather than the first the read came to: the
  count of the fields and the records they belong to, up to twenty of them quoted with each side's
  file, line and the value it wanted, all of them under `--all-findings`, and with `--json` one
  `{"disagree": …}` record each, its `said` array holding every value the rounds asked for. A field
  three rounds want three ways is one entry naming three sides, because it is one field to settle.
  **`--revert` repeated for each ledger** undoes all of those rounds of a file with a single
  write, oldest recorded value first, and refuses ledgers written with another key, since one
  write cannot find the records of both. A campaign that keeps its rounds in the ledger it chose,
  rather than in one each file owns, has an undo that answers for one records file: the entries say
  which file each change came from, so the value an earlier round left in a sibling is never written
  here, and the run names on stderr the files it held rounds for and left standing. Asked about a
  file none of several named files is, the revert says so and names them instead of restoring nothing
  and reporting a verified round; a ledger of one named file still answers for a copy or a renamed
  file, which is how a round is checked after the folder moved.
  **`--all-files`** is the undo of a whole campaign: it takes no TARGET, asks the ledgers which files
  they hold rounds of, and writes each of them back with a pass of its own, printing the report of
  each under the file it counts. One reading of the ledgers serves the whole run, so what a campaign
  costs to take back is the entries its rounds hold rather than the files they are spread over.
  It refuses `-o` and needs `--in-place`, `--dry-run` or `--verify`,
  because the records of several files cannot come out of one stdout as though they were one stream.
  A name the ledger spelled from another folder is looked for beside the ledger that recorded it,
  which is a campaign read back from its own folder, and a file that cannot be found is skipped with
  its name said rather than written. The run exits 1 when any file was left standing, so a campaign
  that came back except for one does not read as though all of it had.
  **`--replay LEDGER`** reads the same rounds the other way: an undo writes back what the oldest round
  found there and a replay writes what the newest round that spoke of each field left there, taking out
  the field the newest round took out. That is the half a patch read the ordinary way cannot carry — it can
  say what a field is to be told and never that a field is to go — so the drift made of a column a round removed,
  which an ordinary `ledger --files --patch-dir` can only count back, has an answer that needs nothing but the
  ledger the campaign already left behind: no patch kept, no round remembered, one command. `--merge-patch`,
  below, is the same drift answered as a patch instead, for a campaign that reconciles by folder. It is
  repeated per ledger like `--revert`, with the newest value winning, and takes its corrections and its
  key from the ledgers, so `--patches`, `--patch-dir`, `--key`, `--merge-patch` and `--revert` are refused in
  the same run because one
  command reads a ledger one way. Unlike an undo it accepts `--no-add`, since a replay writes what a
  round chose to write and a field the records lost should be reported rather than quietly grown back.
  `--dry-run`, `--verify`, `--in-place` and `--all-files` are the same questions, `--json` names the
  ledgers under `replay`, the counts line says `replayed` where an undo says `restored`, and running it
  again changes nothing.
  Several **TARGET** files at once is the same walk in the other direction, because one patch set
  commonly corrects a folder of corpora: each file is repaired with a write of its own, its report is
  printed under the file it counts, and its rounds go into the one `--ledger` the command names — the
  ledger `--all-files` then walks back. **`--revert`** naming several files puts each of them back
  apiece from that same ledger and refuses one whose rounds the ledgers do not hold, so the rounds of
  one file are never written into another; told about only some of the files a ledger speaks of, the
  run names the rest as left standing. Such a run refuses `-o` and needs `--in-place`, `--dry-run` or
  `--verify`, and a TARGET that is not there is said before any file is written, so a mistyped last
  name costs the campaign nothing. `*` and `?` reach the records files the way they reach the patches —
  in a folder name too, with `**` for any depth (`rounds/w*/*.jsonl`, `data/**/rec.jsonl`), a folder
  whose name begins with a dot excepted — and a file two names both match is repaired once.
  Either way the run closes with the counts behind its exit code — `3 records files: 2 took a change
  or already had it, 1 refused` — separating the files that took nothing, that disagree under
  `--verify`, that are no longer where the ledgers read them, that it refused to write, and the
  corrections none of them holds, because
  forty per-file reports state the code only by example and nobody counts forty of them by eye.
  `--json` leaves the line out, since its output is one record per file and a sentence among them is a
  parse error.
  **`--verify`** asks the question after the rounds are merged: does the file say what the
  corrections say? It writes nothing and names the keys that still disagree, the ones no record
  holds, and the ones whose record went away after the ledger wrote them (`--json` for one record
  of it all), exiting 1 when any is left — which is what a script, a CI step or a campaign ledger
  decides on. Asked of several files at once, it counts a correction of a record another of them holds
  as nothing this file is to disagree with, since a patch written across a folder names records that
  live in some of its files; a disagreement and a record its ledger says was there are still failures.
  The corrections **no file of the run** holds are named once for the whole of it, which is the finding
  no single file can make: a mistyped id is missed by every report alike, so forty files each agreeing
  say nothing about whether the patch was right — and the run exits 1 on those keys anyway.
  **`--no-add`** is the rule that keeps a misspelling in a patch from becoming a field of its own: a
  patch field the record never had is refused and named on stderr with the patch file and line that
  asked for it, and with the field of the record whose spelling it came closest to — the difference
  between a line that only prints the bad name and one that says what it should have been. The
  fields the record does have are repaired as they were. `--verify` given the same option
  asks whether the file says what the run was allowed to write, so a campaign does not fail over a
  refusal it chose itself; an undo takes no `--no-add`, because a ledger records values the file
  really did hold.
  **`--merge-patch`** reads the patch as a merge patch instead, which is the shape RFC 7386 gives the word: a
  field whose patch value is `null` is taken out of the record, and a field given a value is written as it
  always was. Asking rather than assuming is the point, because a records file can hold a column whose values
  *are* nulls, and a run that read them as removals would empty the corpus unasked — so the same patch read
  without the option is the run it always was. A `null` naming a field the record lacks is nothing to do rather
  than a refusal, which keeps a merge patch idempotent the way every repair is and leaves `--no-add` nothing to
  add: a field the record lacks is one it goes on lacking, not a column the run grew. A `null` of a field
  `--protect` or `--write-only` holds is kept back the way that field's value would be and named the same way.
  A removal is a change like any other rather than a special case: it is counted, written through the temp file,
  verified against the record that stopped holding it, drawn as `-field` among the changes and `-q in 1 record`
  in the shape line, and recorded in the `--ledger` with the value that stood there, so `--revert` grows the
  column back and `--replay` takes it out again. It is refused of `--revert` or `--replay`, whose corrections come
  from a ledger that has always spelled a removal, because one command reads a ledger one way.
  **`--strict`** is what makes those findings the run's own exit code: a correction no record answered
  — a refused field, a key two records share, a record that named a field twice, a key the file does
  not hold — leaves the command at 1 even when the rest of the round wrote its corrections, while a
  field the run's `--protect` or `--write-only` list held back stays the success it was asked to be.
  Asked of a folder, the run counts the findings in its closing line beside the files it settled, and a
  key one file lacks while a sibling holds it stops being repeated in every report: the finding is the
  correction no file of the run answers, which is named once with the patch line that asked for it and
  counted under `--strict` as the correction written nowhere.
  **`--quiet`** is the same report read for its findings only: a file that wrote no correction and had
  nothing to complain about keeps its lines to itself, so a folder of a hundred files a round had no
  business with prints the two it did. A file the run wrote, refused or held back with a rule is still
  described, the roll-up and the tally of files are still said, and no exit code moves; `--json` already
  answers for every file in machine form, so quieting a run that writes records changes nothing about it.
  **`--patch-dir DIR`** closes the campaign the reconciliation opened: rather than naming one file's
  corrections, the run takes the folder `ledger LEDGER… --files --patch-dir DIR` wrote and gives every
  TARGET the patch named for it, so the dozen files an archived copy went back over are put back by one
  command while each keeps the report it would have written alone. Nothing is paired by hand and no
  manifest is kept, because the patch's own name is the pairing — `x.patch.jsonl` answers the `x.jsonl`
  spelled so, since a name differing only in case belongs to another file on a case-sensitive volume, and a
  records file kept as an archive is answered by the name of the records inside it. A folder that cannot
  say which patch belongs to which file is refused with both sides named and no byte written, because the
  wrong patch puts a real value into the wrong record and no later report undoes it: two patches of one
  name, or two files of the run answering to one name. A patch no TARGET answers is named rather than
  dropped, since the drift it carries is still open, and the notes a campaign keeps beside its patches are
  read as neither. The run closes with the files it asked, the ones no patch here answered and the ones it
  could not pair, and every other option — `--verify`, `--dry-run`, `--ledger`, `--key`, `--protect`,
  `--merge-patch`, `--strict`, `--quiet`, `--all-findings`, `--json` — keeps the meaning it has on a single file, which
  makes the folder a way of asking rather than a second engine.
  **`--all-findings`** is the report asked to say what it counted. A run names twenty of a kind and leaves
  the rest to their count, which is what a report read from the top wants: five hundred drifted records are
  decided by the number rather than by a page of keys. A campaign that has to say *which* five hundred — to
  triage them, to hand them to a person, to compare the finding against yesterday's — asks for the list
  instead, and every finding of it is named: the records that still disagree, the keys no record answers, the
  fields refused or held back, and the changes the round wrote. In machine form the sample this lifts is the
  drift, whose pairs past twenty an audit would otherwise read out of a patch folder. No finding changes and
  no exit code moves, because what was found does not depend on how much of it was printed. The one line left
  counted is the sentence naming which columns a round moved, since it is prose among the counts and two
  hundred column names in its place is not a report anybody reads.
  **`--protect F[,F …]`** is the same refusal for a column a person decides rather than a name a
  patch misspelt: no run writes those fields, whatever it says it found there, and every patch line
  that reached for one is named the way a refusal is. The record is repaired in its other fields, so
  a disputed answer key costs the column and not the round. An undo obeys it too, which is where the
  rule earns its keep: a round kept to it recorded no value of the field, so its revert has none to
  write back, and a round that ignored it left a decided value in the ledger, which an undo asked
  with `--protect` refuses instead of restoring. The two kinds are counted apart in the summary of a
  run, and `--json` gives them as `refused` and `protected`.
  **`--write-only F[,F …]`** is the same protection read the other way: the fields named are the
  only ones the run may write, and every other column a patch speaks of is held back and reported as
  a protected one. It is the rule a patch of whole records needs — a regenerated corpus still
  carries the columns a round was never asked about — and unlike a denylist it holds on the day the
  corpus grows a field nobody thought to name. A column in both lists is held, and an undo given the
  list holds back every column outside it, so a round the list stopped is not restored by an undo
  asked about another one.
  **`verilume-cli ledger LEDGER…`** reads those records back without opening the records file:
  which file a round repaired and whether it is still there, the other files the same ledger holds
  rounds of, the key its records were found by,
  how many records and which fields an undo can put back, when it was written, which records a
  later entry changed again, and which lines an undo would refuse — which is how a campaign
  decides what it may clean up before it deletes anything. The rounds are named the way a search
  names its files: **a name carrying `*` or `?`** and **`-r DIR --names 'l*.jsonl'`** read a folder
  of rounds as one argument, and a ledger two of those names match is read once, so a round is never
  counted twice. The wildcards reach into folder names as far as file names — `rounds/w*/*.jsonl`, and
  `**` for any depth — because a campaign kept a folder per wave is one argument, not one per wave.
  A name with no folder in front of it, `L*.jsonl`, stands in the folder the command runs in and comes
  back as typed, so a file two spellings of it reach is still one round of the campaign.
  `repair`'s `--patches` and `--revert` accept the same names, and a
  pattern that reads the records file among the patches names that file instead of reporting a
  patch that disagrees with it.
  **`ledger LEDGER… --merge -o OUT`** then folds the rounds into one ledger, keeping for each
  record what the oldest round found and what the newest left, and keeping the file each round came
  from, so a single `--revert OUT` ends a file's campaign, names the siblings it leaves for their own
  undo, and one file is what gets archived. The merge prints the undo command of every file the
  rounds speak of besides the one `--all-files` command that walks them all, so a campaign can be
  put back as a whole and a single file on its own. The rounds themselves
  are left as they are; an OUT
  that is one of them, even under the other name a pattern gave it, is refused, and a file that
  already holds a ledger is written over only with `--force`.
  **`ledger LEDGER… --files`** asks the question an audit of the rounds cannot, because an audit judges a
  round by what it recorded while a records file is free to change afterwards: a hand edit, a replaced
  output, a file deleted with its ledger left standing. The ledgers are read as the campaign they add up
  to — each file they name, the rounds that wrote it, the records and changes those rounds add to — and
  then every one of those files is opened and asked whether it still says what the newest round that
  wrote each field left there. One expectation per record is what makes a folder readable: two rounds that
  both corrected `{"id":1}` are one question about the value the campaign ended with, not two questions
  whose older one is a guaranteed complaint. What the folder costs is its entries, not its files: the
  ledgers are read once and their entries filed under the records file each names, so two thousand small
  corpora are audited in the time their entries take, the same as a dozen big ones. A file that drifted
  names the records that say otherwise, each with the field and the value on both sides — which is what
  tells a hand edit from an older copy of the file put back — and the ones no longer in it; a file that is
  not where the ledger read it is — nor beside the ledger, nor
  under its own name here — is said not to be there rather than to be clean, and the run exits 1 on any of
  those, 2 on a file it could not open. Drift is not one finding but two, and the line says which: a
  file that says what the oldest round found rather than what the newest left is marked as looking
  undone, which is the difference between a campaign worth rerunning and a ledger worth trusting. It is the check a campaign ends with and the one a scheduled job
  runs on a corpus: `--json` gives one record per file, so a folder's drift is a list rather than a page.
  **`--patch-dir DIR`** answers the drift instead of only reporting it, because the rounds already hold the
  answer: for each file that disagrees a patch is cut into DIR with one record for each record the file
  disagrees about, saying its key as the round spelled it and what the newest round left each of its fields
  saying — spelled with the round's own bytes, because a patch that reads alike but is spelled otherwise is
  the same finding the next audit makes again. The patch takes the records file's own name, so a folder of
  them reads as the campaign it answers, and the report prints each one as the command that applies it, the
  way the merge prints the undo of every file it folded — with the key the rounds were keyed by on it, since
  a patch of a campaign corrected by `id` and `src` is read wrong by a run looking only for `id`. The walk
  closes with the command that applies the folder whole, which is the shape a campaign of a dozen drifted
  files is reconciled for: `repair TARGET… --patch-dir DIR --in-place` asks each file its own patch. What a patch
  read the ordinary way has no way to say is said instead of written wrong: a record the file dropped, which a
  patch finds by key and cannot make, and a field a round took out, which a patch can set but never remove, are
  counted back as the fields only an undo takes out again, and a drift of nothing else leaves no file and no
  folder behind.
  Where the drift is more than the patch carries, the report names the run that reads the same ledger forward —
  `repair TARGET --replay LEDGER… --in-place` — so every removal the rounds left is closed from
  the ledger beside the file, and applying the patch on its own, which leaves the field standing, is a
  choice the report says it is.
  **`--merge-patch`** is the walk writing the removals instead of counting them: each field the rounds took out
  goes into that file's patch as `"field":null`, which is exactly what `repair TARGET --patches P --merge-patch`
  reads as the field to take out, so a drift made of a column a round dropped is answered by the folder of
  patches rather than left to a replay. The count moves with it: `patch_holds_back` becomes `patch_removals`,
  the per-file line says how many fields the patch takes out with a null rather than how many it held back, and
  the command of each drifted file — and the command of the folder — carries the option whenever a patch of it
  holds one, because a patch written this way has to be read this way and a report a campaign copies should not
  print a run that would set a field to the word `null`. The repair is an ordinary one in the other direction:
  `--in-place` verifies the record after the field left it and `--ledger` of that run holds the value that was
  there, so the column comes back with `--revert`. A record the file lost stays beyond any patch, which finds
  its record by key, and the option is refused of a walk with no `--patch-dir`, since a run that writes no patch
  has nothing for a null to say.
  **`--quiet`** passes by the files that agree, which is the same promise `repair --quiet` makes: a campaign
  of a hundred records files is reconciled for the handful that moved, so the walk says the drift, the
  absences and the files it could not read, and keeps the count it closes with, while a file that holds what
  its rounds left goes unsaid. `--json` is untouched by it, because its rows are the record of the walk
  rather than the report of it, and no exit code moves: what changed is the prose, not the answer. Without
  `--files` there is no file to pass by, so the option is refused rather than ignored.
  **`--all-findings`** is the same walk asked to name rather than to count: twenty drifted records of a file
  is what the report samples, and the option prints every one of them with the value on both sides, while a
  read that is not a walk names every line of a ledger it could not parse instead of the first twenty. The
  counts it closes with and the exit code are the sample's own, and a `--patch-dir` cut holds the same patches
  either way, because the rounds carry the records rather than the report having room for them.
  The window agrees: **File → Audit & Repair → Repair records from a patch file…** runs the same
  engine on the open document's own file, shows first what the patch would change (which records,
  which fields, before and after) and writes nothing until asked, then repairs through a temp file
  with a ledger beside the records and reads the file back. Its dialog picks several files at once,
  and **Add files…** joins more rounds to the list, which merge into one set of corrections before
  the file is read, each named where **Remove** takes it out and **Remove all** clears them; two
  rounds that say different things about one field are refused with both files named, and a round
  that is the records file is refused with that file named. **File → Audit & Repair → Verify file…**
  opens the window on the question a campaign asks afterwards, the one `--verify` answers, and the
  **Verify the file** button asks it again once a round has landed: it reads the records against the
  corrections and writes nothing, naming the records that still disagree and the corrections whose
  key the file never held.
  **Never add a field the record does not have** is `--no-add`, and it is one rule for the three
  questions: the look, the write and the check afterwards are all asked under it, and each field it
  refused is named with the record it was meant for, the round and line that asked for it, and the
  name the record has instead.
  **Protect fields** is `--protect`, the same refusal for the columns a person decides rather than a
  name a patch got wrong: what is listed is written by no round, the record keeps the value it has,
  and each line that reached for one is named apart with the round and line that asked.
  **Write only these fields** is `--write-only`, the same list read the other way: the columns
  named are the only ones the round may write, and the rest are held back and counted with the
  protected ones, so a patch of whole records repairs one column and leaves the record otherwise as
  the file has it.
  **Undo this repair** puts the values from before back, record for record. A document with changes
  that are not in the file, and a packed file, are refused with the reason, and so is a ledger that
  holds the rounds of another file: the window's ledger field is what the run before left rather than a
  pairing chosen now, so a lone name is read as this document's older name only while nothing else
  answers to it — a file that is still there has its own values to go back to, and moving them into
  another one restores what that one never lost. The command line keeps the leniency for a TARGET it
  was typed with, since naming both files is the decision.
  **Put the rounds back** reads that ledger the other way: the values its rounds *left* rather than the
  values they found, which is the run no patch file carries, since a field a round took out of a record
  is gone from the patches as well. It takes the file the ledger box names, so an undo is not where the
  road ends, a campaign's own ledger is enough to put an open document back, and the run it writes is
  itself undoable, because the ledger it read still holds what was there before.
- **File → Audit & Repair → Reconcile a campaign against its ledgers…** is that walk behind a
  dialog rather than behind a command line: several ledgers are chosen at once, their rounds fold
  into one answer per records file, and every file the campaign names is given one of the four
  answers a campaign has — it holds what its rounds left, it says otherwise, it could not be read,
  it is not there — with the counts above the rows, because the count is what says whether anything
  is to do, and with the key the rounds used below them, because that is what a repair run has to be
  told and no patch file says it about itself. A file that disagrees
  names each record with the field and the value on each side, and a file saying what the *oldest* round
  found is marked as put back rather than as edited, which is one finding rather than the other. Naming a
  **Patch folder** answers the drift as well as finding it, one patch per drifted file under the name
  `--patch-dir` would have given it, with the fields a patch cannot carry counted beside the records it
  does carry; a name already in the folder is refused until **Write over a patch already there**, and a
  folder that is a file is refused before any records file is read. **Repair this file** opens the window
  above on that patch with the records file and the key, so the run a report prints for copying is a click.
  The walk is a worker with the status bar's progress and Cancel: a cancel caught in its middle says how
  many files were asked and leaves the window free to be asked again.
- **Put the whole campaign back** and **Replay the campaign forward** are that window's two writes, the
  folder-wide twins of **Put the rounds back**: `repair LEDGER… --revert --all-files --in-place` and its
  `--replay` behind two buttons, so the forty files one campaign reached go back or on without a command per
  file. The plan is the rounds', in the order they first named each file, and each file keeps its own row of
  what the run did to it — records changed, records already standing where the rounds left them, lines no
  round spoke of, and the corrections the file would not take, named a few at a time with the patch each came
  from, since a record with no such field, a key of two records and a key no longer in the file are three
  different things to correct. A file not where its ledgers read it was is counted missing and a file that
  cannot be read is counted refused, which are the two counts a folder-wide run must not blur into a write,
  and a refusal is shown in the engine's own sentence rather than a paraphrase, so one folder cannot tell the
  terminal one story and the screen another. A file another program wrote while its corrections were folded is
  refused rather than swapped. The run is a worker with progress and Cancel, so a campaign across a folder can
  be stopped between two files rather than after all of them, and a stopped run names the files it reached and
  says it was cut short rather than reporting the whole campaign as done. Afterwards a tab holding a file the
  run moved is re-read and the walk is asked again when anything moved, because the answer the window holds
  from before the run describes the campaign the run just changed.
- **File → Audit & Repair → Ledger browser…** answers the question a folder of rounds cannot answer
  about itself: which round touched this record, and what it wrote over. The ledgers are read on a
  worker and listed one field of one record per row, with the round that wrote it, the line the
  record stood on in the file that round read, the field's name, and the value before and after, a
  field that was not there before shown as the dash it is. The rows come from the reader an undo
  trusts and in the order the rounds ran rather than the order the picker named them, so a list
  saying a field changed cannot disagree with the run that could put the value back; two ledgers
  whose rounds key their records apart are refused in the same sentence a revert refuses them.
  **Field** narrows the list to the changes whose field name holds the word, read without regard to
  case because a corpus writes a column one way and a person looks for it another, and **Records**
  to the records whose key holds the text as the ledger spells it; both answer to the finished word
  rather than to every keystroke, because the same folder is walked again after each round lands.
  The line number is the button, opening the records file at that line, which is where an answer is
  checked rather than where it is typed. A list holds 400 changes and says how many of the ledgers'
  entries it read to reach them, so forty rows are not read as proof that nothing else changed, and
  a walk the status bar cancels gives the window back rather than leaving a part of a run that
  cannot be counted.
- **`verilume-cli ledger-entries LEDGER…`** is that question with the console as its answer: one
  field of one record to a line, oldest round first, the value on each side in full rather than the
  head of it, a field a round took out named as gone rather than as the marker the ledger keeps,
  and a closing line counting the entries held against the ones the walk read.
  `--field` and `--record` narrow it as the window's two boxes do, `--limit` is how many changes
  to list (100 unless told, 0 for every one the filters leave), and `--json` gives one record per
  change and then the totals. Only the ledgers are opened and nothing is written, so an edit made to
  the records file afterwards cannot move the answer, and a program that may read but not change
  can be handed the command: the MCP server offers it while `ledger`, which writes a folder of
  patches, stays withheld.
- **File → Audit & Repair → Patch proposals…** is the inbox for corrections an agent files without
  touching a records file: each pair under the root's `.verilume/proposals` folder names its target,
  key fields, reason, creation time and patch row count. Every row carries its lifecycle
  state — **Pending**, **Applied** or **Dismissed** — with the applied time and relative ledger
  when it was applied, and the header counts pending, applied, dismissed and undone; a dismissed
  pair stays in the history list with no actions rather than disappearing. Applying from the inbox
  writes a small
  `<id>.applied.json` record beside the proposal without touching its metadata, naming the ledger
  relative to the workspace root (omitted when the ledger lies outside it, never an absolute user
  path); previews, failures and zero-change runs write no record. When the records file is restored,
  reverted or overwritten so it no longer satisfies the patch, the pair returns to **Pending**
  marked undone while keeping its applied time and ledger, and reapplying it shows **Applied**
  again. **Preview** opens the patch in Repair records under the proposal's own key, composite keys
  included; **Dismiss** renames both files to `.dismissed` rather than deleting them. Listing,
  previewing and dismissing never change records.
- **`verilume-cli proposal list [ROOT] [--json]`** prints the same inbox model from a script without
  creating, changing or deleting anything: lifecycle state, application time, relative ledger and
  undone marker per proposal, problems beside valid entries, and counts. `--json` is one record
  with `proposals`, `problems` and `counts`; exit code 1 means problems were found and 2 means the
  root could not be read. The command lists only, so the MCP server withholds it in favor of the
  typed `verilume_propose` tool.
- **JSON fields…** (View): every key path of JSON records with types, counts, how many records hold
  it, nulls, number ranges and examples; a line saying how many fields the records do not agree on
  with **Show only those** to list just them, plus the same shape check as `verilume-cli schema`
  (below); **Compare shapes with…** censuses another JSON file and lists the four ways it differs,
  the way `verilume-cli shapediff` does; copy as a JSON Schema sketch
  (`verilume-cli stats --fields`) or export the table as CSV.
- **JSON findings…** (View): one window for the findings of JSON parse, `schema`, `shapediff`,
  `keydiff` and evaluation near-duplicates (`eval-check`), with the first file, an optional second
  file, the key fields to compare on, and **Text field** / **Similarity** for the duplicate check.
  Without a second file the check names records that repeat an earlier record; with one it names
  evaluation records that also appear in the training file. Each row names its kind, file and
  line; chips filter by kind and the text box filters by text, and a row click opens the file —
  at the line for a parse or duplicate finding — so a schema finding lands on the file it belongs
  to. **Export schema JSON…**, **Export shapediff JSON…**, **Export keydiff JSON…**, and
  **Export eval JSON…** write JSON Lines equal to the same command's `--json`, built by the
  shared library code, and neither input file is written. **Save clean copy…** writes the
  evaluation file without the matched records, copying every other line byte for byte and
  leaving both inputs untouched. With a second file chosen, **Save clean training copy…** writes
  that training file without the records that match the evaluation file, with the same
  byte-for-byte copy and neither input changed. Notes above the findings say when
  parse problems, fields or pairs were capped and when lines that are not JSON objects were
  left out of the schema census or read as no JSON in the duplicate check.
- **`verilume-cli schema FILE…`** asks the same census the question a campaign needs: where the
  records stop agreeing about their shape. It names the fields not every record has (rarest first,
  with how many held them), the fields seen as more than one kind of value, and the fields of one
  record whose names read as each other misspelled — `explaintion` beside `explanation` is what a
  hand-written patch leaves behind, and naming the pair is what makes the next round correct. The
  items of an array are not missing when the array is empty, and a field under a field some records
  lack is named once, with its parent. Exit code 1 when anything is named, `--json` for one record
  per file, and `--top N` for how many of each kind. Several files, or every file
  `-r DIR [--names PAT] [--except PAT]` reaches, are audited in one run: Verilume work files are
  skipped, a file that cannot be read is named while the rest continue, and closing counts on
  stderr say how many files were clean, had findings, were skipped or failed, with the total
  findings listed; `--json` closes the batch with a `{"status":"total",...}` record of the same
  counts and findings; exit code 2 means a file failed.
- **`verilume-cli shapediff BEFORE AFTER`** compares two corpora of records instead of two
  documents, which is the check a repaired file passes after a round: the fields the second no
  longer has, the fields it grew, the fields whose kinds changed, and the field every record
  used to hold that only
  some hold now — each named with the records that held it, so losing a field from all 3 records
  reads differently from losing one that was already rare. A share that only moves is not a finding;
  the move between *every record* and *not every* is, because that alone breaks what reads the file.
  Exit code 0 when the shapes agree, `--json` for one record for the pair, `--top N` for each list.
  With `--against REF`, every `FILE` or every file `-r DIR` reaches (limited by `--names`, cleared
  by `--except`) is compared against `REF`'s shape in one run: each report names the file and the
  reference, work files are skipped, a file that cannot be read is named while the rest continue,
  and closing counts on stderr give the files and total findings; `--json` writes one record per
  file and closes with a `{"status":"total",...}` record of the same counts and findings. `-o`
  writes one comparison and is refused for a batch, and the exit code is 2 when a file failed.
- **`verilume-cli keydiff BEFORE AFTER [--key F[,F...]] [--patch OUT]`** pairs JSON Lines *records*
  the way `diff-table` pairs rows: both files are bucketed on the field they are keyed on, so the
  order of the records and the order of the fields inside one do not matter, and a record whose
  fields all agree is the same record however it was written — while `7` beside `7.0` is not, since
  a value is what it means. Every changed record names the fields that moved with what they said and
  what they say now, and `--patch OUT` writes the whole difference as an RFC 7386 merge patch, the
  form `repair --merge-patch` reads, so a diff of the corrected file against its target comes back
  empty. Any size, through the same hash buckets on disk; exit code 0 when the records agree,
  `--json` for the findings and the totals, `--all-findings` to name every record rather than the
  first 20 of each kind. With `--against BEFORE`, every `FILE` or every file `-r DIR` reaches
  (limited by `--names`, cleared by `--except`) is compared against `BEFORE` in one run: each
  report names the file and the reference, work files are skipped, a file that cannot be read is
  named while the rest continue, and closing counts on stderr give the files and total findings;
  `--json` writes each finding naming both files, then that pair's total record, and closes the
  batch with a `{"status":"total",...}` record of the same counts and findings. `--patch` and `-o`
  write one pair's output, so a batch refuses them. With `--patch-dir DIR`, a batch writes one
  merge patch per changed file, named as `repair --patch-dir` reads (`<name>.patch.jsonl`, a
  repeated name numbered) that turns that file back to `BEFORE` — a field the reference lacked
  written as `null` for `--merge-patch` to take away — whole through a temporary file, only
  where a record changed, and refused over an existing patch unless `--force`; records that came
  or went are counted as beyond a patch, the closing lines name the patches and print the
  `repair` command with `--key` and `--merge-patch` where they belong, and the total JSON record
  names `patch_file` beside `patched`. A single pair writes its patch with `--patch OUT` and
  refuses `--patch-dir`.
  The exit code is 2 when a file failed.
- **Compare JSON with…** (File): two JSON files compared by structure, key order and formatting
  ignored (`verilume-cli jsondiff`).
- **Tables find their header**: Excel's `sep=;` line, comment and title lines before the table
  are skipped (and kept as they are by sorting and other rewrites), and a table of numbers is
  shown without a header row. A header with one field more or less than the rows (rows that end
  with a delimiter, a column more or less) is still the header, not a title. The CSV toolbar's
  **Header** menu switches the header row and sets the lines to skip and the quote (`"` or `'`).
- **Freeze and hide columns** in tables (a header's right-click menu): frozen columns stay on the
  left while the rest scroll; hidden ones leave the view, not the file.
- **Join tables** (File → Convert data → Join tables…): the rows of one table with the matching rows of another,
  by a key column, as a new table (`verilume-cli join`).
- **Compare tables by key** (a column's menu → Compare table by this column…): two tables paired
  by a key whatever their row order; the rows changed (with the changed columns and
  `old → new` values), removed and added open as a new table. Columns pair up by header name;
  any size, through hash buckets on disk (`verilume-cli diff-table A B --on id`).
- **Pivot tables** (a column's menu → Pivot by this column…): rows by one column (or by hour, day
  or month), columns by another, counts or sums in the cells (`verilume-cli pivot`).
- **Add column…** from an expression over the row (`{price} * {qty}`, `substr({ts}, 0, 10)`,
  `if(…)`, `regex(…)`), previewed as you type (`verilume-cli derive`).
- **Replace in this column…** (a column's menu): a pattern's matches inside one column's values become
  the replacement text and the other columns keep their bytes (`verilume-cli csv FILE replace COL
  PATTERN REPLACEMENT`). Each value is the whole text it is, so
  `^`, `$` and a whole word are the cell's own edges and `$1` its own group; an empty cell takes a
  fill. Previewed on the rows on screen, counted in cells changed rather than lines, and written back
  through the quoting rules, so a value with a comma inside it stays one field.
- **Chart…** of a column: the distribution of its numbers, times or most frequent texts as bars
  under the table; a bar filters the rows to it.
- **Check rows…** (a column's menu, or View → View mode → Check table rows…): every record with another field
  count, a stray or unclosed quote, a control character or text in a number column, listed under
  the table with its line; **Save rows…** writes them to a file, and **Save fixed copy…** repairs
  stray and unclosed quotes into a separate copy without changing the source.
- **More table tools**: **Group rows by this column…** (counts, with sums of another column),
  **Filter rows by conditions…** (several conditions at once), and export as JSON, JSON Lines,
  Markdown or Excel (.xlsx).
- **Folder side bar** (File → Open in another way → Open folder…, Ctrl+Shift+O; View → Side bar, Ctrl+Shift+E): a
  folder's files as a tree on the left, as in Sublime Text — folders first, names in natural
  order (`file2` before `file10`), each file's size, the open file and every chosen row marked. A
  click opens a file or expands a folder; a folder is read only when it is expanded, on a worker, so
  a folder of a million files or a slow network drive never stalls the window, and only the rows on
  screen are drawn. **Filter names** narrows the tree to matching names in the folders read so far.
  Right-click: Find in files here, Replace in files here, Compare folders (this folder goes in as
  the first one), Find duplicate files here (this folder is the one that gets walked), **Rename these…**
  (the chosen rows, from two of them up), Open terminal
  here, Show in folder, Copy
  path, Open with the default app, **New file…**, **New folder…**,
  **New Folder with Selection**,
  **Get Info**, **Compress**, **Rename…** (the name is selected without its extension), **Move
  Here** (when the clipboard holds items from another folder) and **Move to the Recycle Bin** (the
  Trash on macOS and Linux, after asking for the whole choice), so a mistake can be undone there.
  A new file opens in a tab; the tabs of renamed
  files move with them; a file with unsaved changes stops a rename or a move until it is saved or
  closed. The header's **Open folder…** button picks another root for the tree, and the toolbar's
  labeled **Side bar** button brings the tree back after **×** hides it (the root is kept).
- **Working on the files themselves, in the side bar**: **Cut**, **Copy**, **Duplicate** and
  **Paste** on the right-click menu, **Move Here** for copied clipboard items, and a **drag** of
  one row or of the whole choice onto a folder to move it there — hold Alt (Option) and the same
  drag copies instead. Several rows are chosen with Command/Ctrl-click (add one) or Shift-click
  (the run of rows to the last one clicked). A taken plain name asks **Keep Both** or **Replace**
  before anything is written: Keep Both steps over the name — `report.txt` lands as `report 2.txt`
  and the file that was there is not touched — Replace takes the existing name, and Cancel leaves
  both places untouched. Copying a file into its own folder never replaces it. A folder refuses to
  go inside itself or inside one of its own folders. A move onto another disk or a share copies the
  file and then removes it, which is what the system's own move does there. The tabs of moved or
  renamed files follow them to the new path and are read again there; a tab with unsaved changes
  refuses the whole run before anything is written, rather than leaving an edit behind on a path
  that no longer exists. A large move or copy runs as a task with the count of files, the bytes and
  **Cancel**; cancelling stops between the items, says how much was done, and leaves a cut still in
  the clipboard to be pasted again. The file clipboard is Verilume's own: a list of files cannot be
  carried in the system's text clipboard. `verilume FOLDER`, dropping a folder on the window or
  opening one from another launch shows it there; the folder, the expanded folders and whether the
  side bar shows are kept with the session, and the folders are read again when Verilume comes
  back to the front. Find in files starts in the open folder. `.git`, `.svn`, `.hg`, `.DS_Store`
  and `Thumbs.db` are hidden.
- **Finder-style file management in the side bar**: while a side bar row was clicked last and no
  text field has focus, the shortcuts follow IntelliJ IDEA's keymap where it has the action and
  Finder's where it does not, and the right-click menus show the primary chord for the current
  platform. Arrows, Home/End and PageUp/PageDown walk the tree; Shift+Arrow extends the choice;
  Right opens a folder or steps to its first child; Left closes a folder or steps to its parent.
  F4 (or Ctrl/Cmd+Down) opens a file or folder; Shift+F6, F2 or Return renames one row; F6 moves
  the choice to a folder picked in the system dialog; Ctrl/Cmd+Delete, Ctrl/Cmd+Backspace or
  Delete moves the whole choice to the Recycle Bin / Trash after one confirmation; Ctrl/Cmd+D or
  F5 duplicates; Ctrl/Cmd+C/X/V copy, cut and paste; Alt/Option+Ctrl/Cmd+V moves the clipboard into
  the chosen folder (**Move Here**); Ctrl/Cmd+A selects every row shown; Ctrl/Cmd+Shift+N or
  Ctrl+Alt+N (Control+Option+N on macOS) makes a folder; Control+Command+N on macOS makes a **New
  Folder with Selection**; and Ctrl/Cmd+I opens **Get Info**. Batch Trash checks every open tab
  first and refuses the whole batch if any has unsaved changes; successful items leave the
  selection and expanded folders clean and the folders are read again. Get Info shows name, kind,
  file size for a file, modified time and containing folder without walking a folder for a
  recursive size. **Compress** writes a free-named zip beside the first chosen item
  (`report.txt.zip` for one, `Archive.zip` for several) on a worker with progress and Cancel,
  keeping nested relative paths and empty directories and deleting a partial archive on cancel or
  failure. **New Folder with Selection** asks for a name, creates the folder beside the first item
  and moves the choice inside. Out of scope, so the side bar is not a replacement for Finder:
  Quick Look previews, Finder tags, Share/AirDrop, the system's "Open With…" chooser, aliases,
  undoing copy, move or trash beyond the OS Trash and external Finder drag sources.
- **A file workspace: two folders side by side** (View → File workspace, Ctrl+Alt+E; the labeled
  **Files** button in the toolbar): the navigation shell around the editor, and the view a fresh
  launch opens into — Verilume starts in the browser, opening a file hands off to the editor, and
  closing the last document returns to the browser. Two folder panes, each read on
  a worker with only the rows on screen drawn, each with its own folder tabs (**+** new, **×**
  close, click to switch, **⇉** split the current folder into the other pane, **Open folder…**
  picks another folder as a new tab), a filter that
  narrows as you type (`*.md`, `a?.txt` or a substring, case-insensitive; Esc clears), a path bar
  with `~`, `file://` urls and Tab completion, and back/forward/up. Double-click opens a file as a
  document tab or steps into a folder. F5 copies and F6 moves the choice into the other pane;
  Option+Tab hops panes. The copy/move queue runs one job at a time with progress, Cancel,
  Pause/Resume and Retry of a failed job's remaining pairs; the button is asked between items and
  between the chunks of one file, so stopping a large copy answers while it is still moving and a
  file that never finished is not left under the name it wanted. A taken name asks Keep
  Both / Replace once for the whole batch. A finished job offers **Undo** (a move puts every item
  back where it was, a copy sends the copies to the Trash) and **Verify copies** checks the
  destination's SHA-256 against the source after each copy — a move across volumes verifies before
  it removes the source — and fails the job on a mismatch. The panes refresh when a job lands, and
  a pane inside a moved folder follows it.
- **Remote files and URLs** (File → Open in another way → Open remote file or URL…, Ctrl+Shift+U, or on the command
  line): `user@server:/var/log/app.log` or `ssh://user@server:2222/path` is read with the
  system's `ssh` and your keys or agent (no password prompts); `https://…` addresses over the
  web; and `s3://bucket/key` objects (see **Private S3 objects** below). **Read only what is
  shown** (the default) downloads
  nothing up front: a 50 GB file opens with its first megabyte read, and jumping to its end or
  middle fetches the 256 KB blocks around it (the status bar counts what was read). Over the
  web Verilume uses range requests (a server that sends only whole files gets a download); over
  SSH one session sends the parts asked for, and **Find, Find next and Find all run on the
  server** with `grep` (UTF-8 files; Rust regex syntax goes to `grep -P` where it exists), so
  only the matches come over. Line numbers past the first megabyte are estimates (~), since
  counting them would read the whole file. **The whole file** downloads as a task with progress
  and Cancel in the status bar and opens read-only; **its last N MB, then follow** (SSH) opens at once
  and keeps adding what `tail -F` on the server sends, like a local log in follow mode
  (`verilume -f user@server:/var/log/syslog` does the same). The copies are temporary and go
  away with their tabs; closing a followed tab ends its `ssh`, and errors (a refused key, a
  missing file) are shown in ssh's own words.
- **Private S3 objects**: `s3://bucket/key` is read with the AWS keys of the environment
  (`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_SESSION_TOKEN`) or of
  `~/.aws/credentials` and `~/.aws/config` (`AWS_PROFILE` picks the profile;
  `AWS_SHARED_CREDENTIALS_FILE` and `AWS_CONFIG_FILE` move the files), each range request
  signed with Signature Version 4, so a private 20 GB log opens in place like a web file or
  downloads whole in signed 8 MB parts. The bucket's region comes from `AWS_REGION`,
  `AWS_DEFAULT_REGION` or the profile, and when none is set or it is another, from S3's answer.
  `AWS_ENDPOINT_URL_S3`, `AWS_ENDPOINT_URL` or the profile's `endpoint_url` points Verilume at
  MinIO, Ceph, Cloudflare R2 or another S3-compatible store (objects by path there). With no
  keys, public objects open as before. The dialog says whose keys sign the requests. The keys
  stay in memory and are never written or logged; errors name the problem (no such object or
  bucket, a secret key that does not belong to its access key, an unknown access key, an
  expired session token, no permission) and where the keys came from, never the keys. Profiles
  that sign in with AWS SSO, take on a role or get their keys from a program are not read, and
  the error says so. Investigation cases check their `s3://` sources the same way.
- **Container and service logs** (File → Open in another way → Open container or service log…): a picker of
  **Docker** (or Podman) containers, also stopped ones, with their state; **Kubernetes** pods
  of the kubeconfig's contexts, with namespace, ready containers, status (CrashLoopBackOff in
  red) and restarts, a pod's container or all of them, and **its run before the last restart**
  (`--previous`, where a crash's error is); and **systemd services** with the whole journal and
  the kernel's messages. Everything runs on this computer or, with a server in the field, over
  SSH with your keys. The chosen log opens read-only — the last N lines, the last N minutes or
  all of it — **followed** as it grows (`docker logs -f`, `kubectl logs -f`, `journalctl -f`)
  or read once; a container's stderr comes in the same tab, line by line, and journal times are
  ISO 8601 for the time tools. The command is shown before it runs; closing a followed tab ends
  it. Only lists and logs are read: nothing is started, stopped or changed.
- **Go to file** (Search → Go to file…, Ctrl+P): a few letters of a file's name or path find it
  among the open folder's files, as in Sublime Text — `ftree` finds `folder_tree.rs`. Letters in
  the file name, at the start of a word and next to each other count more, and the matched
  letters are lit; `name:42` opens the file at line 42. The folder is listed on a worker (at
  most 200,000 files, without `.git`, `node_modules`, `target`, `__pycache__`, virtual
  environments and the like) and listed again after 15 s or ⟳; with no folder open the open
  tabs and recent files are offered.
- **Go to symbol** (Search → Go to symbol…, Ctrl+R): the functions, methods, classes, types and
  macros defined in a code file, indented under their class, with their line numbers; a few
  letters filter them as in Go to file and Enter goes there. Definitions are found line by line
  on a worker with the highlighter's help, so a `def` inside a docstring or a comment is not
  listed, nor a call such as `return format(x);`. Python, JavaScript, TypeScript, Java, Kotlin,
  Swift, Dart, C#, C/C++, Go, Rust, PHP, Ruby, Lua, PowerShell and shell scripts, as well as
  Markdown headings, CSS selectors, top-level YAML keys, Makefile targets and Dockerfile
  stages; the first 32 MB of a file are read.
- **Tabs and sessions**: Ctrl+Tab in most-recently-used order, pinned tabs, close other tabs /
  tabs to the right, drag to move; after the last tab (at the right end once the tabs do not
  fit) **+** opens a new tab (Ctrl+N) and **▾** lists every open tab (opened on the active one)
  to pick one with the mouse; **File → Sessions** saves the open files with positions,
  bookmarks, pins, filters and highlights under a name; **Open a project file…** and **Keep in a
  file…** there keep the same thing in a `.session` file of the folder being worked on instead, so a
  project travels with its data, can be versioned beside it and opens with
  `verilume path/to/work.session` or a double-click in the file manager — the
  window then names itself for that file and **Update** writes what is open now back into it;
  **Edit → Copy file:line** (Ctrl+Shift+C) for `verilume path:line`.
- **Recent files and session restore**: tabs, positions, bookmarks and settings come back on
  the next start (state in `%APPDATA%\Verilume\state.txt` / `~/.config/verilume`). **Portable
  mode** keeps them in a `Verilume-data` folder next to the program instead (Help → Portable
  mode…), and **Help → Export / Import settings** carries highlights, key bindings, saved
  searches and the look to another computer.
- **Per-file memory**: an encoding chosen with Reopen with encoding, Highlight as, table, hex,
  follow, read-only and wrap, and a table's delimiter, header switch, dragged column widths and
  scroll come back whenever the file opens again (Open recent, a session, the command line).
- **First start**: over the empty document a page offers Open, Open folder and Open remote
  file, the recent files, the main keys (as you have bound them) and **Create a 1 GB sample
  log**: a web-service log written to the temporary folder on a worker, with a progress bar,
  and opened when it is complete (the next time it opens at once). Typing or opening a file
  makes the page go away. After an update, a note shows what changed in every version since the
  one used before (the newest eight), from the changelog built into the program, with a link to
  the full release notes.
- **Updates**: Help → Check for updates asks GitHub for a newer release. Checking by itself
  once a day happens only if you agree when Verilume first starts (Help → Check for updates
  automatically changes it); until then nothing goes out on its own. A dialog shows the
  release notes of every newer version and installs nothing until you choose **Update now**;
  **Skip this version** stops the reminders until the next release. The download is checked
  against its size, the SHA-256 that GitHub publishes, and its Ed25519 release signature against
  the keys compiled into the app; an unsigned or mismatched download is refused as
  unauthenticated before anything is installed. An installed copy runs the new
  installer silently when Verilume closes; a portable copy (zip, tar.gz) swaps its executable in
  place, and an AppImage swaps the AppImage file. **Restart now** reopens your tabs in the new
  version. A copy a package manager installed shows its command instead, so the manager keeps
  knowing the version: `cargo install verilume`, `scoop update verilume`, `brew upgrade verilume`
  (or `brew upgrade --cask verilume-app`), an AUR helper for `verilume-bin`, and for the `.deb`
  and the `.rpm` `sudo apt install`, `sudo dnf install` or (on openSUSE) `sudo zypper install`
  with the download page.
- **Proxies**: the update check and download and files opened from `https://` or `s3://` go
  through `HTTPS_PROXY`, `HTTP_PROXY` or `ALL_PROXY` (with `NO_PROXY`) when one is set, and
  otherwise through the system's proxy, which VPN and proxy programs set: on Windows
  Settings → Network & internet → Proxy (its exceptions too), on macOS the network settings.
  HTTP and SOCKS5 proxies work; an automatic configuration script (PAC) is not read.
- **Ask Verilume** (**AI → Ask Verilume…**, Ctrl+K), optional and off until set up: ask about
  the open file in your own words and an AI model plans Verilume's own steps, which run on your
  computer. The model never reads the file; it gets the file's profile (kind, size, encoding,
  log format and columns, levels, first and last time, CSV header or JSON keys, the first 12
  lines) and each step's short result (counts and at most 20 lines of 200 characters), so the
  cost of a question does not grow with the file. The steps: Find All (with a regular
  expression the model writes, checked by Verilume's engine first: one that does not compile goes
  back to the model with the error), count, filter lines (with context), field queries, the log
  level filter (lines per level counted in one pass), a time range, the time histogram, message
  patterns, the top values of a field, the values a regular expression or its capture group
  matches with their counts (the IPs, URLs or error codes of a log, like
  `grep -o | sort | uniq -c`), for CSV and TSV tables the rows that meet conditions on columns
  named by their header, a column's statistics (empty cells, sum, minimum, maximum, mean,
  distinct and most frequent values) and rows per value with sums (GROUP BY), reading lines or
  the lines around one, time gaps and the selection; highlights, bookmarks, saved searches and going to a line; and changes to the file
  (Replace All, deleting the lines with a match, replacing a few lines), each shown with a
  preview of the first changes and made only after **Apply** (Undo takes it back). Each step is
  a card: its pattern can be changed before **Run**, how many of the first lines it matches is
  shown, and **Show again** brings its result back. Steps that only read run without asking
  with a local model, and with a cloud one once allowed. Answers are short, in the interface's
  language, with clickable `L123` line links; **Bookmark these lines** makes the lines an
  answer names bookmarks (its evidence), and ★ on a search step saves that search under the
  question's name. **AI → Explain the selection** asks about the selected text (the model reads
  only the selection); **AI → Incident report from bookmarks** has the model read the bookmarked
  lines with two lines of context each and write a Markdown report (what happened and when, the
  evidence with line numbers, the likely cause, what to check next); **Copy** and **Open in a
  new tab** under an answer keep it. For scripts, `verilume-cli ask FILE QUESTION` asks the
  provider set up in the app (or one given with `--provider`, `--model`, `--url`, `--workspace`), runs the steps
  (never one that changes the file: a step that would is refused, there being no **Apply** here),
  prints each on stderr and the answer on stdout, or with
  `--json` the answer, the steps with their counts and lines and the tokens; `--plan` prints the
  first step planned without running it. A question may take up to 8 steps (an
  investigation: histogram, patterns over a time range, the context of a line) or 1; the panel
  shows the tokens used and, for Anthropic's models, the cost.
- **Printed pages** (`verilume-cli print FILE`, or `verilume --print`): the file as the pages it
  would occupy on paper — `--paper A4|A3|A5|LETTER|LEGAL|TABLOID`, `--landscape`, `--margins MM`,
  `--font-size PT`, or `--cols N` and `--rows N` said outright. Plain text comes out with a form
  feed between the pages, the shape a print queue has always cut sheets on; `--html` gives one
  file whose `@page` rule tells the browser where its sheets end, carrying the text's characters
  rather than a font's glyphs so that Chinese prints as Chinese. `--numbers` prints the line
  numbers, `--no-wrap` cuts a line at the edge instead of continuing it, `--header` and `--footer`
  answer `{file}`, `{page}`, `{pages}`, `{date}` and `{time}` on every page with a tab moving the
  words to the centre or the right edge, and `--pages 3-9` prints a range. A page holds the text
  the window at the same width shows, because the widths are the editor's own. `--pdf` prints the
  sheet itself: the page is set in a real TrueType face (`--font PATH`, or the first installed one
  with Chinese in it) and only the glyphs the file needed travel inside the document, so it reads
  the same where no Chinese font is installed and still hands its text back to be copied and
  searched. Such a face decides how many places fit across a sheet, which is why a serif Roman
  holds fewer than a terminal width, and a page tighter than its font is said rather than crowded.
- **Printed pages in a window** (**File → Print…**, **Ctrl+Alt+Shift+P**): the same sheet with its
  fields as boxes — the paper and **Landscape**, the margins in millimetres, the type size in
  points, **Line numbers**, **Wrap long lines**, and the **Header** and **Footer** bands answering
  `{file}`, `{page}`, `{pages}`, `{date}` and `{time}`. The line under them says what one page holds
  while the fields are being typed (`A4 portrait: 80 places across, 52 rows down`), and the notice
  says what was written. **Write it as** picks the file: **PDF** set in a real face (**Browse…**
  names one whose shapes the document needs, since a Chinese file prints in a Chinese face or it
  prints boxes), **HTML** for the browser to print, or **Plain text** with a form feed between the
  pages. **Send it to the default printer** puts the sheet in the system's queue as well as in a
  file, and a queue that refuses the job says so with the file it left behind. The document does not
  change, and the run is a worker with the status bar's progress and Cancel.
- **Your own commands, as another program's tools** (`verilume-cli mcp`, or `verilume --mcp`): the
  server side of the Model Context Protocol, revision `2026-07-28` with the older `initialize`
  handshake understood, spoken over the process's own standard input and output — so an agent in
  another program asks Verilume what is in a file of any size and gets the few hundred bytes of what
  Verilume found, while the file never leaves the machine. Nothing listens on a port, because the
  program that launches the server is the one that already trusts it, and the server stops when that
  program closes the pipe. Each command that only reads is one tool, and its parameters are that
  command's own switches and paths read back out of the help, so a command added to Verilume is
  callable there without a second list kept in step; the commands that would change a file, the one
  that would spend the provider's credits, and the one that would start another server are not
  offered and say why when named. What comes back has the secrets in it hidden as **AI → AI
  settings** say, at most 16K bytes of it by default, and only from the folders `--root` named: a
  path reaching outside one, or a link leading out of it, is refused rather than run — including a
  file named in the free-form argument list, which is held to the same folders as one named in a
  parameter; parent traversal, absolute paths outside the roots, links leading out and malformed or
  encoded path candidates are refused before anything runs. Answers carry `truncated` and `bytes`
  when capped, and `--no-redact` turns only redaction off, not the cap. Nothing is written by
  default; rewriting switches (`--in-place`, `--apply`, `--replay`, `--revert` and the rest) are
  always refused. Writing needs `--allow-write` and a name that is not there yet and is not a link.
  With `--allow-write`, `verilume_propose` files a patch proposal pair under the
  `.verilume/proposals` folder of the root that holds the target, without changing any records
  file, refusing an existing pair, a target outside the root or invalid parameters, ready for the
  app's proposal inbox. Malformed JSON, batches, unknown methods, invalid parameters and
  unsupported revisions receive JSON-RPC errors while the server keeps serving, cancellation
  notifications are answered truthfully, and closing standard input ends the process with exit
  code 0; `tests/mcp_boundary.rs` drives the real binary over standard input and output with no
  network or provider access. `verilume-cli mcp
  --print-config` prints the setup a client asks for — the program to run, the folders it may read,
  and what it is allowed to do — so connecting Verilume to an agent is a paste rather than a search
  through the manual. **AI → AI settings** says the same in words inside the window — which folders,
  whether a file may be created, whether secrets come back hidden, how much text one answer carries,
  and how many commands are withheld because they would write — and *Copy client config* hands over
  that same JSON, both read out of the one function the command prints, so the window cannot promise
  a narrower access than the server actually has.
- **AI providers** (**AI → AI settings…**): Anthropic's Messages API (Claude; Claude Opus 5.5 by
  default, with prompt caching and a thinking effort to choose) and the OpenAI-compatible API
  for OpenAI, Google Gemini, Mistral, DeepSeek, xAI, Groq, OpenRouter, Qwen (DashScope), Kimi
  (Moonshot), GLM (Zhipu), any other compatible server, and models on your own computer
  (Ollama, LM Studio, llama.cpp, vLLM). The address and model are editable and the model list
  comes from the provider; **Test connection** checks the key and whether the model calls
  tools; without tool calling the model plans one step as JSON, which small local models manage
  more often. An Anthropic API key of the organization, not scoped to a workspace, needs the
  workspace's ID (**Workspace ID**, or `ANTHROPIC_WORKSPACE_ID`), sent as the
  `anthropic-workspace-id` header. Answers stream and can be stopped; busy providers are retried after
  `retry-after`. Keys: the provider's environment variable (`ANTHROPIC_API_KEY`,
  `OPENAI_API_KEY`, … or `VERILUME_AI_KEY`), else the system keychain (Windows Credential
  Manager, the macOS keychain, the Secret Service on Linux via `secret-tool`), else (portable
  copies, computers without a keychain) `ai-keys.dat`, encrypted with ChaCha20-Poly1305 with a
  key file or a passphrase; never the settings file. Privacy: lines sent to a cloud provider pass
  through Share safely's redaction (IP addresses too if chosen; for a local model only if
  chosen), one question sends at most 16 KB of file text (4–256 KB; past it results keep their
  counts and lose their lines), the first request to each cloud provider is shown before it is
  sent, a local journal of what was sent (`ai-sent.log`) is kept only if turned on, and a server
  on `localhost` gets no proxy and counts as local. Log lines are treated as data, not
  instructions: the model cannot change the file without your Apply, opens no links and runs no
  commands.
- **Which models work**: `tests/ai_eval.rs` asks 33 questions about four generated files whose
  answers are known (a plain log, an nginx access log, JSON Lines and a CSV table: "find all
  errors", "500 responses to /api/pay", "events of user 7", "people from Tashkent older than
  30"…) and scores each model on a valid first step, the right tool, the right count, an answer,
  the time and the tokens. `VERILUME_EVAL_PROVIDER=ollama VERILUME_EVAL_MODEL=… cargo test
  --release --test ai_eval -- --ignored --nocapture` prints the model's row
  (`VERILUME_EVAL_TOOLS=0` for one step as JSON). A scripted model that makes the right calls is
  run with every test, so the questions and their answers stay right. A count counts as found
  when a step finds it or the answer says it. Measured so far (on 2026-12-04, a measurement, not
  a recommendation):

  | Model | Where | Mode | Valid first step | Right tool | Right count | Answered | Time per question | Tokens per question |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | qwen3.8:27b-q8_0 (Ollama 0.40, RTX 5090) | local | tool calling, up to 8 steps | 100 % | 97 % | 96 % | 100 % | 8.4 s | 14,200 |
  | qwen3.8:27b-q8_0 (Ollama 0.40, RTX 5090) | local | JSON, 1 step | 100 % | 97 % | 96 % | 100 % | 8.8 s | 6,200 |
- **A pattern from a description**: the find bar's **AI** button. Describe what to find, or
  tick **The selected lines are examples it must match**; the model writes the text or regular
  expression (and its case and whole-word switches), Verilume compiles it and tries it on the
  examples, asking the model again with the problem when it does not compile or misses an
  example (twice at most), and shows how many of the file's first lines it matches. **Use** puts
  it in the find field; **Find All** runs it. While the assistant is switched off in
  **AI → AI settings** the button opens those settings and sends nothing, however the last question
  was asked.

## Known limitations

Each limitation below is classified by what a user can expect of it, so none is mistaken for a
complete answer:

- **Fix** — the behaviour is handled in code, with the bound named below; where the bound is
  reached the result says so instead of looking whole.
- **Explicit warning** — the interface, result or report states the limit the moment it bites.
- **Documented** — the behaviour is as described here and in `USAGE.md`; the workaround is named.

A row that names two classes has one half fixed in code and the other half warned or documented.

| Limitation | Class | Where it is seen |
| --- | --- | --- |
| Regex matches longer than 1 MB across a window edge; a match needing far-side text (e.g. `"[^"]*"` around a 2 MB field) can be missed | Fix with bound, documented | Truncated matches are reported; **Sel** or the documented field selection gives the exact result |
| No look-around and no backreferences; remote search uses the server's `grep -P` | Fix (refused with rewrite hint), documented | The error names the construct and points at `$1` / `${name}`; remote difference noted here |
| **Whole word** on an ASCII pattern is bounded by ASCII | Explicit warning, documented | Tooltip on every **Whole word** switch; this section |
| Column numbers past 64 KB or 128 KB are byte-based estimates | Explicit warning | Shown as `Col ~N` / ~ count, never as an exact number |
| A CR-only line break is recognised only without LF; mixed CR is a placeholder | Fix for CR-only files; explicit warning for mixed | Mixed CR is drawn as `←`; **Line endings on save** can turn them into breaks |
| CSV field with an unclosed quote makes the rest of the file one record | Explicit warning, fix for counting | Panel names the open quote and points at **Check rows…**; CLI writes it on stderr and `csv stats --json` carries `unclosed_quote` |
| Line sorting, dedup and column "down to the end" handle lines longer than 16 MB as 16 MB pieces | Fix with bound, documented | Exact byte-for-byte pieces with offsets; this section |
| Right-to-left text lays out row by row, keeps stored order past 4 KB and uses their stored order for arrows and Find All | Documented | This section |
| Parquet / Arrow opens as a read-only CSV copy of its rows and cannot be saved back as Parquet | Explicit warning, documented | File header says read-only copy; **Parquet / Arrow file info…** shows columns, statistics and row groups |
| A file truncated while open shows the earlier read; reads past the new end fail | Explicit warning | The file is offered for reloading |
| A save writes a sibling temp file and a killed process can leave it; nothing sweeps it | Documented | This section; Find in Files can list the leftover |
| Syntax highlighting of a file over 64 KB starts in the background | Documented | Start of a comment/string may lag until the pass reaches the row; this section |
| File comparison compares hashes + lengths and re-reads the whole document on each run; it does not follow later edits | Explicit warning, documented | The panel says when the comparison is outdated; a collision is astronomically unlikely |
| Workspace mode is CLI-first; the window holds 50,000 rows; a writing plan covers the batch actions listed above rather than every command; `workspace index` caps at 1,000,000 files; `workspace diff` sees size and nanosecond mtime only | Explicit warning, documented | Header counts and `partial` markers; this section |
| Find in Files caps at 100,000 hits and 100,000 listed names; Go to file at 200,000 names | Explicit warning | "(stopped at …)" under hits or over the list; narrow the pattern or search a subfolder |
| Agent read tools answer in samples (`"sampled": true`) and stop on byte budgets | Explicit warning | The result says how many of the asked lines it returned |
| Smart alerts learn from a line's first 2,000 bytes, cap at 200,000 distinct patterns and keep the last 500 matches | Explicit warning, documented | The alerts list counts the dropped lines; this section |

- Regex matches are exact up to 1 MB of length across window edges; longer matches are found
  by re-searching with a growing window, capped at 256 MB (longer matches are reported
  truncated). A match longer than 1 MB that only ends past the overlap may be reported from a
  later start than strict leftmost-first semantics would give, and one that needs text after
  it to match at all (like `"[^"]*"` around a 2 MB value) can be missed where it crosses one of
  the 16 MB windows the file is searched in. The miss has a shape worth knowing: a pattern that
  cannot even start without that far-side text leaves nothing for the growing window to chase, so
  no part of the match is reported. A search whose span holds the whole value is exact — select the
  field and turn the find bar's **Sel** on, or search a file under one window — which is how to read
  such a value. Both sides of that boundary are pinned by tests.
- The regex engine here has no look-around and no backreferences, so `(?<=\$)100` and `(a)\1`
  are refused instead of being approximated. The error names the construct and points at the
  rewrite: match the wider text, capture the part that matters, and reuse it in **Replace**
  with `$1` or `${name}`. Remote search is a different engine: the pattern is handed to the
  server's `grep -P` when it has one, so a pattern that works against a remote file can be
  refused for a local one.
- **Whole word** with a pattern of plain ASCII letters checks word boundaries by ASCII (it is
  much faster that way): a word that goes on with a non-ASCII letter counts as ending there,
  so a whole-word `caf` also matches the start of `café`, and `error` is a whole word in
  `出现error提示`. A pattern that itself holds a letter outside ASCII is bounded by the words the
  engine knows instead, so a whole-word `数据` matches on its own but not inside `数据库`. The
  rule is on the tooltip of every **Whole word** switch.
- Sorting lines, removing duplicate lines and the column editor's "down to the end" read lines
  of up to 16 MB; a longer line is handled as 16 MB pieces. The cut falls on a character boundary
  rather than through a letter, and the pieces are the line byte for byte, with each one's offset
  where the previous one stopped.
- Column numbers inside soft-broken lines (> 64 KB) are byte-based estimates (`Col ~N`), as is any
  caret more than 128 KB along a line, where counting the cells would cost more than a readout is
  worth.
- A CR-only line break is recognised only in files without LF line breaks (mixed CR is shown
  as a `←` placeholder; **Line endings on save** can turn such CRs into line breaks).
- Right-to-left text is laid out row by row on the cell grid, left-aligned in the text view
  (each row of a wrapped line and each soft-broken piece of a long line on its own). A row
  longer than 4 KB keeps the stored order, so a screen of minified JSON stays fast; with word
  wrap on, rows are as wide as the window. The arrow keys move through the stored order, and a
  block (column) selection and the list of Find All results use the stored order too. A joined
  Arabic word keeps a cell per letter, so it is drawn narrower than its cells, with space
  around it, and inside it the caret falls on letter boundaries that the joined glyphs only
  approximate.
- A Parquet or Arrow file is shown as a CSV copy of its rows: it cannot be edited or saved
  back as Parquet, and its statistics are the footer's (a file written without them shows no
  min / max). A pandas index is a column like the others, in the file's order. An old Parquet
  file whose stored Arrow schema and column type disagree (pyarrow's `version="1.0"` with
  nanosecond times) shows its times in UTC instead of their zone; the instants are the same.
- On Linux/macOS a file that another program truncates while it is open shows what was read
  before, and reads past its new end fail (the file is offered for reloading): open files
  are read in blocks, not mapped, so this cannot crash Verilume.
- A save writes a sibling temp file — `.<name>.<pid>-<hex>.verilume.tmp` — and renames it over the
  target, so an interrupted save leaves the old file or the new one and never half of either. A
  process killed mid-write leaves that temp file where it stands, and nothing sweeps it: the next
  save names its own, so a sweep would have to delete a file it cannot tell from one still being
  written. The bulk replace walk and the workspace index skip the name; Find in Files lists dot
  files, so a leftover in a folder it walks is a file it opens and searches, and deleting it is
  a choice you make rather than something the editor does behind you.
- Syntax highlighting of a file over 64 KB in a language with comments and strings that span
  lines (code, SQL, HTML, …) takes a background pass from the start (200–700 MB a second, about
  40 bytes per 64 KB), so after a jump a row starts in the comment or string it is in. Until
  the pass gets there, it looks 64 KB above the screen, and a comment or string opened further
  up is not seen until you scroll through it from above.
- In the CSV table, a quote that opens a field and is never closed makes the rest of the file
  one record, as RFC 4180 reads it; the table shows it in 64 KB pieces (`↪`). The counts made from
  those records are therefore short of the file, and every report of them says so: **Column
  statistics** and **Groups** name the open quote in the panel and point at **Check rows…** for the
  row it opens on, `csv stats` and `csv group` write the sentence on stderr (and `csv stats
  --json` carries `unclosed_quote`), and the agent's `column_stats` / `group_by` results do too.
- The file comparison compares lines by 64-bit hash + length (a collision would hide a
  difference; astronomically unlikely) and re-synchronises within 4,096 lines / 16 MB. It
  reads the whole document again however small the edit, and a comparison does not follow
  later edits (the panel says when it is outdated).
- Workspace / Corpus mode is CLI-first: the manifest, its refresh, the two comparisons, the parallel
  search, the stats command and the folder audit are available today. The GUI workspace window opens
  a manifest, lists every path it names with its status word, refreshes the manifest in place from
  the folder (through the same atomic temp path the CLI uses), compares it with a second manifest
  without writing either file, lists status, path, extension, size and modified time in a
  virtualized list, chooses rows on click, opens the file one row names on double-click or Enter
  (or through the row's menu, which also shows it in its folder and copies its path), searches the
  manifest's files on a worker with hits grouped by file that open at their line, and opens a
  chosen set of rows only after the plan says what it will reach. It prints the
  total bytes, extension breakdown and manifest date, filters the list by path, extension, byte
  range and status without dropping hidden chosen rows, and restores its state with the session.
  The audit runs
  in the window too, over the whole manifest or the chosen rows, and holds 50,000 rows, so a bigger
  folder is counted and named in the header rather than listed in full; a plan that writes files
  does so only through the window that owns the rule, its count and its undo. **Use repair
  ledgers…** and **Clear** in the workspace window choose the repair ledgers an audit checks, show
  the chosen ledgers above the rows, and carry them in the
  exported reports, so drift, a lost record and an undone file are read beside format findings
  without touching any file. **JSON schema findings** and **Use shape reference…** with **Clear**
  add the same opt-in JSON schema drift and shape comparison to the window's audit and carry them
  in the exported reports.
  `workspace index` caps at 1,000,000 files by default
  and reports when the cap is reached; `workspace search` is read-only and does not apply replacements, and
  `workspace refresh` updates the manifest only, never the files it names. `workspace diff` compares what
  the manifests record — size and modification time — so a file rewritten with the same length in the same
  nanosecond is the one change it cannot see.
- **Find in Files** stops at 100,000 hits and stops listing after 100,000 file names, and the
  results say so: "(stopped at 100,000)" under the hits and "(stopped listing at 100,000 files)"
  over them, so a folder with more files than that is not mistaken for a folder with three. Narrow
  the pattern, or search a subfolder. **Go to file** has its own, larger list of 200,000 names and
  says the same.
- The agent's read tools answer in samples and mark them: a search lists at most 20 of the lines it
  matched, or as many as fit 3,500 bytes of their text, and `read_lines` stops when the lines it
  collected pass 10,500 bytes. Such a result carries `"sampled": true`, and `read_lines`
  also reports the line count it was asked for, so a model reads six of five hundred lines as a
  sample and goes back for the rest instead of quoting the six as the incident.
- **Smart alerts** compare a line's pattern on its first 2,000 bytes and stop learning new patterns
  after 200,000 distinct ones, so in a file whose vocabulary is wilder than that, an alert about a
  "new" message can be an old message whose prefix it never kept. The alerts list keeps the last 500
  matching lines and counts the ones it dropped.
