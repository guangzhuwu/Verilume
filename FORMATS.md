# Verilume file formats

Verilume writes and reads a small set of line-oriented formats that other tools can produce or
consume: workspace manifests, patch files, repair ledgers, line-fix journals, reports, the MCP
interface, and the settings and session files the desktop app uses. This document is the public
contract for those shapes. The executable fixtures in `tests/formats/` and `tests/compat/` show the
same shapes, and `tests/format_spec.rs` checks this document and the fixtures against the library
and command entry points.

## Stability rules

- JSON Lines files are UTF-8 text with one JSON object per non-blank line. Line endings may be LF
  or CRLF; Verilume writes LF. Blank or whitespace-only lines are skipped where a format says so.
- Readers ignore unknown object members. New optional members may be added without changing the
  meaning of an existing member. Removing or renaming a documented member, changing its type, or
  changing how a required member is interpreted requires a new version where the format carries
  one.
- Workspace manifests carry `format` and `version`; this release reads versions 1 to 4 and writes
  version 4. A manifest with another format or an unsupported version is refused with an error
  naming the problem, not guessed at. Version 4 may end with a `trailer` record naming the `--max`
  that stopped the walk; a build that predates it refuses the file by version rather than reporting a
  capped index as a whole folder, which is the worse failure. The report carries `kind` and
  `version` (currently 1).
- Patch, ledger, settings and session files do not carry a numeric version. Their documented
  members and line prefixes remain readable; an older reader can skip a line it does not know (for
  example an unknown session prefix) or a ledger member it does not need. A record that cannot be
  interpreted is reported or refused rather than silently rewritten.
- The line-fix journal carries the `journal` marker `verilume.line-fix` and `version` 1. A record
  with another marker or version is refused with the line number; unknown object members are
  ignored.
- Paths in manifests and reports are displayed relative to the workspace root where the format
  says so, using `/`. Ledger `file` values and manifest `root` values are paths on the machine
  that wrote the file; consumers should treat them as opaque strings. Line-fix journal `file` and
  `quarantine.file` values are relative to the journal folder; absolute and rooted paths are
  refused.

## Input classification

Verilume reads the opening 64 KiB of a file (after any byte-order mark) and classifies it as
text, padded text or binary. Detection reads only that window, so a long file costs the same as a
short one. The evidence that decided the class is kept with the result and stated by the binary
banner and File → Properties (the `Kind` row).

- **UTF-16 first.** A file detected as UTF-16 (or forced to it) is not tested by single-byte NUL
  rules: if more than 1% of its 16-bit units are double NUL it is binary (`Utf16Nuls`), otherwise
  it is UTF-16 text.
- **Executable and archive headers are binary.** ELF, PE (`MZ` with a valid `PE\0\0` offset),
  Mach-O, ZIP, gzip, bzip2, xz, 7z and RAR magic bytes decide binary before any padding test.
- **Padding is a shape, not a ratio.** NUL runs of at least 16 bytes are padding when the NULs
  inside those long runs are at least 90% of all NULs, at least two long runs recur at a regular
  stride (the median gap between run starts, with at least 75% of gaps within ±max(2, 10%) of it),
  and the bytes outside the long runs are at least 90% text-like with at least one line break.
  Such a file is text: the NUL bytes stay in the buffer and are shown as marks, not dropped.
- **Everything else with NULs is binary.** Scattered single NULs, a long run without the padding
  shape, or padding whose surrounding bytes fail the text check are refused with the deciding
  evidence (`ScatteredNuls` or `NulRunsNotPadding`).
- **Control bytes decide when no NUL is present.** More than 10% of the window in control bytes
  (other than tab, newline, carriage return, form feed and escape) is binary (`ControlBytes`).

The fixture set under `testdata/input-rules/` pins each shape. The small files are committed and
`cargo run --bin gen-testfiles` regenerates them; the non-UTF-8 path is created by tests where the
filesystem allows such a name.

| Fixture | Shape | Class | Deciding evidence |
| --- | --- | --- | --- |
| `padded-export.txt` | 1,200 fixed-width records with 31-byte NUL runs every 80 bytes | padded text | NUL runs at a regular stride with printable records and line breaks; exceeds the old 1% NUL ratio |
| `truncated-tail.txt` | fixed-width records followed by a short line and a 40-byte NUL tail | padded text | repeated stride of 80 bytes and printable text outside the runs |
| `scattered-nuls.txt` | one isolated NUL in each log line | binary | scattered single NULs, no long runs |
| `utf16le-bom.txt` | UTF-16LE with a byte-order mark | UTF-16 text | byte-order mark, then no double-NUL units |
| `utf16le-no-bom.txt` | UTF-16LE ASCII with no mark | UTF-16 text | alternating NUL pattern detected as UTF-16 before the single-byte rule |
| `elf-header.bin` | ELF header | binary | `\x7FELF` magic |
| `pe-header.bin` | DOS header pointing at a PE signature | binary | valid PE header magic |
| `sparse-hole.dat` | text head, zero-filled hole, text tail | binary | long NUL run without a regular padding stride |
| `invalid-start.txt` | valid UTF-8 with invalid byte run at the start | text | UTF-8 outside the invalid run; no NUL or control evidence |
| `invalid-middle.txt` | valid UTF-8 with invalid byte run in the middle | text | same |
| `invalid-end.txt` | valid UTF-8 with invalid byte run at the end | text | same |
| `non-utf8-\xFF.txt` | plain text behind a non-UTF-8 path name (created where supported) | text | contents do not depend on the path spelling |
| `zero-region.bin` | binary blocks with regular 32-byte NUL runs | binary | NUL runs match a stride but surrounding controls fail the printable-text check |
| `archive-nuls.zip` | stored ZIP holding 4 KiB of NUL bytes | binary | ZIP archive magic |
| `utf16-cjk-no-bom.txt` | CJK UTF-16LE without a mark, detected as a single-byte code page | binary | scattered NULs from line breaks survive the misdetection |

### Byte preservation

Bytes that make no character in the encoding in use are counted and shown as decode marks, while
the buffer keeps the original source bytes. Reopening, reloading, editing a range that does not
touch such a run, changing the encoding view (which re-decodes the bytes without writing), and
undoing an unrelated edit all preserve the run byte-for-byte; no U+FFFD is written in its place.
Only an edit whose range touches the run, or an explicit save in another encoding (which counts
the bytes it cannot represent), may change those bytes.

### Line index cache fingerprint

For a file of at least 8 MiB, a finished line index may be kept between runs in a cache file
beside the settings: one count per 64 KiB block, no file text. The cache carries a witness of the
file it counted: the file's length and identity, and SHA-256 digests of three 64 KiB windows at
the start, middle and the end. It is refused and the index is rebuilt when the length changed,
when the path now names another file, when the encoding or line-ending rule differs, or when any
of those three windows holds different bytes. A same-length rewrite inside one of the windows is
therefore rejected even though the file's size and timestamp could look unchanged; a same-length
change outside all three windows is not noticed by this fingerprint, which is the accepted cost
of not reading a whole file to validate an index.

## Workspace manifest

`verilume workspace index`, `refresh` and `diff` read and write workspace manifests: JSON Lines
with a header record followed by one entry record per file.

The first non-blank line is the header:

| Field | Type | Meaning |
| --- | --- | --- |
| `format` | string | Always `verilume-workspace`. Another value is refused as not a manifest. |
| `version` | integer | `1`, `2` or `3`. This release writes `3` and reads `1..=3`. Version `4` or higher is refused with "version N is not supported". |
| `root` | string | The folder the manifest describes. The writer canonicalizes it; the reader returns it as recorded. |
| `created` | integer, optional | Unix seconds when the manifest was written. Omitted when unknown. |
| `follow_links` | boolean, optional | `true` when the manifest was built with `--follow-links`. Omitted when false, which is also what versions 1 and 2 mean. |

Each following non-blank line is an entry:

| Field | Type | Meaning |
| --- | --- | --- |
| `path` | string | Path relative to `root`, using `/` as separator. Must not escape `root`: absolute paths, `..` parts, empty paths and backslashes are refused with the line number. |
| `size` | integer | File size in bytes. |
| `mtime` | integer, optional | Modification time in Unix seconds. |
| `mtime_ns` | integer, optional | Modification time in Unix nanoseconds. Version 1 manifests do not carry it; version 2 and later writers include it when the filesystem reports it. |

A malformed entry is reported with its line number. Unknown members are ignored. The reader checks
the header on open and validates `format` and `version`; it does not require every entry to carry
both time fields, and every entry path must stay inside `root`.

A manifest whose indexing walk was cut by `--max` ends with one further record, written after the
last entry because only the walk knows it stopped:

| Field | Type | Meaning |
| --- | --- | --- |
| `trailer` | object | Present once, as the last record, when the walk stopped early. |
| `trailer.capped` | integer | How many files the walk had indexed when `--max` stopped it, which is the cap itself. |

The record is not an entry and is not counted in `files`. A manifest without it names the whole
folder, and `workspace stats`, `diff` and `audit` report no `partial`. Where a manifest has one,
those commands report the number (`partial` in JSON) so that a part of a folder is never read as the
folder.

Writing an index walks the workspace folder by folder: files first, then subfolders ordered by
name, recursively (a depth-first walk). Temporary files written by the editor
(`.verilume.tmp`, `.bigtext.tmp`, `.bak.tmp`) and the manifest destination are excluded. By
default a directory symbolic link is not walked; a file link is listed only when its resolved
target stays inside the workspace root, and a link that leads outside is skipped. With
`--follow-links`, directory links whose target is inside the root are walked, a link back to a
folder already on the walk chain is skipped so cycles end, and a directory link that leads
outside the root is refused with an error. A file link still has to resolve inside the root.
The manifest is replaced atomically so a reader never sees a half-written header. `workspace diff`
is read-only; `workspace refresh` compares against the existing manifest and rewrites it in
version 4, keeping a `follow_links` header set to true for later refreshes, and writes the `trailer`
record itself when its own walk was cut by `--max`. Version 1 manifests
compare by `mtime` (seconds); version 2 and later stamps can use `mtime_ns`. Readers check that a
link read from the disk still resolves inside the root before opening it.

`tests/formats/manifest-v1.workspace.jsonl`:

```json
{"format":"verilume-workspace","version":1,"root":"/data/corpus","created":1700000000}
{"path":"README.md","size":128,"mtime":1700000100}
{"path":"data/clean.jsonl","size":64,"mtime":1700000200}
```

`tests/formats/manifest-v2.workspace.jsonl` adds the sub-second stamp:

```json
{"format":"verilume-workspace","version":2,"root":"/data/corpus","created":1700000000}
{"path":"README.md","size":128,"mtime":1700000100,"mtime_ns":1700000100123456789}
{"path":"data/clean.jsonl","size":64,"mtime":1700000200}
```

`tests/formats/manifest-v3.workspace.jsonl` records the symbolic-link policy:

```json
{"format":"verilume-workspace","version":3,"root":"/data/corpus","created":1700000000,"follow_links":true}
{"path":"README.md","size":128,"mtime":1700000100,"mtime_ns":1700000100123456789}
{"path":"data/clean.jsonl","size":64,"mtime":1700000200}
```

`tests/formats/manifest-v4.workspace.jsonl` is the form a cut walk leaves behind: two entries, then
the record saying the walk stopped at two.

```json
{"format":"verilume-workspace","version":4,"root":"/data/corpus","created":1700000000}
{"path":"README.md","size":128,"mtime":1700000100,"mtime_ns":1700000100123456789}
{"path":"data/clean.jsonl","size":64,"mtime":1700000200}
{"trailer":{"capped":2}}
```

The workspace commands also emit JSON summaries (see [Command JSON and exit codes](#command-json-and-exit-codes)).
`workspace diff` and `refresh` rows use the `stamp` object `{size, mtime, mtime_ns}` where a
stamp is known, with `null` for the side that has no file.

## Patch files

A patch is JSON Lines read by `repair --patches FILE` (one or more files; the switch is
`--patches`). Each non-blank line is
one JSON object. Every field of the object whose name is not a key field is a correction to write
to the record found by the key fields; the key field names default to `id` and are chosen with
`--key`:

```
verilume repair records.jsonl --patches patch.jsonl --key src,id --in-place
```

- Key fields are matched in the order given to `--key` (default `id`). A line must include every
  key field and at least one other field; a key-only line, a non-object line, a missing key field
  or a file that is not UTF-8 JSON is an error and the run writes nothing.
- Values are raw JSON tokens: strings, numbers, booleans, `null`, arrays and objects are written
  as they appear, not re-encoded from a string.
- Two lines for the same key merge field by field. If both lines state the same value for a
  field, the field is accepted once. If they state different values for one field, loading fails
  with a `Refusal::Disagree`: every stated side is recorded with its patch file, source line and
  value, and no file is changed. In `--json` mode the command prints one disagreement record per
  unsettled field followed by an error record and exits with code 2.
- An ordinary patch reads a `null` value as the JSON value `null` to write. With
  `--merge-patch` a `null` value means "remove this field from the record"; a field the record does
  not have is then nothing to do. The same switch applies to patches produced by `ledger --merge-patch`.
- `--write-only` restricts a run to fields the record already has; `--protect` refuses protected
  fields; those are run options, not properties of the patch file.

`tests/formats/patch.jsonl` shows the field-wise merge (the third line adds `explanation` to the
record already patched by the first):

```json
{"id":1,"answer":"B"}
{"id":2,"answer":"C"}
{"id":1,"explanation":"because B"}
```

The loaded fixes are keyed by `id`: `1` has `answer` = `"B"` and `explanation` = `"because B"`;
`2` has `answer` = `"C"`.

`tests/formats/patch-conflict.jsonl` is refused because two lines disagree about `answer`:

```json
{"id":1,"answer":"B"}
{"id":1,"answer":"C"}
```

`tests/formats/patch-composite.jsonl` uses a two-field key when the run passes `--key src,id`:

```json
{"src":"alpha","id":7,"note":"fixed"}
```

`tests/formats/merge-patch.jsonl` holds a `null` value that is a value for an ordinary patch and a
removal for `--merge-patch`:

```json
{"id":1,"answer":"B","obsolete":null}
```

In `repair --json`, a disagreement is printed as one line per field before the final error line:

```json
{"disagree":{"key":{"id":1},"field":"answer","said":[{"patch":"patch-conflict.jsonl","line":1,"value":"\"B\""},{"patch":"patch-conflict.jsonl","line":2,"value":"\"C\""}]}}
```

A removal side carries `"remove":true` instead of `value`. The final error line has the usual
`{"error":"..."}` shape and the command exits 2. With no disagreement and a normal run, the `said`
records are not printed.

## Write confirmation

A writing run proves the byte ranges it touched in two places. Before publication it reads back
the staged temporary file; a failure there does not publish, leaving the original untouched. After
publication it reopens the path afresh (never a mapping of the old file) and reads only the touched
ranges back; a range beyond the end, a short read or a digest that differs is reported
`unconfirmed` with the `expected` and `observed` digests. That ordering is deliberate: a failed
post-publication check **leaves the published file in place and reports unconfirmed rather than
reverting it**. Rolling back silently would destroy a change the ledger or journal already says was
applied, so taking a round back is an explicit undo (`repair --revert`, `jsonl-fix --revert` or
`csv-fix --revert`), not a side effect of a failed proof. A target that changed between preview and
apply is reported `drifted` with both digests instead of being written over. Reports count
`confirmed`, `unconfirmed` and `drifted` targets and carry a bounded `not_confirmed` list; on a
verified write `repaired` counts only confirmed records, not everything attempted.

## Repair ledger

`repair --ledger FILE` appends one JSON object per repaired record to a ledger. The ledger is
append-only: an existing line is never edited or removed, and a later repair round adds its lines
after the earlier rounds, leaving the earlier bytes identical. A line records what changed, the
file it changed, the record's key and the line of the record file, so an undo or replay can work
from the ledger alone.

| Field | Type | Meaning |
| --- | --- | --- |
| `at` | integer, optional | Unix milliseconds when the round was written. Present on entries this build appends; a merged ledger may omit it when no input entry carried a time. |
| `file` | string, optional | The records file the round changed, as a path string. A merged ledger may omit it when unknown. |
| `line` | integer | One-based line number of the record in the records file at the time of the round. |
| `key` | object | Key field names mapped to their JSON values in the order the run used (default `{"id":...}`). |
| `changes` | array | The fields changed by this entry; may be empty in a hand-written entry, in which case there is nothing to undo. |
| `origin` | string, optional | Entry point that performed the round: `window`, `command line` or `protocol`. Absent on entries written by older builds or by hand. |
| `actor` | string, optional | Caller's audit label, stored verbatim (up to 128 single-line characters); never consulted for permission. Absent when none was supplied, or on older or hand-written entries. |
| `confirmed` | boolean, optional | Whether the round's staged read-back confirmed it. Absent on entries written by older builds or by hand. |

Each element of `changes` contains:

| Field | Type | Meaning |
| --- | --- | --- |
| `field` | string | Field name that changed. |
| `before` | JSON token or `null` | The value the field held before the round. Absent before an addition, written as `null` with `added:true`. |
| `after` | JSON token or `null` | The value the round wrote. A removal is written as the marker string `"!"` with `gone:true`; an addition is the new value. |
| `added` | boolean | True when the field was absent before the round. |
| `gone` | boolean | True when the round removed the field. Legacy entries that predate `gone` are read as removed when `after` is the marker `"!"`; this build writes `gone` explicitly. |

Blank lines are skipped. An unreadable or structurally incomplete line is counted as refused by
`ledger` / `ledger-entries` rather than treated as a change. Fields named `field`, `before`,
`after`, `added` and `gone` are the stable members, and `origin`, `actor` and `confirmed` are
optional additions that readers accept when absent; unknown members are ignored.

Reading rounds (`repair --revert`, `--replay`, `ledger --merge`, `ledger --files`,
`ledger-entries`) sorts input ledgers by their earliest `at` (ties keep input order), then walks
entries oldest round first. All ledgers in one walk must use the same key field names. A bounded
reader can stop early and reports how many entries were read, how many were shown and whether it
stopped; a refused line is reported with its file and line.

Merging folds entries by `(file, key)`: the oldest entry supplies `before` and `added`, the newest
supplies `after` and `gone`, and a record changed by more than one round appears once (the folded
count reports how many records were changed again). The merged line keeps `at` only when known,
`file` only when known, then writes `line`, `key` and `changes`. When rounds carry attribution or
proof marks, the folded line also writes `origin`, `actor` and `confirmed` for the newest round
that carries each, plus aligned `origins`, `actors`, `proofs` and `times` arrays with one element
per folded round in round order (`null` where that round did not carry the member, and each array
present only when at least one round carries it). Reading a merged ledger again restores those
per-round marks, so a later merge of a merged ledger keeps every origin. A merge with no records
to write is an error rather than an empty ledger. An existing merge destination is refused unless
`--force` is given. `ledger-entries` emits one row per change (round, ledger line, key, file, field
and both values, plus `origin`, `actor`, `confirmed`, the source `ledger` and `entry_line`, and
`superseded_by` when a later round changed the same field of the same record) plus a closing count
record; its `--field`, `--record`, `--origin` and `--file` filters and `--limit N` (`0` means all)
narrow the list, and it exits 1 when the filters leave nothing.

`tests/formats/ledger.jsonl` shows an ordinary value change, an addition, and a removal:

```json
{"at":1700000000123,"file":"/data/corpus/records.jsonl","line":1,"key":{"id":1},"changes":[{"field":"answer","before":"A","after":"B","added":false,"gone":false},{"field":"note","before":null,"after":"checked","added":true,"gone":false}]}
{"at":1700000001456,"file":"/data/corpus/records.jsonl","line":2,"key":{"id":2},"changes":[{"field":"obsolete","before":"old","after":"!","added":false,"gone":true}]}
```

`tests/formats/ledger-round2.jsonl` is a second round changing the same record's `answer` again:

```json
{"at":1700000005000,"file":"/data/corpus/records.jsonl","line":1,"key":{"id":1},"changes":[{"field":"answer","before":"B","after":"C","added":false,"gone":false}]}
```

Merged oldest-to-newest, those two ledgers produce two records and three changes, with the first
record's `answer` folded from `"A"` to `"C"` and the addition and removal kept:

```json
{"at":1700000000123,"file":"/data/corpus/records.jsonl","line":1,"key":{"id":1},"changes":[{"field":"answer","before":"A","after":"C","added":false,"gone":false},{"field":"note","before":null,"after":"checked","added":true,"gone":false}]}
{"at":1700000001456,"file":"/data/corpus/records.jsonl","line":2,"key":{"id":2},"changes":[{"field":"obsolete","before":"old","after":"!","added":false,"gone":true}]}
```

## Line-fix journal

`jsonl-fix` and `csv-fix` append to a line-fix journal when given `--ledger FILE` with
`--in-place`, and read it with `--revert JOURNAL`; the repair workshop writes the same journal. The
journal is JSON Lines with one object per line and no blank lines. A line that is malformed, has
an unknown marker or version, names an unsupported record type or format, or fails the checks
below is refused with `line N: ...`; the command writes no targets and does not edit the journal.
Unknown object members are ignored.

Every record carries:

| Field | Type | Meaning |
| --- | --- | --- |
| `journal` | string | Always `verilume.line-fix`. |
| `version` | integer | Always `1`; another value is refused as an unsupported version. |
| `type` | string | `fix` or `undo`. |
| `at` | integer | Unix milliseconds when the record was written. |

A `fix` record also carries:

| Field | Type | Meaning |
| --- | --- | --- |
| `format` | string | `jsonl` or `csv`. |
| `file` | string | Target path relative to the journal folder. |
| `before` | object | `{bytes, sha256}` of the target before the repair. |
| `after` | object | `{bytes, sha256}` of the target after the repair. |
| `counts` | object | `{records, repaired, unrepaired}` counts for the run. |
| `edits` | array | Changed spans only; unchanged regions are never stored. |
| `quarantine` | object, optional | The removed sidecar as `{file, bytes, sha256}`. |
| `origin` | string, optional | Entry point that applied the fix: `window`, `command line` or `protocol`. Absent on records written by older builds, by hand, or with `null`. |
| `actor` | string, optional | Caller's audit label, stored verbatim (up to 128 single-line characters); never consulted for permission. Absent when none was supplied, on older or hand-written records, or with `null`. |
| `confirmed` | boolean, optional | Whether the staged read-back confirmed the fix. Absent on older or hand-written records, or with `null`. |

The three attribution and proof members are written on `fix` records only; `undo` records never
carry them. A record missing them still reads, and its `origin`, `actor` and `confirmed` are
treated as unknown rather than refused.

`file` and `quarantine.file` are relative and name a file: empty strings, absolute paths, rooted
paths and drive-prefixed paths are refused; `.` and `..` components are allowed. `sha256` values
are 64 lowercase hexadecimal characters. `edits` are ordered by strictly increasing byte offset
and never overlap. Each edit is an object:

| Field | Type | Meaning |
| --- | --- | --- |
| `at` | integer | Byte offset in the before file where the replaced span starts. |
| `line` | integer | One-based line number of the changed text; zero is refused. |
| `before` | string | Base64 of the replaced bytes; empty for an insertion. |
| `after` | string | Base64 of the replacement bytes; empty for a deletion. |

The base64 fields use the standard RFC 4648 alphabet with padding, and an empty byte string is
the empty string. An empty `edits` array is accepted only when `before` and `after` are equal and
`quarantine` is present. The edit spans must fit the before file, and their sizes must produce
`after.bytes`; a mismatch, an invalid digest or invalid base64 is refused.

An `undo` record also carries `entry`, the one-based ordinal of a `fix` record. Only `fix` records
increment the ordinal. `entry` must name a fix that appeared earlier in the journal and must not
repeat an undo for the same fix.

Applying edits forward replaces each `before` span with `after` in offset order and copies the
unchanged bytes between them. Reversing walks the edits from the end and locates each span in the
after file at `at` plus the size change accumulated from earlier edits, checking the bytes and the
before digest. The current target must still match the recorded digest: a target that drifted
from `after` is refused, and a repair never overwrites a target whose `before` digest no longer
matches.

Writing is write-ahead: the fix record is appended, flushed and synced before the repaired target
replaces the original. An undo record is appended only after the restore succeeds. Reverting walks
fix records in reverse journal order, skipping fixes that already have an undo record. A target
that matches `before` is already restored: the undo record still records the bookkeeping unless
this is a dry run. A missing target, or a target matching neither digest, is refused; a later
refusal for a target also blocks earlier fixes for the same target. A dry run validates the
reversal without changing the target, journal or sidecar, and a repeated undo changes nothing. A
quarantine sidecar is removed only when its bytes still match the recorded digest; a modified
sidecar is kept and reported, an absent one is reported absent, and a refused target keeps its
sidecar.

`tests/formats/line-fix-journal.jsonl` holds a JSONL fix with a quarantine sidecar, a CSV fix and
an undo record. The same records, indented for reading:

```json
{
  "journal": "verilume.line-fix",
  "version": 1,
  "type": "fix",
  "at": 1700000000000,
  "format": "jsonl",
  "file": "data/bad.jsonl",
  "before": {
    "bytes": 20,
    "sha256": "661c2d8d89f01407a71e8363b4a7f3769b06bdb47c75b07c269fc38dd4a53736"
  },
  "after": {
    "bytes": 18,
    "sha256": "c63f6dd68b68601e7315ea40d28bc34e55379e4fa65f82b1d32228429aeafcde"
  },
  "counts": {"records": 2, "repaired": 2, "unrepaired": 0},
  "edits": [
    {"at": 7, "line": 1, "before": "LA==", "after": ""},
    {"at": 17, "line": 2, "before": "LA==", "after": ""}
  ],
  "quarantine": {
    "file": "quarantine/bad.jsonl",
    "bytes": 28,
    "sha256": "305b3bb062a49103b1c0578a058eea162c4b4465305090efe6d8978ea5dc9d89"
  }
}
```

The second fix changes one CSV field:

```json
{
  "journal": "verilume.line-fix",
  "version": 1,
  "type": "fix",
  "at": 1700000000500,
  "format": "csv",
  "file": "data/table.csv",
  "before": {
    "bytes": 8,
    "sha256": "492d5ea496056f1a6a6592241032fab764c321596317930b4fa0e1e8bc3b7470"
  },
  "after": {
    "bytes": 10,
    "sha256": "2d630f2478d8102f2f88be6238322b0178a5cac0e6c6514faba956d18bba9bc4"
  },
  "counts": {"records": 2, "repaired": 1, "unrepaired": 0},
  "edits": [{"at": 6, "line": 2, "before": "Mg==", "after": "IjIi"}]
}
```

The undo record marks the first fix as reverted:

```json
{"journal": "verilume.line-fix", "version": 1, "type": "undo", "at": 1700000001000, "entry": 1}
```

## Reports

Both repair and workspace audit can write a report pair: a Markdown file for people and a JSON
file for programs. `--report OUT` picks the names: `OUT` ending in `.json` names the JSON half and
its sibling `.md` is the Markdown half; `OUT` ending in `.md` names the Markdown half and its
sibling `.json` is the JSON half; any other `OUT` is treated as a base name with `.md` and `.json`
added. A report name that would overwrite a file the command reads or writes is refused. The
Markdown half is written first, then the JSON half. A preview (`--dry-run`) or check (`--verify` or
`--files`) report never claims a completed repair; its rows use the status of what was found or
checked.

The JSON report has these top-level members:

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | string | Always `verilume.report`. |
| `version` | integer | `1`. |
| `tool` | string | Program name that wrote the report (`verilume`). |
| `tool_version` | string | Program version, for example `0.27.0`. |
| `generated` | integer | Unix seconds when the report was made. |
| `generated_at` | string | The same instant formatted as RFC 3339 UTC (`2025-12-24T22:20:00Z`). |
| `summary` | object | Counts `{ok, findings, refused, cancelled}`, all integers. |
| `rows` | array | One row object per file or item, in report order. |
| `notices` | array of strings | Free-form additions such as `run: repair` or the checked formats. |

A row has required members `path`, `status` and `reason`. `status` is one of `ok`, `findings`,
`refused` or `cancelled`. Optional members are omitted when not applicable: `inputs` (array of
input file names), `changed`, `already`, `not_taken` (non-negative integers), `verified`
(boolean), and for a row read from a ledger entry `ledger` (the ledger path) with `entry_line`
(the one-based line in that ledger). `refused` and `cancelled` rows carry no counts or verification
result.

| Status | Meaning |
| --- | --- |
| `ok` | The item was handled or checked and met the run's expectation. |
| `findings` | The item was read and differs from what was expected, or holds format findings; the run did not complete it. |
| `refused` | The item could not be handled because a rule refused it or its input could not be read. |
| `cancelled` | The run stopped before reaching the item. |

For `workspace audit`, audit statuses map onto report statuses as follows: audit `ok` to `ok`;
audit `findings` and `changed` to `findings`; audit `missing` and `unreadable` to `refused`; audit
`skipped` and `skipped_binary` to `cancelled`. A run that was cancelled or did not open its input
adds a `cancelled` row. Notices include the scope, the workspace root, the checked formats
(`csv, tsv, psv, json, jsonl, ndjson`), whether JSON schema findings were counted, the JSON shape
reference when one was given, and, when repair ledgers were checked, the ledger paths.

### Report JSON

`tests/formats/report.json` is the fixture for this shape:

```json
{
  "generated": 1766614800,
  "generated_at": "2025-12-24T22:20:00Z",
  "kind": "verilume.report",
  "notices": [
    "run: repair",
    "key fields: id"
  ],
  "rows": [
    {
      "already": 1,
      "changed": 2,
      "inputs": [
        "patch.jsonl"
      ],
      "not_taken": 0,
      "path": "done.log",
      "reason": "repaired 2 records; 1 already agreed",
      "status": "ok",
      "verified": true
    },
    {
      "already": 0,
      "changed": 0,
      "inputs": [
        "patch.jsonl"
      ],
      "not_taken": 1,
      "path": "drift.log",
      "reason": "the file does not hold 1 corrections: id=7 answer",
      "status": "findings",
      "verified": false
    },
    {
      "inputs": [
        "protected.jsonl"
      ],
      "path": "held.log",
      "reason": "protected field answer",
      "status": "refused"
    },
    {
      "path": "cut.log",
      "reason": "stopped before this file",
      "status": "cancelled"
    }
  ],
  "summary": {
    "cancelled": 1,
    "findings": 1,
    "ok": 1,
    "refused": 1
  },
  "tool": "verilume",
  "tool_version": "0.27.0",
  "version": 1
}
```

### Report Markdown

`tests/formats/report.md` is the fixture for the Markdown rendering of the same report:

```markdown
# Verilume report

- tool: verilume 0.27.0
- generated: 2025-12-24T22:20:00Z
- summary: 1 ok, 1 findings, 1 refused, 1 cancelled

| status | path | changed | already | not taken | verified | reason | inputs |
| --- | --- | ---: | ---: | ---: | --- | --- | --- |
| ok | done.log | 2 | 1 | 0 | yes | repaired 2 records; 1 already agreed | patch.jsonl |
| findings | drift.log | 0 | 0 | 1 | no | the file does not hold 1 corrections: id=7 answer | patch.jsonl |
| refused | held.log | — | — | — | — | protected field answer | protected.jsonl |
| cancelled | cut.log | — | — | — | — | stopped before this file | — |

## Notices

- run: repair
- key fields: id
```

The table columns are fixed in the order `status`, `path`, `changed`, `already`, `not taken`,
`verified`, `reason`, `inputs`. When any row names a ledger source (as `reconcile --report` rows
do), `ledger` and `entry line` columns are added after `path`, giving the order `status`, `path`,
`ledger`, `entry line`, `changed`, `already`, `not taken`, `verified`, `reason`, `inputs`. Missing
counts and verification render as an em dash (`—`), as does an empty `inputs` list. `verified`
renders as `yes` or `no`. Cell text escapes `|` and flattens
line breaks and tabs to spaces so a value cannot break the table. Notices are listed under
`## Notices` as `- ` bullets; when there are none, the section is omitted. Text values in either
half pass through the settings redactor per value; when no redactor is available, non-empty text is
written as `<hidden>`.

### Investigation case report

An investigation case (`.verilume-case`, see `verilume::case`) can be saved as the same kind of
pair: **Save report…** in the case window writes `NAME.md` and `NAME.json` beside each other, and
`verilume::case::report_pair` returns both texts with one redactor salt so a secret reads the same
way in each half. The two halves follow the report pair naming rules above. The Markdown half keeps
the incident report a person reads: the title and summary, a source table (with the check result
when the case was checked), then each piece of evidence with its note, excerpt and time. Table
cells escape `|` and flatten line breaks and tabs, as in the shared report table.

The JSON half has these top-level members:

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | string | Always `verilume.case-report`. |
| `version` | integer | `1`. |
| `tool` | string | Program name that wrote the report (`verilume`). |
| `tool_version` | string | Program version, for example `0.27.0`. |
| `generated` | integer | Unix seconds when the report was made. |
| `generated_at` | string | The same instant formatted as RFC 3339 UTC. |
| `checked` | boolean | Whether a check result is included (`true`) or the case alone (`false`). |
| `title` | string | The case title, or empty when it has none. |
| `summary` | string | The case summary, or empty. |
| `created`, `updated` | string | The case's timestamps as stored (RFC 3339 UTC). |
| `sources` | array | One object per source, in case order. |
| `evidence` | array | One object per piece of evidence, in case order. |

A source object has `id`, `path`, `size`, `head_sha256`, `head_len` and, when present, `rel`
(its path from the case folder), `member` (the archive member), `unpacked` (`true` when offsets
are in unpacked text), `modified` and `encoding`. When `checked` is `true` it also has `state` and
`state_text` (see below), and a missing source adds `state_detail` with the reason. A source
`state` is one of `same`, `grown`, `changed`, `replaced`, `missing` or `not_checked`; the Markdown
table shows the matching `state_text` (`Unchanged`, `Grown (lines added)`, `Changed`,
`Replaced (another file)`, `Not found`, `Not checked`).

An evidence object has `source`, `line`, `line_exact`, `line_span`, `lines`, `start`, `end`,
`sha256`, `note`, `text` and `text_cut`; `time`, `zone`, `utc` and `added` appear when the case
has them. `lines` is `null` when `text_cut` is `true`. It repeats the source's `path` and, when
present, `rel`, `member` and `unpacked`, so a script can follow the same path reference without
joining it back to the source list. When `checked` is `true` it also has `state` and `state_text`:
`ok` (`In place`), `changed` (`Changed since it was added`), `out_of_range` (`Past the end of the
file`) or `unchecked` (`Not checked`). Without a check, source and evidence objects omit the
`state` and `state_text` members and `checked` is `false`.

Paths keep their readable local or address spelling; secrets embedded in an address are hidden.
Every text value read from the case — title, summary, paths, members, notes, excerpts, times and
encoding names — passes the settings redactor per value. `tests/formats/case-report.json` and
`tests/formats/case-report.md` show both halves of the same checked case.

## Command JSON and exit codes

Commands that support `--json` write one JSON value (sometimes JSON Lines: one record per line)
to stdout and keep diagnostics on stderr. An error in JSON mode is written on stdout as
`{"error":"..."}` and returns exit code 2; in text mode an error is written on stderr as
`verilume <command>: <message>` and also returns 2. The general convention is:

- `0`: the command completed; for search commands, something matched; for check/diff commands, no
  findings.
- `1`: the command completed but found nothing, found findings or differences, or refused to
  write some or all corrections (per command below).
- `2`: an error, a refused command, an unreadable input, or a disagreement that stopped a run.

Exit codes are stable; `--json` does not change the code for a given outcome.

### Workspace commands

`workspace index ROOT --out INDEX [--follow-links] [--json]` writes a version 4 manifest. Its JSON
record has
`{"index","root","files","bytes","excluded","excluded_by_rule","unreadable","capped"}`: the
manifest path, workspace root, file and byte counts, excluded counts (total and by `--except`
rule), unreadable count, and whether the file cap was reached. Errors return 2.

`workspace stats INDEX [--json]` prints
`{"root","files","bytes","extensions":[{"extension","files","bytes"}],"partial"}` and returns 0.
`partial` is the cap the indexed manifest recorded, or `null` for a manifest that names its whole
folder.

`workspace diff INDEX [--json]` and `workspace refresh INDEX [--json]` share these counts and
rows, plus `partial` with the same meaning: for a refresh it is the file the run wrote, for a diff it
is the manifest it read.

| Field | Meaning |
| --- | --- |
| `command` | `"diff"` or `"refresh"`. |
| `root` | Workspace root recorded in the manifest. |
| `added`, `removed`, `changed`, `same` | File counts against the manifest. |
| `missing`, `unreadable`, `over_limit` | Findings that prevented a normal comparison. |
| `findings` | Total findings (`missing + unreadable + added + removed + changed + over_limit`). |
| `capped`, `truncated` | Whether a walk limit or output limit shortened the row list. |
| `rows` | Change rows `{path, status, from?, to?}`. |

`refresh` adds `index` (the manifest path) and `files` (the number of entries written). A change
row's `status` is one of `added`, `removed`, `changed`, `same`, `unreadable`, `over_limit` or
`missing`; `from` and `to` are stamps `{size, mtime, mtime_ns}` or `null`. `diff` does not write
the manifest. Both return 0 when `findings` is 0, 1 when `findings` is greater than 0, and 2 on an
error.

`workspace search --json` prints one record per hit, `{"file","line","offset","text"}`, and returns
0 for at least one hit, 1 for none, 2 on an error.

`workspace audit INDEX [--ledger LEDGER]... [--schema] [--shape REF] [--chat] [--json]` prints
`{"command":"workspace audit","root","ok","findings","changed","missing","unreadable","skipped",
"skipped_binary","over_limit","truncated","index_capped","cancelled","ledgers","schema","shape","chat","rows"}`.
`index_capped` is the cap recorded in the manifest this audit read, or null when that index names its
whole folder; the files past it were never named, so no row can show them and the report says so in a
notice.
Each row has `path`,
`status` (one of `ok`, `findings`, `changed`, `missing`, `unreadable`, `skipped`,
`skipped_binary`), `findings` (count), `details` (array), and optional `error`, `size`, `mtime_ns`.
When repair ledgers were checked, a readable row also carries `ledger`: `{rounds, entries, records,
changes, says_otherwise, not_in_file, drift: [{key, field, says, meant}], undone}`. `ledgers` lists
the checked ledger paths. `schema` says whether JSON schema drift findings were counted; `shape` is
the JSON shape reference path or null; `chat` says whether JSON Lines were read as chat records.
With `--schema`, a JSON or JSON Lines file reports fields
missing from some records, fields holding more than one kind of value, and close names that read as
each other misspelled. With `--shape REF`, each JSON or JSON Lines file is compared with the
reference's records and reports fields only in the reference, only in this file, changed in kind,
or held by every record on one side only; a reference with no JSON records is refused. With
`--chat`, each JSON Lines record is checked as a conversation (roles, content, tool calls,
ShareGPT `conversations` or legacy `prompt`/`completion`); JSON documents keep the document check.
Nothing in
the audit writes to a file; a drifted or undone row reports
what the newest round holds and leaves the bytes alone. The command returns 0 when no attention
is needed (`findings`, `changed`, `missing` and `unreadable` are all zero), 1 when any of them is
non-zero, and 2 on an error. `--report OUT` writes a report pair in addition to stdout.

### Repair and ledger commands

`repair TARGET --patches PATCH... [--json]` (with `-o`, `--in-place`, `--dry-run` or `--verify`)
prints one JSON object with these members:

| Member | Type | Meaning |
| --- | --- | --- |
| `file` | string | Records file repaired or checked. |
| `key` | array of strings | Key field names in matching order. |
| `patches` | array | Patch files read. |
| `revert`, `replay` | boolean | Whether the run undid or replayed from a ledger. |
| `other_files` | array | Other files the ledger names. |
| `records` | integer | Records read. |
| `repaired` | integer | Records changed (or that would change in a dry run); on a verified write, only confirmed records. |
| `confirmed`, `unconfirmed`, `drifted` | integer | Target counts from the write confirmation: confirmed writes, published writes whose read-back did not confirm, and targets that changed between preview and apply. |
| `not_confirmed` | array | Bounded list of `{"target","status","expected","observed","reason"}` for targets that were not confirmed or drifted. |
| `already` | integer | Records already holding the requested values. |
| `untouched` | integer | Records not named by any correction. |
| `repeated` | integer | Corrections naming the same value again. |
| `missing`, `ambiguous` | integer | Keys not found or matching more than one record. |
| `protect`, `write_only` | boolean or list | Protected and write-only options in effect. |
| `refused`, `protected` | array | Refused corrections and protected fields held back. |
| `dry_run` | boolean | True when nothing was written. |
| `verified` | boolean or null | Whether a read-back of the written file matched. |
| `added_fields`, `removed_fields` | array | `{"field","records"}` counts of fields added or removed. |
| `ledger` | string or null | Ledger path appended to. |
| `changes` | array | One `{"line","key","fields":[{"field","before","added","after","removed"}]}` per changed record. |

`missing`, `refused` and `protected` entries include `key`, `patch_line` and `patch`; refused
entries also include `field` and a `near` hint; protected entries include `field`. `--verify` prints
`{"file","key","protect","write_only","verify":true,"patches","revert","replay","checked","ok",
"wrong","drift","absent":[{"key","patch_line","patch","was_there"}]}`. When no disagreement is
disabled, disagreement records are printed before the error as shown under [Patch files](#patch-files).

For a run over one file, exit code 0 means it completed, 1 means no key matched, `--strict` left a
correction unwritten, or `--verify` found drift or a missing correction; 2 means an error or a
refused run. For a run over several files, 2 means a file could not be paired or refused what it
was handed, 1 means nothing was written or a check found drift, and 0 otherwise.

`ledger LEDGER... [--json]` audits ledgers without touching the records files. Its record has
`ledger`, `entries`, `records`, `changes`, `key` (array), `file` (first records file or null),
`there` (whether that file exists), `files` (all records files), `first_at`, `last_at`,
`from_file_date`, `repeated` (records changed again by a later round), `fields` (array of
`{"field","changes","added","removed"}`), `refused` and `refused_more`. It returns 1 when no ledger
holds a record, 0 otherwise, and 2 on an error.

`ledger LEDGER... --merge -o OUT [--force] [--json]` prints a record with `merged` (OUT),
`records`, `changes`, `folded` (records changed again), `key`, `file`, `there`, `files`, `first_at`,
`last_at` and `from` (input ledgers). It returns 0 when records were written, 1 when there was
nothing to write, and 2 on an error or refused destination.

`ledger-entries LEDGER... [--json]` prints change rows `{"round","line","key","file","field",
"before","after","origin","actor","confirmed","ledger","entry_line","superseded_by"}` and a
closing count record; `before` is null when the field was absent before the round and `after` is
null when the round took it out; `origin`, `actor` and `confirmed` are null when the entry did not
carry them, and `superseded_by` is null unless a later round changed the same field of the same
record (in which case it names that round, ledger and line). The `--field`, `--record`, `--origin`
and `--file` filters narrow the rows. It returns 1 when the filters leave nothing and 2 when a
ledger cannot be read, disagrees about its key, or holds nothing to undo.

`reconcile LEDGER... [--json]` walks each recorded field against the records files as they are
now, in the order a revert walks the rounds. It prints one row per recorded field:
`{"round","line","key","file","field","status","expected","observed","reason","ledger",
"entry_line","superseded_by"}`. `status` is `still matching`, `superseded`, `drifted` or
`missing target`; `expected` is what the entry left the field saying, `observed` is what the file
says now, `reason` explains the verdict, and `ledger` with `entry_line` cites where the row came
from. The closing record is `{"status":"total","entries","rows","still_matching","superseded",
"drifted","missing_targets","files"}`. Exit code 1 when any field drifted or any target is
missing, 2 when a ledger cannot be read. `--report OUT` also writes a Markdown and JSON report
pair whose rows each cite the ledger path and entry line.

### Finding commands

`schema FILE... [--top N] [--json]` and `schema -r DIR ... [--top N] [--json]` print one record
per file read: `{"file","records","fields","skipped","capped","missing","mixed","clashes",
"findings"}`. `records` counts the JSON objects read, `fields` the distinct key paths seen,
`skipped` the lines that were not JSON objects, `capped` says the path census reached its cap,
and `findings` is the total of the three finding arrays before `--top` cuts each list (default
10). Each `missing` entry is `{"path","records"}` for a field some records lack, rarest first,
with how many records held it; each `mixed` entry is `{"path","types"}` with the kinds joined
by ` | `; each `clashes` entry is `{"a","b","edits"}` for two names under one parent that read as
each other misspelled. A batch writes a record per file and then a closing
`{"status":"total","files","clean","with_findings","skipped","failed","findings"}` record:
`files` counts the files named or reached, `clean` the ones with no finding, `with_findings` the
ones with any, `skipped` Verilume work files, `failed` files that could not be read, and
`findings` the total. The same totals go to stderr. The exit code is 0 when no finding is
reported, 1 when any is, and 2 on an error or a failed file.

`shapediff BEFORE AFTER [--top N] [--json]` and `shapediff --against REF FILE... [--top N]
[--json]` print one record per comparison: `{"first","second","records","fields","dropped",
"added","kinds","optional","findings"}`. `records` is `{"first","second"}` with the JSON objects
each corpus holds and `fields` the same pair for the distinct key paths seen. Each `dropped`
entry is `{"path","seen","records"}` for a field only the first corpus holds; each `added` entry
has the same shape for a field only the second holds; each `kinds` entry is `{"path","from",
"to"}` for a field both hold whose kinds changed; each `optional` entry is `{"path","from",
"to"}` for a field held by every record on one side only, with each side's `[seen,records]`
pair. `findings` is the total of the four arrays before `--top` cuts each list (default 10). A
batch writes one record per comparison and then a closing
`{"status":"total","files","clean","with_findings","skipped","failed","findings"}` record with
the same meanings as the one `schema` writes and the same totals on stderr. The exit code is 0
when the shapes agree, 1 when any finding is reported, and 2 on an error or a failed file.

`keydiff BEFORE AFTER [--key F[,F...]] [--patch OUT] [--json]` writes one finding record for
each changed, removed or added key and then a total record; a batch (`--against BEFORE FILE...`)
writes each finding with `first` and `second` naming the compared pair, then that pair's total,
and closes with `{"status":"total","files","clean","with_findings","skipped","failed",
"findings"}` for the batch. A finding is `{"status","key","changes","patch"}`: `status` is
`changed`, `removed` or
`added`; `key` is the key object as parsed JSON (or its text when not JSON); each `changes`
entry is `{"field","op","from","to"}`, where `op` is `changed`, `added` or `dropped`, `from` is
left out when the field was added and `to` when it was dropped, and values are JSON values; and
`patch` is the forward RFC 7386 merge patch text for a changed record, or null otherwise. A
single `--patch OUT` writes each changed record's `patch` line; a batch `--patch-dir DIR` writes
one restore patch per changed file, named for `repair --patch-dir`. The total is `{"status":
"total","first","second","keyed_on","records","same","changed","field_changes","removed",
"added","keys_repeated","not_records","without_key","gained_nulls","patched","patch_file",
"findings"}`: `status` is `"total"`, `keyed_on` is the key field array, `records` is
`{"before","after"}` counting JSON objects, `same`, `changed`, `field_changes`, `removed` and
`added` count records and differing fields, `keys_repeated`, `not_records` and `without_key`
are `{"before","after"}` counts of repeated keys, unparsed lines and records without a key,
`gained_nulls` counts fields grown to null, `patched` counts records written to a patch or is
null when no patch was asked for, `patch_file` names the patch written or is null, and
`findings` is `changed + removed + added`. The exit code is 0 when `findings` is 0, 1 when it is
non-zero, and 2 on an error or a failed file.

`jsonl-fix FILE... [--json]` reports a repair only with `--dry-run`, `-o OUT` or `--in-place`
(a plain run prints repaired lines on stdout, where a report would mix with them) and writes one
record per file read: `{"file","mode","changed","lines","valid","repaired","unrepaired","fixes",
"problems","capped","confirmed","unconfirmed","drifted","not_confirmed"}`. `confirmed`,
`unconfirmed` and `drifted` count targets from the write confirmation, and `not_confirmed` lists
each target with `status`, `expected`, `observed` and `reason`; on a verified write `repaired`
counts only confirmed records. `mode` is `preview` for `--dry-run`, `copy` for `-o OUT` and `in-place`
for a rewrite (`--in-place`, or `-o` naming the input); `changed` says whether any line would be
or was rewritten; `lines` counts non-empty lines read; `valid`, `repaired` and `unrepaired`
count lines already valid, rewritten to valid JSON (a comment-only line that was removed or a
double-encoded line unwrapped with `--unwrap` counts here), and still invalid; `fixes` has one count
per kind (`trailing_comma`, `duplicate_comma`, `trailing_semicolon`, `semicolon_separator`,
`leading_separator`,
`missing_comma`,
`missing_colon`, `missing_bracket`, `equals_separator`,
`python_literal`, `js_literal`, `sql_literal`, `ruby_literal`, `ruby_symbol`,
`non_finite`, `number_syntax`,
`single_quote`, `template_string`, `string_prefix`, `smart_quote`, `full_width`,
`full_width_number`, `unicode_space`, `unescaped_quote`, `comment`,
`unwrapped`, `unquoted_key`,
`unquoted_value`, `control_char`, `bad_escape`, `bom`);
`problems` lists at most
10000 unrepaired lines as `{"line","at","message"}`, with 1-based `line`, the line's starting
byte `at`, and the repair `message`; `capped` says whether that list was cut. With
`--quarantine BAD` (one file with `-o OUT` or
`--in-place`), unrepaired lines are left out of the repaired output and written to `BAD` as JSON
Lines records `{"line","at","message","text"}`, where `message` is the repair message and `text`
is the line without its line break;
the record also carries `quarantine` (the displayed path) and `quarantined` (the count), and
`changed` is true when a line was repaired or quarantined. A batch and `--dry-run` refuse
`--quarantine`, and `BAD` may not name the input or output. With `--quarantine-dir DIR` (a batch
with `--in-place`), each file read gets its own sidecar at `DIR/<file name>.bad.jsonl`, written
like `BAD` above, and every file record carries `quarantine` and `quarantined`; a clean file still
writes an empty sidecar, replacing a stale one. `DIR` is created if missing, may not be a file,
and refuses `--quarantine`, `--dry-run`, two inputs with the same file name or a sidecar that
would land on an input; a recursive run skips files inside `DIR`. A batch (several files or
`-r DIR`, with `--dry-run` or `--in-place`) writes a record for every file read and then
`{"status":"total","files","changed","unchanged","skipped","failed","lines","valid","repaired",
"unrepaired","fixes"}`; a file that could not be read is named on stderr and counted only in
`failed`, and a Verilume work file in `skipped`. The exit code is 0 when every line is valid
afterwards (or every still-invalid line was quarantined), 1 when any line remains invalid, and 2
on an error or a failed file.

`csv-fix FILE... [--json]` reports a repair only with `--dry-run`, `-o OUT` or `--in-place`
(a plain run writes repaired bytes on stdout, where a report would mix with them) and writes one
record per file read: `{"file","mode","changed","records","repaired","unrepaired","fixes",
"problems","capped","confirmed","unconfirmed","drifted","not_confirmed"}`. `confirmed`,
`unconfirmed` and `drifted` count targets from the write confirmation, and `not_confirmed` lists
each target with `status`, `expected`, `observed` and `reason`; on a verified write `repaired`
counts only confirmed repaired fields. `mode` is `preview` for `--dry-run`, `copy` for `-o OUT` and `in-place`
for a rewrite (`--in-place`, or `-o` naming the input); `changed` says whether any field would be
or was rewritten; `records` counts records read; `repaired` counts fields rewritten so their
quote syntax reads back cleanly; `unrepaired` counts records whose field count differs from the
table's; `fixes` has one count per quote fault (`stray_quote`, `unclosed_quote`); `problems`
lists at most 10000 unrepaired records as `{"line","at","got","want"}`, with 1-based `line`, the
record's starting byte `at`, its field count `got` and the table's `want`, and `capped` says
whether that list was cut. With `--quarantine BAD` (one file with `-o OUT` or `--in-place`),
records whose field count differs are left out of the repaired output and written to `BAD` as
JSON Lines records `{"line","at","got","want","message","text"}`, where `message` says the
count difference and `text` is the record without its trailing line break; the record also carries `quarantine` (the displayed path) and `quarantined` (the
count), and `changed` is true when a field was repaired or a record was quarantined. A batch and
`--dry-run` refuse `--quarantine`, and `BAD` may not name the input or output. With
`--quarantine-dir DIR` (a batch with `--in-place`), each file read gets its own sidecar at
`DIR/<file name>.bad.jsonl`, written like `BAD` above, and every file record carries `quarantine`
and `quarantined`; a clean file still writes an empty sidecar, replacing a stale one. `DIR` is
created if missing, may not be a file, and refuses `--quarantine`, `--dry-run`, two inputs with
the same file name or a sidecar that would land on an input; a recursive run skips files inside
`DIR`. A batch (several files or `-r DIR`, with `--dry-run` or `--in-place`) writes a record for
every file read and then
`{"status":"total","files","changed","unchanged","skipped","failed","records","repaired",
"unrepaired","fixes"}`; a file that could not be read is named on stderr and counted only in
`failed`, and a Verilume work file in `skipped`. The exit code is 0 when every record has the
table's field count afterwards (or every record that still differs was quarantined), 1 when any
record still differs, and 2 on an error or a failed file.

### Evaluation checks

`eval-check EVAL [--against TRAIN] [--field PATH] [--threshold N] [--top N] [--keep OUT]
[--keep-train OUT] [--json]` prints one
record per matching pair, `{"status","eval","eval_line","eval_at","against","match_line","match_at",
"similarity"}`. `status` is `"duplicate"` without `--against` and `"leak"` with it; `eval` and
`against` (or null) are the paths as displayed, lines are 1-based physical lines, offsets are
bytes, and `similarity` is the estimated MinHash similarity at or above the threshold. For one
EVAL, the last record is `{"status":"total","eval","against","field","threshold","records":
{"eval":{"records","used","missing","bad"},"against":{...} or null},"matches","capped"}`:
`field` is the named path or null, and `records` counts each line, the ones that held usable text,
the ones whose text was
empty or absent, and the ones that were not JSON or UTF-8. `--top N` cuts the pair records and
leaves `matches` whole; `capped` says the run reached 10000 matches, and the text mode also says
so on stderr. With `--keep OUT`, `OUT` receives the evaluation file without the matched records
(within the file, a record is compared only with earlier kept records; with `--against`, only
with the training records), and every other line — blank, not JSON or UTF-8 included — is copied
byte for byte. With `--keep-train OUT`, which needs `--against TRAIN`, `EVAL` is the indexed side
and `TRAIN` is streamed; `OUT` receives the training file without the records that match `EVAL`,
every other line is copied byte for byte, and `kept` and `dropped` count the training file's lines.
In both cases the total record also carries `{"clean":{"out","kept","dropped"}}` for `--keep` or
`{"clean_train":{"out","kept","dropped"}}` for `--keep-train`, where `out` is the displayed output
path, `kept` counts the lines written, and `dropped` counts every matched record even when
`matches` reached its cap. The two switches cannot be used together. Each refuses to overwrite
`EVAL`, `TRAIN` or the report output, and the report output refuses to overwrite `EVAL` or `TRAIN`.
A batch (several EVAL files or `-r DIR`) writes each file's pair records and total with its
`eval`, then closes with `{"status":"total","files","clean","with_findings","skipped","failed",
"findings"}` for the batch. The command returns 0 when no pair is found, 1 when any is found, and
2 on an error or when no record held text to compare.

### Other JSON commands

`filter`, `count`, `grep`, `levels` and the other reading commands follow the same error shape and
exit convention: 0 when something matched, 1 when nothing matched, 2 on an error. Their records
include `file`, `line`, `offset`, `text` and `context` (where applicable); `count` prints one
`{"file","count"}` record per file; `stats` prints the detailed statistics object. A command's
`--json` output is stable in the same additive sense as the files above: existing names, types and
meanings do not change, and new members may appear.

## MCP interface

`verilume mcp` speaks JSON-RPC 2.0 over stdin/stdout, one JSON object per line. Each response has
`jsonrpc: "2.0"`, the request `id`, and either `result` or `error`. Notifications (requests without
an id) get no reply. A line longer than 1 MiB is refused; server messages go to stderr so the
protocol stream stays clean.

### Protocol versions and handshake

This server supports the modern protocol version `2026-07-28` and the legacy versions
`2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`.

- `server/discover` is the modern handshake. Its result carries `supportedVersions` (newest first),
  `capabilities` (`{"tools":{}}`), `instructions` (including the `verilume_help` tool name),
  `resultType` `"complete"`, plus `_meta["io.modelcontextprotocol/serverInfo"]` naming the server
  (`{"name":"verilume","version":"..."}`).
- `initialize` is the legacy handshake. Its result carries the negotiated `protocolVersion`,
  `capabilities`, `serverInfo` and `instructions`.
- `ping` returns `{}`.
- A modern request must carry the `_meta` object under `params` with both
  `io.modelcontextprotocol/protocolVersion` and `io.modelcontextprotocol/clientCapabilities`;
  missing metadata is an invalid-params error.
  An unsupported version returns JSON-RPC error `-32022` with
  `data:{"supported":[...],"requested":"..."}`.
- Every modern response carries `resultType` set to `"complete"` and
  `_meta["io.modelcontextprotocol/serverInfo"]`.

Errors use JSON-RPC codes `-32700` (parse error), `-32600` (invalid request), `-32601` (unknown
method) and `-32602` (invalid params).

### Tools

`tools/list` returns `{"tools":[...]}`. Each offered command is exposed as a tool whose name is
`verilume_<command>`, with `title` (`Verilume ...`), `description`, and an `inputSchema` object of
type `object` containing the command's named parameters as properties and an `args` property of
type `array` whose items are strings. A separate `verilume_help` tool takes an optional
`{"command":{"type":"string"}}` and returns the command's usage text.

Ten commands are not offered over MCP because they change files or spend credits: `replace`,
`print`, `rename`, `repair`, `ledger`, `case`, `split`, `sqldump`, `ask` and `mcp`. Calling one
returns a tool result with `isError:true`, no `structuredContent`, and text saying it is "not
offered here".

The following switches can never be passed through MCP: `--in-place`, `--apply`, `--force`,
`--bak`, `--revert`, `--replay`, `--merge`, `--merge-patch`, `--all-files` and `--relocate`. The
server is read-only by default. Output switches `-o`, `--out`, `--output`, `--out-dir`, `--patch`,
`--patch-dir`, `--keep` and `--keep-train` write nothing unless `--allow-write` is given, and then
only a new file under one of the allowed roots and not through a symlink. `--root DIR` may be
repeated to set the readable folders (the working directory if none is given); a path that
escapes every root or follows a link out of one is refused. `--settings FILE` chooses the privacy
settings, `--no-redact` turns redaction off, and `--limit N` caps tool output bytes.

`tools/call` returns
`{"content":[{"type":"text","text":"..."}],"isError":false|true,"structuredContent":{...}}`. A
command result's structured content is `{"command","argv","exit","bytes","truncated","hidden"}`;
`isError` is true when the command exits with code 2 or more. The help tool returns
`structuredContent` `{"command":"..."}` when a command was named or `{"commands":[...]}` when it
was not. Hidden-tool calls return only text content.

`--print-config` (and the library `mcp::plan`) prints the client setup as JSON:

```json
{
  "mcpServers": {
    "verilume": {
      "command": "verilume",
      "args": ["mcp", "--root", "/data/corpus", "--limit", "16384"]
    }
  },
  "verilume": {
    "roots": ["/data/corpus"],
    "write": "refused",
    "redact": "on",
    "limit": 16384,
    "tools": ["verilume_filter", "..."],
    "notOffered": ["replace", "print", "rename", "repair", "ledger", "case", "split", "sqldump", "ask", "mcp"],
    "note": "..."
  }
}
```

With `--allow-write` the args include `--allow-write` and the descriptor says
`"write":"new files only"`; when redaction is off it includes `--no-redact` and the descriptor says
`"redact":"off"`.

`tests/formats/mcp-handshake.jsonl` is a complete modern exchange: `server/discover`, `tools/list`,
a `tools/call` to `verilume_help` for `workspace`, and a `tools/call` to the hidden
`verilume_repair`:

```json
{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}},"name":"verilume_help","arguments":{"command":"workspace"}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}},"name":"verilume_repair","arguments":{}}}
```

## Patch proposals

An agent's correction suggestion is a pair of files under the workspace root's
`.verilume/proposals` folder: `<id>.proposal.json` holds the metadata below and
`<id>.patch.jsonl` holds an ordinary patch keyed by the metadata's `key` fields. Creating a
proposal adds only those two new files; it never changes a records file. Dismissing renames both
to `.proposal.dismissed` and `.patch.dismissed` rather than deleting them. The metadata file is
UTF-8 JSON with a trailing newline:

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | string | Always `verilume.proposal`. |
| `version` | integer | Currently `1`. Unknown versions are refused. |
| `id` | string | File stem; letters, digits, `-` and `_`. Must match the metadata filename. |
| `target` | string | Records file path relative to the root, using `/`; absolute paths and escapes are refused. |
| `key` | array of strings | Record key fields, each trimmed and non-empty; omitted or empty defaults to `id` when created. |
| `reason` | string, optional | Why the correction is suggested, at most 2000 characters. |
| `created` | string | UTC time, RFC 3339 with a `Z` suffix. |
| `patch` | string | Plain sibling filename under `.verilume/proposals`, not a path. |
| `rows` | integer | Number of JSON Lines records in the patch. |

The patch file is UTF-8 JSON Lines: each non-blank line is one record object carrying every key
field as a non-null value and at least one field outside the key. It is bounded at 1 MiB. A
listing refuses metadata whose `id` has characters outside letters, digits, `-` and `_` or whose
filename does not match it, whose `target` escapes the root (including through a symbolic link),
or whose patch is missing, linked or not a regular file; malformed metadata is reported without
hiding valid proposals.

`tests/formats/proposal.json`:

```json
{
  "kind": "verilume.proposal",
  "version": 1,
  "id": "p-20261208T090000Z",
  "target": "data/records.jsonl",
  "key": [
    "src",
    "id"
  ],
  "reason": "Restore the corrected answer for the two records.",
  "created": "2026-12-08T09:00:00Z",
  "patch": "p-20261208T090000Z.patch.jsonl",
  "rows": 1
}
```

The proposal's patch uses the composite-key shape shown in `patch-composite.jsonl`, stored beside
the metadata under the `patch` filename.

### Proposal application record

When a person applies a proposal from the inbox and at least one record changes with a ledger
written, the app adds `<id>.applied.json` beside the proposal pair. The proposal metadata is never
modified; preview, failed and zero-change runs write no record. The record is UTF-8 JSON with a
trailing newline, written through a temporary sibling and rename:

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | string | Always `verilume.proposal-application`. |
| `version` | integer | Currently `1`. Unknown versions are refused. |
| `id` | string | Must match the proposal metadata's `id`. |
| `target` | string | Must match the proposal metadata's `target`. |
| `rows` | integer | Must match the proposal metadata's `rows`. |
| `at` | string | UTC time of the apply, RFC 3339 with a `Z` suffix. |
| `ledger` | string, optional | Repair ledger path relative to the workspace root using `/`; omitted when the ledger is outside the root, never an absolute path. |

`tests/formats/proposal-application.json`:

```json
{
  "kind": "verilume.proposal-application",
  "version": 1,
  "id": "p-20261208T090000Z",
  "target": "data/records.jsonl",
  "rows": 1,
  "at": "2026-12-08T09:05:00Z",
  "ledger": "ledgers/2026-12-08-repair.jsonl"
}
```

A malformed or mismatched application record is reported as a problem without hiding the
proposal. A pair renamed to `.proposal.dismissed` and `.patch.dismissed` stays listed as
`dismissed` history rather than disappearing.

### Proposal listing and CLI contract

`verilume-cli proposal list [ROOT] [--json]` prints the proposal listing without creating,
changing, renaming or deleting any file, and never creates `.verilume`. The text form prints one
line per proposal with its state, id, target, rows and any application time and relative ledger,
then the counts; problems go to stderr. Exit codes are 0 for a clean listing, 1 when `problems`
is non-empty, and 2 when `ROOT` is missing, unreadable or not a folder.

With `--json` the command prints one JSON object with `proposals`, `problems` and `counts`.
Each entry holds the metadata fields `id`, `target`, `key`, `reason`, `created`, `patch` and `rows`
alongside `state` (`pending`, `applied` or `dismissed`) and, when an application record exists, an
`applied` object with `at`, `ledger` (null when absent) and `undone`. An entry is `applied` while
its records target still satisfies the patch, and returns to `pending` with `undone` true when the
target no longer does. `counts` holds `pending`, `applied`, `dismissed` and `undone`; the first
three always sum to the number of proposals and `undone` is at most `pending`.

## Session and configuration compatibility

Settings and sessions are line-oriented `key=value` text. Both readers tolerate a UTF-8 BOM on
the first line, CRLF line endings, and lines longer than 4 MiB are skipped. Unknown keys are
ignored, so a newer file stays usable by an older release.

### Settings

The app's state file and an exported settings file start with a header line:

- `# Verilume session state` — the app's state file (`STATE_HEADER`).
- `# Verilume settings` — an exported settings file (`SETTINGS_HEADER`).

Older releases wrote `# BigText session state` and `# BigText settings`; both remain readable.
A file with one of these headers, or one with `saved=` lines, is accepted by
`saved_searches(path)`; anything else (a log, table or binary file) is rejected as
`InvalidData` so a wrong path is not mistaken for a settings file with no saved searches.

Saved searches are `saved=name|flags|invert|column|pattern` lines, where `flags` is a string of
`r` (regex), `c` (case sensitive), `w` (whole word) and `d` (dot matches all); `invert` is `1` for
inverted matching and `0` otherwise; `column` is a zero-based table column or empty; and `pattern`
is the query text (the fifth field, so it may itself contain `|`). The compat fixture
`tests/compat/settings/v0.4.0.txt` starts with the legacy `# BigText settings` header and contains
saved searches `Timeouts / refused`, `Not healthcheck` (inverted, column 2) and `Ошибки входа`.
The compatibility tests live under `tests/compat/` and are guarded by
`cargo test --bin verilume compat_tests`.

### Sessions

A session file starts with `# Verilume session`, or the legacy `# BigText session`, followed by
one directive per line:

| Line | Meaning |
| --- | --- |
| `tab=...` | One open tab and its file (fields include the file path). |
| `note=...` | A note attached to a tab. |
| `pinned=INDEX` | The tab at `INDEX` is pinned. |
| `filter=INDEX|LEVELS|INVERT|FLAGS|PATTERN` | The tab's saved filter. |
| `filterterm=INDEX|NEGATED|FLAGS|PATTERN` | A Narrow condition added to the filter. |
| `fileopt=...` | Encoding, view and table layout chosen for a file. |
| `mark=...` | A highlight or mark definition. |
| `folder=PATH` | The side bar's folder. |
| `folder_open=0|1` | Whether the side bar was visible. |
| `folder_expand=PATH` | A folder expanded in the side bar. |
| `folder_sort=ID` | The side bar ordering. |
| `folder_desc=1` | Descending side bar order. |
| `active=INDEX` | Index of the active tab. |

Lines whose key is not in the table are ignored. `tests/compat/session/v0.4.0.txt` is a legacy
`# BigText session` fixture with tabs, filters, file options, marks and an `active=` line. A
project/session file opened by the app is still detected by either header when the first line is
exactly the header (a trailing CR is accepted).

## Fixtures and guards

`tests/formats/` holds byte-for-byte contract fixtures for everything above, with `.gitattributes`
turning off line-ending conversion so the files stay as shown:

| Fixture | Format |
| --- | --- |
| `manifest-v1.workspace.jsonl` | Version 1 workspace manifest (no `mtime_ns`). |
| `manifest-v2.workspace.jsonl` | Version 2 workspace manifest (with `mtime_ns`). |
| `manifest-v3.workspace.jsonl` | Version 3 workspace manifest with `follow_links`. |
| `patch.jsonl` | Ordinary patch with duplicate keys merged field-wise. |
| `patch-conflict.jsonl` | Two patch lines disagreeing about one field. |
| `patch-composite.jsonl` | Patch keyed by two fields (`src`, `id`). |
| `merge-patch.jsonl` | Merge patch using `null` to remove a field. |
| `ledger.jsonl` | First append-only repair round. |
| `ledger-round2.jsonl` | Second round changing the same records file. |
| `report.json` | Shared report in JSON. |
| `report.md` | The same report in Markdown. |
| `mcp-handshake.jsonl` | Modern MCP discover, tools/list, help and hidden-tool refusal. |
| `proposal.json` | Patch proposal metadata with a relative target and composite key. |
| `proposal-application.json` | Proposal application sidecar with a relative ledger path. |

The compatibility fixtures under `tests/compat/` cover older settings, sessions, recovery and
state files. Run the format guard with:

```
cargo test --test format_spec
```

`tests/formats/README.md` lists the same fixtures from the test directory. The format guard checks
that this document names each fixture and every contract member, that the library reads the
fixtures and produces the same reports, that the command entry points print the documented JSON
members and exit codes, that the MCP fixture walks the modern handshake, and that legacy settings
and session headers still load.
