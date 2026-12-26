//! Verilume's tools for scripts, without a window: `verilume-cli COMMAND …` (or `verilume --COMMAND
//! …`). They stream like the editor does, so they work on files of any size.
//!
//! Exit codes: 0 done (for the commands that search: something was found), 1 nothing found
//! (for the diff family and `validate`: the files differ, or there are problems), 2 an error.
//! USAGE.md has the table per command; it does not change before 2.0 once 1.0 is out.

use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::csv;
use crate::encoding::{self, Detected};
use crate::file::{display_path, OpenMode, Source};
use crate::filter::{self, FilterSpec};
use crate::index::LineIndex;
use crate::jobs::{human_bytes, CancelToken, Progress};
use crate::lines::LineReader;
use crate::loglevel::{self, Level, Levels};
use crate::merge::{self, Input};
use crate::search::{Matcher, Query};
use crate::split::{self, SplitBy};
use crate::table_export::{self, Format};
use crate::text::TextBuf;
use crate::timestamp;
use crate::witness::{Stale, Witness};

pub const USAGE: &str = "\
verilume-cli: Verilume's tools for scripts (verilume --COMMAND works too)
COMMAND --help (or -h) prints only that command's part of this help;
--version (or -V) prints the version.

  filter [-v] [-i] [-w] [-E] [CONTEXT] PATTERN FILE [-o OUT]
        Lines with a match (-v: without one; -i: ignore case; -w: whole words;
        -E: regular expression). To OUT in the file's encoding, or to the
        console. Exit code 1 when no line matched.
        More patterns: -e PAT (each must match; with --any, one of them does),
        --not PAT (must not match); all can be repeated.
  levels ERROR,WARN,INFO,DEBUG [CONTEXT] FILE [-o OUT]
        Lines of these log levels.
  CONTEXT of filter and levels: -A N / -B N / -C N lines after / before /
    around each line, --entries the whole log entry (a stack trace under the
    line), -n line numbers (\"12:\" a match, \"13-\" context); \"--\" between
    groups; --from TIME / --to TIME only the lines between those times
    (\"14:30\", \"2024-05-01 14:30:00\"; --to includes its second).
  extract [-i] [-w] [-E] [-g N] [--count] PATTERN FILE [-o OUT]
        Only the matched texts (or capture group N), one per line; with
        --count, each different one with how often it matched, most first.
  count [-v] [-i] [-w] [-E] PATTERN FILE
        The number of lines with a match.
  split (--size 100MB | --lines 1000000 | --time 1h) FILE [--out-dir DIR]
          [--gz|--zst|--xz|--bz2] [--csv] [--repeat-header]
        Parts name.part001.ext, … cut at line breaks (compressed: .ext.gz,
        …); prints their paths. Sizes are binary: 100MB (or 100M, 100MiB) is
        100 × 1,048,576 bytes; KB, GB and TB likewise. --time puts one span of
        the log's own clock in each part, cut on the whole hours the lines
        print (30s, 5m, 1h, 2d); a line with no time of its own stays with the
        line above it. With --csv (automatic for .csv and .tsv) a part ends
        between records and --lines counts records; --repeat-header writes the
        header row at the top of every part but the first.
  stats [--fields] FILE...
        Size, lines, encoding, line breaks by kind, the longest line, NUL and
        non-UTF-8 bytes, and the first and last times;
        with --fields, the key paths of JSON records (JSON Lines or an array's
        items) with their types, counts, nulls, numbers and examples, as CSV.
  merge FILE FILE... [-o OUT]
        Log lines of all files in time order, each labelled with its file.
  gaps FILE [--min 30s] [--top N] [--bursts]
        Places where the next timestamp is at least that much later (or
        earlier: the clock went back), with line numbers; --min in ms, s, m
        or min, h or d (not M, which could be a month). --top N lists the
        first N and says how many were left out. A file with more gaps than
        the scan lists at all is said on stderr, so the list is never
        mistaken for a count. Exit code 1 when there are none. --bursts
        instead lists the runs of ten or more timestamps within a second of
        each other — one storm of events, not a list of them — as the lines
        it covers, how many stamped lines it holds, and the time between its
        first and last. --min does not change a burst, and --top takes the
        first N in the file's order.
  compare-logs A [B] [--a-from T] [--a-to T] [--b-from T] [--b-to T]
          [--top N] [-o OUT]
        Before and after (a deploy): log A against log B, or two time ranges
        of one log (A alone, --a-to 14:30 --b-from 14:30: a range takes its
        from time, not its to time), as a Markdown report:
        lines, the message patterns new in B, gone from A and with the
        biggest changes in share (--top of each, 20); web server logs also
        4xx and 5xx rates and p50, p95 and p99 request times. N/A where a
        side has no data.
  case CASE [show | check [--relocate] | report [-o OUT | --report OUT] |
          add FILE:LINE [--lines N] [--note TEXT] [--title TEXT]]
        An investigation case (.verilume-case; older .bigtext-case files still open; File -> Investigation case in
        the app): show (the default) lists its sources and evidence; check
        reads each source again (a file, a web or S3 address, SSH) and says
        which evidence is no longer where it was taken, exit code 1 when any
        (--relocate looks for moved lines and saves the case with their new
        places); report prints the case as Markdown, -o writes that Markdown
        to a file and --report OUT writes the Markdown and JSON pair beside
        each other (OUT naming either half); add puts line LINE of
        FILE (and the N-1 after it) into the case with a note, creating the
        case. The files themselves are never copied into the case.
  traces FILE [TRACE_ID] [--sort slowest|errors|spans|start] [--top N]
          [--grep TEXT]
        Distributed traces in OpenTelemetry (OTLP JSON), Jaeger or Zipkin
        JSON exports, or JSON log lines with trace and span ids and a
        duration or end time: the traces as CSV (slowest first; --grep keeps
        those whose id, span names or services contain TEXT); with TRACE_ID,
        that trace's waterfall: each span's start after the trace, its
        duration and its name under its parent. Exit code 1 when there are
        no spans or no such trace.
  parquet FILE [--rows] [--jsonl] [--columns A,B] [--head N] [-o OUT]
        A Parquet or Arrow IPC file (Feather v2, an .arrows stream): its
        columns with their types and statistics (nulls, min, max), how they
        are stored, its row groups (record batches) and metadata (--json:
        as JSON); with --rows, its rows as CSV (nested values as text), or
        with --jsonl as JSON Lines (nesting kept), only the --columns asked
        for, in their order, and at most --head N rows. Exit code 2 when the
        file is damaged or Verilume was built without the parquet feature.
  patterns FILE [--top N] [--rare] [-o OUT]
        The log's message templates (numbers, ids, IPs and paths replaced by
        <n>, <hex>, <ip>, <path>) with how many lines each has, as CSV, most
        lines first (--rare: fewest first).
  join LEFT RIGHT (--on COL | --left-on COL --right-on COL) [--inner] [-o OUT]
        Each row of the LEFT table with the other columns of the RIGHT table's
        rows with the same key (COL: a header name or a 1-based number), as
        CSV; rows without a match get empty fields, or are left out (--inner).
  jsonl FILE [-q QUERY] [-v] [--fields a,b.c] [--to jsonl|csv] [--count]
          [-o OUT]
  query FILE -q QUERY ... (the same)
        Lines that meet a field query: JSON Lines, logfmt (key=value), or a web
        server or syslog log by its columns (.status >= 500 and .method = POST).
        ==, !=, <, >, <=, >=, in (a, b), contains, ~ regex, exists, missing,
        joined with and, or, not and parentheses; a time value without a date
        compares with the time of day (.time >= 10:00). As they are, only some
        fields (--fields), or as CSV; --count prints how many.
  jsondiff A B
        Two JSON files compared by structure, whatever the key order and the
        formatting: path: old -> new, path: added, path: removed. Exit code 0
        when they are the same, 1 when they differ.
  diff A B [-w] [-i] [-t] [--mask RE] [-U N] [-q] [--words] [-o OUT]
        A unified diff (diff -u) with N lines of context (3), of files of any
        size; -w ignores white space, -i case, -t the timestamp at the start
        of each line, --mask what RE matches (ids, durations); --words marks
        the words that moved inside a changed line instead of the whole of
        it; -q only says whether they differ. Exit code 0 when they are the
        same, 1 when they differ.
  diff-bytes A B [-l] [--max N] [-o OUT]
        Two files compared byte by byte at the same offsets, like cmp, of any
        size (archives and compressed files as they are): how many places and
        bytes differ, the first offset and the sizes. Bytes that differ fewer
        than 8 equal bytes apart are one place, and a longer file's tail is
        one. With -l, the places as CSV: offset, length and the first 16
        bytes of A and of B as hex (empty where that file has ended), the
        first N with --max. Exit code 0 when they are the same, 1 when they
        differ.
  diff-dir A B [--by content|size] [--hidden] [--names '*.c;*.h']
          [--ignore-case] [-q] [--csv] [-o OUT]
        Two folders compared name by name, of any size: a row for each name one
        side holds alone (a folder one side has is one row for its whole
        subtree), for each name whose bytes disagree, for each one that is a
        folder on one side and a file on the other, and for each the walk could
        not read. --by content (the default) reads both files to settle a name
        whose size repeated; --by size settles it by its length alone, which
        answers two huge trees in the time a listing takes. --ignore-case pairs
        REPORT.TXT with report.txt, for trees from machines whose folders do not
        tell capitals from small letters; --hidden takes the dot-names in, and
        --names cuts the same masks on both sides, so a name the run was told to
        ignore is never called missing. -q writes nothing and answers by the exit
        code, and --csv is one row per name, where a folder leaves its size cell
        blank because the subtree columns are what count it. Exit code 0 when the
        folders agree, 1 when they do not.
  only-in A B [-w] [-i] [-t] [--mask RE] [--count] [-o OUT]
        The lines of A that occur nowhere in B, whatever their order, in A's
        order (files of any size); -w, -i, -t and --mask as for diff; --count
        prints how many. Exit code 0 when there are none, 1 when there are.
  diff-table A B (--on COL | --left-on COL --right-on COL) [--all] [-o OUT]
        Two tables compared by a key column (COL: a header name or a 1-based
        number; --right-on when B's differs) whatever their row order, as CSV:
        status (changed, removed, added; same with --all), the key, the
        changed columns, and A's columns with \"old → new\" where a value
        changed. Columns pair up by header name. Exit code 0 when they are the
        same, 1 when they differ.
  keydiff BEFORE AFTER [--key F[,F...]] [--all-findings] [--patch OUT] [-o OUT]
  keydiff --against BEFORE FILE... [-r DIR [--names PAT] [--except PAT]]
          [--key F[,F...]] [--all-findings]
        Two JSON Lines files compared by the field their records are keyed on
        (`id`, or a comma list of them), whatever the order of the records and
        of the fields inside one: which records were corrected and which field
        did it, as \"old → new\", and which records came and which went. The
        same record written another way is the same record. --patch OUT writes
        the correction as a merge patch, so `repair BEFORE --patch OUT
        --merge-patch` turns the first file into the second but for the records
        that came or went, which no patch says. shapediff compares the shapes of
        two corpora, this their records; diff-table does this to a CSV table.
        --json writes every finding and then the counts. --all-findings names
        every record rather than the first 20 of each kind, and reports the
        records that agree instead of only counting them.
        With --against BEFORE, every FILE or every file `-r DIR` reaches
        (limited by --names, cleared by --except) is compared against BEFORE in
        one run: each report names the file and the reference, work files are
        skipped, a file that cannot be read is named while the rest continue,
        and closing counts on stderr give the files and total findings. --json
        writes each finding naming both files and then that pair's total
        record. A batch refuses --patch and -o, which write one pair's output.
        Exit code 0 when the records agree, 1 when one differs, 2 for an error.
  csv FILE cut COLS | drop COLS | sort --by COL [--desc] | where COND... |
           stats COL | group COL [--sum COL] | replace COL PATTERN REPLACEMENT
           [-i] [-w] [-E] [-o OUT] [--delimiter X] [--no-header]
        The table view's column tools, streamed: keep or delete columns, sort
        rows (files up to 1 GB), keep the rows where every condition holds
        (col=v, col!=v, col~v contains, col>n, col<n; or col eq|ne|has|gt|lt v,
        col empty, col nonempty — quote > and < for cmd.exe), a column's
        statistics, rows per value, or PATTERN changed in one column's values
        and nowhere else, which is what a header's menu does in the window.
        replace asks -i, -w and -E of a cell's value rather than of the line
        around it, so a ^ or $ reaches the value's own start and end, and its
        exit code is 1 when no cell changed. Columns are header names or
        1-based numbers; --delimiter , ; | or tab. A column with more distinct
        values than the count holds is said on stderr, since its rows per value
        are then a part of the file.
  replace [-i] [-w] [-E] [-k] PATTERN REPLACEMENT FILE [-o OUT | --in-place [--bak] [--force]]
  replace [-i] [-w] [-E] [-k] PATTERN REPLACEMENT -r DIR --in-place
          [--names '*.log;*.gz'] [--except 'vendor; *.bak'] [--bak] [--force]
  replace [-i] [-w] [-E] [-k] --pairs LIST FILE [-o OUT | --in-place [--bak] [--force]]
  replace [-i] [-w] [-E] [-k] --pairs LIST -r DIR --in-place
        Every match replaced by REPLACEMENT as written (with -E: $1, ${name},
        \\n and \\t in it), streamed, keeping the encoding and line breaks;
        -k (or --keep-case) writes it in the case the match it answers stood
        in, so one run of -i turns THE, The and the into THEIR, Their and
        their, while a \\u, \\l, \\U or \\L the replacement typed keeps its say
        on the character it speaks of; --in-place swaps the file atomically
        (--bak keeps the old one) and refuses a file another program changed
        while it ran or one marked read-only (--force anyway). -r DIR does the
        same in every file of a
        folder whose name fits --names and no --except rule holds back, one swap
        per file and nothing written of a file it refuses, which it names and
        passes over; a file another program wrote while the run worked is left as
        that program left it. A folder named in --except is not entered, which is
        how a vendor tree stays out of a sweep.
        --pairs LIST takes the pairs from a file: a line per pair, the finding and the writing split
        by a tab or by =>, # a comment, an empty line skipped, the list read in its own encoding.
        Every line is searched in the same pass and the earlier line of the list answers where two
        reach the same place, so a file is written once rather than once per pair. With -E a finding
        is a pattern whose own groups the writing names with $1; a plain line writes what it was
        typed as. -k shapes every line's writing by the case its own match stood in, which is how a
        list mends a name the file spells three ways. --pairs beside PATTERN or REPLACEMENT is
        refused, and a list with no pair in it is
        a mistake rather than a run that changes nothing.
        Exit code 1 when nothing matched.
  rename [FILES...] [-r DIR] [--names '*.jpg;*.png'] [--except 'vendor; *.bak']
          [--take-out X --put-in Y] [-E] [--prefix P] [--suffix S]
          [--case lower|upper|title|keep] [--number START[,STEP[,WIDTH]]]
          [--whole] [-q] [--csv] [-o OUT] | --apply
        One rule over a batch of names, as the side bar's Rename files… window
        reads it, of any size: the plan is what a run answers and --apply is what
        writes it. Take out is the text to lose (with -E a pattern whose groups
        $1 to $99 go back in any order, and $$ a dollar sign) and put in what
        stands in its place. --number counts the files as
        START[,STEP[,WIDTH]], where a field left empty keeps its own default,
        {n} in any of the rules writes a file's number into it, and with no rule
        at all the number goes after the name; --prefix and --suffix go at the
        ends of the name, --case
        spells it again, and --whole reaches past the last dot instead of leaving
        the extension as it stands. The names are the ones given, or every file of
        -r DIR that fits --names with no --except rule holding it back. A name the
        folder cannot take is listed with its reason and left alone: a run that
        quietly skipped two of them would read as one that finished. --csv is one
        row per name as path,new,why, and -q writes nothing. Exit code 0 when a
        name changes, 1 when none does.
  dupes DIR [--min SIZE] [--hidden] [--names '*.jpg;*.png'] [--top N]
          [--csv] [-o OUT]
        Which files of a folder hold the same bytes, the biggest waste first: the
        walk takes their sizes, reads the front page of the ones whose size
        repeated and digests only what still agrees, so most of a folder costs a
        listing. Names are under DIR, and the first of a group is the one a sweep
        leaves where it is — with --csv that row says keep=true, so a script
        removes the copies and not the file. --min 4KB leaves smaller files out
        (1 byte by default), --hidden takes the dot-folders back in (a .git is a
        tree of copies by design), --names picks what to look at, and --top how
        many groups are listed (10, or all of them with --csv). A run that
        stopped at a limit, found folders deeper than it goes, or could not read
        a name says so on stderr, since what it answered is then a part of the
        folder. Exit code 1 when nothing is a copy of anything.
  workspace index DIR --out INDEX [--names '*.jsonl;*.md']
          [--except 'vendor;node_modules'] [--hidden] [--max N]
        Writes a persistent JSON Lines workspace manifest for DIR: each file's
        relative path, size and modification time. Hidden folders are left out
        unless --hidden; --names and --except use the same masks as grep -r.
        Up to --max files are indexed (1,000,000 by default), and the run says
        when the cap was reached. The manifest is written atomically and .verilume.tmp
        files are never indexed.
  workspace refresh INDEX [--root DIR] [--names LIST] [--except LIST]
          [--hidden] [--max N] [--limit N] [--json]
        Updates an index in place from the folder it names and prints the paths that
        moved: added (the folder has it, the index does not), removed (the index named
        it and the folder no longer does) and changed (both name it and its size or
        modification time differs). The rest is counted as same and never listed. The
        new index is built beside the old one and moved over it only when it is
        complete, so a cancelled or failing run leaves the index as it was. --names,
        --except, --hidden and --max mean what they do in index; past a --max cut the
        paths an index still names are counted over_limit, since the folder holds them.
        --root rebases the index onto the folder it moved to; a folder that is simply
        gone is an error rather than a guess. Exit code 0 when nothing moved, 1 when
        something did, 2 for an error.
  workspace diff A B [--limit N] [--json]
  workspace diff INDEX [--limit N] [--json]
        Two forms: what index B added, dropped and saw change since index A, or — with
        one index — how the folder it names disagrees with it. Read-only, which is the
        difference from refresh. A path with no file there is missing (per-entry) or
        removed (a side of the comparison no longer names it). Neither form opens a
        file, so nothing counts as binary here. The counts cover the whole comparison;
        --limit caps the rows printed (1000) and truncated says rows were left out.
        Exit code 0 when the sides agree, 1 when they do not, 2 for an error.
  workspace search INDEX PATTERN [-i] [-w] [-E] [--names LIST]
          [--except LIST] [--jobs N] [--limit N] [--max-file SIZE] [--json]
        Searches the files named by a workspace manifest in parallel, with at most
        --jobs workers (default: available CPUs, at most 16). Results print in
        manifest order as file:line:text, or with --json as {file, line, offset,
        text} records. --limit caps matches reported (1000; one file contributes
        at most that many), and --max-file skips files larger than SIZE. Missing,
        binary, unreadable and changed-since-index files are counted on stderr.
        Exit code 0 when something matched, 1 when nothing did, 2 for an error.
  workspace stats INDEX [--json]
        Files, bytes and the extension breakdown of a workspace manifest.
  workspace audit INDEX [--ledger LEDGER]... [--schema] [--shape REF] [--chat]
          [--limit N] [--max N] [--jobs N] [--quiet] [--json] [--report OUT]
        Opens every file the manifest names and says what is wrong in it, one row per file:
        findings (a CSV record with the wrong field count, an unclosed quote, a JSON line that
        does not parse), changed (the file moved since the index), missing (no file behind the
        name), unreadable (there and not readable, with what the folder answered kept), skipped
        (past --max) and skipped_binary (bytes no text checker reads). Only the formats a checker
        exists for are opened, so a clean row is a checked file rather than an unchecked one. It
        shares one per-file measuring with search, so the two cannot disagree about a changed or a
        binary file. --ledger names a repair ledger whose newest round each audited file must
        still agree with; repeatable, read-only, and a file whose rounds are undone is reported
        as such. --schema also counts what JSON records disagree about: fields missing from some
        records, fields with more than one kind of value, and close names that read as each other
        misspelled. --shape REF also compares each JSON file's shape with the JSON records of REF,
        naming fields lost or added, kinds that moved and fields no longer held by every record.
        --chat reads each JSON Lines record as a chat conversation, checking message roles,
        content, tool calls and prompt/completion shapes; JSON documents keep the document check.
        None of these options writes anything. --max caps files opened (1,000,000),
        --jobs workers (CPUs,
        at most 16), --limit rows shown to a person (1000; --json emits every row and --quiet
        none). The counts cover every file; only the printed rows stop at --limit. --report OUT
        also saves the run as a Markdown and JSON report pair beside each other, the same two
        forms the window exports; OUT ending in .json names the JSON half. Exit code 0 when
        nothing needs a person, 1 when some file has findings, changed, missing or unreadable, 2
        for an error.
  saved [--settings FILE]
        The searches saved in Verilume (the search bar's star menu);
        filter, count and grep --saved NAME run one. Exit code 1 when there
        are none, 2 when FILE is not a Verilume settings file.
  --json on filter, levels, grep, count, stats, replace (with -o or
    --in-place), repair, ledger, saved, keydiff, csv stats and workspace gives one JSON
    record per line ({file, line, offset, text, context}; replace --in-place
    gives {file, replaced}, and with -r one per file it passed over too);
    workspace refresh and diff give one record with the counts and a rows array of
    {path, status, from, to}, where from and to are {size, mtime, mtime_ns};
    workspace audit gives one record with the status counts, the ledgers it checked, whether
    schema findings were counted, whether JSON Lines were read as chat records, the shape
    reference and a rows array of
    {path, status, findings, details, ledger?, error?, size?, mtime_ns?};
    errors as {\"error\": …}.
  -- ends the options: a pattern after it may start with a dash.

  grep [-i] [-w] [-E] PATTERN FILES... | -r DIR [--names '*.log'] [--except 'vendor']
        Find in files without a window: file:line:text for every line with a
        match, over files, *.log patterns or a folder (compressed files are
        unpacked on the way). --names picks the folder's files and --except
        keeps names out of the walk, a folder named there not being entered; a
        rule that took nothing away is said on stderr.
  filter, count and levels take several FILES, *.log names and -r DIR
    [--names] [--except] too (file: before each output line; count gives each
    file's count and a total), and --out-dir DIR for one name.filtered.ext per
    input.

  head [-n N] FILE [-o OUT]
  tail [-n N] FILE [-o OUT]
        The first or last N lines (10), read from that end only.
  slice FILE (--lines A-B | --bytes A-B | --from TIME [--to TIME])
          [--with-header] [-o OUT]
        Lines A to B (1-based, inclusive), the lines around bytes A to B, or
        the lines from one time to another (inclusive to the second; a --to
        without a date is on --from's day), found by binary search in a time-
        ordered log; --with-header puts line 1 first. Exit code 1 when nothing
        is in the range.
  sort [-r] [-n] [-i] [-u] [--natural] [--length] [-k FIELD [-t SEP]] FILE [-o OUT]
        The lines sorted (-r reversed, -n by the number at their start, -i
        ignoring case, -u each once, --natural with digit runs read as
        numbers, so v1.2.10 follows v1.2.9, --length by the count of
        characters in the line), of a file of any size
        (temporary runs and a merge). -k orders by one column of each line
        rather than by the line as a whole, counting fields from 1 and
        cutting at -t SEP (blanks
        when it is not given, which stand for a run of spaces or tabs); equal
        fields fall back to the whole line and a line without that field
        comes last.
  uniq [-c] FILE [-o OUT]
        Each line once, sorted; with -c, count<TAB>line, most frequent first.
  words FILE [-o OUT]
        Each word with the number of times it occurs, count<TAB>word, most
        frequent first, of a file of any size: the words are written one to a
        line and counted by the sorting engine's own count mode. Words are
        lowercased, and each stands as it is written: don't, state-of-the-art
        and 10,000 are one word apiece. Equal counts fall to the word that
        comes first in the alphabet, the way every tie does here.
  transform --op upper|lower|title|toggle|numbers|noblanks|merge|trim|ansi|tabs|untabs FILE [-o OUT]
        The file in UPPERCASE or lowercase, with each word capitalised, every
        letter's case flipped, its line numbers filled as a series rising
        from the first, blank lines dropped, all lines merged into one with a
        single space for every break, trailing white space trimmed, ANSI
        colour escapes removed, tabs as spaces or leading spaces as
        tabs (width 4), streamed.
  hash [--algo sha224|sha256|sha384|sha512|all] FILE...
        The SHA-2 digest of each file as the tools write it: the hex, two
        spaces and the name, the shape shasum prints, so a quoted checksum
        is checked with a look. The bytes are streamed and no file size
        caps it; all prints the four digests, the order the dialog lists
        them in. Exit code 0 when every file was read.
  format FILE [--style pretty|minify] [-o OUT]
        JSON (or JSON Lines, a value per line) indented by two spaces (pretty,
        the default) or with all insignificant white space removed (minify);
        key order, numbers and escapes stay as written.
  derive FILE --name NAME --expr EXPR [-o OUT]
        The table with a new last column computed per row, like {price} * {qty},
        substr({ts}, 0, 10) or if({status} = \"ok\", 1, 0).
  pivot FILE --rows COL --cols COL [--value COL --agg sum|mean|min|max]
          [--by hour|day|month] [-o OUT]
        A pivot table as CSV: a row per value of --rows (or per hour, day or
        month of a time column), a column per value of --cols, row counts or
        the aggregated --value in the cells, and a total column.
  validate FILE... [-r DIR [--names PAT] [--except PAT]]
          [--as csv|json|jsonl] [--no-header] [--numeric 3,5] [--chat]
        Checks a CSV / TSV table: rows with another field count, stray or
        unclosed quotes, control characters, and (--numeric) text in number
        columns (1-based). A JSON file is checked strictly as one value, a
        JSON Lines file line by line; --as gives the kind when the file does
        not look like it. With --chat, JSON Lines records are checked as chat
        conversations: message roles and content, tool calls, ShareGPT
        conversations, and prompt/completion. Prints line: problem; exit code
        1 when any. A run that stops listing at its limit says so on stderr,
        so a file with more problems than the list holds is never read as
        nearly clean. Several files, or every file -r DIR reaches (limited by
        --names, cleared by --except), are checked in one run: each problem
        is prefixed with its file, a file that cannot be read is named while
        the rest continue, work files are skipped, and closing counts on
        stderr say how many files were clean, had problems, were skipped or
        failed, with the total problems listed. Exit code 2 means a file
        failed.
  jsonl-fix FILE... [-o OUT | --in-place [--bak] [--force] | --dry-run]
  jsonl-fix -r DIR [--names PAT] [--except PAT]
          [--in-place [--bak] [--force] | --dry-run]
        Repairs the usual syntax dirt in JSON Lines, line by line and streaming:
        a trailing comma before a closing bracket, Python's True, False and None,
        JavaScript's undefined (written as null), NaN, Infinity, -Infinity and
        +Infinity (written as null), single-quoted strings and objects whose bare
        keys are identifiers, raw control characters inside strings, \\' and
        \\xHH escapes, and a byte order mark at the start of a line. A line that
        is already valid, and a blank line, is copied byte for byte; a line that
        cannot be made valid is left as it was and listed on stderr, and none of
        its tentative repairs are counted. -o writes the result to OUT instead of
        the console; naming FILE itself is the same guarded rewrite as --in-place
        (--bak keeps the old copy, --force goes past both checks), which cannot
        be given with -o and refuses a file marked read-only or one another
        program wrote while the run worked. A compressed file cannot be rewritten
        in place. --dry-run reports the same counts and lists without writing
        anything or printing repaired lines, and cannot be given with -o or
        --in-place. Several FILEs, or every file -r DIR reaches (limited by
        --names and cleared by --except; --names and --except need -r), are
        repaired in place together: --in-place is required to write and
        --dry-run previews the batch without touching a file; -o has no meaning
        for a batch, files of Verilume's own work (.verilume.tmp, .bigtext.tmp,
        .bak) are skipped, and a file that fails is reported while the run goes
        on. The report goes to stderr: each changed or still-invalid file by
        name, then the totals; exit code 0 when every line is valid after the
        run, 1 when any line is still invalid, 2 an error or a failed file.
  eval-check EVAL... [-r DIR [--names PAT] [--except PAT]]
          [--against TRAIN] [--field PATH] [--threshold 0.8] [--top N]
          [--keep OUT] [--keep-train OUT] [-o OUT]
        Checks an evaluation set in JSON Lines for records that repeat or nearly
        repeat an earlier record, and with --against, for evaluation records
        that also appear in a training file. Text is taken from messages,
        conversations, prompt/completion, instruction/input or a common field
        such as text, question or input; --field names another field (a dotted
        path reaches nested values). A pair is reported at or above --threshold
        (0.8, from 0 to 1) with an estimated similarity; --top N is how many
        pairs the text report lists (10; JSON lists all unless --top is given).
        With --keep OUT, the evaluation file is written again without the
        records that match an earlier kept record, or with --against, a record
        in the training file; every other line is copied as it is. With
        --keep-train OUT (needs --against), the training file is written again
        without the records that match EVAL; the counts are its lines. --keep
        and --keep-train refuse to write over EVAL, TRAIN or the report, and
        cannot be used together. Several EVAL files, or every file -r DIR
        reaches (limited by --names, cleared by --except), are checked in one
        run: each report is printed in turn, a file that cannot be read is
        named while the rest continue, work files are skipped, and closing
        counts on stderr give files and matches. --keep, --keep-train and -o
        write one file, so a batch refuses them. Exit code 1 when any pair is
        found, and 2 when no record held text or a file failed.
  schema FILE... [-r DIR [--names PAT] [--except PAT]] [--top N] [-o OUT]
        What the records of a JSON Lines file, or of a JSON array, disagree
        about their shape being: the fields not every record has, the fields
        that hold more than one kind of value, and the fields of one record
        whose names read as each other misspelled — which is what a campaign
        looks at before it writes patches, and after a run that refused to add
        a field. --top N is how many of each are listed (10). Exit code 1 when
        any file has a finding, and 2 for a file with no JSON records. Several
        files, or every file -r DIR reaches (limited by --names, cleared by
        --except), are audited in one run: work files are skipped, a file that
        cannot be read is named while the rest continue, and closing counts on
        stderr give files and findings; exit code 2 means a file failed.
        `stats --fields` writes the same census as CSV, every field and its
        counts, without judging it.
  shapediff BEFORE AFTER [--top N] [-o OUT]
  shapediff --against REF FILE... [-r DIR [--names PAT] [--except PAT]] [--top N]
        How the shape of one JSON Lines file differs from another, which is
        what a repaired file is checked against after a round: the fields the
        second no longer has, the fields it grew, the fields whose kinds
        changed, and the field every record used to hold that only some of
        them hold now. Two documents compared path by path is `jsondiff`;
        this compares the corpus. --top N is how many of each are listed
        (10). With --against REF, every FILE or every file -r DIR reaches
        (limited by --names, cleared by --except) is compared against REF's
        shape instead: each report names the file and REF, work files are
        skipped, a file that cannot be read is named while the rest
        continue, and closing counts on stderr give files and findings. -o
        writes one comparison, so a batch refuses it. Exit code 0 when the
        shapes agree, 1 when they do not, and 2 for a file with no JSON
        records, fewer than two files given, or a file that failed.
  report FILE [--urls | --minutes | --slow] [--top N] [-o OUT]
        Reports of a web server log (nginx / Apache, AWS ALB or Classic ELB,
        IIS): requests by status, the top URLs, the minutes with the most 5xx
        errors and the slowest requests, as text (the first 10 of each, or
        N); or one of them in full as CSV: --urls (requests, 4xx, 5xx, bytes
        and times per URL), --minutes (requests, 4xx and 5xx per minute),
        --slow (the 1,000 slowest requests with their line numbers).
  redact FILE [-o OUT] [--ips] [--pattern RE]... [--no-tokens] [--no-urls]
          [--no-keys] [--no-emails]
        The file with secrets and personal data hidden, to share it: tokens
        (also GitHub, AWS, Slack, Stripe and Google keys on their own),
        Authorization and Cookie headers, secrets in URLs, password= and
        \"secret\": values, the base64 body of a private key block (its
        markers stay), e-mail addresses, with --ips IP addresses, with
        --pattern more (its first group, or the match). Each becomes a label
        like <email-3f9a2c>, the same for the same value in one run. What was
        hidden is counted on stderr. The rules find common secrets, not every
        one: look at the result before you share it.
  sqldump FILE [tables | extract TABLE[,TABLE...] | rows TABLE | split]
          [-o OUT] [--out-dir DIR] [--no-settings] [--format csv|jsonl]
          [--limit N]
        A SQL dump (mysqldump, pg_dump's plain format, SQLite's .dump), read in
        one pass: tables lists its tables with their rows and bytes as CSV;
        extract writes those tables (CREATE, rows, keys, indexes, triggers and
        for PostgreSQL their sequences) with the dump's opening and closing
        settings, so the file restores on its own (--no-settings: without
        them); split writes into --out-dir (the dump's folder) the files that
        restore the dump in the order of their names: NAME.0-before-tables.sql
        (functions, types), NAME.1-TABLE.sql per table, NAME.2-after-tables.sql
        (views, routines, foreign keys added after the data); rows writes the
        table's rows (its INSERT values or COPY lines split into columns, named
        by its CREATE TABLE) as CSV with a header, NULL empty, or with
        --format jsonl as JSON Lines, NULL null; --limit N only the first N.
        Nothing is executed. Exit code 1 when the table has no rows.
  sqlite FILE [info | tables | rows TABLE] [-o OUT] [--format csv|jsonl]
          [--limit N]
        A SQLite database file, read as SQLite stores it and without running any
        SQL: info tells its page size, its encoding and what its schema holds;
        tables lists every table, index, view and trigger as CSV with its own
        columns and CREATE statement; rows writes the rows of one table as CSV
        with a header, NULL empty, or with --format jsonl as JSON Lines, NULL
        --limit N only the first N. Overflow pages are followed, so a value
        longer than a page comes back whole. A WITHOUT ROWID table, an index and
        a view have no rows to read. A -wal file beside it is read as part of
        the database, since rows a session committed may still be in the log
        and not yet in the file; frames of a transaction that never finished
        are left out, and info says how many of them there were. Exit code 1
        when a table has none.
  values FIELD FILE [-o OUT]
        The values of a JSON Lines or logfmt (key=value) field with how many
        lines have each and their first and last time, as CSV, most frequent
        first. Nested JSON keys: user.id.
  convert FILE --to json|jsonl|md|xlsx|csv [--kind KIND] [--path $.a] [-o OUT]
        A CSV / TSV table as JSON, JSON Lines, Markdown or Excel (.xlsx needs
        -o); JSON Lines as CSV or one JSON array; a JSON array (or the one at
        --path, or the first under the top object) as JSON Lines; logfmt
        (key=value) lines, and nginx / Apache, AWS load balancer (ALB, Classic),
        IIS and syslog logs and the log formats saved in the app (File → Log
        formats), as CSV with a column per field. --kind
        json|jsonl|logfmt|log|csv when the kind is not what it looks like.
        The header and lines before the table (sep=;, comments) are detected;
        --header / --no-header, --skip N and --quote ' override that (also
        for validate).
  print [--paper A4|A3|A5|LETTER|LEGAL|TABLOID] [--landscape] [--margins MM]
        [--font-size PT] [--font PATH] [--cols N] [--rows N] [--numbers]
        [--tab N] [--header TEXT] [--footer TEXT] [--pages A[-B]] [--no-wrap]
        [--html | --pdf] [-o OUT] FILE
        The file as the pages of a sheet: text with a form feed between the
        pages, which is what a spooler cuts sheets on, or (--html) one HTML
        file whose @page rule says where its own sheets end, or (--pdf) a PDF
        set in a real face, with its own copy of the letters it needs, so that
        Chinese comes back out of it as Chinese. --cols and --rows win over
        the sheet, and a page holds the text the window at that width shows, a
        Chinese character taking the two places it is drawn in. --header and
        --footer print on every page, where {file} {page} {pages} {date}
        {time} are answered and a tab moves the words to the centre or the
        right edge. --numbers prints the line numbers. --pdf is set in --font,
        or the first installed face that has Chinese in it, and counts the
        places that face holds. Exit code 1 when the range holds no page.
  repair TARGET [TARGET...] --patches PATCH [--patches PATCH...]
          [--patch-dir DIR] [-o OUT | --in-place [--bak] [--force]]
          [--key F[,F...]] [--dry-run] [--verify] [--no-add] [--merge-patch]
          [--strict] [--quiet] [--all-findings] [--protect F[,F...]]
          [--write-only F[,F...]] [--ledger FILE]
          [--revert LEDGER [--revert LEDGER...]]
          [--replay LEDGER [--replay LEDGER...]] [--all-files] [--report OUT]
        Corrects records in a JSON Lines file by key (id, or a comma list
        for a composite key): PATCH holds the records as they should be, and
        each line of the target replaces only the fields its patch names,
        leaving the rest of the file byte for byte as written. A target kept
        packed (.jsonl.gz, .zst, .xz, .bz2) is repaired through its container
        and written back packed, a patch file is read the same way, and an
        output named plain unpacks on the way out. More than one TARGET,
        spelled out or reached by * and ?, is corrected in one pass, each
        file with its own write, its own report under its name and its own
        rounds in the one --ledger; such a run writes no -o and asks for
        --in-place, --dry-run or --verify. A run over several files closes
        with a count of the ones it settled, took nothing, could not find and
        refused, which is its exit code said in words; --json leaves the line
        out, because a sentence among records is a parse error. --patches can
        be given more than once, and the files are merged into one set of
        corrections before the target is read, so the rounds of a campaign
        are applied with a single pass; two files that say different things
        about one field are an error naming both of them. A key that two
        records share, a patch that disagrees with itself, or a record that
        names a field twice is left alone and counted in the report of the
        run, which also says the fields the records gained or lost. The keys
        a run could not find and the fields it refused name the file and line
        that asked for them, which is how a stale round is found among six. Of
        a run over several files a key one of them does not hold is counted in
        that file's own line and named once by the run, patch line and all, when
        no file of it holds the record at all.
        The result is read back and checked before it replaces anything, and
        a file marked
        read-only is not written at all (--force anyway). --ledger FILE
        records each change so --revert LEDGER puts the old values back,
        reading what to write from the ledger itself rather than from a
        patch file. A ledger is appended to, so it cannot be a packed file,
        though a merged one named .gz is read for an undo. Either of --revert
        and --replay can be given more than once, which folds several rounds
        into one write: the oldest recorded value wins an undo and the newest
        wins a replay. Ledgers written with a different key are refused;
        ledgers that repaired several records files keep their rounds apart,
        because one write puts one file back, and the run names the files it
        left alone. Naming more than one TARGET with --revert or --replay
        writes each of them in one command, and a file whose rounds the ledgers
        do not hold is refused rather than written from the rounds of another.
        --replay LEDGER reads the same rounds the other way: it writes what the
        newest round that spoke of a field left there and takes out the field
        the newest round took out, which is the half a patch file carries only
        under --merge-patch, and which a ledger always held.
        It is the answer to a file an older copy went back over, and it needs
        only the ledger, so a campaign does not have to have kept the patches
        it was written from. A run takes --revert or --replay, not both,
        because one command that wrote a field back and wrote it on would
        report a number of changes no reader could follow. --no-add asks a
        replay the question it asks a patch, since a replay writes what a round
        chose to write; an undo writes values the file really did hold, so
        --no-add says nothing there. --all-files needs no TARGET and leaves
        none of them standing: it writes each file the ledgers hold rounds of,
        the way the command reads them, one write apiece, and prints the report
        of each under its name. Running the undo again changes nothing, and so
        does running the replay. A name of TARGET, --patches, --revert or
        --replay can carry * and ? in any part
        of it, folder names included, and ** stands for any depth, which is how
        the files of a campaign are read at once; one a pattern and its own
        name both match is read once, and a folder whose name begins with a dot
        is not one * reaches. --dry-run reports and
        writes nothing; --verify asks the other question, whether the file
        says what the corrections say, and names the keys that disagree or
        are gone. Asked of several files, it counts a correction of a record
        another of them holds as nothing this file is to disagree with, and
        names once, for the run, the corrections no file of it holds — which
        is where a mistyped id in a patch is caught rather than excused by
        every file apart. --no-add keeps a patch from
        giving a record a field it never had, which is how a misspelling in
        a patch quietly grows the schema of a campaign: the field is named on
        stderr with the patch file and line that asked for it and the field of
        the record it is closest to, and the fields the record has are repaired
        as they were.
        --merge-patch reads a patch the way a merge patch is written: a field
        whose patch value is null is taken out of the record, and a field given
        a value is written as it always was. The reading is asked for rather
        than assumed, because a records file can hold a column whose values are
        nulls, and a run that read them as removals would empty it unasked. A
        null naming a field the record does not have is nothing to do, so a
        merge patch stays idempotent the way every repair is, and --no-add says
        nothing about it: a field the record lacks is one it goes on lacking,
        not a column the run grew. A null of a field a rule protects is held
        back the way its value would be. Each removal is a change like any
        other, so --ledger records the value that was there and --revert puts
        the field back, --replay takes it out again, and --verify asks whether
        the record stopped holding it.
        --protect F[,F...] is the stricter rule for a column a
        person decides, such as an answer key: no run writes it, whatever its
        patch says it found there, and every line that tried is named the same
        way. An undo obeys --protect too, because the point is the column and
        not the patch. --write-only F[,F...] is the same protection read the
        other way: the run writes the fields named and holds back every other,
        which is the rule a patch of whole records needs, because a column
        nobody thought about is then left alone rather than applied. A field
        named in both lists is held. --verify under any of these rules does not
        blame the file for what the run refused; an undo takes no --no-add,
        because a ledger records values the file really did hold. --json gives
        one record with the counts, every change and every refusal.
        --strict makes the report of a run its exit code: the command leaves 1 when a
        correction could not be written because no record has that field, when a key stood
        for more than one record, when a record named a field twice, when the one file named
        did not hold the key, or — of a run over several — when no file of it holds it. A
        field --protect or --write-only held back is not such a finding, since holding it is
        what the run was told to do. It pairs with --no-add, the rule that turns a misspelt
        field into a refusal rather than a column none of the records ever had.
        --quiet says nothing about a file that has nothing to report: it keeps the lines of
        such a file and prints the rest, so a campaign over a folder reads as its findings
        rather than as a page of counts lines. A file whose corrections were all already
        there, and one file of a run over several that holds none of them, have nothing to
        say; a column a rule held back is a line worth reading, which is the way --quiet
        and --strict part company. The tally a run over several files closes with is still
        said, and no exit code moves. --json carries every finding of every file already,
        so --quiet leaves it alone.
        --patch-dir DIR answers the campaign the reconciliation cut: rather than naming the
        corrections of a file it takes the folder ledger LEDGER... --files --patch-dir DIR
        wrote and gives each TARGET the patch named for it, so a hundred files drifted by one
        archived copy are put back by one command, and no file reads a patch that was cut for
        its sibling. Which patch answers which file is the folder's own naming — x.patch.jsonl
        answers the x.jsonl spelled so, and a TARGET kept packed is answered by the name of the
        records inside it — so a pairing the folder cannot make is refused with both sides
        named and nothing written: two patches of one name, or two files of the run answering
        to one name. A
        patch no TARGET answers is named rather than dropped, and the notes and other files a
        campaign keeps in the folder are read as neither. Each file is repaired by the run it
        would be by alone, so its report stands under its name and --in-place, --dry-run,
        --verify, --key, --ledger, --protect, --write-only, --no-add, --merge-patch, --strict,
        --quiet and --json keep the meaning they have there; the run closes with the files it asked, the
        ones no patch here answered and the ones it could not pair, and asks a stream of
        records (no --in-place, --dry-run or --verify) of one file only, since a folder writes
        several places at once. It leaves 2 when a file could not be paired or refused what it
        was handed, 1 when it wrote nothing at all or — checking — when any file it asked
        disagreed, and 0 otherwise.
        --all-findings is about the report rather than the run: every record is read and every
        correction applied either way, and the option only decides how much of what the run found
        it names. Twenty of a kind is what a report read from the top wants — a folder whose five
        hundred records drifted is decided by its count, not by a page of keys — and a run that
        has to say which five hundred asks for this. The lists grow with it: the records that
        still disagree, the keys not found, the fields refused or held back, and the changes the
        round wrote. --json carries the refusals and the misses of every file in full already, so
        what it adds there is the drift with its values. No exit code moves, because what was
        found was found either way. --report OUT also saves the run as a Markdown and JSON
        report pair beside each other, the same two forms the window exports; OUT ending in
        .json names the JSON half, and a preview or check is never written as a completed
        repair. The report names the files, patches or ledgers, counts, refusals and what was
        left unprocessed, and refuses a name that would write over a file the run uses.
        Without -o, --in-place or --dry-run the repaired records are the
        stdout, so the report goes to stderr. Exit code 1 when no key matched, when
        --strict left a correction unwritten, when --verify finds a correction the
        file does not hold, when a run over several files finds a correction none of
        them holds, or, under --all-files, when a file the ledgers named could not be
        put back.

  ledger LEDGER... [-r DIR --names '*.jsonl' [--except 'drafts']]
        [--merge -o OUT] [--force] [--files] [--quiet] [--all-findings]
        [--patch-dir DIR] [--merge-patch]
        Reads what --ledger FILE recorded, without opening the records
        file: the file each round repaired (and whether it is there now) and
        the other files the same ledger holds rounds of, the key its records
        were found by, how many records and which fields it
        can put back, when the round was written, which records a later entry
        changed again, and which lines an undo would refuse. A name can carry
        * and ?, and -r DIR --names finds a folder's ledgers; one that two
        names match is read once. Without --merge or --patch-dir it writes
        nothing and --json gives one record per ledger, and exits 1 when none
        of them holds a record. --merge folds the ledgers into one in OUT,
        oldest round first,
        keeping which file each round came from, so one archived file holds
        every round of a campaign and each records file is undone on its own;
        the merge prints the undo command of each, and, for a campaign of
        several files, the one command that puts them all back. The rounds it
        read are left alone, a OUT that already holds a ledger needs
        --force, and a round with nothing to undo is an error rather than an
        empty file. --files reads the ledgers as the campaign they add up to
        and opens every records file they name to ask a question an audit
        cannot: whether the file still says what its newest round left there.
        Each file gets its rounds, entries, records and changes, then either
        that it holds what its rounds left or the records that say otherwise,
        each with the field and the value on both sides, and the ones no
        longer in it, and a file that went away is said to be not there. A file
        that says what the oldest round found, rather than what the newest
        left, is said to look undone, which is the difference
        between rerunning the rounds and trusting the ledger. --quiet passes by
        the files that hold what their rounds left, which is how a campaign of a
        hundred of them is read as the handful that moved; the files that
        drifted, went away or could not be read are said as they were, and so is
        the count the walk closes with, and no exit code moves. Without --files
        there is no file to pass by, so it is refused. --all-findings names what a read counts instead
        of sampling twenty of: every record of a walk that says otherwise, with the value on both
        sides, and every line of a ledger this run could not read. The counts and the exit codes are
        the same either way, and the list is what a folder reconciled by hand reads instead of a patch
        file standing in for one. --patch-dir DIR
        answers the drift as well as finding it: each file that disagrees gets
        a patch file in DIR holding the record's key and what the newest round
        left each of its fields saying, spelled as the round spelled it, named
        for the records file and with -2 added when two of them share a name,
        and the line for each file prints the repair command that applies it, with --key when the
        rounds were keyed by more than id, so --patch FILE can put the same values back. The walk
        closes with the repair command that applies the whole folder at once, its TARGETs left for
        the run to name — the command carries --merge-patch when a patch of
        the folder holds a null. A record the file no longer holds is beyond
        any patch, which finds its record by key, so a file whose drift is
        made of nothing else gets no file; the run that carries all of it is
        repair TARGET --replay LEDGER, which writes what the rounds left from
        the ledger alone. One already in DIR is refused without --force.
        Without --patch-dir it writes nothing, and it exits 1 when any file
        drifted or is missing and 2 when one could not be read or a patch was
        refused.
        --merge-patch makes the fields the rounds took out part of the patch
        rather than a count beside the file: each is written with a null, which
        is what repair TARGET --patches P --merge-patch reads as the field to
        take out, so a drift that is a column a round dropped is answered by
        the folder instead of left to --replay. A patch written this way has to
        be read this way, so the command of each file carries the option
        whenever its patch holds a null, and its line counts the fields the
        patch takes out instead of the fields it holds back. A record the file
        lost is still beyond a patch. --merge-patch without --patch-dir is
        refused: a walk that writes no patch has nothing for a null to say.

  ask FILE QUESTION... [--plan] [--json] [--provider ID] [--model M]
          [--url URL] [--workspace ID] [--steps N] [--settings FILE]
        Asks the AI provider set up in the app (AI -> AI settings) about the
        file, as Ask Verilume does: the model plans Verilume's steps, which run
        here, and gets only the file's profile and the steps' short results
        (secrets hidden as the settings say). Prints each step on stderr and
        the answer; --plan only prints the first step planned, without running
        it; --json the answer, the steps and the tokens as JSON. It never
        changes the file. --provider anthropic|openai|ollama|… and --model,
        --url override the settings; the key comes from the provider's
        environment variable (ANTHROPIC_API_KEY, …, VERILUME_AI_KEY) or the
        system keychain. --workspace names the workspace for an Anthropic
        organization key that is not scoped to one (or ANTHROPIC_WORKSPACE_ID).
        Exit code 2 when the provider fails.

  mcp [--root DIR]... [--settings FILE] [--limit N] [--no-redact]
          [--allow-write] [--print-config]
        Serves the commands above to another program as an MCP server, over
        this process's own standard input and output: one JSON-RPC message per
        line, the answer on the line back, revision 2026-07-28 with the
        initialize era understood. Nothing listens on a port, because the
        program that launches the server is the one that trusts it, and the
        server stops when that program closes the pipe. Each command that only
        reads is a tool whose parameters are its own switches and paths, so a
        model asks for the report instead of being shown the file; what comes
        back is the text the command printed, with the secrets in it hidden as
        the AI settings say and at most --limit bytes of it (default 16K, a
        size spelled like one: 4096, 64K). replace, rename, repair, ledger,
        case, split, sqldump and ask are not offered, because they would
        change the user's files or spend their credits, and naming one says
        why. -o and its like write nothing unless --allow-write was given, and
        then only to a file that is not there yet, and not through a link.
        --root DIR is a folder the
        caller may read, repeatable, and the working directory without it: a
        path a tool spells that reaches outside every --root is refused, as is
        a link that leads out of one, and a file named in args is held to the
        same rule as one named in a parameter. --settings FILE takes the
        privacy of another settings file than the app's, and --no-redact passes
        the text through as it is. --print-config prints the setup a client
        needs — the program to run, the folders it may read, and what it may
        do — as JSON, and starts no server. The server reads until its input
        closes, and its own
        lines go to stderr, which keeps the protocol's channel clean.
        Exit code 2 for an option that does not make sense.

-o OUT ending in .gz, .zst, .xz or .bz2 is written compressed.

Exit codes: 0 done, 1 nothing found or the files disagree (for the diff
family and validate: they disagree, or there are problems), 2 error.
";

const COMMANDS: [&str; 57] = [
    "filter",
    "levels",
    "count",
    "split",
    "stats",
    "merge",
    "convert",
    "report",
    "print",
    "sqldump",
    "sqlite",
    "redact",
    "values",
    "gaps",
    "patterns",
    "compare-logs",
    "case",
    "traces",
    "parquet",
    "extract",
    "validate",
    "jsonl-fix",
    "eval-check",
    "schema",
    "shapediff",
    "repair",
    "ledger",
    "join",
    "pivot",
    "derive",
    "jsonl",
    "query",
    "jsondiff",
    "diff",
    "diff-bytes",
    "diff-dir",
    "only-in",
    "diff-table",
    "keydiff",
    "transform",
    "hash",
    "format",
    "sort",
    "uniq",
    "words",
    "head",
    "tail",
    "slice",
    "grep",
    "replace",
    "rename",
    "dupes",
    "workspace",
    "saved",
    "csv",
    "ask",
    "mcp",
];

/// Every command named in [`USAGE`], in the order the help lists them. Another interface over the
/// engine — the MCP server in [`crate::mcp`] — reads its own surface out of this list and the help,
/// so a command added here is callable there without a second list to keep in step.
pub fn commands() -> &'static [&'static str] {
    &COMMANDS
}

/// Whether `arg` starts a command of the windowed program: `--filter`. A bare `filter` is a
/// file name there, so a file named like a command opens; `verilume-cli` takes both forms.
pub fn is_command(arg: &str) -> bool {
    arg.strip_prefix("--")
        .is_some_and(|name| COMMANDS.contains(&name))
}

/// What [`Args::parse`] fails with on `-h` or `--help` (not after `--`, and not as an option's
/// value): the command prints its part of the help instead.
const HELP: &str = "\0help";

/// The part of [`USAGE`] about `cmd`: its entry (with the commands that share one, as head and
/// tail do), the notes that name it or no command, and the closing paragraphs. `None` for an
/// unknown command.
pub fn command_help(cmd: &str) -> Option<String> {
    let depth = |l: &str| l.len() - l.trim_start_matches(' ').len();
    // The command an entry's first line is about: `  filter [-v] …`.
    let heads = |l: &str| depth(l) == 2 && l.split_whitespace().next() == Some(cmd);
    let entry_start = |l: &str| {
        depth(l) == 2
            && l.split_whitespace()
                .next()
                .is_some_and(|w| COMMANDS.contains(&w))
    };
    let names = |b: &[&str], c: &str| {
        b.iter().any(|l| {
            l.split(|ch: char| !(ch.is_ascii_lowercase() || ch == '-'))
                .any(|w| w == c)
        })
    };
    // Blocks: a line two spaces in with the deeper lines under it (an entry or a note), or a
    // paragraph at the margin. Synopsis lines go ten spaces in, descriptions eight.
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut after_blank = true;
    for line in USAGE.lines() {
        if line.trim().is_empty() {
            after_blank = true;
            continue;
        }
        let d = depth(line);
        let joins = blocks.last().is_some_and(|b| match (depth(b[0]), d) {
            (2, 3..) => true,
            (0, 0) => !after_blank,
            // An entry without a description shares the next one's (head and tail).
            (2, 2) => entry_start(b[0]) && entry_start(line) && !b.iter().any(|l| depth(l) == 8),
            _ => false,
        });
        match blocks.last_mut() {
            Some(b) if joins => b.push(line),
            _ => blocks.push(vec![line]),
        }
        after_blank = false;
    }
    let entry = blocks
        .iter()
        .find(|b| entry_start(b[0]) && b.iter().any(|l| heads(l)))?;
    let mut out: Vec<&str> = entry.clone();
    for b in &blocks {
        let note = depth(b[0]) == 2 && !entry_start(b[0]);
        if note && (names(b, cmd) || !COMMANDS.iter().any(|c| names(b, c))) {
            out.extend(b);
        }
    }
    // The paragraphs at the margin after the first (the title): -o OUT.gz and the exit codes.
    for b in blocks.iter().filter(|b| depth(b[0]) == 0).skip(1) {
        out.push("");
        out.extend(b);
    }
    Some(out.join("\n") + "\n")
}

struct Fail(String);

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Fail {
        Fail(e.to_string())
    }
}

type Res<T> = Result<T, Fail>;

fn fail<T>(msg: impl Into<String>) -> Res<T> {
    Err(Fail(msg.into()))
}

/// One side of a disagreement, as JSON: where it was said and what it wanted, which for a removal is the
/// fact that the field is to go rather than a value. A script settling a quarrel needs the values; places
/// alone only say which files to open.
fn side_of(side: &crate::repair::Side) -> serde_json::Value {
    let patch = side.patch.display().to_string();
    let line = side.line;
    match side.removes {
        true => serde_json::json!({"patch": patch, "line": line, "remove": true}),
        false => serde_json::json!({"patch": patch, "line": line, "value": side.value}),
    }
}

/// Turns a set of patches the loaders refused into the run's failure. Two rounds that want different values
/// for one field of one record are the refusal a campaign can act on in a single sitting: the report names
/// every field the rounds quarrel over, with all the values it was given, rather than the first the walk
/// happened to find. With `--json` each field is a record of its own, which is how a script hands them back
/// to the rounds that owe the fix. In prose the list of fields is capped the way every other report of the
/// run caps its lists, and it is told once however many files the run names, because the refusal belongs to
/// the patches they were all handed.
fn refused(why: crate::repair::Refusal, out: &mut dyn Write) -> Fail {
    let apart = match why {
        crate::repair::Refusal::Cannot(msg) => return Fail(msg),
        why => why,
    };
    let head = apart.head();
    let told = REFUSED.with(|r| r.borrow_mut().replace(head.clone()).as_ref() == Some(&head));
    if told {
        return Fail(head);
    }
    if !json() {
        return Fail(apart.summary(named_limit()));
    }
    for one in apart.disagreements() {
        let _ = writeln!(
            out,
            "{}",
            serde_json::json!({
                "disagree": {
                    "key": serde_json::from_str(&one.key_json)
                        .unwrap_or_else(|_| serde_json::Value::String(one.key_json.clone())),
                    "field": one.field,
                    "said": one.sides.iter().map(side_of).collect::<Vec<_>>(),
                }
            })
        );
    }
    Fail(head)
}

/// The arguments of one command: flags, options with a value, and the rest.
struct Args {
    flags: Vec<String>,
    opts: Vec<(String, String)>,
    rest: Vec<String>,
    /// Where each of `rest` stands in the arguments it came from, which is how a run taking several
    /// files hands them to itself one at a time without losing the options around them.
    positions: Vec<usize>,
}

impl Args {
    fn parse(args: &[String], flags: &[&str], opts: &[&str]) -> Res<Args> {
        let mut a = Args {
            flags: Vec::new(),
            opts: Vec::new(),
            rest: Vec::new(),
            positions: Vec::new(),
        };
        let mut it = args.iter().enumerate();
        while let Some((i, x)) = it.next() {
            if x == "--" {
                // Everything after `--` is a pattern or a file, even when it starts with `-`.
                for x in it {
                    a.rest.push(x.1.clone());
                    a.positions.push(x.0);
                }
                break;
            } else if flags.contains(&x.as_str()) {
                a.flags.push(x.clone());
            } else if opts.contains(&x.as_str()) {
                let v = it
                    .next()
                    .ok_or_else(|| Fail(format!("{x} needs a value")))?;
                a.opts.push((x.clone(), v.1.clone()));
            } else if x == "-h" || x == "--help" {
                return fail(HELP);
            } else if x.starts_with('-') && x.len() > 1 && x.parse::<f64>().is_err() {
                return fail(format!("unknown option {x}"));
            } else {
                a.rest.push(x.clone());
                a.positions.push(i);
            }
        }
        Ok(a)
    }

    fn flag(&self, names: &[&str]) -> bool {
        self.flags.iter().any(|f| names.contains(&f.as_str()))
    }

    fn opt(&self, names: &[&str]) -> Option<&str> {
        self.opts
            .iter()
            .rev()
            .find(|(k, _)| names.contains(&k.as_str()))
            .map(|(_, v)| v.as_str())
    }

    /// Every value of a repeated option, in order.
    fn all(&self, names: &[&str]) -> Vec<&str> {
        self.opts
            .iter()
            .filter(|(k, _)| names.contains(&k.as_str()))
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

thread_local! {
    /// `--json`: records rather than text.
    static JSON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn json() -> bool {
    JSON.with(|j| j.get())
}

thread_local! {
    /// `--all-findings`: the report names every finding rather than the first twenty of each kind.
    static SAY_ALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };

    /// The patch-set refusal this run already told in full. A run over a folder hands every file the same
    /// patches, so a set the loaders refused is refused for each of them alike — and the list belongs to
    /// the patches rather than to any one file, so it is said once and the files it stopped are left to
    /// the count the run closes with.
    static REFUSED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Whether this run was told to name everything it found. Set from the options of the command that
/// reports, so a window or a run that never asked reads as it always did.
fn say_all() -> bool {
    SAY_ALL.with(|s| s.get())
}

/// How many of a kind a report names, which is [`NAMED`] unless the run was told to name them all.
fn named_limit() -> usize {
    match say_all() {
        true => usize::MAX,
        false => NAMED,
    }
}

/// The check a report of this run is built on: every record that disagrees with its values when the run
/// was told to name them all, and otherwise the first [`NAMED`] of them with their keys counted in full.
fn checked(
    target: &Path,
    fixes: &[crate::repair::Fix],
    key: &[String],
    rule: crate::repair::Rule<'_>,
) -> Result<crate::repair::Check, String> {
    match say_all() {
        true => crate::repair::verify_every(target, fixes, key, rule),
        false => crate::repair::verify(target, fixes, key, rule),
    }
}

thread_local! {
    /// Unpacked copies of compressed inputs, removed when the command is done.
    static TEMPS: std::cell::RefCell<Vec<PathBuf>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn open(path: &Path) -> Res<(TextBuf, Detected)> {
    // A .gz / .zst / .xz / .bz2 input is unpacked first.
    let unpacked;
    let path = match crate::decompress::detect(path) {
        Some(kind) => {
            let t =
                crate::decompress::unpack(path, kind, &CancelToken::new(), &Progress::default())
                    .map_err(|e| Fail(format!("{}: {e}", display_path(path))))?
                    .ok_or_else(|| Fail("cancelled".into()))?;
            TEMPS.with(|v| v.borrow_mut().push(t.clone()));
            unpacked = t;
            unpacked.as_path()
        }
        None => path,
    };
    let src = Source::open(path, OpenMode::Auto)
        .map_err(|e| Fail(format!("{}: {e}", display_path(path))))?;
    let n = src.len().min(1 << 20);
    let det = encoding::detect(&src.read(0..n)?, n == src.len());
    let len = src.len();
    let mut buf = TextBuf::new(Arc::new(src), LineIndex::new(len), det.codec);
    buf.blocking = true;
    Ok((buf, det))
}

/// Writes through `w`, refusing to seek (for the console).
struct NoSeek<W>(W);

impl<W: Write> Write for NoSeek<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl<W> Seek for NoSeek<W> {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::Error::other("cannot seek"))
    }
}

/// Writes to `-o FILE` (via a temporary file, moved into place when done) or to `out`.
fn with_output(
    target: Option<&str>,
    out: &mut dyn Write,
    f: impl FnOnce(&mut dyn WriteSeek) -> Res<()>,
) -> Res<()> {
    match target {
        Some(t) => {
            let path = PathBuf::from(t);
            let temp = crate::save::temp_path_for(&path);
            let file = crate::save::create_temp(&temp, &path)
                .map_err(|e| Fail(crate::save::describe(&e, &path)))?;
            let r = (|| {
                // -o out.gz (.zst, .xz, .bz2) is compressed on the way.
                let buf = io::BufWriter::with_capacity(8 << 20, &file);
                let mut w = crate::decompress::Packer::new(
                    // A pipe into -o has no size to promise, so the volume is asked as it goes.
                    crate::decompress::guarded(&temp, buf),
                    crate::decompress::target_kind(&path),
                )?;
                f(&mut w)?;
                let mut w = w.finish()?;
                w.flush()?;
                drop(w);
                file.sync_all()?;
                Ok(())
            })();
            drop(file);
            match r {
                Ok(()) => crate::save::finalize(&temp, &path, false).map_err(Fail),
                Err(e) => {
                    let _ = std::fs::remove_file(&temp);
                    Err(e)
                }
            }
        }
        None => {
            let mut w = NoSeek(io::BufWriter::new(out));
            f(&mut w)?;
            w.flush()?;
            Ok(())
        }
    }
}

trait WriteSeek: Write + Seek {}
impl<T: Write + Seek> WriteSeek for T {}

/// Writes one text file through the same temp-and-move path `-o` uses.
fn write_report_file(path: &Path, text: &str) -> Res<()> {
    let target = path
        .to_str()
        .ok_or_else(|| Fail(format!("report path is not UTF-8: {}", display_path(path))))?;
    with_output(Some(target), &mut io::sink(), |w| {
        w.write_all(text.as_bytes())?;
        Ok(())
    })
}

/// Writes a report as the Markdown and JSON pair the chosen name stands for, the same two forms
/// the window saves. The Markdown is written first and the JSON beside it.
fn write_text_pair(chosen: &Path, md_text: &str, json_text: &str) -> Res<()> {
    let (md, json_path) = crate::report::pair_paths(chosen);
    write_report_file(&md, md_text)?;
    write_report_file(&json_path, json_text)
}

fn write_report_pair(report: &crate::report::Report, chosen: &Path) -> Res<()> {
    let md_text = report.markdown();
    let json_value = report.json();
    let mut json_text =
        serde_json::to_string_pretty(&json_value).unwrap_or_else(|_| json_value.to_string());
    json_text.push('\n');
    write_text_pair(chosen, &md_text, &json_text)
}

/// Refuses a report name that would write over a file the run is reading or writing.
fn guard_report_path(chosen: &Path, guarded: &[&Path]) -> Res<()> {
    let (md, json_path) = crate::report::pair_paths(chosen);
    for out in [&md, &json_path] {
        if let Some(at) = guarded.iter().find(|p| crate::repair::same_file(out, p)) {
            return fail(format!("--report would write over {}", display_path(at)));
        }
    }
    Ok(())
}

/// The `--report OUT` name from a command's raw arguments, validated the way `Args` reads it.
fn report_option(args: &[String]) -> Res<Option<PathBuf>> {
    let mut found = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--report" {
            let Some(value) = it.next() else {
                return fail("--report needs a value");
            };
            if value.is_empty() {
                return fail("--report needs a file name");
            }
            found = Some(PathBuf::from(value));
        }
    }
    Ok(found)
}

fn option_values<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == name {
            if let Some(value) = it.next() {
                out.push(value.as_str());
            }
        }
    }
    out
}

fn raw_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn raw_opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    option_values(args, name).into_iter().last()
}

fn repair_kind_word(args: &[String]) -> &'static str {
    if raw_flag(args, "--verify") {
        "check"
    } else if raw_flag(args, "--dry-run") {
        "preview"
    } else if raw_opt(args, "--replay").is_some() {
        "replay"
    } else if raw_opt(args, "--revert").is_some() {
        "undo"
    } else {
        "repair"
    }
}

fn repair_inputs(patches: &[PathBuf], ledgers: &[PathBuf]) -> Vec<String> {
    if !ledgers.is_empty() {
        ledgers.iter().map(|p| display_path(p)).collect()
    } else {
        patches.iter().map(|p| display_path(p)).collect()
    }
}

fn repair_check_row(
    target: &Path,
    check: &crate::repair::Check,
    misses: usize,
    inputs: Vec<String>,
) -> crate::report::Row {
    let absent = check.wrong.len() + misses;
    let clean = absent == 0;
    let reason = if clean {
        "the file says what every correction says".to_string()
    } else {
        format!(
            "the file does not hold {absent} corrections: {}",
            check.words()
        )
    };
    crate::report::Row::new(
        display_path(target),
        if clean {
            crate::report::Status::Ok
        } else {
            crate::report::Status::Findings
        },
        reason,
    )
    .with_inputs(inputs)
    .with_counts(0, 0, absent as u64)
    .with_verified(clean)
}

fn repair_outcome_row(
    target: &Path,
    outcome: &crate::repair::Outcome,
    inputs: Vec<String>,
    verb: &str,
    preview: bool,
    handed: bool,
    verified: bool,
) -> crate::report::Row {
    let changed = outcome.applied.len() as u64;
    let refused = outcome.unwritten(handed) as u64;
    let held = outcome.kept.len() as u64;
    let not_taken = refused + held;
    let mut reason = if preview {
        format!(
            "preview only: {changed} of {} records would change, {} already say so",
            outcome.records, outcome.already
        )
    } else if changed == 0 && outcome.already == 0 {
        "nothing needed changing".to_string()
    } else {
        format!(
            "{verb} {changed} records; {} already agreed",
            outcome.already
        )
    };
    if refused > 0 {
        reason.push_str(&format!("; {refused} corrections the file would not take"));
    }
    if held > 0 {
        reason.push_str(&format!("; {held} fields held back by the rule"));
    }
    if outcome.untouched > 0 {
        reason.push_str(&format!("; {} lines left as they were", outcome.untouched));
    }
    let status = if preview || (changed == 0 && outcome.already == 0) || not_taken > 0 {
        crate::report::Status::Findings
    } else {
        crate::report::Status::Ok
    };
    let row = if preview {
        crate::report::Row::new(display_path(target), status, reason)
            .with_inputs(inputs)
            .with_counts(0, outcome.already, changed + not_taken)
    } else {
        crate::report::Row::new(display_path(target), status, reason)
            .with_inputs(inputs)
            .with_counts(changed, outcome.already, not_taken)
    };
    if verified {
        row.with_verified(true)
    } else {
        row
    }
}

/// The report of one repair run, in the same shape the window exports.
#[allow(clippy::too_many_arguments)]
fn single_report(
    kind: &str,
    key: &[String],
    rule: crate::repair::Rule<'_>,
    patches: &[PathBuf],
    ledgers: &[PathBuf],
    ledger_written: Option<&Path>,
    others: &[String],
    row: crate::report::Row,
) -> crate::report::Report {
    let mut report =
        crate::report::Report::new("verilume", env!("CARGO_PKG_VERSION"), crate::report::now());
    report.notice(format!("run: {kind}"));
    if !ledgers.is_empty() {
        let list: Vec<String> = ledgers.iter().map(|p| display_path(p)).collect();
        report.notice(format!("ledger: {}", list.join(", ")));
    }
    if !patches.is_empty() {
        let list: Vec<String> = patches.iter().map(|p| display_path(p)).collect();
        report.notice(format!("patches: {}", list.join(", ")));
    }
    if let Some(l) = ledger_written {
        report.notice(format!("undo record: {}", display_path(l)));
    }
    if !key.is_empty() {
        report.notice(format!("key fields: {}", key.join(",")));
    }
    if rule.no_add {
        report.notice("rule: never add a field the record does not have");
    }
    if !rule.keep.is_empty() {
        report.notice(format!("rule: protected fields: {}", rule.keep.join(",")));
    }
    if !rule.only.is_empty() {
        report.notice(format!("rule: write only fields: {}", rule.only.join(",")));
    }
    if !others.is_empty() {
        report.notice(format!("other files in the ledger: {}", others.join(", ")));
    }
    report.push(row);
    report
}

/// The report of a run over several records files, from the rows the per-file runs made and the
/// notices only the whole run can say.
fn campaign_report(
    args: &[String],
    notices: Vec<String>,
    rows: Vec<crate::report::Row>,
) -> crate::report::Report {
    let mut report =
        crate::report::Report::new("verilume", env!("CARGO_PKG_VERSION"), crate::report::now());
    report.notice(format!("run: {}", repair_kind_word(args)));
    let patches = option_values(args, "--patches");
    if !patches.is_empty() {
        report.notice(format!("patches: {}", patches.join(", ")));
    }
    let mut ledgers = option_values(args, "--revert");
    ledgers.extend(option_values(args, "--replay"));
    if !ledgers.is_empty() {
        report.notice(format!("ledger: {}", ledgers.join(", ")));
    }
    if let Some(dir) = raw_opt(args, "--patch-dir") {
        report.notice(format!("patch folder: {dir}"));
    }
    if let Some(key) = raw_opt(args, "--key") {
        report.notice(format!("key fields: {key}"));
    }
    if raw_flag(args, "--no-add") {
        report.notice("rule: never add a field the record does not have");
    }
    let protect = option_values(args, "--protect");
    if !protect.is_empty() {
        report.notice(format!("rule: protected fields: {}", protect.join(",")));
    }
    let only = option_values(args, "--write-only");
    if !only.is_empty() {
        report.notice(format!("rule: write only fields: {}", only.join(",")));
    }
    for notice in notices {
        report.notice(notice);
    }
    for row in rows {
        report.push(row);
    }
    report
}

fn query(a: &Args, pattern: &str) -> Query {
    Query {
        pattern: pattern.to_string(),
        regex: a.flag(&["-E", "--regex"]),
        case_sensitive: !a.flag(&["-i", "--ignore-case"]),
        whole_word: a.flag(&["-w", "--word"]),
        dot_all: false,
    }
}

/// Writes the kept lines: in the file's encoding to a file, as UTF-8 to the console. With
/// `numbers`, each line starts with its line number ("12:" a match, "13-" context, like grep).
#[allow(clippy::too_many_arguments)]
fn write_kept(
    buf: &TextBuf,
    file: &str,
    m: &Matcher,
    spec: FilterSpec,
    terms: &[filter::Term],
    numbers: bool,
    target: Option<&str>,
    out: &mut dyn Write,
) -> Res<u64> {
    let cancel = CancelToken::new();
    let mut kept = 0;
    let json = json();
    let numbers = numbers || json;
    with_output(target, out, |w| {
        let to_file = target.is_some() && !json;
        if to_file && !numbers {
            kept = filter::write_lines_to(buf, m, spec, terms, &mut &mut *w, &cancel, None)?
                .map(|n| n.lines)
                .unwrap_or(0);
            return Ok(());
        }
        let codec = buf.codec;
        let bom = codec.bom_len as u64;
        if to_file && bom > 0 {
            w.write_all(
                &buf.read(0..bom)
                    .ok_or_else(|| Fail("could not read the file".into()))?,
            )?;
        }
        let mut err: Option<io::Error> = None;
        let mut prev: Option<u64> = None;
        // Line breaks counted up to an offset: (offset, breaks before it).
        let mut counted = (0u64, 0u64);
        let end = filter::filter_lines_with(buf, m, spec, terms, &cancel, None, |ls, le, kind| {
            let r = (|| -> io::Result<()> {
                if let Some(pe) = prev.filter(|&pe| spec.has_context() && ls > pe && !json) {
                    if to_file {
                        w.write_all(&codec.encode("--"))?;
                        w.write_all(&filter::line_break_before(buf, pe))?;
                    } else {
                        writeln!(w, "--")?;
                    }
                }
                prev = Some(le);
                let mut prefix = String::new();
                if numbers {
                    let mut n = counted.1;
                    buf.for_each_chunk(counted.0..ls, |base, c| {
                        n += codec.count_nl(c, base);
                        true
                    })
                    .ok_or_else(|| io::Error::other("could not read the file"))?;
                    counted = (ls, n);
                    prefix = format!(
                        "{}{}",
                        n + 1,
                        if kind == filter::LineKind::Hit {
                            ':'
                        } else {
                            '-'
                        }
                    );
                }
                let bytes = buf
                    .read(ls.max(bom)..le)
                    .ok_or_else(|| io::Error::other("could not read the file"))?;
                if json {
                    let text = codec.decode_lossy(&bytes);
                    let line: u64 = prefix.trim_end_matches([':', '-']).parse().unwrap_or(0);
                    let rec = serde_json::json!({"file": file, "line": line, "offset": ls, "text": text.trim_end_matches(['\n', '\r']), "context": kind != filter::LineKind::Hit});
                    return writeln!(w, "{rec}");
                }
                if to_file {
                    w.write_all(&codec.encode(&prefix))?;
                    w.write_all(&bytes)
                } else {
                    let text = codec.decode_lossy(&bytes);
                    writeln!(w, "{prefix}{}", text.trim_end_matches(['\n', '\r']))
                }
            })();
            if let Err(e) = r {
                err = Some(e);
                return false;
            }
            kept += 1;
            true
        });
        match err {
            Some(e) => Err(e.into()),
            None if end == crate::search::SearchEnd::Unavailable => fail("could not read the file"),
            None => Ok(()),
        }
    })?;
    Ok(kept)
}

/// Flags of the context options (-A/-B/-C take a value).
const CONTEXT_FLAGS: [&str; 3] = ["--entries", "-n", "--line-numbers"];
const CONTEXT_OPTS: [&str; 8] = [
    "-A",
    "--after",
    "-B",
    "--before",
    "-C",
    "--context",
    "--from",
    "--to",
];

/// The filter with the context options.
fn spec_from(a: &Args, invert: bool) -> Res<FilterSpec> {
    let num = |names: &[&str]| -> Res<Option<u32>> {
        a.opt(names)
            .map(|v| {
                v.parse::<u32>()
                    .ok()
                    .filter(|&n| n <= filter::CONTEXT_MAX)
                    .ok_or_else(|| {
                        Fail(format!("not a line count (0-{}): {v}", filter::CONTEXT_MAX))
                    })
            })
            .transpose()
    };
    let around = num(&["-C", "--context"])?;
    let before = num(&["-B", "--before"])?.or(around).unwrap_or(0);
    let after = num(&["-A", "--after"])?.or(around).unwrap_or(0);
    Ok(FilterSpec {
        invert,
        column: None,
        before,
        after,
        entries: a.flag(&["--entries"]),
        range: None,
    })
}

/// The lines between `--from TIME` and `--to TIME` (up to and including that second).
fn time_range(a: &Args, buf: &TextBuf) -> Res<Option<(u64, u64)>> {
    let (from, to) = (a.opt(&["--from"]), a.opt(&["--to"]));
    if from.is_none() && to.is_none() {
        return Ok(None);
    }
    let parse = |t: Option<&str>| {
        t.map(|t| timestamp::parse_input(t).ok_or_else(|| Fail(format!("not a time: {t}"))))
            .transpose()
    };
    match timestamp::time_range(buf, parse(from)?, parse(to)?, &CancelToken::new()) {
        Ok(r) => Ok(Some(r)),
        Err(_) => fail("the file has no timestamps"),
    }
}

fn cmd_filter(args: &[String], out: &mut dyn Write, count_only: bool) -> Res<i32> {
    let flags = [
        &[
            "-v",
            "--invert",
            "-i",
            "--ignore-case",
            "-w",
            "--word",
            "-E",
            "--regex",
            "--any",
        ][..],
        &CONTEXT_FLAGS,
    ]
    .concat();
    let a = Args::parse(
        args,
        &flags,
        &[
            &["-o", "--output", "-e", "--pattern", "--not"][..],
            &CONTEXT_OPTS,
        ]
        .concat(),
    )?;
    if count_only && a.opt(&["-o", "--output"]).is_some() {
        return fail("count prints a number and writes no file; redirect it instead (> FILE)");
    }
    let mut pats: Vec<String> = a
        .all(&["-e", "--pattern"])
        .into_iter()
        .map(String::from)
        .collect();
    let file = match &a.rest[..] {
        [pattern, file] => {
            pats.insert(0, pattern.clone());
            file
        }
        [file] if !pats.is_empty() => file,
        _ => return fail("needs PATTERN (or -e PATTERN) and FILE"),
    };
    let (buf, _) = open(Path::new(file))?;
    // --any: one alternation of the patterns; otherwise every pattern must match.
    let any = a.flag(&["--any"]) && pats.len() > 1;
    let driver = if any {
        let regex = a.flag(&["-E", "--regex"]);
        let alt: Vec<String> = pats
            .iter()
            .map(|p| {
                format!(
                    "(?:{})",
                    if regex {
                        p.clone()
                    } else {
                        regex_syntax::escape(p)
                    }
                )
            })
            .collect();
        Query {
            pattern: alt.join("|"),
            regex: true,
            ..query(&a, "")
        }
    } else {
        query(&a, &pats[0])
    };
    let m = Matcher::new(&driver, buf.codec).map_err(Fail)?;
    let mut owned: Vec<(Matcher, bool)> = Vec::new();
    for p in if any { &[][..] } else { &pats[1..] } {
        owned.push((Matcher::new(&query(&a, p), buf.codec).map_err(Fail)?, false));
    }
    for p in a.all(&["--not"]) {
        owned.push((Matcher::new(&query(&a, p), buf.codec).map_err(Fail)?, true));
    }
    let terms: Vec<filter::Term> = owned
        .iter()
        .map(|(m, negated)| filter::Term {
            m,
            negated: *negated,
        })
        .collect();
    let mut spec = spec_from(&a, a.flag(&["-v", "--invert"]))?;
    spec.range = time_range(&a, &buf)?;
    let n = if count_only {
        let mut n = 0u64;
        filter::filter_lines_with(
            &buf,
            &m,
            FilterSpec {
                invert: spec.invert,
                range: spec.range,
                ..Default::default()
            },
            &terms,
            &CancelToken::new(),
            None,
            |_, _, _| {
                n += 1;
                true
            },
        );
        if json() {
            writeln!(out, "{}", serde_json::json!({"file": file, "count": n}))?;
        } else {
            writeln!(out, "{n}")?;
        }
        n
    } else {
        write_kept(
            &buf,
            file,
            &m,
            spec,
            &terms,
            a.flag(&["-n", "--line-numbers"]),
            a.opt(&["-o", "--output"]),
            out,
        )?
    };
    Ok(if n > 0 { 0 } else { 1 })
}

fn cmd_levels(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &CONTEXT_FLAGS,
        &[&["-o", "--output"][..], &CONTEXT_OPTS].concat(),
    )?;
    let [names, file] = &a.rest[..] else {
        return fail("needs LEVELS and FILE");
    };
    let mut levels = Levels::default();
    for n in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        let l = Level::ALL.into_iter().find(|l| {
            l.name().eq_ignore_ascii_case(n)
                || (n.eq_ignore_ascii_case("warning") && *l == Level::Warn)
        });
        match l {
            Some(l) if !levels.contains(l) => levels = levels.toggled(l),
            Some(_) => {}
            None => return fail(format!("unknown level {n} (ERROR, WARN, INFO, DEBUG)")),
        }
    }
    let q = loglevel::query(levels).ok_or_else(|| Fail("no levels".into()))?;
    let (buf, _) = open(Path::new(file))?;
    let m = Matcher::new(&q, buf.codec).map_err(Fail)?;
    let spec = FilterSpec {
        range: time_range(&a, &buf)?,
        ..spec_from(&a, false)?
    };
    let n = write_kept(
        &buf,
        file,
        &m,
        spec,
        &[],
        a.flag(&["-n", "--line-numbers"]),
        a.opt(&["-o", "--output"]),
        out,
    )?;
    Ok(if n > 0 { 0 } else { 1 })
}

/// "100MB", "1.5G", "500k" or a number of bytes.
/// "100MB", "100M" or "100MiB" (all 100 × 1,048,576 bytes; KB, GB and TB likewise).
/// A size written the way a person writes it: `4k`, `10 MB`, `512`, `1mib`. The size fields of the
/// windows take the same spelling, so what a script passes `--size` is what the same run looks like
/// with the folder typed into a box.
pub fn parse_size(s: &str) -> Option<u64> {
    let t = s.trim().to_ascii_lowercase();
    let t = t.trim_end_matches('b');
    let t = t.strip_suffix('i').unwrap_or(t);
    let (num, mul) = match t.chars().last()? {
        'k' => (&t[..t.len() - 1], 1u64 << 10),
        'm' => (&t[..t.len() - 1], 1 << 20),
        'g' => (&t[..t.len() - 1], 1 << 30),
        't' => (&t[..t.len() - 1], 1 << 40),
        _ => (t, 1),
    };
    let v: f64 = num.trim().parse().ok()?;
    (v > 0.0).then_some((v * mul as f64) as u64)
}

fn cmd_split(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--gz", "--zst", "--xz", "--bz2", "--csv", "--repeat-header"],
        &["--size", "--lines", "--time", "--out-dir"],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let by = match (a.opt(&["--size"]), a.opt(&["--lines"]), a.opt(&["--time"])) {
        (Some(s), None, None) => {
            SplitBy::Bytes(parse_size(s).ok_or_else(|| Fail(format!("not a size: {s}")))?)
        }
        (None, Some(n), None) => SplitBy::Lines(
            n.parse()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| Fail(format!("not a line count: {n}")))?,
        ),
        (None, None, Some(t)) => SplitBy::Time(
            crate::gaps::parse_duration(t)
                .ok_or_else(|| Fail(format!("not a duration: {t} (try 30s, 5m, 1h, 2d)")))?,
        ),
        _ => return fail("give exactly one of --size, --lines and --time"),
    };
    let path = Path::new(file);
    let dir = a
        .opt(&["--out-dir"])
        .map(PathBuf::from)
        .or_else(|| path.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "part".into());
    let (buf, _) = open(path)?;
    let pack = crate::decompress::Kind::ALL
        .into_iter()
        .find(|k| a.flag(&[&format!("--{}", k.extension())]));
    // A .csv or .tsv file (or --csv) is cut between records; --lines then counts records.
    let lower = file.to_ascii_lowercase();
    let as_csv = a.flag(&["--csv"]) || lower.ends_with(".csv") || lower.ends_with(".tsv");
    if as_csv && matches!(by, SplitBy::Time(_)) {
        return fail(
            "--time cuts lines by their timestamps, and one record may span \
             several: cut the CSV by --size or --lines",
        );
    }
    let csv = if as_csv {
        Some(split::CsvSplit {
            dialect: table_of(&buf, file, &a)?.dialect,
            repeat_header: a.flag(&["--repeat-header"]),
        })
    } else {
        None
    };
    let parts = split::split_to_files(
        &buf,
        by,
        &dir,
        &name,
        pack,
        csv,
        &CancelToken::new(),
        &Progress::default(),
    )?
    .unwrap_or_default();
    for p in &parts {
        writeln!(out, "{}", display_path(p))?;
    }
    // No parts (an empty file): 1, like the commands that find nothing.
    Ok(if parts.is_empty() { 1 } else { 0 })
}

fn cmd_stats(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &["--fields"], &[])?;
    if a.rest.is_empty() {
        return fail("needs FILE");
    }
    if a.flag(&["--fields"]) {
        for file in &a.rest {
            let (buf, _) = open(Path::new(file))?;
            let f = crate::json_fields::field_stats(&buf, &CancelToken::new(), None)
                .map_err(Fail)?
                .unwrap_or_default();
            crate::json_fields::fields_to_csv(&f, &mut &mut *out)?;
        }
        return Ok(0);
    }
    for file in &a.rest {
        let path = Path::new(file);
        let (buf, det) = open(path)?;
        let codec = buf.codec;
        let Some(st) = crate::stats::scan(&buf.snapshot(), &CancelToken::new(), None, |_| {})
        else {
            return fail(format!("{}: could not read the file", display_path(path)));
        };
        if json() {
            let span = crate::stats::time_span(&buf).map(|(f, l)| {
                let key = |s: timestamp::Stamp| timestamp::format_key(s.ms, s.has_date, true);
                (key(f), key(l))
            });
            let rec = serde_json::json!({
                "file": display_path(path), "bytes": buf.len(), "lines": st.lines, "encoding": codec.enc.name(),
                "lf": st.lf, "crlf": st.crlf, "cr": st.cr, "final_line_break": st.final_break,
                "longest_line": {"bytes": st.longest.0, "line": st.longest.1 + 1}, "nul": st.nul, "not_utf8": st.invalid_utf8,
                "first_time": span.as_ref().map(|s| s.0.clone()), "last_time": span.map(|s| s.1),
            });
            writeln!(out, "{rec}")?;
            continue;
        }
        writeln!(out, "file: {}", display_path(path))?;
        writeln!(
            out,
            "size: {} ({} bytes)",
            human_bytes(buf.len()),
            buf.len()
        )?;
        writeln!(out, "lines: {}", st.lines)?;
        writeln!(out, "encoding: {}", codec.enc.name())?;
        writeln!(
            out,
            "line endings: {} (LF {}, CRLF {}, CR {})",
            det.line_ending.name(),
            st.lf,
            st.crlf,
            st.cr
        )?;
        writeln!(
            out,
            "final line break: {}",
            if st.final_break { "yes" } else { "no" }
        )?;
        writeln!(
            out,
            "longest line: {} bytes (line {})",
            st.longest.0,
            st.longest.1 + 1
        )?;
        if st.nul > 0 {
            writeln!(
                out,
                "NUL bytes: {} (first at byte {})",
                st.nul,
                st.first_nul.unwrap_or(0)
            )?;
        }
        if st.invalid_utf8 > 0 {
            writeln!(
                out,
                "bytes that are not UTF-8: {} (first at byte {})",
                st.invalid_utf8,
                st.first_invalid.unwrap_or(0)
            )?;
        }
        if let Some((f, l)) = crate::stats::time_span(&buf) {
            let key = |s: timestamp::Stamp| timestamp::format_key(s.ms, s.has_date, true);
            writeln!(out, "first time: {}", key(f))?;
            writeln!(out, "last time: {}", key(l))?;
            if f.has_date && l.has_date {
                writeln!(
                    out,
                    "span: {}",
                    timestamp::format_delta(l.ms - f.ms).trim_start_matches('+')
                )?;
            }
        }
        if a.rest.len() > 1 {
            writeln!(out)?;
        }
    }
    Ok(0)
}

fn cmd_merge(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &[], &["-o", "--output"])?;
    if a.rest.len() < 2 {
        return fail("needs two or more files");
    }
    let mut inputs = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for f in &a.rest {
        let p = Path::new(f);
        let mut label = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| f.clone());
        let base = label.clone();
        let mut k = 1;
        while names.contains(&label) {
            k += 1;
            label = format!("{base} ({k})");
        }
        names.push(label.clone());
        inputs.push(Input {
            buf: open(p)?.0,
            label,
        });
    }
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        merge::merge_to(&inputs, &mut &mut *w, &CancelToken::new(), None)?;
        Ok(())
    })?;
    Ok(0)
}

/// What a file holds, from its first lines: json, jsonl, logfmt or csv.
fn sniff_kind(buf: &TextBuf) -> &'static str {
    // An array from its first byte: it may be one line of any length, not read as lines.
    if crate::json::top_array(buf, &CancelToken::new()).is_some() {
        return "json";
    }
    let mut r = LineReader::new(buf);
    let mut lines = Vec::new();
    while lines.len() < 10 {
        let Ok(Some((_, l))) = r.next() else { break };
        let t = l.trim_ascii();
        if !t.is_empty() {
            lines.push(t.to_vec());
        }
    }
    match lines.first().and_then(|l| l.first()) {
        Some(b'[') => "json",
        Some(b'{')
            if lines.len() > 1
                && lines
                    .iter()
                    .all(|l| l.first() == Some(&b'{') && l.last() == Some(&b'}')) =>
        {
            "jsonl"
        }
        Some(b'{') => "json",
        _ if crate::logformat::Format::guess(&lines).is_some() => "log",
        _ if lines
            .iter()
            .filter(|l| {
                crate::fields::line_fields(&String::from_utf8_lossy(l))
                    .is_some_and(|f| f.0 == crate::fields::Syntax::Logfmt)
            })
            .count()
            * 2
            > lines.len() =>
        {
            "logfmt"
        }
        _ => "csv",
    }
}

fn cmd_convert(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--no-header", "--header"],
        &[
            "--to", "--kind", "--from", "--path", "-o", "--output", "--skip", "--quote",
        ],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let to = a
        .opt(&["--to"])
        .ok_or_else(|| Fail("give --to json, jsonl, md, xlsx or csv".into()))?
        .to_ascii_lowercase();
    let target = a.opt(&["-o", "--output"]);
    let (buf, _) = open(Path::new(file))?;
    let cancel = CancelToken::new();
    // `--from` is the name before 0.15, kept until 2.0.
    let from = match a.opt(&["--kind", "--from"]) {
        Some(f) => f.to_ascii_lowercase(),
        None => sniff_kind(&buf).to_string(),
    };
    match (from.as_str(), to.as_str()) {
        ("json", "jsonl") => {
            let at = match a.opt(&["--path"]) {
                Some(p) => crate::json::resolve(&buf, &crate::json::parse_path(p).map_err(Fail)?, &cancel).map_err(Fail)?.0,
                None => crate::json::find_array(&buf, &cancel).map_err(Fail)?.0,
            };
            with_output(target, out, |w| {
                crate::json::array_to_lines(&buf, at, &mut &mut *w, &cancel, None).map_err(Fail)?;
                Ok(())
            })?;
            return Ok(0);
        }
        ("jsonl", "json") => {
            with_output(target, out, |w| {
                crate::json::lines_to_array(&buf, &mut &mut *w, &cancel, None)?;
                Ok(())
            })?;
            return Ok(0);
        }
        ("jsonl", "csv") | ("json", "csv") => {
            // A JSON array's items (the top-level array's, or those of the one at --path),
            // read value by value: the array may be on one line, or an item on several.
            let array = match a.opt(&["--path"]) {
                _ if from != "json" => None,
                Some(p) => Some(
                    crate::json::resolve(&buf, &crate::json::parse_path(p).map_err(Fail)?, &cancel)
                        .map_err(Fail)?
                        .0,
                ),
                None => crate::json::top_array(&buf, &cancel),
            };
            with_output(target, out, |w| {
                match array {
                    Some(at) => crate::json::array_to_csv(&buf, at, &mut &mut *w, &cancel, None)?,
                    // One object (per line) as a table, too.
                    None => crate::json::jsonl_to_csv(&buf, &mut &mut *w, &cancel, None)?,
                };
                Ok(())
            })?;
            return Ok(0);
        }
        ("log", "csv") => {
            let f = crate::logformat::detect(&buf)?.ok_or_else(|| Fail(format!("{file}: not an nginx / Apache, AWS load balancer, IIS or syslog log, nor one of your log formats (File → Convert data → Log formats in the app)")))?;
            with_output(target, out, |w| {
                crate::logformat::to_csv(&buf, &f, &mut &mut *w, &cancel, None)?;
                Ok(())
            })?;
            return Ok(0);
        }
        ("logfmt", "csv") => {
            with_output(target, out, |w| {
                crate::fields::logfmt_to_csv(&buf, &mut &mut *w, &cancel, None)?;
                Ok(())
            })?;
            return Ok(0);
        }
        ("csv", _) => {}
        (f, t) => return fail(format!("cannot convert {f} to {t} (json → jsonl, jsonl → json or csv, logfmt or log → csv, csv → json, jsonl, md, xlsx)")),
    }
    let format = Format::ALL
        .into_iter()
        .find(|f| f.ext() == to || (to == "markdown" && *f == Format::Markdown))
        .ok_or_else(|| Fail(format!("unknown format {to}")))?;
    if format == Format::Xlsx && target.is_none() {
        return fail("an .xlsx workbook needs -o FILE");
    }
    let g = table_of(&buf, file, &a)?;
    let spec = table_export::Spec {
        dialect: g.dialect,
        cols: None,
        header: g.header,
        format,
    };
    let mut cut = false;
    with_output(target, out, |w| {
        let st = table_export::export(&buf, spec, w, &CancelToken::new(), None)?;
        if let Some(st) = st {
            cut = st.truncated;
        }
        Ok(())
    })?;
    if cut {
        // The app's export says the same thing; a script that sees only a written file assumes the
        // whole table went into it.
        let _ = writeln!(
            err,
            "Excel takes at most {} rows and {} columns; the rest was left out",
            crate::table_export::XLSX_MAX_ROWS,
            crate::table_export::XLSX_MAX_COLS
        );
    }
    Ok(0)
}

fn cmd_report(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--urls", "--minutes", "--slow"],
        &["--top", "-o", "--output"],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let top = a
        .opt(&["--top"])
        .map(|n| {
            n.parse::<usize>()
                .map_err(|_| Fail(format!("not a number: {n}")))
        })
        .transpose()?;
    let (buf, _) = open(Path::new(file))?;
    let f = crate::logformat::detect(&buf)?
        .filter(|f| f.has_requests())
        .ok_or_else(|| {
            Fail(format!(
                "{file}: not a web server log (nginx / Apache, AWS ALB or Classic ELB, IIS)"
            ))
        })?;
    let r =
        crate::logformat::report(&buf, &f, &CancelToken::new(), None, |_| {})?.unwrap_or_default();
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        let w = &mut &mut *w;
        if a.flag(&["--urls"]) {
            crate::logformat::urls_csv(&r, w, top)?;
        } else if a.flag(&["--minutes"]) {
            crate::logformat::minutes_csv(&r, w)?;
        } else if a.flag(&["--slow"]) {
            crate::logformat::slow_csv(&r, w, top)?;
        } else {
            crate::logformat::write_summary(&r, &f, w, top.unwrap_or(10))?;
        }
        Ok(())
    })?;
    Ok(if r.requests > 0 { 0 } else { 1 })
}

fn cmd_redact(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &[
            "--ips",
            "--no-tokens",
            "--no-urls",
            "--no-keys",
            "--no-emails",
        ],
        &["-o", "--output", "--pattern"],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let opts = crate::redact::Options {
        tokens: !a.flag(&["--no-tokens"]),
        urls: !a.flag(&["--no-urls"]),
        keys: !a.flag(&["--no-keys"]),
        emails: !a.flag(&["--no-emails"]),
        ips: a.flag(&["--ips"]),
        custom: a
            .all(&["--pattern"])
            .into_iter()
            .map(String::from)
            .collect(),
    };
    let mut r = crate::redact::Redactor::new(&opts, crate::redact::random_salt()).map_err(Fail)?;
    let (buf, _) = open(Path::new(file))?;
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        crate::redact::redact_to(&buf, 0..buf.len(), &mut r, w, &CancelToken::new(), None)?;
        Ok(())
    })?;
    let hidden: Vec<String> = crate::redact::KINDS
        .iter()
        .zip(r.counts())
        .filter(|(_, n)| *n > 0)
        .map(|(k, n)| format!("{k} {n}"))
        .collect();
    eprintln!(
        "hidden: {}",
        if hidden.is_empty() {
            "nothing".to_string()
        } else {
            hidden.join(", ")
        }
    );
    Ok(0)
}

/// What a sheet is printed with when the caller does not say: 20mm of margin and 10-point type,
/// which is how a log printed for reading at a desk has always been printed.
const PRINT_MARGIN: f64 = 20.0;
const PRINT_SIZE: f64 = 10.0;

/// `--pages 3` or `--pages 3-9`: the first page wanted and the last, or `None` for the end.
fn pages_of(spec: &str) -> Res<(usize, Option<usize>)> {
    let bad = || Fail(format!("--pages wants A or A-B, not {spec}"));
    let (head, tail) = match spec.split_once('-') {
        Some((_, "")) | None => (spec, None),
        Some((a, b)) => {
            if b.contains('-') {
                return Err(bad());
            }
            (a, Some(b))
        }
    };
    let count = |s: &str| -> Res<usize> {
        s.trim()
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(bad)
    };
    let from = count(head)?;
    let to = match tail {
        Some(b) => {
            let last = count(b)?;
            if last < from {
                return fail(format!("--pages {spec} counts back from page {from}"));
            }
            Some(last)
        }
        None => None,
    };
    Ok((from, to))
}

/// The face a sheet is set in, or the reason it is not: a file that is not a TrueType font is a
/// mistake to stop on, not a page to print as boxes.
fn face_of(path: &Path) -> Res<crate::pdf::Face> {
    let name = display_path(path);
    crate::pdf::Face::load(path).map_err(|e| Fail(format!("{name}: {e}")))
}

fn cmd_print(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    use crate::print as pg;
    let a = Args::parse(
        args,
        &["--landscape", "--numbers", "--no-wrap", "--html", "--pdf"],
        &[
            "--paper",
            "--margins",
            "--font-size",
            "--font",
            "--cols",
            "--rows",
            "--header",
            "--footer",
            "--tab",
            "--pages",
            "-o",
            "--output",
        ],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let paper = match a.opt(&["--paper"]) {
        None => pg::paper("A4").unwrap_or(&pg::PAPERS[0]),
        Some(n) => pg::paper(n).ok_or_else(|| {
            let names: Vec<&str> = pg::PAPERS.iter().map(|p| p.name).collect();
            Fail(format!(
                "no paper {n} ({}; --landscape turns any of them)",
                names.join(", ")
            ))
        })?,
    };
    let landscape = a.flag(&["--landscape"]);
    let margin = a
        .opt(&["--margins"])
        .map(|v| -> Res<f64> {
            v.parse::<f64>()
                .ok()
                .filter(|x| x.is_finite() && *x >= 0.0)
                .ok_or_else(|| Fail(format!("--margins wants millimetres, not {v}")))
        })
        .transpose()?;
    let size = a
        .opt(&["--font-size"])
        .map(|v| -> Res<f64> {
            v.parse::<f64>()
                .ok()
                .filter(|x| x.is_finite() && *x > 0.0)
                .ok_or_else(|| Fail(format!("--font-size wants points, not {v}")))
        })
        .transpose()?;
    let whole = |key: &str, v: &str| -> Res<usize> {
        v.parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| Fail(format!("{key} wants a count of at least 1, not {v}")))
    };
    let header = a.opt(&["--header"]).map(str::to_string);
    let footer = a.opt(&["--footer"]).map(str::to_string);
    let bands = pg::reserved(header.as_deref(), footer.as_deref());
    let sheet = pg::Sheet {
        paper,
        landscape,
        margin: margin.unwrap_or(PRINT_MARGIN),
        size: size.unwrap_or(PRINT_SIZE),
    };
    // A PDF is set in a real face, and a real face decides how many places fit across a sheet: the
    // font is chosen before the page is measured so that the columns it needs are the columns cut.
    // `--cols` and `--rows` still win over both.
    let pdf = a.flag(&["--pdf"]);
    if pdf && a.flag(&["--html"]) {
        return fail("takes one shape, --html for the browser or --pdf for the printer");
    }
    if !pdf && a.opt(&["--font"]).is_some() {
        return fail("--font measures a sheet that is set in a face, which only --pdf is");
    }
    let face = if !pdf {
        None
    } else if let Some(p) = a.opt(&["--font"]) {
        Some(face_of(Path::new(p))?)
    } else {
        match crate::pdf::system_font() {
            Some(p) => Some(face_of(&p)?),
            None => return fail("no TrueType font here to print with; name one with --font PATH"),
        }
    };
    let (auto_cols, auto_rows) = match &face {
        None => sheet.fit(bands),
        Some(f) => {
            let (cell, row) = f.metrics(sheet.size);
            pg::fit_mm(sheet.paper, sheet.landscape, sheet.margin, cell, row, bands)
        }
    };
    let mut lay = pg::Layout {
        cols: a
            .opt(&["--cols"])
            .map(|v| whole("--cols", v))
            .transpose()?
            .unwrap_or(auto_cols),
        rows: a
            .opt(&["--rows"])
            .map(|v| whole("--rows", v))
            .transpose()?
            .unwrap_or(auto_rows),
        gutter: 0,
        header,
        footer,
        wrap: !a.flag(&["--no-wrap"]),
        tab: a
            .opt(&["--tab"])
            .map(|v| whole("--tab", v))
            .transpose()?
            .unwrap_or(crate::text::rows::TAB_WIDTH),
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let zone = crate::sysinfo::local_offset(now / 1000).unwrap_or(0);
    let v = pg::Vars {
        file: display_path(Path::new(file)),
        date: crate::timestamp::wall_text(now, zone, "%F"),
        time: crate::timestamp::wall_text(now, zone, "%R"),
    };
    let (from, to) = match a.opt(&["--pages"]) {
        None => (1, None),
        Some(spec) => pages_of(spec)?,
    };
    let (buf, _) = open(Path::new(file))?;
    let cancel = CancelToken::new();
    let progress = Progress::default();
    let read = |e: std::io::Error| Fail(format!("{file}: {e}"));
    // A line-number column wants the file's largest number, and `{pages}` wants the page count:
    // either one is a pass of its own before the text can be written.
    if a.flag(&["--numbers"]) {
        let (_, lines) = pg::measure(&buf, &lay, &cancel, &progress).map_err(&read)?;
        lay.gutter = pg::gutter(lines);
    }
    let counted = lay.header.as_deref().is_some_and(|s| s.contains("{pages}"))
        || lay.footer.as_deref().is_some_and(|s| s.contains("{pages}"));
    let total = if counted {
        Some(
            pg::measure(&buf, &lay, &cancel, &progress)
                .map_err(&read)?
                .0,
        )
    } else {
        None
    };
    let job = pg::Job {
        lay: &lay,
        v: &v,
        from,
        to,
        pages: total,
    };
    let html = a.flag(&["--html"]);
    let mut pages = 0usize;
    let mut note = String::new();
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        pages = match (&face, html) {
            (Some(f), _) => {
                let rep = crate::pdf::write(w, &buf, &job, &sheet, f, &cancel, &progress)
                    .map_err(&read)?;
                // Both of these are about the sheet being wrong rather than the file, so they are
                // said once the page count is known and never change what was written.
                if rep.missing > 0 {
                    note = format!(
                        "{} characters the font has no shape for, drawn as a box\n",
                        rep.missing
                    );
                }
                if rep.tight {
                    note.push_str("the sheet is tighter than the font, so the places crowd\n");
                }
                rep.pages
            }
            (None, true) => {
                pg::write_html(&buf, &job, &cancel, &progress, &sheet, w).map_err(&read)?
            }
            (None, false) => pg::write_text(&buf, &job, &cancel, &progress, w).map_err(&read)?,
        };
        Ok(())
    })?;
    // `pages` counts the file's pages, which is what a range beyond the end still lays out to find.
    let printed = if pages >= from {
        to.unwrap_or(pages).min(pages) - from + 1
    } else {
        0
    };
    let where_ = match a.opt(&["-o", "--output"]) {
        Some(o) => display_path(Path::new(o)),
        None => "the console".to_string(),
    };
    let _ = writeln!(err, "{pages} pages, {printed} of them printed to {where_}");
    if let Some(f) = &face {
        if !f.monospaced() {
            // The grid is honest only if a letter fits its place, so a serif face is
            // spaced by its broadest one: fewer places across the sheet than a terminal would show.
            let _ = writeln!(
                err,
                "the font is not monospaced, so its places are spaced for its widest letter"
            );
        }
    }
    if !note.is_empty() {
        let _ = write!(err, "{note}");
    }
    Ok(i32::from(printed == 0))
}

fn cmd_sqldump(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--no-settings"],
        &["-o", "--output", "--out-dir", "--format", "--limit"],
    )?;
    let (file, action, names) = match &a.rest[..] {
        [f] => (f, "tables", None),
        [f, act] => (f, act.as_str(), None),
        [f, act, n] => (f, act.as_str(), Some(n.as_str())),
        _ => return fail("needs FILE [tables | extract TABLE | rows TABLE | split]"),
    };
    let (buf, _) = open(Path::new(file))?;
    let cancel = CancelToken::new();
    let dump = crate::sqldump::scan(&buf, &cancel, None, |_| {})?.unwrap_or_default();
    let settings = !a.flag(&["--no-settings"]);
    match (action, names) {
        ("tables", None) => {
            with_output(a.opt(&["-o", "--output"]), out, |w| {
                Ok(crate::sqldump::tables_csv(&dump, &mut &mut *w)?)
            })?;
            Ok(if dump.tables.is_empty() { 1 } else { 0 })
        }
        ("extract", Some(names)) => {
            let mut which = Vec::new();
            for n in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                match dump.find(n) {
                    Some(i) => which.push(i),
                    None => {
                        return fail(format!(
                            "no table {n} in {file} (verilume-cli sqldump {file} tables lists them)"
                        ))
                    }
                }
            }
            with_output(a.opt(&["-o", "--output"]), out, |w| {
                crate::sqldump::write_tables(
                    &buf,
                    &dump,
                    &which,
                    if settings {
                        crate::sqldump::Extract::WHOLE
                    } else {
                        crate::sqldump::Extract::BARE
                    },
                    &mut &mut *w,
                    &cancel,
                    None,
                )?;
                Ok(())
            })?;
            Ok(0)
        }
        ("rows", Some(name)) => {
            let Some(t) = dump.find(name) else {
                return fail(format!(
                    "no table {name} in {file} (verilume-cli sqldump {file} tables lists them)"
                ));
            };
            use crate::sqldump::rows::{self, RowFormat};
            let format = match a.opt(&["--format"]).unwrap_or("csv") {
                "csv" => RowFormat::Csv,
                "jsonl" | "json" => RowFormat::Jsonl,
                f => return fail(format!("--format {f}: give csv or jsonl")),
            };
            let limit = match a.opt(&["--limit"]) {
                Some(v) => Some(
                    v.parse::<u64>()
                        .map_err(|_| Fail(format!("--limit {v}: not a number")))?,
                ),
                None => None,
            };
            let mut n = 0;
            with_output(a.opt(&["-o", "--output"]), out, |w| {
                n = rows::write_rows(&buf, &dump, t, format, limit, &mut &mut *w, &cancel, None)?
                    .unwrap_or(0);
                Ok(())
            })?;
            Ok(if n == 0 { 1 } else { 0 })
        }
        ("split", None) => {
            let path = Path::new(file);
            let dir = a
                .opt(&["--out-dir"])
                .map(PathBuf::from)
                .or_else(|| path.parent().map(Path::to_path_buf))
                .unwrap_or_default();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let stem = name
                .trim_end_matches(".gz")
                .trim_end_matches(".zst")
                .trim_end_matches(".xz")
                .trim_end_matches(".bz2")
                .trim_end_matches(".sql")
                .to_string();
            std::fs::create_dir_all(&dir)?;
            let files = crate::sqldump::split(&buf, &dump, &dir, &stem, settings, &cancel, None)?
                .unwrap_or_default();
            for (p, n) in &files {
                writeln!(out, "{}\t{}", p.display(), human_bytes(*n))?;
            }
            Ok(if files.is_empty() { 1 } else { 0 })
        }
        _ => fail("needs tables, extract TABLE[,TABLE...], rows TABLE or split"),
    }
}

/// A SQLite database file read as it is stored, which is what [`crate::sqlite`] does.
fn cmd_sqlite(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &[], &["-o", "--output", "--format", "--limit"])?;
    let (file, action, name) = match &a.rest[..] {
        [f] => (f, "info", None),
        [f, act] => (f, act.as_str(), None),
        [f, act, n] => (f, act.as_str(), Some(n.as_str())),
        _ => return fail("needs FILE [info | tables | rows TABLE]"),
    };
    let path = Path::new(file);
    let db = crate::sqlite::Db::open(path)?;
    let cancel = CancelToken::new();
    let shown = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or(file.clone());
    match (action, name) {
        ("info", None) => {
            write!(out, "{}", db.info().text(&shown))?;
            for o in db.objects()? {
                writeln!(out, "{:<8} {}  {}", o.kind, o.name, o.list_note())?;
            }
            Ok(0)
        }
        ("tables", None) => {
            use crate::sqldump::rows::csv_field;
            let objects = db.objects()?;
            with_output(a.opt(&["-o", "--output"]), out, |w| {
                let mut w = std::io::BufWriter::new(&mut *w);
                let mut row = |f: &[&str]| -> Res<()> {
                    for (i, s) in f.iter().enumerate() {
                        if i > 0 {
                            w.write_all(b",")?;
                        }
                        csv_field(&mut w, s)?;
                    }
                    w.write_all(b"\n")?;
                    Ok(())
                };
                row(&["type", "name", "parent", "root", "columns", "rowid", "sql"])?;
                for o in &objects {
                    row(&[
                        &o.kind,
                        &o.name,
                        &o.parent,
                        &o.root.to_string(),
                        &o.columns
                            .iter()
                            .map(|c| c.name.as_str())
                            .collect::<Vec<_>>()
                            .join(";"),
                        if o.rowid { "yes" } else { "no" },
                        &o.sql,
                    ])?;
                }
                w.flush()?;
                Ok(())
            })?;
            Ok(if objects.is_empty() { 1 } else { 0 })
        }
        ("rows", Some(name)) => {
            let Some(o) = db.find(name)? else {
                return fail(format!(
                    "no table {name} in {file} (verilume-cli sqlite {file} tables lists them)"
                ));
            };
            if !o.browsable() {
                return fail(format!(
                    "{} {name} has no rows to read: {}",
                    o.kind,
                    if o.root == 0 {
                        "it stores nothing"
                    } else if !o.rowid {
                        "a WITHOUT ROWID table keys its rows in an index b-tree"
                    } else {
                        "an index holds keys, not rows"
                    }
                ));
            }
            let format = match a.opt(&["--format"]).unwrap_or("csv") {
                "csv" => crate::sqlite::Format::Csv,
                "jsonl" | "json" => crate::sqlite::Format::Jsonl,
                f => return fail(format!("--format {f}: give csv or jsonl")),
            };
            let limit = match a.opt(&["--limit"]) {
                Some(v) => Some(
                    v.parse::<u64>()
                        .map_err(|_| Fail(format!("--limit {v}: not a number")))?,
                ),
                None => None,
            };
            let mut n = 0;
            with_output(a.opt(&["-o", "--output"]), out, |w| {
                n = crate::sqlite::write(
                    &db,
                    o.root,
                    &o.columns,
                    format,
                    limit,
                    &mut &mut *w,
                    &cancel,
                    None,
                )?
                .unwrap_or(0);
                Ok(())
            })?;
            Ok(if n == 0 { 1 } else { 0 })
        }
        _ => fail("needs info, tables or rows TABLE"),
    }
}

fn cmd_values(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &[], &["-o", "--output"])?;
    let [key, file] = &a.rest[..] else {
        return fail("needs FIELD and FILE");
    };
    let (buf, _) = open(Path::new(file))?;
    // JSON Lines when the first non-empty line is an object, otherwise logfmt.
    let mut r = LineReader::new(&buf);
    let mut syntax = crate::fields::Syntax::Logfmt;
    while let Some((_, l)) = r.next()? {
        match l.trim_ascii().first() {
            None => continue,
            Some(b'{') => syntax = crate::fields::Syntax::Json,
            Some(_) => {}
        }
        break;
    }
    let c = crate::fields::value_counts(&buf, key, syntax, &CancelToken::new(), None)?
        .unwrap_or_default();
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        Ok(crate::fields::counts_to_csv(&c, key, &mut &mut *w)?)
    })?;
    Ok(if c.lines > 0 { 0 } else { 1 })
}

/// The dialect of a table file (by its name and content).
/// The table in `file`: its delimiter, the lines before it and whether it has a header, with
/// `--skip N`, `--quote '` and `--header` / `--no-header` overriding what was detected.
fn table_of(buf: &TextBuf, file: &str, a: &Args) -> Res<csv::TableGuess> {
    let bom = buf.codec.bom_len as u64;
    let sample = buf
        .read(bom..buf.len().min(bom + 64 * 1024))
        .ok_or_else(|| Fail("could not read the file".into()))?;
    let preferred = if file.to_ascii_lowercase().ends_with(".tsv") {
        b'\t'
    } else {
        b','
    };
    let mut g = csv::detect_table(
        &buf.codec,
        &sample,
        bom + sample.len() as u64 == buf.len(),
        preferred,
        bom,
    );
    if let Some(n) = a.opt(&["--skip"]) {
        let n: usize = n
            .parse()
            .map_err(|_| Fail(format!("not a line count: {n}")))?;
        let mut at = bom;
        for _ in 0..n {
            at = crate::filter::line_end_at(buf, at).unwrap_or(buf.len());
        }
        g.skip = n;
        g.dialect.start = if n == 0 { 0 } else { at };
    }
    match a.opt(&["--quote"]) {
        Some(q) if q.len() == 1 => g.dialect.quote = q.as_bytes()[0],
        Some(q) => return fail(format!("the quote is one character, not {q}")),
        None => {}
    }
    if a.flag(&["--no-header"]) {
        g.header = false;
    } else if a.flag(&["--header"]) {
        g.header = true;
    }
    Ok(g)
}

/// A column given as a header name or a 1-based number.
fn column_index(buf: &TextBuf, g: &csv::TableGuess, col: &str) -> Res<usize> {
    if let Ok(n) = col.parse::<usize>() {
        return if n > 0 {
            Ok(n - 1)
        } else {
            fail("columns count from 1")
        };
    }
    let mut names = Vec::new();
    csv::for_each_record(buf, g.dialect, &CancelToken::new(), None, |r| {
        names = r
            .fields
            .iter()
            .filter_map(|f| {
                buf.read(f.clone())
                    .map(|b| csv::field_value(&buf.codec, g.dialect, &b))
            })
            .collect();
        false
    });
    names
        .iter()
        .position(|n| n.trim() == col.trim())
        .ok_or_else(|| Fail(format!("no column named {col}")))
}

fn cmd_join(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--inner", "--no-header", "--header"],
        &[
            "--on",
            "--left-on",
            "--right-on",
            "-o",
            "--output",
            "--skip",
            "--quote",
        ],
    )?;
    let [lf, rf] = &a.rest[..] else {
        return fail("needs LEFT and RIGHT");
    };
    let (left, _) = open(Path::new(lf))?;
    let (right, _) = open(Path::new(rf))?;
    let (lg, rg) = (table_of(&left, lf, &a)?, table_of(&right, rf, &a)?);
    let (lc, rc) = match (
        a.opt(&["--on"]),
        a.opt(&["--left-on"]),
        a.opt(&["--right-on"]),
    ) {
        (Some(c), None, None) => (c, c),
        (None, Some(l), Some(r)) => (l, r),
        _ => return fail("give --on COL, or --left-on COL and --right-on COL"),
    };
    let spec = crate::csv_join::JoinSpec {
        left_key: column_index(&left, &lg, lc)?,
        right_key: column_index(&right, &rg, rc)?,
        inner: a.flag(&["--inner"]),
        header: lg.header && rg.header,
    };
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        crate::csv_join::join_to(
            (&left, lg.dialect),
            (&right, rg.dialect),
            spec,
            &mut &mut *w,
            &CancelToken::new(),
            None,
        )?;
        Ok(())
    })?;
    Ok(0)
}

/// One condition of `csv … where`: `col=v` (or `col eq v`, `col empty` in words).
fn parse_conds(tokens: &[String], col: &dyn Fn(&str) -> Res<usize>) -> Res<Vec<csv::Cond>> {
    use csv::CondOp;
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];
        let sym = [
            ("!=", CondOp::NotEquals),
            ("!~", CondOp::NotContains),
            ("=", CondOp::Equals),
            ("~", CondOp::Contains),
            (">", CondOp::Greater),
            ("<", CondOp::Less),
        ];
        if let Some((at, len, op)) = sym
            .iter()
            .filter_map(|(s, op)| t.find(s).map(|at| (at, s.len(), *op)))
            .min_by_key(|x| x.0)
        {
            out.push(csv::Cond {
                col: col(&t[..at])?,
                op,
                value: t[at + len..].to_string(),
            });
            i += 1;
            continue;
        }
        let word = tokens
            .get(i + 1)
            .map(|w| w.to_ascii_lowercase())
            .unwrap_or_default();
        let (op, takes) = match word.as_str() {
            "eq" => (CondOp::Equals, true),
            "ne" => (CondOp::NotEquals, true),
            "has" => (CondOp::Contains, true),
            "gt" => (CondOp::Greater, true),
            "lt" => (CondOp::Less, true),
            "empty" => (CondOp::Empty, false),
            "nonempty" => (CondOp::NotEmpty, false),
            _ => {
                return fail(format!(
                    "not a condition: {t} (col=v, col>n, col~v, or col eq v)"
                ))
            }
        };
        let value = if takes {
            tokens
                .get(i + 2)
                .cloned()
                .ok_or_else(|| Fail(format!("{t} {word} needs a value")))?
        } else {
            String::new()
        };
        out.push(csv::Cond {
            col: col(t)?,
            op,
            value,
        });
        i += if takes { 3 } else { 2 };
    }
    if out.is_empty() {
        return fail("where needs a condition");
    }
    Ok(out)
}

fn cmd_csv(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &[
            "--no-header",
            "--header",
            "--desc",
            "-i",
            "--ignore-case",
            "-w",
            "--word",
            "-E",
            "--regex",
        ],
        &[
            "-o",
            "--output",
            "--skip",
            "--quote",
            "--delimiter",
            "--by",
            "--sum",
        ],
    )?;
    let (file, op, rest) = match &a.rest[..] {
        [file, op, rest @ ..] => (file, op.as_str(), rest),
        _ => {
            return fail(
                "needs FILE and an operation (cut, drop, sort, where, stats, group, replace)",
            )
        }
    };
    let (buf, _) = open(Path::new(file))?;
    let mut g = table_of(&buf, file, &a)?;
    if let Some(d) = a.opt(&["--delimiter"]) {
        g.dialect.delim = match d {
            "tab" | "\\t" | "\t" => b'\t',
            d if d.len() == 1 => d.as_bytes()[0],
            d => return fail(format!("the delimiter is one character or tab, not {d}")),
        };
    }
    let d = g.dialect;
    let col = |t: &str| -> Res<usize> {
        column_index(&buf, &g, t).map_err(|Fail(e)| {
            let mut names = Vec::new();
            csv::for_each_record(&buf, d, &CancelToken::new(), None, |r| {
                names = r
                    .fields
                    .iter()
                    .filter_map(|f| {
                        buf.read(f.clone())
                            .map(|b| csv::field_value(&buf.codec, d, &b))
                    })
                    .collect();
                false
            });
            Fail(format!("{e}; the columns are {}", names.join(", ")))
        })
    };
    let cols = |list: &str| {
        list.split(',')
            .map(|c| col(c.trim()))
            .collect::<Res<Vec<usize>>>()
    };
    let to = a.opt(&["-o", "--output"]);
    let cancel = CancelToken::new();
    let one = |what: &str| {
        rest.first()
            .cloned()
            .ok_or_else(|| Fail(format!("{op} needs {what}")))
    };
    match op {
        "cut" | "drop" => {
            let mut c = cols(&one("COLUMNS")?)?;
            with_output(to, out, |w| {
                if op == "cut" {
                    csv::rewrite_to(
                        &buf,
                        d,
                        &csv::Rewrite::Select(c.clone()),
                        &mut &mut *w,
                        &cancel,
                        None,
                    )?;
                } else {
                    c.sort_unstable();
                    c.dedup();
                    csv::delete_columns_to(&buf, d, &c, &mut &mut *w, &cancel, None)?;
                }
                Ok(())
            })?;
            Ok(0)
        }
        "sort" => {
            let by = match a.opt(&["--by"]) {
                Some(b) => b.to_string(),
                None => one("--by COLUMN")?,
            };
            if buf.len() > csv::SORT_MAX {
                return fail(format!(
                    "sorting works on files up to {}; this one is {}",
                    human_bytes(csv::SORT_MAX),
                    human_bytes(buf.len())
                ));
            }
            let rw = csv::Rewrite::Sort {
                col: col(&by)?,
                desc: a.flag(&["--desc"]),
                header: g.header,
            };
            with_output(to, out, |w| {
                csv::rewrite_to(&buf, d, &rw, &mut &mut *w, &cancel, None)?;
                Ok(())
            })?;
            Ok(0)
        }
        "where" => {
            let conds = parse_conds(rest, &col)?;
            let mut kept = 0;
            with_output(to, out, |w| {
                kept = csv::filter_rows_to(&buf, d, &conds, g.header, &mut &mut *w, &cancel, None)?
                    .map(|x| x.0)
                    .unwrap_or(0);
                Ok(())
            })?;
            Ok(if kept > 0 { 0 } else { 1 })
        }
        "stats" => {
            let c = col(&one("a COLUMN")?)?;
            let st = csv::column_stats(&buf, d, c, g.header, &cancel, None)
                .map_err(|_| Fail("could not read the file".into()))?;
            // A quote the file never closes turns every line after it into one field, so the row
            // count of the column is short by however many lines it hid. The number alone reads as
            // a fact about the data, which is why the reason for it is said next to it.
            if st.unclosed {
                writeln!(
                    err,
                    "verilume csv stats: a quoted field runs to the end of the file, so the rows \
                     after its quote stand as one field and the counts are of fewer rows than the \
                     file has. Run verilume csv validate for the row the quote opens on."
                )?;
            }
            if json() {
                let top: Vec<serde_json::Value> = st
                    .top
                    .iter()
                    .map(|(v, n)| serde_json::json!({"value": v, "count": n}))
                    .collect();
                writeln!(
                    out,
                    "{}",
                    serde_json::json!({
                        "column": st.name,
                        "rows": st.rows,
                        "empty": st.empty,
                        "numbers": st.numeric,
                        "sum": st.sum,
                        "min": st.min,
                        "max": st.max,
                        "mean": st.mean(),
                        "distinct": st.distinct,
                        "unclosed_quote": st.unclosed,
                        "top": top
                    })
                )?;
                return Ok(0);
            }
            writeln!(out, "column: {}", st.name)?;
            writeln!(out, "rows: {}", st.rows)?;
            writeln!(out, "empty: {}", st.empty)?;
            if st.numeric > 0 {
                writeln!(out, "numbers: {}", st.numeric)?;
                writeln!(out, "sum: {}", st.sum)?;
                if let (Some(lo), Some(hi)) = (st.min, st.max) {
                    writeln!(out, "min: {lo}\nmax: {hi}")?;
                }
                if let Some(m) = st.mean() {
                    writeln!(out, "mean: {m}")?;
                }
            }
            writeln!(
                out,
                "distinct: {}{}",
                st.distinct,
                if st.distinct_capped { "+" } else { "" }
            )?;
            for (v, n) in st.top.iter().take(10) {
                writeln!(out, "  {n}\t{v}")?;
            }
            Ok(0)
        }
        "group" => {
            let key = col(&one("a COLUMN")?)?;
            let sum = a.opt(&["--sum"]).map(col).transpose()?;
            let gr = csv::group_by(&buf, d, key, sum, g.header, &cancel, None)
                .map_err(|_| Fail("could not read the file".into()))?;
            with_output(to, out, |w| {
                csv::groups_to_csv(&gr, &mut &mut *w)?;
                Ok(())
            })?;
            // A column with more values than the count holds loses the rest of them from the CSV,
            // and a file that reads as a whole grouping is the one mistake worth naming out loud.
            if gr.capped {
                writeln!(
                    err,
                    "verilume csv group: only the first {} values are counted, so the rest of the \
                     column's values are missing from the output",
                    csv::GROUPS_MAX
                )?;
            }
            if gr.unclosed {
                writeln!(
                    err,
                    "verilume csv group: a quoted field runs to the end of the file, so the rows \
                     after its quote stand as one value and the counts are of fewer rows than the \
                     file has. Run verilume csv validate for the row the quote opens on."
                )?;
            }
            Ok(0)
        }
        "replace" => {
            let [name, pattern, with] = rest else {
                return fail("replace needs COL, PATTERN and REPLACEMENT");
            };
            let rw = csv::Rewrite::ReplaceColumn {
                col: col(name)?,
                query: query(&a, pattern),
                with: with.to_string(),
                header: g.header,
            };
            let mut cells = 0;
            with_output(to, out, |w| {
                cells = csv::rewrite_to(&buf, d, &rw, &mut &mut *w, &cancel, None)?
                    .map(|s| s.count)
                    .unwrap_or(0);
                Ok(())
            })?;
            // The table is what stdout holds, so the count that decides the exit code is said where
            // a script reading the pipe cannot trip over it.
            if cells == 0 {
                let _ = writeln!(
                    err,
                    "verilume csv replace: no value of {name} matched {pattern}"
                );
            }
            Ok(if cells > 0 { 0 } else { 1 })
        }
        _ => fail(format!(
            "unknown csv operation {op} (cut, drop, sort, where, stats, group, replace)"
        )),
    }
}

/// The settings file `--settings FILE` names, or the app's.
fn settings_path(a: &Args) -> Res<PathBuf> {
    match a.opt(&["--settings"]) {
        Some(p) => Ok(PathBuf::from(p)),
        None => crate::settings_file::state_file()
            .ok_or_else(|| Fail("no settings file (give --settings FILE)".into())),
    }
}

/// `ask FILE QUESTION…`: the AI assistant from the command line (see [`crate::ai::agent::drive`]).
fn cmd_ask(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    use crate::ai::agent::{drive, Config, Next, Session};
    use crate::ai::config::{resolve_key, AiConfig};
    use crate::ai::privacy::Redact;
    use crate::ai::profile::Profile;
    use crate::ai::tools;
    let a = Args::parse(
        args,
        &["--json", "--plan"],
        &[
            "--provider",
            "--model",
            "--url",
            "--workspace",
            "--steps",
            "--settings",
        ],
    )?;
    let Some((file, words)) = a.rest.split_first() else {
        return fail("ask needs a FILE and a question");
    };
    let question = words.join(" ");
    if question.trim().is_empty() {
        return fail("ask needs a question after the FILE");
    }
    // The app's AI settings, when there are any.
    let lines: Vec<String> = match settings_path(&a).ok().map(std::fs::read) {
        Some(Ok(b)) => String::from_utf8_lossy(&b)
            .lines()
            .filter(|l| l.starts_with("ai_"))
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    };
    let mut cfg = AiConfig::from_lines(&lines);
    if let Some(id) = a.opt(&["--provider"]) {
        if crate::ai::preset(id).is_none() {
            let ids: Vec<&str> = crate::ai::PRESETS.iter().map(|p| p.id).collect();
            return fail(format!(
                "unknown provider {id}; the providers are: {}",
                ids.join(", ")
            ));
        }
        cfg.provider = id.to_string();
    }
    let Some(mut p) = cfg.provider() else {
        return fail("no AI provider is set up: choose one in the app (AI -> AI settings) or give --provider");
    };
    if let Some(m) = a.opt(&["--model"]) {
        p.model = m.to_string();
    }
    if let Some(u) = a.opt(&["--url"]) {
        p.url = u.to_string();
    }
    if let Some(w) = a.opt(&["--workspace"]) {
        p.workspace = w.to_string();
    }
    let preset = crate::ai::preset(&p.id).ok_or_else(|| Fail("unknown provider".into()))?;
    let store = crate::ai::keys::KeyStore::for_this_copy();
    p.key = resolve_key(&store, preset).0;
    p.check().map_err(|e| Fail(e.user_text()))?;
    let steps = match a.opt(&["--steps"]) {
        Some(n) => n
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=8).contains(n))
            .ok_or_else(|| Fail(format!("--steps takes 1 to 8, not {n}")))?,
        None => cfg.steps as usize,
    };
    let (buf, _) = open(Path::new(file))?;
    let local = p.is_local();
    let mut privacy = cfg.privacy.clone();
    if local {
        privacy.redact = cfg.redact_local;
    }
    let cancel = CancelToken::new();
    let name = Path::new(file)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut red = Redact::new(&privacy);
    let profile = Profile::build(&buf, &name, &cancel).to_json(&mut |s| red.text(s));
    let conf = cfg.conf(&p.id);
    let mut session = Session::new(Config {
        tools: conf.map(|c| c.tools).unwrap_or(true),
        max_steps: steps,
        explain: true,
        // The command line never changes the file.
        writes: false,
        effort: (p.protocol == crate::ai::Protocol::Anthropic).then_some(cfg.effort),
        max_tokens: 8192,
        language: "English".into(),
        limit: privacy.limit,
    });
    let json = a.flag(&["--json"]);
    let say = |err: &mut dyn Write, s: String| {
        if !json {
            let _ = writeln!(err, "{s}");
        }
    };
    say(
        err,
        format!(
            "Asking {} ({}, {}): the file's profile and the steps' short results are sent, never the file.",
            preset.name,
            p.model.trim(),
            if local { "on this computer" } else { "cloud" }
        ),
    );
    if a.flag(&["--plan"]) {
        session.ask(&question, Some(&profile));
        let reply = p
            .send(&session.request(), &cancel, &mut |_| {})
            .map_err(|e| Fail(e.user_text()))?;
        return match session.on_reply(&reply) {
            Next::Calls(steps) => {
                for st in &steps {
                    let checked = match &st.call {
                        Ok(_) => String::new(),
                        Err(e) => format!(" (invalid: {e})"),
                    };
                    if json {
                        writeln!(
                            out,
                            "{}",
                            serde_json::json!({"tool": st.name, "input": st.input, "note": st.note, "error": st.call.as_ref().err()})
                        )?;
                    } else {
                        writeln!(out, "{} {}{checked}", st.name, st.input)?;
                    }
                }
                Ok(0)
            }
            Next::Answer(t) => {
                writeln!(out, "{t}")?;
                Ok(0)
            }
            Next::Again => fail("the model did not reply with a step"),
        };
    }
    let mut red = Redact::new(&privacy);
    let mut redact = |s: &str| red.text(s);
    let mut run = |c: &tools::Call| {
        // The window previews a change and applies it on a click; this command has no such thing,
        // so a step that would write is refused instead of left waiting for a user who is not
        // there — otherwise the model reports an edit that never happened.
        if c.kind() == tools::Kind::Write {
            return Err(
                "this command never changes a file: ask about it, or make the change in \
                        Verilume's window, where a change waits for Apply"
                    .into(),
            );
        }
        tools::run(
            &mut tools::Run {
                buf: &buf,
                cancel: &cancel,
                name: &name,
                selection: None,
                bookmarks: &[],
                notes: &[],
                redact: &mut redact,
            },
            c,
        )
    };
    let (answer, done) = drive(
        &mut session,
        &p,
        &question,
        Some(&profile),
        &mut run,
        &cancel,
        &mut |_| {},
    )
    .map_err(|e| Fail(e.user_text()))?;
    if json {
        let steps: Vec<serde_json::Value> = done
            .iter()
            .map(|d| {
                serde_json::json!({
                    "tool": d.step.name,
                    "input": d.step.input,
                    "error": d.step.call.as_ref().err(),
                    "n": d.output.as_ref().and_then(|o| o.n),
                    "lines": d.output.as_ref().map(|o| o.lines.clone()).unwrap_or_default(),
                })
            })
            .collect();
        let u = session.usage;
        writeln!(
            out,
            "{}",
            serde_json::json!({"answer": answer, "steps": steps, "model": p.model.trim(),
                "tokens": {"input": u.total_input(), "output": u.output}})
        )?;
    } else {
        for d in &done {
            let what = match (&d.step.call, &d.output) {
                (Err(e), _) => format!("not run: {e}"),
                (Ok(_), Some(o)) => o
                    .summary
                    .replace("{n}", &o.n.map(|n| n.to_string()).unwrap_or_default()),
                (Ok(_), None) => "failed".into(),
            };
            say(err, format!("  {} {} -> {what}", d.step.name, d.step.input));
        }
        writeln!(out, "{}", answer.trim())?;
    }
    Ok(0)
}

/// `--saved NAME [--settings FILE]` replaced by the saved search's pattern and switches.
fn with_saved(rest: &[String]) -> Res<Vec<String>> {
    let Some(i) = rest.iter().position(|a| a == "--saved") else {
        return Ok(rest.to_vec());
    };
    let name = rest
        .get(i + 1)
        .ok_or_else(|| Fail("--saved needs a NAME".into()))?
        .clone();
    let mut others: Vec<String> = Vec::new();
    let mut settings = None;
    let mut it = rest.iter().enumerate();
    while let Some((k, x)) = it.next() {
        if k == i || k == i + 1 {
            continue;
        }
        if x == "--settings" {
            settings = it.next().map(|(_, v)| v.clone());
            continue;
        }
        others.push(x.clone());
    }
    let path = match settings {
        Some(p) => PathBuf::from(p),
        None => crate::settings_file::state_file()
            .ok_or_else(|| Fail("no settings file (give --settings FILE)".into()))?,
    };
    let all = crate::settings_file::saved_searches(&path)
        .map_err(|e| Fail(format!("{}: {e}", display_path(&path))))?;
    let s = all
        .iter()
        .find(|s| s.name == name)
        .ok_or_else(|| Fail(format!("no saved search named “{name}”")))?;
    let mut out = Vec::new();
    if s.query.regex {
        out.push("-E".into());
    }
    if !s.query.case_sensitive {
        out.push("-i".into());
    }
    if s.query.whole_word {
        out.push("-w".into());
    }
    if s.invert {
        out.push("-v".into());
    }
    out.push("-e".into());
    out.push(s.query.pattern.clone());
    out.extend(others);
    Ok(out)
}

fn cmd_saved(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &[], &["--settings"])?;
    let path = settings_path(&a)?;
    let all = crate::settings_file::saved_searches(&path)
        .map_err(|e| Fail(format!("{}: {e}", display_path(&path))))?;
    for s in &all {
        let flags = crate::settings_file::query_flags(&s.query);
        if json() {
            writeln!(
                out,
                "{}",
                serde_json::json!({"name": s.name, "pattern": s.query.pattern, "regex": s.query.regex, "case_sensitive": s.query.case_sensitive, "whole_word": s.query.whole_word, "invert": s.invert})
            )?;
        } else {
            writeln!(
                out,
                "{}\t{}{}{}",
                s.name,
                s.query.pattern,
                if flags.is_empty() {
                    String::new()
                } else {
                    format!("  ({flags})")
                },
                if s.invert { "  (lines without)" } else { "" }
            )?;
        }
    }
    Ok(if all.is_empty() { 1 } else { 0 })
}

/// The refusal a file's own read-only mark brings, which `--force` answers. Nothing else would ask
/// it: an atomic write renames a new file over the target, which needs the folder's permission
/// only, so the mark would survive with different bytes under it.
fn read_only_guard(path: &Path, force: bool) -> Option<String> {
    (!force && crate::save::read_only(path)).then(|| {
        format!(
            "{} is marked read-only: --in-place would replace what the mark protects; clear the mark, or use --force",
            display_path(path)
        )
    })
}

/// How the file is no longer the one `was` was taken of, unless `--force` answered the question in
/// advance. A script has no one to ask, so a refusal is the only safe default, and it says in the
/// message how to get past it.
fn in_place_stale(was: Option<&Witness>, path: &Path, force: bool) -> Option<Stale> {
    if force {
        return None;
    }
    was?.stale(path)
}

/// Why writing over `path` now would throw away work this command never saw, in the words of the
/// error. The output was built from the bytes read at the start, so anything written since is
/// simply gone — which a script has to be told, because it is not here to be asked.
fn in_place_words(stale: Stale, path: &Path) -> String {
    let file = display_path(path);
    match stale {
        Stale::Replaced => format!(
            "{file} is not the file this command read: something replaced it since. --in-place would put this output where that file is; write it with -o OUT, or use --force"
        ),
        Stale::Appended { by } => format!(
            "{file} grew by {} while this command worked, as a log being written does. --in-place would drop what was appended; read it again, or use --force",
            human_bytes(by)
        ),
        Stale::Truncated { by } => format!(
            "{file} lost {} while this command worked (something cut it). --in-place would write the whole old text back over that; use --force",
            human_bytes(by)
        ),
        Stale::Rewritten => format!(
            "{file} changed while this command worked (another program wrote to it). --in-place would replace it with output built from the older bytes; use --force"
        ),
    }
}

/// `replace --pairs LIST`: the lines of a file are the searches and their replacements at once,
/// which is the shape of a bulk correction — the name a transcript misheard, the term a project
/// renamed — where one invocation has to fix a file and 40 of them would rewrite it 40 times over.
/// The search is the alternation of the list's lines, each in a group of its own, so that a line's
/// replacement can name its own groups; `-E` makes a line a pattern, `-w` matches only whole ones.
///
/// The list is bound to a search of its pattern as UTF-8: where the groups of an alternation land
/// is the pattern's doing rather than the text's, so one binding serves a file of any encoding.
fn search_and_template(
    a: &Args,
    list: Option<&str>,
    pattern: &str,
    replacement: &str,
) -> Res<(Query, crate::replace::Template)> {
    let Some(f) = list else {
        let q = query(a, pattern);
        // A plain-text run writes the replacement as it was typed, so the only thing it can take
        // from the match is the case the match stood in, which is what --keep-case asks for.
        let keep = a.flag(&["-k", "--keep-case"]);
        let tpl = if q.regex {
            crate::replace::Template::new(replacement, true)
        } else {
            crate::replace::Template::verbatim(replacement)
        }
        .keeping_case(keep);
        return Ok((q, tpl));
    };
    let here = Path::new(f);
    let (lb, _) = open(here)?;
    let Some(bytes) = lb.read(0..lb.len()) else {
        return fail(format!("could not read the list {}", display_path(here)));
    };
    let pairs = crate::replace::pair_list(&lb.codec.decode_lossy(&bytes)).map_err(Fail)?;
    let pending = crate::replace::Template::pairs(
        &pairs,
        a.flag(&["-E", "--regex"]),
        a.flag(&["-w", "--word"]),
    )
    .map_err(Fail)?
    .keeping_case(a.flag(&["-k", "--keep-case"]));
    let q = Query {
        pattern: pending.pattern().to_string(),
        regex: true,
        case_sensitive: !a.flag(&["-i", "--ignore-case"]),
        whole_word: false,
        dot_all: false,
    };
    let m = Matcher::new(&q, crate::encoding::Codec::utf8()).map_err(Fail)?;
    let tpl = pending.bind(&m).map_err(Fail)?;
    Ok((q, tpl))
}

fn cmd_replace(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &[
            "-i",
            "--ignore-case",
            "-w",
            "--word",
            "-E",
            "--regex",
            "-k",
            "--keep-case",
            "--in-place",
            "--bak",
            "--force",
        ],
        &[
            "-o",
            "--output",
            "-r",
            "--recursive",
            "--names",
            "--except",
            "--pairs",
        ],
    )?;
    if let Some(dir) = a.opt(&["-r", "--recursive"]) {
        return replace_under(&a, dir, out, err);
    }
    // A list stands for the pattern and the replacement, so only the file is named on the command
    // line, and a run asked for both is refused rather than half read.
    let (pattern, replacement, file) = match (a.opt(&["--pairs"]), &a.rest[..]) {
        (Some(_), [file]) => ("", "", file.as_str()),
        (Some(_), _) => {
            return fail("a --pairs LIST is both the pattern and the replacement: give it one FILE")
        }
        (None, [pattern, replacement, file]) => {
            (pattern.as_str(), replacement.as_str(), file.as_str())
        }
        (None, _) => return fail("needs PATTERN, REPLACEMENT and FILE"),
    };
    let path = Path::new(file);
    if a.flag(&["--in-place"]) && crate::decompress::detect(path).is_some() {
        return fail("--in-place does not work on a compressed file; give -o OUT");
    }
    if json() && !a.flag(&["--in-place"]) && a.opt(&["-o", "--output"]).is_none() {
        return fail(
            "--json needs -o OUT or --in-place: the replaced text would mix with the record",
        );
    }
    let (buf, _) = open(path)?;
    // What the file was before anything was built from it, so that a write later on can be checked
    // against it: --in-place replaces bytes this command never saw if a program wrote the file
    // while it ran.
    let was = Witness::at(path);
    let (q, tpl) = search_and_template(&a, a.opt(&["--pairs"]), pattern, replacement)?;
    let m = Matcher::new(&q, buf.codec).map_err(Fail)?;
    let cancel = CancelToken::new();
    let count = if a.flag(&["--in-place"]) {
        if let Some(m) = read_only_guard(path, a.flag(&["--force"])) {
            return fail(m);
        }
        let t = crate::save::Transform::Replace {
            matcher: &m,
            template: &tpl,
            range: 0..buf.len(),
        };
        let (temp, stats) =
            match crate::save::write_temp(&buf, path, t, &cancel, &Progress::default()) {
                Ok(x) => x,
                Err(crate::save::SaveError::Io(e)) => return fail(e),
                Err(crate::save::SaveError::Cancelled) => return fail("cancelled"),
            };
        // The file is still mapped until the buffer goes.
        drop(buf);
        let stale = in_place_stale(was.as_ref(), path, a.flag(&["--force"]));
        if stats.count == 0 {
            let _ = std::fs::remove_file(&temp);
        } else if let Some(stale) = stale {
            let _ = std::fs::remove_file(&temp);
            return fail(in_place_words(stale, path));
        } else {
            crate::save::finalize(&temp, path, a.flag(&["--bak"])).map_err(Fail)?;
        }
        stats.count
    } else {
        let mut n = 0;
        with_output(a.opt(&["-o", "--output"]), out, |w| {
            n = crate::replace::replace_all_to(
                &buf,
                &m,
                &tpl,
                0..buf.len(),
                &mut &mut *w,
                &cancel,
                None,
            )?
            .map(|s| s.count)
            .unwrap_or(0);
            Ok(())
        })?;
        n
    };
    if json() {
        writeln!(
            out,
            "{}",
            serde_json::json!({"file": file, "replaced": count})
        )?;
    } else if a.flag(&["--in-place"]) {
        writeln!(out, "{count} replaced")?;
    }
    Ok(if count > 0 { 0 } else { 1 })
}

/// `replace PATTERN REPLACEMENT -r DIR`: the swap one file gets, done in every file of a folder
/// whose name fits `--names`. Which files, what each one cost and what a refusal means for the exit
/// code are the command line's; the writing itself is [`crate::replace_files`]'s, shared with the
/// window, so a file is refused for the same reason in both.
fn replace_under(a: &Args, dir: &str, out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let list = a.opt(&["--pairs"]);
    let (pattern, replacement) = match (list, &a.rest[..]) {
        (Some(_), []) => ("", ""),
        (Some(_), _) => {
            return fail("a --pairs LIST is both the pattern and the replacement of a sweep")
        }
        (None, [pattern, replacement]) => (pattern.as_str(), replacement.as_str()),
        (None, _) => return fail("needs PATTERN and REPLACEMENT, and the folder with -r DIR"),
    };
    if !a.flag(&["--in-place"]) {
        return fail(
            "-r replaces inside the files it finds: add --in-place, or use grep -r to look first",
        );
    }
    if a.opt(&["-o", "--output"]).is_some() {
        return fail("-r with -o OUT has no meaning: each file of the folder keeps its own place");
    }
    let files = file_list(
        &[],
        Some(dir),
        a.opt(&["--names"]),
        a.opt(&["--except"]),
        err,
    )?;
    if files.is_empty() {
        return fail(format!("{dir} holds no file to replace in"));
    }
    let (q, tpl) = search_and_template(a, list, pattern, replacement)?;
    let cancel = CancelToken::new();
    let run = crate::replace_files::replace_paths(
        &files,
        &q,
        &tpl,
        a.flag(&["--bak"]),
        a.flag(&["--force"]),
        &cancel,
        None,
    );
    for c in &run.changes {
        if json() {
            writeln!(
                out,
                "{}",
                serde_json::json!({"file": c.path, "replaced": c.hits})
            )?;
        } else {
            writeln!(out, "{} replaced in {}", c.hits, display_path(&c.path))?;
        }
    }
    // The search itself not compiling is the command's mistake rather than the folder's, so it is
    // said once instead of once per file.
    let bad = run
        .passed
        .iter()
        .find(|(_, why)| matches!(why, crate::replace_files::Pass::Pattern(_)))
        .map(|(_, why)| pass_words(why, Path::new("")));
    for (path, why) in &run.passed {
        if matches!(why, crate::replace_files::Pass::Pattern(_)) {
            continue;
        }
        if json() {
            writeln!(
                out,
                "{}",
                serde_json::json!({"file": path, "passed": pass_kind(why)})
            )?;
        } else {
            writeln!(out, "{}", pass_words(why, path))?;
        }
    }
    if let Some(e) = bad {
        return fail(e);
    }
    if run.cancelled {
        return fail(format!(
            "stopped after {} {} replaced",
            run.changes.len(),
            if run.changes.len() == 1 {
                "file"
            } else {
                "files"
            }
        ));
    }
    Ok(if run.replacements > 0 { 0 } else { 1 })
}

/// `rename [FILES...] [-r DIR] RULE`: the window's Multi-Rename rule over a batch of names, answering
/// the way the window does — the plan first, and nothing written until `--apply` is said. A rename is
/// the one operation here whose mistake does not sit in a file the run can be pointed back to, so a run
/// that only says what each name *would* become is the useful default rather than a step someone forgot
/// to finish.
fn cmd_rename(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    use crate::rename::{Case, Count, Spec, Why};
    let a = Args::parse(
        args,
        &["-E", "--regex", "--whole", "--apply", "-q", "--csv"],
        &[
            "-o",
            "--output",
            "-r",
            "--recursive",
            "--names",
            "--except",
            "--take-out",
            "--put-in",
            "--prefix",
            "--suffix",
            "--case",
            "--number",
        ],
    )?;
    let (take, put) = (a.opt(&["--take-out"]), a.opt(&["--put-in"]));
    if take.is_some() != put.is_some() {
        return fail("--take-out and --put-in go together: either of them alone renames nothing");
    }
    let case = match a.opt(&["--case"]) {
        None => Case::Keep,
        Some("keep") => Case::Keep,
        Some("lower") => Case::Lower,
        Some("upper") => Case::Upper,
        Some("title") => Case::Title,
        Some(w) => return fail(format!("--case is keep, lower, upper or title, not {w}")),
    };
    let count = match a.opt(&["--number"]) {
        None => None,
        Some(w) => {
            // An empty field is the window's empty box, which means the default rather than the next
            // field shifted down: `--number 1,,3` is a start of 1 counted by 1 written to three digits.
            let parts: Vec<&str> = w.split(',').map(str::trim).collect();
            if parts.len() > 3 {
                return fail("--number is START[,STEP[,WIDTH]]");
            }
            let field = |i: usize, dflt: i64| -> Res<i64> {
                match parts.get(i).filter(|s| !s.is_empty()) {
                    None => Ok(dflt),
                    Some(s) => s
                        .parse()
                        .map_err(|_| Fail(format!("--number wants a number, not {s}"))),
                }
            };
            let width = match parts.get(2).filter(|s| !s.is_empty()) {
                None => 0,
                Some(s) => s
                    .parse::<u8>()
                    .map_err(|_| Fail(format!("--number's width is a count of digits, not {s}")))?,
            };
            Some(Count {
                start: field(0, 1)?,
                step: field(1, 1)?,
                width,
            })
        }
    };
    let spec = Spec {
        find: take.unwrap_or_default().to_string(),
        with: put.unwrap_or_default().to_string(),
        regex: a.flag(&["-E", "--regex"]),
        prefix: a.opt(&["--prefix"]).unwrap_or_default().to_string(),
        suffix: a.opt(&["--suffix"]).unwrap_or_default().to_string(),
        case,
        count,
        whole: a.flag(&["--whole"]),
    };
    if spec == Spec::default() {
        return fail(
            "needs a rule: --take-out and --put-in, --prefix, --suffix, --case or --number",
        );
    }
    let files = file_list(
        &a.rest,
        a.opt(&["-r", "--recursive"]),
        a.opt(&["--names"]),
        a.opt(&["--except"]),
        err,
    )?;
    if files.is_empty() {
        return fail("needs the names to rename, or the folder with -r DIR");
    }
    // A name that is not in the folder is a typo rather than a batch, and a plan that promises to
    // rename it is worse than the refusal.
    for p in &files {
        if std::fs::symlink_metadata(p).is_err() {
            return fail(format!("{} is not there", display_path(p)));
        }
    }
    let crate::rename::Plan { rows, at } = crate::rename::settled_on_disk(&spec, &files);
    // A pattern that cannot be read is the command's mistake rather than the folder's, and the engine
    // says it once on every row, so it is heard from here rather than from a list of refusals.
    if let Some(Why::Pattern(e)) = rows.iter().find_map(|r| r.why.as_ref()) {
        return fail(format!("the pattern cannot be read: {e}"));
    }
    let stuck = rows.iter().filter(|r| r.why.is_some()).count();
    let kept = rows.iter().filter(|r| r.why.is_none() && r.same()).count();
    let quote = |s: &str| {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let word = |w: &Why| -> &'static str {
        match w {
            Why::Empty => "empty",
            Why::Illegal => "illegal",
            Why::Pattern(_) => "pattern",
            Why::Clashes => "clash",
            Why::Exists => "exists",
            Why::Cycle => "cycle",
        }
    };
    let say = |w: &Why| -> &'static str {
        match w {
            Why::Empty => "the rule leaves no name to call the file by",
            Why::Illegal => "a folder cannot hold that as one name",
            Why::Pattern(_) => "the pattern cannot be read",
            Why::Clashes => "another name of this batch wants it too",
            Why::Exists => "the folder holds that name for something else",
            Why::Cycle => "two names want each other's place",
        }
    };
    let mut done = 0;
    if a.flag(&["--apply"]) {
        let mut applied: Vec<(PathBuf, PathBuf)> = Vec::new();
        for &i in &at {
            let r = &rows[i];
            // A folder this same run renamed carries what is in it along, so the row's own place is
            // where the earlier rename left it rather than where the plan was read.
            let from = crate::rename::follow(&r.from, &applied);
            let to = from
                .parent()
                .map(|d| d.join(&r.to))
                .unwrap_or_else(|| PathBuf::from(&r.to));
            if let Err(e) = std::fs::rename(&from, &to) {
                // What went through stays through. Taking it back would be a second chance to lose a
                // name, so the run says how far it got instead of undoing itself in the dark.
                return fail(format!(
                    "{} {} written, then the folder said no: {}: {e}",
                    applied.len(),
                    if applied.len() == 1 {
                        "name was"
                    } else {
                        "names were"
                    },
                    display_path(&from)
                ));
            }
            applied.push((from, to));
        }
        done = applied.len();
    }
    let n = if a.flag(&["--apply"]) { done } else { at.len() };
    if !a.flag(&["-q"]) {
        with_output(a.opt(&["-o", "--output"]), out, |w| {
            let w = &mut &mut *w;
            if a.flag(&["--csv"]) {
                writeln!(w, "path,new,why")?;
                for r in &rows {
                    let why = match &r.why {
                        Some(x) => word(x),
                        None if r.same() => "same",
                        None => "",
                    };
                    writeln!(
                        w,
                        "{},{},{why}",
                        quote(&r.from.to_string_lossy()),
                        quote(&r.to),
                    )?;
                }
                return Ok(());
            }
            for r in &rows {
                let from = display_path(&r.from);
                match &r.why {
                    // The name the rule wanted is part of the answer: a batch of two thousand rows is
                    // read one refusal at a time, and the rule is not on the screen beside them.
                    Some(x) if r.to.is_empty() => writeln!(w, "{from}: {}", say(x))?,
                    Some(x) => writeln!(w, "{from} → {}: {}", r.to, say(x))?,
                    None if r.same() => {}
                    None => writeln!(w, "{from} → {}", r.to)?,
                }
            }
            let listed = rows.iter().any(|r| !r.same());
            let said = if a.flag(&["--apply"]) {
                "renamed"
            } else {
                "to rename"
            };
            write!(
                w,
                "{}{n} {} {said}",
                if listed { "\n" } else { "" },
                if n == 1 { "name" } else { "names" }
            )?;
            if stuck > 0 {
                write!(
                    w,
                    ", {} the folder cannot take",
                    if stuck == 1 {
                        "1 name".to_string()
                    } else {
                        format!("{stuck} names")
                    }
                )?;
            }
            if kept > 0 {
                write!(
                    w,
                    ", {} already right",
                    if kept == 1 {
                        "1 is".to_string()
                    } else {
                        format!("{kept} are")
                    }
                )?;
            }
            writeln!(w)?;
            Ok(())
        })?;
    }
    // A list a script reads is not a plan that said no: which names the rule could not carry is the
    // part that would otherwise be missing from the answer.
    if stuck > 0 && (a.flag(&["-q"]) || a.flag(&["--csv"])) {
        let _ = writeln!(
            err,
            "verilume rename: {} of these {} names could not be moved as the rule reads them",
            stuck,
            files.len()
        );
    }
    Ok(if n > 0 { 0 } else { 1 })
}

/// `dupes DIR`: which files of a folder hold the same bytes. The walk is the duplicate finder's own,
/// shared with the window, so that a script and a person looking at one folder are told the same thing
/// about it — and what the walk could not see is said out loud rather than left in a shorter answer.
fn cmd_dupes(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--hidden", "--csv"],
        &["-o", "--output", "--min", "--names", "--top"],
    )?;
    let [dir] = &a.rest[..] else {
        return fail("needs DIR");
    };
    let opts = crate::duplicates::Opts {
        min_size: match a.opt(&["--min"]) {
            Some(t) => parse_size(t).ok_or_else(|| Fail(format!("not a size: {t}")))?,
            None => 1,
        },
        hidden: a.flag(&["--hidden"]),
        patterns: crate::find_files::patterns(a.opt(&["--names"]).unwrap_or("")),
    };
    let top = match a.opt(&["--top"]) {
        Some(t) => Some(
            t.parse::<usize>()
                .map_err(|_| Fail(format!("not a count: {t}")))?,
        ),
        None => None,
    };
    let r = crate::duplicates::find(Path::new(dir), &opts, &CancelToken::new(), None)
        .map_err(|e| Fail(format!("{dir}: {e}")))?;
    let quote = |s: &str| {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let csv = a.flag(&["--csv"]);
    // A sweep works from the whole list, so the machine's form is not cut short unless it is asked
    // to be; the text one is a report a person reads, and ten groups of it is already the story.
    let shown = if csv {
        top.unwrap_or(usize::MAX)
    } else {
        top.unwrap_or(10)
    };
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        let w = &mut &mut *w;
        if csv {
            writeln!(w, "hash,size,names,keep,path")?;
            for g in r.groups.iter().take(shown) {
                for (i, f) in g.files.iter().enumerate() {
                    writeln!(
                        w,
                        "{},{},{},{},{}",
                        g.hash,
                        g.size,
                        g.files.len(),
                        i == 0,
                        quote(&f.rel.display().to_string())
                    )?;
                }
            }
            return Ok(());
        }
        writeln!(
            w,
            "{} files, {} under {}",
            r.files,
            human_bytes(r.bytes),
            display_path(Path::new(dir))
        )?;
        writeln!(
            w,
            "{} {} in {} {}, {} reclaimable",
            r.dupes,
            if r.dupes == 1 { "copy" } else { "copies" },
            r.groups.len(),
            if r.groups.len() == 1 {
                "group"
            } else {
                "groups"
            },
            human_bytes(r.wasted)
        )?;
        writeln!(
            w,
            "looked at: {} of a repeated size, {} by their front page, {} read whole ({})",
            r.candidates,
            r.heads,
            r.hashed,
            human_bytes(r.read_bytes)
        )?;
        if r.skipped > 0 {
            writeln!(
                w,
                "left out: {} under {}",
                r.skipped,
                human_bytes(opts.min_size)
            )?;
        }
        if r.groups.is_empty() {
            return Ok(());
        }
        for g in r.groups.iter().take(shown) {
            writeln!(
                w,
                "\n{}\t{} names\t{}",
                human_bytes(g.size),
                g.files.len(),
                g.hash
            )?;
            for (i, f) in g.files.iter().enumerate() {
                // The first name is the one a sweep leaves where it is, which is the fact a person
                // cleaning up needs before they choose what goes.
                writeln!(
                    w,
                    "{} {}",
                    if i == 0 { "  keep  " } else { "        " },
                    f.rel.display()
                )?;
            }
        }
        if let Some(more) = r.groups.len().checked_sub(shown) {
            if more > 0 {
                writeln!(
                    w,
                    "\nnot every group is here ({} of {}): --top N lists more, --csv lists every \
                     one.",
                    shown,
                    r.groups.len()
                )?;
            }
        }
        Ok(())
    })?;
    // What the answer is not sure about, since a folder that walked to a limit reads as a folder
    // that was clean.
    if r.capped {
        let _ = writeln!(
            err,
            "verilume dupes: the folder holds more copies than {} groups it lists",
            r.groups.len()
        );
    }
    if r.too_deep > 0 {
        let _ = writeln!(
            err,
            "verilume dupes: {} {} deeper than the walk go{} and stay{} uncounted",
            r.too_deep,
            if r.too_deep == 1 {
                "folder is"
            } else {
                "folders are"
            },
            if r.too_deep == 1 { "es" } else { "" },
            if r.too_deep == 1 { "s" } else { "" }
        );
    }
    if !r.errors.is_empty() {
        let (what, why) = &r.errors[0];
        let _ = writeln!(
            err,
            "verilume dupes: {} {} could not be read, the first of them {} ({})",
            r.errors.len(),
            if r.errors.len() == 1 { "name" } else { "names" },
            display_path(what),
            why
        );
    }
    Ok(if r.groups.is_empty() { 1 } else { 0 })
}

fn cmd_workspace(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let Some((action, rest)) = args.split_first() else {
        return fail(
            "needs index DIR | refresh INDEX | diff A B | search INDEX PATTERN \
             | audit INDEX | stats INDEX",
        );
    };
    if action == "-h" || action == "--help" {
        return Err(Fail(HELP.into()));
    }
    match action.as_str() {
        "index" => workspace_index(rest, out, err),
        "refresh" => workspace_refresh(rest, out, err),
        "diff" => workspace_diff(rest, out, err),
        "search" => workspace_search(rest, out, err),
        "audit" => workspace_audit(rest, out, err),
        "stats" => workspace_stats(rest, out),
        other => fail(format!(
            "unknown workspace action {other} (index, refresh, diff, search, audit, stats)"
        )),
    }
}

fn workspace_index(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--hidden"],
        &["-o", "--out", "--names", "--except", "--max"],
    )?;
    let [dir] = &a.rest[..] else {
        return fail("needs DIR");
    };
    let Some(dest) = a.opt(&["-o", "--out"]) else {
        return fail("needs --out INDEX");
    };
    let max = match a.opt(&["--max"]) {
        Some(t) => match t.parse::<u64>() {
            Ok(n) if n > 0 => Some(n),
            _ => return fail(format!("not a count: {t}")),
        },
        None => Some(crate::workspace::DEFAULT_MAX_FILES),
    };
    let names = crate::find_files::patterns(a.opt(&["--names"]).unwrap_or(""));
    let except = crate::find_files::patterns(a.opt(&["--except"]).unwrap_or(""));
    let cancel = CancelToken::new();
    let opts = crate::workspace::IndexOpts {
        names: &names,
        except: &except,
        hidden: a.flag(&["--hidden"]),
        max_files: max,
        cancel: &cancel,
    };
    let summary = crate::workspace::write_index(Path::new(dir), Path::new(dest), &opts)
        .map_err(|e| Fail(format!("{dir}: {e}")))?;
    for p in summary.unused_except(&except) {
        let _ = writeln!(
            err,
            "verilume workspace: --except '{p}' took nothing away in {dir}"
        );
    }
    if summary.capped {
        let _ = writeln!(
            err,
            "verilume workspace: the index stops at {} files and is partial; raise --max to index more",
            summary.files
        );
    }
    if json() {
        writeln!(
            out,
            "{}",
            serde_json::json!({
                "index": display_path(Path::new(dest)),
                "root": display_path(&summary.root),
                "files": summary.files,
                "bytes": summary.bytes,
                "excluded": summary.left_out(),
                "excluded_by_rule": summary.excluded,
                "unreadable": summary.unreadable,
                "capped": summary.capped,
            })
        )?;
    } else {
        writeln!(
            out,
            "indexed {} files ({}) under {} -> {}",
            summary.files,
            human_bytes(summary.bytes),
            display_path(&summary.root),
            display_path(Path::new(dest))
        )?;
        if summary.left_out() > 0 {
            writeln!(out, "left out: {} names by --except", summary.left_out())?;
        }
        if summary.unreadable > 0 {
            writeln!(
                out,
                "unreadable: {} names or folders could not be read",
                summary.unreadable
            )?;
        }
    }
    Ok(0)
}

/// Updates an index from the folder it names and prints the paths that moved. The new index is
/// built beside the old one and moved over it only when it is complete.
fn workspace_refresh(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--hidden"],
        &["--root", "--names", "--except", "--max", "--limit"],
    )?;
    let [index] = &a.rest[..] else {
        return fail("needs INDEX");
    };
    let limit = row_limit(&a)?;
    let max = match a.opt(&["--max"]) {
        Some(t) => match t.parse::<u64>() {
            Ok(n) if n > 0 => Some(n),
            _ => return fail(format!("not a count: {t}")),
        },
        None => Some(crate::workspace::DEFAULT_MAX_FILES),
    };
    let names = crate::find_files::patterns(a.opt(&["--names"]).unwrap_or(""));
    let except = crate::find_files::patterns(a.opt(&["--except"]).unwrap_or(""));
    let cancel = CancelToken::new();
    let opts = crate::workspace::RefreshOpts {
        names: &names,
        except: &except,
        hidden: a.flag(&["--hidden"]),
        max_files: max,
        root: a.opt(&["--root"]).map(Path::new),
        limit,
        cancel: &cancel,
    };
    let d = crate::workspace::refresh(Path::new(index), &opts).map_err(|e| Fail(e.to_string()))?;
    let subject = format!("{index} with {}", display_path(&d.root));
    print_diff("refresh", &subject, Some(index), &d, limit, out, err)?;
    Ok(if d.findings() > 0 { 1 } else { 0 })
}

/// Compares two indexes, or one index with the folder it names. Nothing is written: `refresh` is
/// the command that answers the same questions and then updates the index.
fn workspace_diff(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &[], &["--limit"])?;
    let limit = row_limit(&a)?;
    let cancel = CancelToken::new();
    let (d, subject) = match &a.rest[..] {
        [index] => {
            let d = crate::workspace::diff_disk(Path::new(index), limit, &cancel)
                .map_err(|e| Fail(e.to_string()))?;
            let subject = format!("{index} with {}", display_path(&d.root));
            (d, subject)
        }
        [older, newer] => {
            let d = crate::workspace::diff_manifests(
                Path::new(older),
                Path::new(newer),
                limit,
                &cancel,
            )
            .map_err(|e| Fail(e.to_string()))?;
            (d, format!("{older} with {newer}"))
        }
        _ => return fail("needs A B | INDEX"),
    };
    print_diff("diff", &subject, None, &d, limit, out, err)?;
    Ok(if d.findings() > 0 { 1 } else { 0 })
}

/// How many rows a comparison keeps.
fn row_limit(a: &Args) -> Res<usize> {
    match a.opt(&["--limit"]) {
        Some(t) => match t.parse::<usize>() {
            Ok(n) if n > 0 => Ok(n),
            _ => fail(format!("not a positive row count: {t}")),
        },
        None => Ok(crate::workspace::DEFAULT_LIMIT),
    }
}

/// The machine's word for what happened to a path, which is also the word the rows print: one
/// spelling for a person and a script.
fn status_word(status: crate::workspace::Status) -> &'static str {
    use crate::workspace::Status::*;
    match status {
        Added => "added",
        Removed => "removed",
        Changed => "changed",
        Same => "same",
        Unreadable => "unreadable",
        OverLimit => "over_limit",
        Missing => "missing",
    }
}

/// The counts of a comparison, with the zeroes left out: a refresh that found one changed file in a
/// million is not worth six numbers.
fn diff_counts(d: &crate::workspace::Diff) -> String {
    let mut parts = Vec::new();
    if d.added > 0 {
        parts.push(format!("{} added", d.added));
    }
    if d.removed > 0 {
        parts.push(format!("{} removed", d.removed));
    }
    if d.changed > 0 {
        parts.push(format!("{} changed", d.changed));
    }
    if d.missing > 0 {
        parts.push(format!("{} missing", d.missing));
    }
    if d.unreadable > 0 {
        parts.push(format!("{} unreadable", d.unreadable));
    }
    if d.over_limit > 0 {
        parts.push(format!("{} past --max", d.over_limit));
    }
    if parts.is_empty() {
        return format!("no changes ({} the same)", d.same);
    }
    parts.push(format!("{} same", d.same));
    parts.join(", ")
}

/// One comparison: a single record for a script, or a counts line and the rows that explain it.
/// The counts always cover the whole comparison; only the rows stop at `--limit`. `index` is the
/// file a refresh rewrote, which is the one thing a diff cannot name.
fn print_diff(
    command: &str,
    subject: &str,
    index: Option<&str>,
    d: &crate::workspace::Diff,
    limit: usize,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Res<()> {
    if json() {
        let mut rec = serde_json::json!({
            "command": command,
            "root": display_path(&d.root),
            "added": d.added,
            "removed": d.removed,
            "changed": d.changed,
            "same": d.same,
            "missing": d.missing,
            "unreadable": d.unreadable,
            "over_limit": d.over_limit,
            "findings": d.findings(),
            "capped": d.capped,
            "truncated": d.truncated,
            "rows": d.rows,
        });
        if let Some(index) = index {
            // The refreshed index holds exactly the paths the folder offered and the walk kept.
            rec["index"] = serde_json::json!(index);
            rec["files"] = serde_json::json!(d.added + d.changed + d.same);
        }
        writeln!(out, "{rec}")?;
    } else {
        writeln!(out, "{command} {subject}: {}", diff_counts(d))?;
        for c in &d.rows {
            let word = status_word(c.status);
            let sizes = match (c.from, c.to) {
                (Some(f), Some(t)) => {
                    format!("  {} -> {}", human_bytes(f.size), human_bytes(t.size))
                }
                (Some(f), None) => format!("  {}", human_bytes(f.size)),
                (None, Some(t)) => format!("  {}", human_bytes(t.size)),
                (None, None) => String::new(),
            };
            writeln!(out, "{word:<10} {}{sizes}", c.path)?;
        }
    }
    if d.truncated {
        let _ = writeln!(
            err,
            "verilume workspace: rows stopped at --limit {limit}, the counts cover everything"
        );
    }
    if d.capped {
        let _ = writeln!(
            err,
            "verilume workspace: the index stops at --max and is partial; \
             the paths past it are counted over_limit"
        );
    }
    Ok(())
}

fn workspace_search(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["-i", "--ignore-case", "-w", "--word", "-E", "--regex"],
        &["--names", "--except", "--jobs", "--limit", "--max-file"],
    )?;
    let [index, pattern] = &a.rest[..] else {
        return fail("needs INDEX PATTERN");
    };
    let jobs = match a.opt(&["--jobs"]) {
        Some(t) => match t.parse::<usize>() {
            Ok(n) if (1..=crate::workspace::MAX_JOBS).contains(&n) => n,
            _ => {
                return fail(format!(
                    "not a count of 1 to {}: {t}",
                    crate::workspace::MAX_JOBS
                ))
            }
        },
        None => crate::workspace::default_jobs(),
    };
    let limit = match a.opt(&["--limit"]) {
        Some(t) => match t.parse::<usize>() {
            Ok(n) if n > 0 => n,
            _ => return fail(format!("not a positive match count: {t}")),
        },
        None => crate::workspace::DEFAULT_LIMIT,
    };
    let max_file = match a.opt(&["--max-file"]) {
        Some(t) => Some(parse_size(t).ok_or_else(|| Fail(format!("not a size: {t}")))?),
        None => None,
    };
    let query = Query {
        pattern: pattern.clone(),
        regex: a.flag(&["-E", "--regex"]),
        case_sensitive: !a.flag(&["-i", "--ignore-case"]),
        whole_word: a.flag(&["-w", "--word"]),
        dot_all: false,
    };
    let opts = crate::workspace::SearchOpts {
        names: crate::find_files::patterns(a.opt(&["--names"]).unwrap_or("")),
        except: crate::find_files::patterns(a.opt(&["--except"]).unwrap_or("")),
        jobs,
        limit,
        max_file,
    };
    let outcome = crate::workspace::search(Path::new(index), &query, &opts, &CancelToken::new())
        .map_err(|e| Fail(e.to_string()))?;
    for hit in &outcome.hits {
        if json() {
            writeln!(
                out,
                "{}",
                serde_json::json!({
                    "file": hit.file,
                    "line": hit.line,
                    "offset": hit.offset,
                    "text": hit.text,
                })
            )?;
        } else {
            writeln!(out, "{}:{}:{}", hit.file, hit.line, hit.text)?;
        }
    }
    let s = &outcome.summary;
    let mut notes = Vec::new();
    if s.stopped_at_limit {
        notes.push(format!("stopped at --limit {limit}"));
    }
    if s.changed > 0 {
        notes.push(format!("{} changed since the index", s.changed));
    }
    if s.skipped_missing > 0 {
        notes.push(format!("{} missing", s.skipped_missing));
    }
    if s.skipped_binary > 0 {
        notes.push(format!("{} binary", s.skipped_binary));
    }
    if s.skipped_large > 0 {
        notes.push(format!("{} over --max-file", s.skipped_large));
    }
    if s.skipped_unreadable > 0 {
        notes.push(format!("{} unreadable", s.skipped_unreadable));
    }
    if let Some(why) = &s.first_error {
        notes.push(format!("first unreadable: {why}"));
    }
    if !notes.is_empty() {
        let _ = writeln!(err, "verilume workspace: {}", notes.join("; "));
    }
    Ok(if outcome.hits.is_empty() { 1 } else { 0 })
}

fn workspace_stats(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &[], &[])?;
    let [index] = &a.rest[..] else {
        return fail("needs INDEX");
    };
    let st = crate::workspace::stats(Path::new(index), &CancelToken::new())
        .map_err(|e| Fail(e.to_string()))?;
    if json() {
        let extensions: Vec<serde_json::Value> = st
            .extensions
            .iter()
            .map(|e| {
                serde_json::json!({
                    "extension": e.extension,
                    "files": e.files,
                    "bytes": e.bytes,
                })
            })
            .collect();
        writeln!(
            out,
            "{}",
            serde_json::json!({
                "root": display_path(&st.root),
                "files": st.files,
                "bytes": st.bytes,
                "extensions": extensions,
            })
        )?;
    } else {
        writeln!(
            out,
            "{} files, {} under {}",
            st.files,
            human_bytes(st.bytes),
            display_path(&st.root)
        )?;
        if !st.extensions.is_empty() {
            writeln!(out, "extensions:")?;
            for e in &st.extensions {
                let label = if e.extension == "(none)" {
                    "(no extension)".to_string()
                } else {
                    format!(".{}", e.extension)
                };
                writeln!(
                    out,
                    "  {:<14} {:>10} {:>10}",
                    label,
                    human_bytes(e.bytes),
                    e.files
                )?;
            }
        }
    }
    Ok(0)
}

/// The audit's counts with the zeroes left out, the way a comparison reads: a folder of a million
/// clean exports is worth one line, and the numbers that are not there are the ones that are fine.
fn audit_counts(c: &crate::workspace::AuditCounts) -> String {
    let mut parts = Vec::new();
    if c.findings > 0 {
        parts.push(format!("{} with findings", c.findings));
    }
    if c.changed > 0 {
        parts.push(format!("{} changed", c.changed));
    }
    if c.missing > 0 {
        parts.push(format!("{} missing", c.missing));
    }
    if c.unreadable > 0 {
        parts.push(format!("{} unreadable", c.unreadable));
    }
    if c.skipped_binary > 0 {
        parts.push(format!("{} binary", c.skipped_binary));
    }
    if c.skipped > 0 {
        parts.push(format!("{} past --max", c.skipped));
    }
    if parts.is_empty() {
        return format!("nothing to report ({} ok)", c.ok);
    }
    parts.push(format!("{} ok", c.ok));
    parts.join(", ")
}

/// Opens every file a manifest names and reports what is wrong in it, one row per file. This is the
/// question a folder of data files is really asked, and it is answered about every file rather than
/// about the ones that matched, which is what separates it from `workspace search`.
fn workspace_audit(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--quiet", "--schema", "--chat"],
        &[
            "--limit", "--max", "--jobs", "--report", "--ledger", "--shape",
        ],
    )?;
    let [index] = &a.rest[..] else {
        return fail("needs INDEX");
    };
    let report_at = match a.opt(&["--report"]) {
        Some("") => return fail("--report needs a file name"),
        Some(t) => Some(PathBuf::from(t)),
        None => None,
    };
    let shape_at = match a.opt(&["--shape"]) {
        Some("") => return fail("--shape needs a file name"),
        Some(t) => Some(PathBuf::from(t)),
        None => None,
    };
    let ledgers: Vec<PathBuf> = a
        .all(&["--ledger"])
        .into_iter()
        .map(PathBuf::from)
        .collect();
    if ledgers.iter().any(|p| p.as_os_str().is_empty()) {
        return fail("--ledger needs a file name");
    }
    if let Some(out) = &report_at {
        let mut guarded: Vec<&Path> = vec![Path::new(index.as_str())];
        guarded.extend(ledgers.iter().map(PathBuf::as_path));
        guarded.extend(shape_at.iter().map(PathBuf::as_path));
        guard_report_path(out, &guarded)?;
    }
    let jobs = match a.opt(&["--jobs"]) {
        Some(t) => match t.parse::<usize>() {
            Ok(n) if (1..=crate::workspace::MAX_JOBS).contains(&n) => n,
            _ => {
                return fail(format!(
                    "not a count of 1 to {}: {t}",
                    crate::workspace::MAX_JOBS
                ))
            }
        },
        None => crate::workspace::default_jobs(),
    };
    let max = match a.opt(&["--max"]) {
        Some(t) => match t.parse::<u64>() {
            Ok(n) if n > 0 => n,
            _ => return fail(format!("not a file count: {t}")),
        },
        None => crate::workspace::DEFAULT_MAX_FILES,
    };
    // `--limit` caps the rows a person is shown; the counts and the JSON cover every file audited.
    let limit = match a.opt(&["--limit"]) {
        Some(t) => match t.parse::<usize>() {
            Ok(n) if n > 0 => n,
            _ => return fail(format!("not a positive row count: {t}")),
        },
        None => crate::workspace::DEFAULT_LIMIT,
    };
    // A quiet run keeps its silence out of the machine form: `--json` already lists every row.
    let quiet = a.flag(&["--quiet"]) && !json();
    let schema = a.flag(&["--schema"]);
    let chat = a.flag(&["--chat"]);
    let cancel = CancelToken::new();
    let shape_reference = match &shape_at {
        Some(path) => Some(
            crate::workspace::read_shape_reference(path, &cancel)
                .map_err(|e| Fail(format!("workspace audit: {e}")))?,
        ),
        None => None,
    };
    let opts = crate::workspace::AuditOpts {
        cancel: &cancel,
        progress: None,
        limit,
        jobs,
        max,
        max_file: None,
        schema,
        shape: shape_reference.as_ref(),
        chat,
    };
    let run = if ledgers.is_empty() {
        crate::workspace::audit_disk(Path::new(index), &opts)
            .map_err(|e| Fail(format!("workspace audit: {e}")))?
    } else {
        crate::workspace::audit_disk_with_ledgers(Path::new(index), &opts, &ledgers)
            .map_err(|e| Fail(format!("workspace audit: {e}")))?
    };
    use crate::workspace::AuditStatus as S;
    let c = &run.counts;
    let attention = c.findings + c.changed + c.missing + c.unreadable;
    if json() {
        let rec = serde_json::json!({
            "command": "workspace audit",
            "root": display_path(&run.root),
            "ok": c.ok,
            "findings": c.findings,
            "changed": c.changed,
            "missing": c.missing,
            "unreadable": c.unreadable,
            "skipped": c.skipped,
            "skipped_binary": c.skipped_binary,
            "over_limit": run.over_limit,
            "truncated": run.truncated,
            "cancelled": run.cancelled,
            "ledgers": run.ledgers.iter().map(|p| display_path(p)).collect::<Vec<_>>(),
            "schema": run.schema,
            "shape": run.shape.as_ref().map(|p| display_path(p)),
            "chat": run.chat,
            "rows": run.rows,
        });
        writeln!(out, "{rec}")?;
    } else {
        writeln!(out, "workspace audit {index}: {}", audit_counts(c))?;
        if run.schema {
            writeln!(out, "JSON schema findings were counted")?;
        }
        if run.chat {
            writeln!(out, "JSON Lines checked as chat records")?;
        }
        if let Some(shape) = &run.shape {
            writeln!(out, "checked against JSON shape: {}", display_path(shape))?;
        }
        if !run.ledgers.is_empty() {
            let names = run
                .ledgers
                .iter()
                .map(|p| display_path(p))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(out, "checked against repair ledgers: {names}")?;
        }
        if !quiet {
            let mut shown = 0;
            for r in &run.rows {
                if r.status == S::Ok {
                    continue;
                }
                if shown >= limit {
                    break;
                }
                // A finding shows the complaint the checker was most sure of; an unreadable file
                // shows what the folder answered, because that is the part that sends a person out.
                let note = match r.status {
                    S::Findings => r
                        .details
                        .first()
                        .map(|d| format!("  {d}"))
                        .unwrap_or_default(),
                    S::Unreadable => r
                        .error
                        .as_deref()
                        .map(|w| format!("  {w}"))
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                writeln!(out, "{:<12} {}{note}", r.status.word(), r.path)?;
                shown += 1;
            }
            let rest = run
                .rows
                .iter()
                .filter(|r| r.status != S::Ok)
                .count()
                .saturating_sub(shown);
            if rest > 0 {
                let _ = writeln!(
                    err,
                    "verilume workspace: {rest} more to report not shown (raise --limit {limit})"
                );
            }
        }
    }
    if run.cancelled {
        let _ = writeln!(
            err,
            "verilume workspace: the audit stopped before it finished"
        );
    }
    if run.truncated {
        let _ = writeln!(
            err,
            "verilume workspace: the audit opened --max {max} files; the rest are counted skipped"
        );
    }
    if let Some(out) = &report_at {
        let report = crate::workspace::audit_report(&run, "workspace", None);
        write_report_pair(&report, out)?;
    }
    Ok(if attention > 0 { 1 } else { 0 })
}

/// The machine's word for a reason a run passed a file over with, for `--json`.
fn pass_kind(why: &crate::replace_files::Pass) -> &'static str {
    use crate::replace_files::Pass::*;
    match why {
        Binary => "binary",
        Packed => "packed",
        ReadOnly => "read-only",
        Pattern(_) => "pattern",
        Io(_) => "io",
        Changed(_) => "changed",
        Cancelled => "cancelled",
    }
}

/// Why a file was left as it was, in the words the command line says it in. The engine keeps the
/// reason as a type; a single file's form of two of these sentences already exists, and a folder is
/// no place to invent a second one.
fn pass_words(why: &crate::replace_files::Pass, path: &Path) -> String {
    use crate::replace_files::Pass::*;
    match why {
        Binary => format!("{} is not text; left as it is", display_path(path)),
        Packed => format!(
            "{} is an archive Verilume unpacks to read; -r writes text, so it is left as it is",
            display_path(path)
        ),
        ReadOnly => read_only_guard(path, false).unwrap_or_default(),
        Pattern(e) | Io(e) => e.clone(),
        Changed(stale) => in_place_words(*stale, path),
        Cancelled => "the run was stopped".into(),
    }
}

/// The fields a round moved in one direction: each name with the records it moved in, most-changed
/// first.
type Moved = Vec<(String, u64)>;

/// The fields a round put into records that did not hold them, and the ones it took out, each name
/// counted over the records it happened in and most-changed first. The names matter more than the
/// numbers: a patch written against the wrong column says the same wrong thing two hundred times,
/// and the mistake is one name a reader can recognise at a glance.
fn moved_fields(outcome: &crate::repair::Outcome) -> (Moved, Moved) {
    use std::collections::BTreeMap;
    let mut grew: BTreeMap<&str, u64> = BTreeMap::new();
    let mut shrank: BTreeMap<&str, u64> = BTreeMap::new();
    for x in &outcome.applied {
        for e in &x.edits {
            if e.after.is_empty() {
                *shrank.entry(e.field.as_str()).or_default() += 1;
            } else if e.before.is_none() {
                *grew.entry(e.field.as_str()).or_default() += 1;
            }
        }
    }
    let most_first = |map: BTreeMap<&str, u64>| {
        let mut list: Vec<(String, u64)> =
            map.into_iter().map(|(f, n)| (f.to_string(), n)).collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        list
    };
    (most_first(grew), most_first(shrank))
}

/// The two moves as the report says them, in the `+field` and `-field` notation the record lines
/// already use, with the names past the sixth left to the count that follows them.
fn shape_moved(grew: &Moved, shrank: &Moved) -> String {
    let part = |sign: char, list: &[(String, u64)]| {
        let shown: Vec<String> = list
            .iter()
            .take(6)
            .map(|(f, n)| {
                let word = if *n == 1 { "record" } else { "records" };
                format!("{sign}{f} in {n} {word}")
            })
            .collect();
        let mut text = shown.join(", ");
        if list.len() > 6 {
            text.push_str(&format!(", +{} more", list.len() - 6));
        }
        text
    };
    [part('+', grew), part('-', shrank)]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// How many of a kind a report names before it leaves the rest to their count.
const NAMED: usize = 20;

/// Writes the first [`NAMED`] of `lines` — all of them under `--all-findings` — each padded like the
/// count that follows them. A patch set
/// naming keys the corpus has never seen would print one line per key, and a report read on a
/// terminal is read from the top: twenty say what the rest are, and the count is what decides
/// whether opening the patch file again is worth the reading.
fn named(
    lines: impl Iterator<Item = String>,
    total: usize,
    pad: &str,
    w: &mut dyn Write,
) -> Res<()> {
    let named = named_limit();
    for l in lines.take(named) {
        writeln!(w, "{pad}{l}")?;
    }
    if total > named {
        writeln!(w, "{pad}… and {} more", total - named)?;
    }
    Ok(())
}

/// Where a correction was asked for, in the words a report of a miss quotes: the line of the patch file
/// that named the record, or the line of the patch itself where a ledger wrote it. The round a key came
/// from is the actionable half of a miss, because a campaign reading six patch files learns which of them
/// has gone stale rather than only that some record is not there.
fn asked_at(key: &str, line: u64, patch: Option<&PathBuf>) -> String {
    match patch {
        Some(p) => format!("{key} (line {line} of {})", display_path(p)),
        None => format!("{key} (patch line {line})"),
    }
}

/// Field names as the options that take a list of them spell it: comma separated, trimmed, with
/// blanks dropped and a name given twice counting once, read across every occurrence of the option.
fn field_list(lists: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for names in lists {
        for name in names.split(',') {
            let name = name.trim();
            if !name.is_empty() && !out.iter().any(|have| have == name) {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// The drift sample as a script reads it: the record, the field the two say differently, and the value
/// each side holds there. The values are the text as the file and the correction spell it, and a field
/// one side does not hold is the word `nothing` rather than a JSON null, which a reader would have to
/// guess the meaning of.
fn drift_json(drifted: &[crate::repair::Drift]) -> Vec<serde_json::Value> {
    drifted
        .iter()
        .map(|d| {
            serde_json::json!({
                "key": serde_json::from_str(&d.key)
                    .unwrap_or_else(|_| serde_json::Value::String(d.key.clone())),
                "field": d.field,
                "says": d.says,
                "meant": d.meant,
            })
        })
        .collect()
}

/// What one records file came back from a repair with: the code that file's report earned, how many
/// corrections the file would not take because its records disagree with the patch — a field no record
/// has, a key two records share, a record that names a field twice, or (for a run of one file) a key the
/// file does not hold — and whether the file has anything at all to show for the run. The last is what a
/// run over several files sorts its files by, rather than by the code, because `--strict` raises the code
/// of a file that did its work and refused a field while doing it.
struct Run {
    code: i32,
    unwritten: usize,
    nothing: bool,
    row: Option<crate::report::Row>,
}

/// Merges corrected records into a records file by key, or undoes a repair from its ledger. The
/// report of a run goes to `out`, except when stdout is the repaired records themselves, and then
/// to `err`, so a script reading records never has the counts of the run mixed into them.
fn cmd_repair(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    Ok(repair_one(args, out, err, false, None, None)?.code)
}

/// `whole` says this run is one file of a several-file command the same run is finishing at once: the
/// other files are still to come rather than left standing, and a counts line has to say which file it
/// counts.
///
/// `shared` is handed to a checked run whose every file is asked about the same corrections, which is
/// a run reading patches rather than a campaign undo, where each file's rounds are its own. The keys
/// this file holds no record of go into it, and the list is left out of this file's report: a patch
/// across a folder names records that live in some of its files, so only the whole run can say
/// whether a key belongs to a sibling or to no file at all.
///
/// `rounds` is the ledgers a several-file command already read. Every file of a campaign is put back
/// from the same rounds, so one read answers for all of them: a ledger of four hundred thousand entries
/// costs a second to read and a minute to read two hundred times, which is more than the writes do.
fn repair_one(
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
    whole: bool,
    mut shared: Option<&mut Vec<String>>,
    rounds: Option<&crate::repair::Rounds>,
) -> Res<Run> {
    let a = Args::parse(
        args,
        &[
            "--in-place",
            "--bak",
            "--force",
            "--dry-run",
            "--verify",
            "--no-add",
            "--merge-patch",
            "--strict",
            "--quiet",
            "--all-findings",
            "--all-files",
        ],
        &[
            "-o",
            "--output",
            "--patches",
            "--patch-dir",
            "--key",
            "--ledger",
            "--revert",
            "--replay",
            "--protect",
            "--write-only",
            "--report",
        ],
    )?;
    // How much a report names is a property of the run, the way records rather than text is: set from the
    // options here, so every list this run prints — at any depth of a walk over files — answers to the
    // same command line.
    SAY_ALL.with(|s| s.set(a.flag(&["--all-findings"])));
    // What a null of a patch says belongs to the patch file rather than to the records, and only the run
    // knows which kind of file it was handed: read a merge patch as a set of values and the field a round
    // dropped is written back as the four bytes of a null rather than taken out, and read a file of values
    // the other way and a column of them is emptied.
    let merge = a.flag(&["--merge-patch"]);
    // The two ways a run reads its ledgers: back to what the oldest round found, or forward to what the
    // newest left. One command does one of them, because a run that both wrote a field back and wrote it
    // on would report a number of changes no reader could follow.
    let reverting = a.all(&["--revert"]);
    let replaying = a.all(&["--replay"]);
    if !reverting.is_empty() && !replaying.is_empty() {
        return fail(
            "--revert and --replay read a ledger two ways: choose which one the run writes",
        );
    }
    let forward = !replaying.is_empty();
    let undoing = !reverting.is_empty();
    let from = if forward { "--replay" } else { "--revert" };
    let sources: &[&str] = match forward {
        true => &replaying,
        false => &reverting,
    };
    let ledgers = file_list(
        &sources.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        None,
        None,
        None,
        err,
    )?;
    // A patch file cannot prove that a field the record lacks was meant as a new one, which is how a
    // misspelling quietly grows the schema of a campaign. Refusing to add is the run's rule, not
    // anything the patch can say about itself.
    // A column a person decides — an answer key, a source line — is the one a generated patch must
    // not reach, whatever it says it found there. The run still repairs the other fields of those
    // records, so one disputed column costs that field and not the whole round.
    let protect = field_list(&a.all(&["--protect"]));
    if a.opt(&["--protect"]).is_some() && protect.is_empty() {
        return fail("--protect names no field");
    }
    // The same protection read the other way. A patch of whole records — a regenerated corpus that
    // still carries the old columns — says more than a round was asked to change, and a list of what
    // to write is the rule that holds when a corpus grows a field nobody named.
    let written = field_list(&a.all(&["--write-only"]));
    if a.opt(&["--write-only"]).is_some() && written.is_empty() {
        return fail("--write-only names no field");
    }
    let rule = crate::repair::Rule {
        no_add: a.flag(&["--no-add"]),
        keep: &protect,
        only: &written,
    };
    // Whether a run that wrote less than it was told to is a report or a failure. The findings it counts
    // are the ones where the patch disagreed with the file; a field the run's own rule held back is what
    // the rule asked for, so holding it is not a finding at all.
    let strict = a.flag(&["--strict"]);
    // Whether the report of this file is only said when the file has something to say. A machine record
    // is not a report: --json already lists every finding, so quieting it would take the finding away.
    let quiet = a.flag(&["--quiet"]) && !json();
    let report_at = match a.opt(&["--report"]) {
        Some("") => return fail("--report needs a file name"),
        Some(t) => Some(PathBuf::from(t)),
        None => None,
    };
    // An undo writes back values the file really did hold, so refusing to add a field says nothing about
    // it; a replay writes what the rounds left, which is the case --no-add exists for — a record the file
    // has since lost its field on should be reported, not quietly grown.
    if rule.no_add && undoing {
        return fail("--no-add speaks of a patch: an undo writes back what its ledger found there");
    }
    if !ledgers.is_empty() {
        if a.opt(&["--patches"]).is_some() || a.opt(&["--patch-dir"]).is_some() {
            return fail(format!(
                "{from} takes the corrections from the ledger; drop --patches or --patch-dir"
            ));
        }
        if a.opt(&["--key"]).is_some() {
            return fail(format!("{from} takes the key from the ledger; drop --key"));
        }
        if merge {
            return fail(format!(
                "{from} reads its corrections from the ledger, not a patch: drop --merge-patch"
            ));
        }
    }
    // A campaign keeps the rounds of a folder of records files in one ledger, so the undo of the
    // round that finished it has to say which file it meant or, better, name them all and write each
    // one back. The files come from the ledgers rather than from a glob, because the ledger is what
    // proves a file was repaired here instead of merely sitting in the same folder.
    if a.flag(&["--all-files"]) {
        if a.opt(&["--patch-dir"]).is_some() {
            return fail(
                "--all-files writes the files a campaign's ledgers name; --patch-dir pairs the files this run names",
            );
        }
        if ledgers.is_empty() {
            return fail(
                "--all-files writes the files a repair wrote rounds of: give it --revert or --replay LEDGER",
            );
        }
        if !a.rest.is_empty() {
            return fail(
                "--all-files names no TARGET: it puts back every file the ledgers hold rounds of",
            );
        }
        if a.opt(&["-o", "--output"]).is_some() {
            return fail("--all-files writes more than one file: drop -o and use --in-place");
        }
        // Without TARGET the records of each file would otherwise be printed one after another as
        // though they were a single stream, which is how a campaign ends up merged by an undo.
        if !a.flag(&["--in-place", "--dry-run", "--verify"]) {
            return fail(
                "--all-files puts back several files: give it --in-place, --dry-run or --verify",
            );
        }
        let rounds = crate::repair::Rounds::read(&ledgers).map_err(Fail)?;
        let files = rounds.files();
        if files.is_empty() {
            return fail("the ledgers hold the rounds of no file, so there is nothing to write");
        }
        return walk_campaign(&rounds, args, out, err).map(|code| Run {
            code,
            unwritten: 0,
            nothing: code != 0,
            row: None,
        });
    }
    // The records files the command names, read the way the patch files of a campaign are read: `*`
    // and `?` expanded, and a file two names both match taken once.
    let targets = file_list(&a.rest, None, None, None, err)?;
    // The folder a reconciliation wrote, applied as one command: every file is asked about its own patch,
    // so a record the file does not hold is a finding about that file rather than a key the run folds
    // away as a sibling's, and a campaign of two thousand files is read in the time its three patches
    // take. Which patch answers which file is the folder's own naming, so the run writes nothing it cannot
    // pair, and a run naming several files prints no stream of records either.
    if let Some(dir) = a.opt(&["--patch-dir"]) {
        if dir.is_empty() {
            return fail("--patch-dir needs a folder of patches");
        }
        if !a.all(&["--patches"]).is_empty() {
            return fail(
                "--patches names the corrections of a file and --patch-dir pairs a folder of them: choose which",
            );
        }
        if targets.is_empty() {
            return fail("--patch-dir writes the files this run names: give it TARGET...");
        }
        if targets.len() > 1 && a.opt(&["-o", "--output"]).is_some() {
            return fail("--patch-dir writes each file it paired: drop -o and use --in-place");
        }
        if targets.len() > 1 && !a.flag(&["--in-place", "--dry-run", "--verify"]) {
            return fail(
                "a folder of patches writes several files at once: give the run --in-place, --dry-run or --verify",
            );
        }
        let at = Path::new(dir);
        if !at.is_dir() {
            return fail(format!("“{dir}” is no folder of patches"));
        }
        let gone: Vec<String> = targets
            .iter()
            .filter(|t| !t.exists())
            .map(|t| display_path(t))
            .collect();
        if !gone.is_empty() {
            return fail(format!("no records file to repair: {}", gone.join(", ")));
        }
        return repair_paired(at, &targets, args, &a.positions, out, err).map(|code| Run {
            code,
            unwritten: 0,
            nothing: code != 0,
            row: None,
        });
    }
    // One patch set commonly corrects several corpora, and a folder repaired by one command is the
    // reason to try: each file gets its own write and its own counts line, because a run that printed
    // one total for the folder could not say which file left a record standing.
    if targets.len() > 1 {
        if a.opt(&["-o", "--output"]).is_some() {
            return fail(
                "several records files write to several places: drop -o and use --in-place",
            );
        }
        // Repairs of several files printed one after another would read as a single merged stream,
        // which is the mistake an undo of a campaign then has to be told apart from an output.
        if !a.flag(&["--in-place", "--dry-run", "--verify"]) {
            return fail(
                "several records files would print their repairs together: give the run --in-place, --dry-run or --verify",
            );
        }
        // A name that is not there is a typo in the command rather than a file to be created, and
        // finding out halfway through leaves a campaign repaired in some of its files only.
        let gone: Vec<String> = targets
            .iter()
            .filter(|t| !t.exists())
            .map(|t| display_path(t))
            .collect();
        if !gone.is_empty() {
            return fail(format!("no records file to repair: {}", gone.join(", ")));
        }
        return repair_targets(&targets, &ledgers, args, &a.positions, out, err).map(|code| Run {
            code,
            unwritten: 0,
            nothing: code != 0,
            row: None,
        });
    }
    // A TARGET on the command line is also what picks the file a shared ledger puts back: a campaign
    // keeps the rounds of a folder of records files in the ledger it chose rather than in one each
    // file owns, and one write can only put one of them back.
    let asked = targets.first().cloned();
    let undo = if ledgers.is_empty() {
        None
    } else {
        // The rounds a campaign's files are put back from are read once for the command, and a run
        // standing alone — the GUI's single file, a script's one TARGET — reads them here.
        let read;
        let rounds = match rounds {
            Some(have) => have,
            None => {
                read = crate::repair::Rounds::read(&ledgers).map_err(Fail)?;
                &read
            }
        };
        // The direction decides which end of the campaign the entries are read from, and this is the
        // lenient read: a lone ledger name speaking for the file asked about, which puts a renamed
        // records file back.
        let folds = |want: &Path| match forward {
            true => rounds.replay(want, true),
            false => rounds.undo(want, true),
        };
        Some(match &asked {
            // A run naming several files asks of each one the question the ledger answers by name;
            // guessing that the rounds of one file belong to another would write a value into a
            // records file that never held it. One file is the command's own pairing of a ledger with a
            // records file, which a script types and the window does not, so the command line keeps the
            // leniency that puts a renamed file back and the window refuses it — see
            // [`crate::repair::undo_written`]. A campaign walk is neither: its ledgers name the file
            // every round was written on, so the pairing is the engine's decision, read the same way by
            // the window that puts the same campaign back — see
            // [`crate::repair::campaign_corrections`].
            Some(want) => match whole {
                true => crate::repair::campaign_corrections(rounds, want, forward).map_err(Fail)?,
                false => folds(want).map_err(Fail)?,
            },
            None => rounds.whole(forward),
        })
    };
    let key = match &undo {
        Some(u) => u.key.clone(),
        None => a
            .opt(&["--key"])
            .unwrap_or(crate::repair::DEFAULT_KEY)
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
    };
    if key.is_empty() {
        return fail("--key names no field");
    }
    let target = match asked {
        Some(t) => t,
        None => match undo.as_ref().and_then(|u| u.target.clone()) {
            Some(t) => t,
            None => return fail("needs TARGET: the records file to repair"),
        },
    };
    let patches = file_list(
        &a.all(&["--patches"])
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>(),
        None,
        None,
        None,
        err,
    )?;
    // A glob over the folder of a campaign reads the records file among the patches, whose lines
    // would then be corrections of themselves. Naming the file says more than blaming a patch for
    // disagreeing with it.
    if patches.iter().any(|p| crate::repair::same_file(p, &target)) {
        return fail(format!(
            "“{}” is a patch file and the records file, which cannot correct itself",
            display_path(&target)
        ));
    }
    let fixes = match (&undo, patches.is_empty()) {
        (Some(u), _) => u.fixes.clone(),
        (None, false) if merge => {
            crate::repair::load_many_removals(&patches, &key).map_err(|why| refused(why, out))?
        }
        (None, false) => {
            crate::repair::load_many(&patches, &key).map_err(|why| refused(why, out))?
        }
        (None, true) => {
            return fail("needs --patches PATCH, or --revert LEDGER, or --replay LEDGER")
        }
    };
    // More than one file can owe its rounds to the same ledger, and a run that says it restored the
    // records of one of them is worth reading together with the names of the ones it left standing.
    // A campaign run leaves none of them standing, since the command writes the others too.
    let others: Vec<String> = match (undo.as_ref(), whole) {
        (Some(u), false) => u
            .others
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    if !others.is_empty() {
        let _ = writeln!(
            err,
            "left alone: the ledgers hold the rounds of {} as well",
            others.join(", ")
        );
    }
    let dry = a.flag(&["--dry-run"]);
    let in_place = a.flag(&["--in-place"]);
    let check_only = a.flag(&["--verify"]);
    let to = a.opt(&["-o", "--output"]).map(PathBuf::from);
    if dry && (in_place || to.is_some()) {
        return fail("--dry-run writes nothing: drop --in-place or -o");
    }
    if in_place && to.is_some() {
        return fail("--in-place writes the file it read: drop -o");
    }
    let ledger = a.opt(&["--ledger"]).map(PathBuf::from);
    if check_only && (in_place || to.is_some() || dry || ledger.is_some()) {
        return fail("--verify writes nothing: drop --in-place, -o, --dry-run or --ledger");
    }
    if ledger.is_some() && !in_place && to.is_none() {
        return fail("--ledger needs --in-place or -o: it records what a file now holds");
    }
    if json() && !in_place && to.is_none() && !dry && !check_only {
        return fail(
            "--json needs -o OUT or --in-place: the repaired records would mix with the report",
        );
    }
    if let Some(out) = &report_at {
        let mut keep: Vec<&Path> = vec![target.as_path()];
        keep.extend(patches.iter().map(PathBuf::as_path));
        keep.extend(ledgers.iter().map(PathBuf::as_path));
        if let Some(p) = &to {
            keep.push(p.as_path());
        }
        if let Some(p) = &ledger {
            keep.push(p.as_path());
        }
        guard_report_path(out, &keep)?;
    }
    if in_place {
        if let Some(m) = read_only_guard(&target, a.flag(&["--force"])) {
            return fail(m);
        }
    }
    if check_only {
        let check = checked(&target, &fixes, &key, rule).map_err(Fail)?;
        // A run standing in for a folder of records files asks its question of each file apart, and a
        // correction of a record that lives in one of the others is not a disagreement here — which is
        // how the write path already reads a key it could not find. A record the ledger says was there
        // and is gone still is, and a single file named keeps being asked whether every correction
        // reached it, because nothing else is left to answer for the ones it does not hold.
        let misses: Vec<String> = check
            .absent
            .iter()
            .filter(|f| f.present || !whole)
            .map(|f| f.key_json.clone())
            .collect();
        let clean = check.wrong.is_empty() && misses.is_empty();
        // A check that found nothing to complain about is the report a quiet run keeps to itself, because
        // across a campaign folder it is the one line every file that already agrees repeats. A finding is
        // always worth its page, so the lists below are left to speak as they were.
        let telling = !quiet || !clean;
        if json() {
            writeln!(
                out,
                "{}",
                serde_json::json!({
                    "file": target.display().to_string(),
                    "key": key,
                    "protect": protect,
                    "write_only": written,
                    "verify": true,
                    "patches": patches.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                    "revert": match forward {
                        false => ledgers.iter().map(|l| l.display().to_string()).collect::<Vec<_>>(),
                        true => Vec::new(),
                    },
                    "replay": match forward {
                        true => ledgers.iter().map(|l| l.display().to_string()).collect::<Vec<_>>(),
                        false => Vec::new(),
                    },
                    "checked": fixes.len(),
                    "ok": clean,
                    "wrong": check.wrong,
                    "drift": drift_json(&check.drifted),
                    "absent": check.absent.iter().map(|f| serde_json::json!({
                        "key": serde_json::from_str(&f.key_json)
                            .unwrap_or_else(|_| serde_json::Value::String(f.key_json.clone())),
                        "patch_line": f.line,
                        "patch": f.from.as_ref().map(|p| p.display().to_string()),
                        "was_there": f.present,
                    })).collect::<Vec<_>>(),
                })
            )?;
        } else {
            // Several sources are worth naming: the reader of an audit wants to know that the
            // rounds were merged, not that one file said all of this.
            let many = match (patches.len(), ledgers.len()) {
                (0, n) if n > 1 => format!(" from {n} ledgers"),
                (n, 0) if n > 1 => format!(" from {n} patch files"),
                _ => String::new(),
            };
            if telling {
                writeln!(
                    out,
                    "{} correction{} checked against {}{many}",
                    fixes.len(),
                    if fixes.len() == 1 { "" } else { "s" },
                    display_path(&target)
                )?;
            }
            let mut list = |v: &[String], what: &str| -> Res<()> {
                named(v.iter().map(|k| format!("{what}: {k}")), v.len(), "  ", out)
            };
            list(&check.wrong, "still disagrees")?;
            let gone: Vec<String> = check
                .absent
                .iter()
                .filter(|f| !f.present)
                .map(|f| asked_at(&f.key_json, f.line, f.from.as_ref()))
                .collect();
            match shared.as_mut() {
                // A key with no record here says nothing about this file when the run asked every
                // file the same question: it belongs to a sibling, or to no file of the run at all,
                // and only the whole of it can tell which. Listing it in every report of the folder
                // buries the one that matters.
                Some(missing) => missing.extend(gone),
                None => list(&gone, "not in the file")?,
            }
            let lost: Vec<String> = check
                .absent
                .iter()
                .filter(|f| f.present)
                .map(|f| f.key_json.clone())
                .collect();
            list(&lost, "the record its ledger says was there is gone")?;
            if clean && telling {
                // A file of a several-file run is not expected to hold every correction, only to say
                // nothing against the ones that name a record of its own.
                let said = if whole {
                    "nothing here disagrees with its correction"
                } else {
                    "the file says what every correction says"
                };
                writeln!(out, "{said}")?;
            }
        }
        // A check has nothing to hold back: every finding a verify run can make is a disagreement that
        // already earns the 1, and --strict asks about corrections a run chose not to write.
        let row = repair_check_row(
            &target,
            &check,
            misses.len(),
            repair_inputs(&patches, &ledgers),
        );
        if !whole {
            if let Some(out) = report_at.as_deref() {
                let report = single_report(
                    "check",
                    &key,
                    rule,
                    &patches,
                    &ledgers,
                    None,
                    &others,
                    row.clone(),
                );
                write_report_pair(&report, out)?;
            }
        }
        return Ok(Run {
            code: if clean { 0 } else { 1 },
            unwritten: 0,
            nothing: !clean,
            row: Some(row),
        });
    }
    // What the file was before any of this, so the write at the end can be refused if another
    // program changed it while the merge was running (see `replace --in-place`).
    let was = Witness::at(&target);
    let mut outcome = crate::repair::Outcome::default();
    let mut verified = false;
    if dry {
        outcome =
            crate::repair::merge(&target, &fixes, &key, rule, &mut io::sink()).map_err(Fail)?;
    } else if in_place {
        outcome = crate::repair::in_place(
            &target,
            &fixes,
            &key,
            rule,
            ledger.as_deref(),
            a.flag(&["--bak"]),
            &crate::repair::Watch::default(),
            || {
                in_place_stale(was.as_ref(), &target, a.flag(&["--force"]))
                    .map(|stale| in_place_words(stale, &target))
            },
        )
        .map_err(Fail)?;
        verified = true;
    } else {
        with_output(to.as_deref().and_then(|p| p.to_str()), out, |w| {
            outcome =
                crate::repair::merge(&target, &fixes, &key, rule, &mut &mut *w).map_err(Fail)?;
            Ok(())
        })?;
        if let Some(p) = &to {
            let check = crate::repair::verify(p, &fixes, &key, rule).map_err(Fail)?;
            if !check.wrong.is_empty() {
                return fail(check.words());
            }
            verified = true;
        }
    }
    if !in_place {
        if let Some(l) = &ledger {
            let wrote_to = to.as_ref().unwrap_or(&target);
            if let Err(e) = crate::repair::record(l, wrote_to, &outcome) {
                // The records are whole where they were meant to go, so only the record of them
                // failed. The message says which, because the silence is what a revert would read.
                return fail(format!(
                    "{e}: {} holds the corrections, but nothing says what stood there before, so --revert cannot undo them",
                    display_path(wrote_to)
                ));
            }
        }
    }
    // A run over several files prints its notes before the counts line that carries the name, so the
    // notes name the file themselves; a single-file run has no such doubt to clear up.
    let at = if whole {
        format!("{}: ", display_path(&target))
    } else {
        String::new()
    };
    named(
        outcome
            .ambiguous
            .iter()
            .map(|k| format!("left alone: {k} is the key of more than one record")),
        outcome.ambiguous.len(),
        &at,
        err,
    )?;
    // The round a key came from is the actionable half of a miss: a campaign that reads six patch
    // files at once learns which of them has gone stale, not only that some record is not there.
    let misses: Vec<String> = outcome
        .missing
        .iter()
        .map(|m| asked_at(&m.key_json, m.line, m.patch.as_ref()))
        .collect();
    // A key one file of a run over several does not hold says nothing about that file: it is a sibling's
    // record, or it is in no file of the run at all, and only the whole of it can say which. Such a miss
    // is therefore handed up, named once by the run rather than in every report that lacks the record.
    let handed = whole && shared.is_some();
    match shared.as_mut() {
        Some(asked) if handed => asked.extend(misses),
        _ => named(
            misses.iter().map(|m| format!("not found: {m}")),
            misses.len(),
            &at,
            err,
        )?,
    }
    // The rounds of a campaign are read together, so a line number needs the file it counts in,
    // and a name that is close to one the record has is worth saying out loud.
    named(
        outcome.novel.iter().map(|n| {
            let where_ = match &n.patch {
                Some(p) => format!("line {} of {}", n.line, display_path(p)),
                None => format!("patch line {}", n.line),
            };
            let near = match &n.near {
                Some(s) => format!(", and the record has {s}"),
                None => String::new(),
            };
            format!(
                "refused: {} has no field {} ({where_}){near}",
                n.key_json, n.field
            )
        }),
        outcome.novel.len(),
        &at,
        err,
    )?;
    // A patch that reaches a protected column is not wrong about the record; it is arguing with the
    // rule the run was given. The line it stands on is what tells a campaign which patch to reword.
    named(
        outcome.kept.iter().map(|k| {
            let where_ = match &k.patch {
                Some(p) => format!("line {} of {}", k.line, display_path(p)),
                None => format!("patch line {}", k.line),
            };
            format!("kept: {} holds {} as it is ({where_})", k.key_json, k.field)
        }),
        outcome.kept.len(),
        &at,
        err,
    )?;
    let (grew, shrank) = moved_fields(&outcome);
    // Whether the file has a report to give at all. A folder run otherwise prints a counts line for every
    // file the corrections said nothing about, and the reports worth reading sit under them; the lists
    // above are empty exactly when nothing was refused or held back, so a file with nothing to say has
    // said it all by then and only the line that counts the run is left to keep.
    let telling = !quiet
        || !outcome.applied.is_empty()
        || !outcome.novel.is_empty()
        || !outcome.ambiguous.is_empty()
        || !outcome.kept.is_empty()
        || outcome.repeated > 0
        || (!handed && !outcome.missing.is_empty());
    if json() {
        let changes: Vec<serde_json::Value> = outcome
            .applied
            .iter()
            .map(|x| {
                let key = serde_json::from_str(&x.key_json)
                    .unwrap_or_else(|_| serde_json::Value::String(x.key_json.clone()));
                serde_json::json!({
                    "line": x.line,
                    "key": key,
                    "fields": x.edits.iter().map(|e| {
                        let value = |raw: &[u8]| serde_json::from_slice::<serde_json::Value>(raw)
                            .unwrap_or_else(|_| serde_json::Value::String(String::from_utf8_lossy(raw).into_owned()));
                        serde_json::json!({
                            "field": e.field,
                            "before": e.before.as_ref().map(|v| value(v)),
                            // A record that held `null` looks the same as one that held nothing at
                            // all once the old value is written as JSON, so the run says which.
                            "added": e.before.is_none(),
                            "after": if e.after.is_empty() { serde_json::Value::Null } else { value(&e.after) },
                            "removed": e.after.is_empty(),
                        })
                    }).collect::<Vec<_>>(),
                })
            })
            .collect();
        writeln!(
            out,
            "{}",
            serde_json::json!({
                "file": target.display().to_string(),
                "key": key,
                "patches": patches.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                "revert": match forward {
                    false => ledgers.iter().map(|l| l.display().to_string()).collect::<Vec<_>>(),
                    true => Vec::new(),
                },
                "replay": match forward {
                    true => ledgers.iter().map(|l| l.display().to_string()).collect::<Vec<_>>(),
                    false => Vec::new(),
                },
                "other_files": others,
                "records": outcome.records,
                "repaired": outcome.applied.len(),
                "already": outcome.already,
                "untouched": outcome.untouched,
                "repeated": outcome.repeated,
                "missing": outcome
                    .missing
                    .iter()
                    .map(|m| {
                        serde_json::json!({
                            "key": serde_json::from_str::<serde_json::Value>(&m.key_json)
                                .unwrap_or_else(|_| serde_json::Value::String(m.key_json.clone())),
                            "patch_line": m.line,
                            "patch": m.patch.as_ref().map(|p| p.display().to_string()),
                        })
                    })
                    .collect::<Vec<_>>(),
                "ambiguous": outcome.ambiguous,
                "protect": protect,
                "write_only": written,
                "refused": outcome
                    .novel
                    .iter()
                    .map(|n| {
                        serde_json::json!({
                            "key": serde_json::from_str::<serde_json::Value>(&n.key_json)
                                .unwrap_or_else(|_| serde_json::Value::String(n.key_json.clone())),
                            "field": n.field,
                            "patch_line": n.line,
                            "patch": n.patch.as_ref().map(|p| p.display().to_string()),
                            "near": n.near,
                        })
                    })
                    .collect::<Vec<_>>(),
                "protected": outcome
                    .kept
                    .iter()
                    .map(|k| {
                        serde_json::json!({
                            "key": serde_json::from_str::<serde_json::Value>(&k.key_json)
                                .unwrap_or_else(|_| serde_json::Value::String(k.key_json.clone())),
                            "field": k.field,
                            "patch_line": k.line,
                            "patch": k.patch.as_ref().map(|p| p.display().to_string()),
                        })
                    })
                    .collect::<Vec<_>>(),
                "dry_run": dry,
                "verified": verified,
                "added_fields": grew
                    .iter()
                    .map(|(f, n)| serde_json::json!({"field": f, "records": n}))
                    .collect::<Vec<_>>(),
                "removed_fields": shrank
                    .iter()
                    .map(|(f, n)| serde_json::json!({"field": f, "records": n}))
                    .collect::<Vec<_>>(),
                "ledger": ledger.as_ref().map(|l| l.display().to_string()),
                "changes": changes,
            })
        )?;
    } else if telling {
        // Without -o, --in-place or --dry-run the repaired records *are* the stdout, so the report
        // goes where it cannot spoil them.
        let w: &mut dyn Write = if in_place || to.is_some() || dry {
            out
        } else {
            err
        };
        // A replay writes what the campaign ended on rather than what it found, so the line says which of
        // the two the file was put back to; a reader of a campaign folder decides what to trust by it.
        let did = match (dry, undo.is_some(), forward) {
            (true, true, false) => "would restore",
            (true, true, true) => "would replay",
            (true, false, _) => "would repair",
            (false, true, false) => "restored",
            (false, true, true) => "replayed",
            (false, false, _) => "repaired",
        };
        let word = if outcome.applied.len() == 1 {
            "record"
        } else {
            "records"
        };
        // A campaign run prints one counts line per file it put back, and a page of them with no name
        // on any of them cannot be read as saying which file changed how much.
        let of_file = if whole {
            format!("{}: ", display_path(&target))
        } else {
            String::new()
        };
        // A record left alone because it names a corrected field twice writes nothing and is not
        // already right either, so it is said in the line that counts the run rather than only in
        // the JSON: it is how a round silently doing less than it was told first becomes visible.
        let mut tail = String::new();
        if outcome.repeated > 0 {
            let n = outcome.repeated;
            let noun = if n == 1 { "record" } else { "records" };
            tail.push_str(&format!(", {n} {noun} named a field twice"));
        }
        // A round kept to --no-add can refuse every field its patch named, which is the same
        // silence: the run said nothing about the record and wrote nothing into it either.
        if !outcome.novel.is_empty() {
            let n = outcome.novel.len();
            let noun = if n == 1 { "field" } else { "fields" };
            tail.push_str(&format!(", {n} {noun} refused"));
        }
        // The same silence has a second cause, and the fix is the other way round: a refused field
        // means the patch is wrong, a protected one means the run was told to leave the column be.
        if !outcome.kept.is_empty() {
            let n = outcome.kept.len();
            let noun = if n == 1 { "field" } else { "fields" };
            tail.push_str(&format!(", {n} {noun} protected"));
        }
        if verified {
            tail.push_str(", verified");
        }
        writeln!(
            w,
            "{of_file}{did} {} {word} of {} ({} already said so, {} not found, {} of several records{tail})",
            outcome.applied.len(),
            outcome.records,
            outcome.already,
            outcome.missing.len(),
            outcome.ambiguous.len(),
        )?;
        // A round that grew a name none of the records had is the damage no later read points out.
        // It is said before the list of records, which is where nobody looks at it in time.
        let moved = shape_moved(&grew, &shrank);
        if !moved.is_empty() {
            writeln!(w, "  {moved}")?;
        }
        let cap = named_limit();
        for x in outcome.applied.iter().take(cap) {
            let fields: Vec<String> = x
                .edits
                .iter()
                .map(|e| {
                    let text = |raw: &[u8]| String::from_utf8_lossy(raw).into_owned();
                    match &e.before {
                        None => format!("+{}={}", e.field, text(&e.after)),
                        _ if e.after.is_empty() => format!("-{}", e.field),
                        // The new value comes from the patch file, which a run reads as UTF-8; the old one
                        // was cut from the records file, which is not always written in that.
                        Some(held) => format!(
                            "{}: {} -> {}",
                            e.field,
                            outcome.codec.decode_lossy(held),
                            text(&e.after)
                        ),
                    }
                })
                .collect();
            writeln!(w, "  {} {}", x.line, fields.join(", "))?;
        }
        if outcome.applied.len() > cap {
            writeln!(w, "  … and {} more", outcome.applied.len() - cap)?;
        }
    }
    // What the run left unwritten because its records disagree with what it was handed. A field the
    // rules held back is missing from this: that is the run doing what it was told, not the patch
    // asking for something the file cannot answer.
    let unwritten = outcome.unwritten(handed);
    // A file whose every line was refused, or that found no key to write, has nothing to show for the
    // run; one that wrote its changes and refused a field has the changes.
    let nothing = outcome.took_nothing();
    let verb = match (dry, undo.is_some(), forward) {
        (true, true, false) => "would restore",
        (true, true, true) => "would replay",
        (true, false, _) => "would repair",
        (false, true, false) => "restored",
        (false, true, true) => "replayed",
        (false, false, _) => "repaired",
    };
    let row = repair_outcome_row(
        &target,
        &outcome,
        repair_inputs(&patches, &ledgers),
        verb,
        dry,
        handed,
        verified,
    );
    if !whole {
        if let Some(out) = report_at.as_deref() {
            let kind = if dry {
                "preview"
            } else if undo.is_some() {
                if forward {
                    "replay"
                } else {
                    "undo"
                }
            } else {
                "repair"
            };
            let report = single_report(
                kind,
                &key,
                rule,
                &patches,
                &ledgers,
                ledger.as_deref(),
                &others,
                row.clone(),
            );
            write_report_pair(&report, out)?;
        }
    }
    Ok(Run {
        code: if nothing || (strict && unwritten > 0) {
            1
        } else {
            0
        },
        unwritten,
        nothing,
        row: Some(row),
    })
}

/// Repairs each of the records files a run named, one write each, in the order it named them. The
/// options are handed to every file with one TARGET at a time put back on the end, which is how a
/// glob and the folder it stands for share a key, a rule and a ledger. The run closes with a count of
/// what it did with the files, since forty per-file reports say the code only by example. A check of
/// patch corrections hands every file the same list, so the run also names — once, rather than in each
/// report — the corrections no file of it holds, and fails on those. A file the run cannot write
/// refuses the whole command with 2, the way a campaign undo does; otherwise the run exits 1 when no
/// file took a correction, or — checking rather than writing — when any file still disagrees.
fn repair_targets(
    targets: &[PathBuf],
    ledgers: &[PathBuf],
    args: &[String],
    positions: &[usize],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Res<i32> {
    let report_at = report_option(args)?;
    if let Some(out) = &report_at {
        let mut guarded: Vec<&Path> = targets.iter().map(PathBuf::as_path).collect();
        guarded.extend(ledgers.iter().map(PathBuf::as_path));
        let extra: Vec<PathBuf> = option_values(args, "--patches")
            .into_iter()
            .chain(option_values(args, "--ledger"))
            .map(PathBuf::from)
            .collect();
        guarded.extend(extra.iter().map(PathBuf::as_path));
        guard_report_path(out, &guarded)?;
    }
    let each: Vec<String> = args
        .iter()
        .enumerate()
        .filter(|(i, _)| !positions.contains(i))
        .map(|(_, arg)| arg.clone())
        .collect();
    let checking = args.iter().any(|arg| arg == "--verify");
    let strict = args.iter().any(|arg| arg == "--strict");
    // A run of patches asks every file the same question, so the keys none of them holds is the run's
    // own finding, told once rather than in every report; a run reading its corrections from ledgers asks
    // each file about the rounds that file wrote, undo or replay alike, and a key one of them misses is
    // that file's business alone.
    let by_ledger = args
        .iter()
        .any(|arg| arg == "--revert" || arg == "--replay");
    let shared = !by_ledger;
    // A campaign keeps the rounds of every file of the run in the ledger it chose, so the ledgers are
    // read once here and handed to each file, rather than read again by every file of the folder.
    let rounds = match ledgers.is_empty() {
        true => None,
        false => Some(crate::repair::Rounds::read(ledgers).map_err(Fail)?),
    };
    let mut tally = Tally {
        strict,
        ..Default::default()
    };
    let mut gaps: Vec<String> = Vec::new();
    // The head of every refusal the run has told, so that one patch set handed to every file of a folder
    // is not answered with the same list once per file; the count of files it stopped closes the report.
    let mut told: Vec<String> = Vec::new();
    let mut report_rows: Vec<crate::report::Row> = Vec::new();
    let mut first = true;
    for named in targets {
        let mut run = each.clone();
        run.push(named.display().to_string());
        let mut miss = Vec::new();
        match repair_one(
            &run,
            out,
            err,
            true,
            shared.then_some(&mut miss),
            rounds.as_ref(),
        ) {
            Ok(one) => {
                if let Some(row) = one.row {
                    report_rows.push(row);
                }
                tally.unwritten += one.unwritten;
                // Sorted by what the file did, not by its code: under --strict a file that wrote its
                // corrections and refused one of them is not one that took nothing.
                if one.nothing {
                    tally.none += 1;
                } else {
                    tally.ok += 1;
                }
                if shared {
                    // Only a file the run read gets a vote. One that refused the command answered nothing
                    // about its keys, and folding its empty list in would erase the roll-up that says
                    // which correction no file of the run holds at all.
                    gaps = match first {
                        true => miss,
                        false => gaps
                            .into_iter()
                            .filter(|key| miss.iter().any(|k| k == key))
                            .collect(),
                    };
                    first = false;
                }
            }
            Err(Fail(m)) => {
                report_rows.push(crate::report::Row::new(
                    display_path(named),
                    crate::report::Status::Refused,
                    m.clone(),
                ));
                // The same sentence from the next file of the run is the same fact: one patch set handed
                // to every file says why it refused all of them in the same words, and a folder of two
                // hundred would otherwise print the list of disagreements two hundred times. The count of
                // files it stopped is what the report closes with.
                let head = m.lines().next().unwrap_or_default().to_string();
                if !told.contains(&head) {
                    let _ = writeln!(err, "verilume repair: {m}");
                    told.push(head);
                }
                tally.refused += 1;
            }
        }
    }
    // A run naming some of the files a campaign holds rounds of leaves the others standing, which is
    // the half of the report the next undo would otherwise have to work out for itself.
    let alone: Vec<String> = rounds
        .as_ref()
        .map(|have| have.files().to_vec())
        .unwrap_or_default()
        .iter()
        .filter(|held| !targets.iter().any(|t| crate::repair::same_file(held, t)))
        .map(|held| held.display().to_string())
        .collect();
    if !alone.is_empty() {
        let _ = writeln!(
            err,
            "left alone: the ledgers hold the rounds of {} as well",
            alone.join(", ")
        );
    }
    // The corrections no file of the run holds are the finding no report of a single file can make,
    // and they are why a folder where every file agrees can still leave the run at 1: a mistyped id,
    // or a record that went away, reads as clean for each file taken on its own.
    tally.gap = gaps.len();
    if !gaps.is_empty() && !json() {
        let _ = named(
            gaps.iter()
                .map(|key| format!("no file of this run holds: {key}")),
            gaps.len(),
            "  ",
            out,
        );
    }
    tally.tell(out, checking, targets.len());
    if let Some(out) = &report_at {
        let mut notices = Vec::new();
        if !alone.is_empty() {
            notices.push(format!("left alone: {}", alone.join(", ")));
        }
        if !gaps.is_empty() {
            let mut names: Vec<String> = gaps.iter().take(20).cloned().collect();
            if gaps.len() > 20 {
                names.push(format!("and {} more", gaps.len() - 20));
            }
            notices.push(format!(
                "{} corrections no file of this run holds: {}",
                gaps.len(),
                names.join(", ")
            ));
        }
        let report = campaign_report(args, notices, report_rows);
        write_report_pair(&report, out)?;
    }
    Ok(if tally.refused > 0 {
        2
    } else if if checking {
        tally.none > 0 || tally.gap > 0
    } else {
        // A correction no file of the run holds is one the round could not write anywhere, which is the
        // finding --strict exists for and no single file's report can tell.
        tally.ok == 0 || (strict && tally.unwritten + tally.gap > 0)
    } {
        1
    } else {
        0
    })
}

/// Writes every records file a campaign holds rounds of, one write each, in the order the ledgers first
/// name them, back to what its rounds found or forward to what they left — whichever way the command read
/// them, since the per-file run is dispatched with the same options it was given. Each file gets the report
/// the single-file run gives it, with its name in front, because a run that prints four counts lines has to
/// say which file each one counts, and the run closes with the count of files it settled against the ones it
/// could not reach. It refuses outright with 2 when one of its files cannot be read at all; otherwise it
/// exits 1 when a file was left standing, which is the whole campaign undone in none of them, and 0
/// otherwise. Which files the campaign is, and what leaves it standing, are the engine's answers —
/// [`crate::repair::campaign_plan`] and [`crate::repair::CampaignCounts`] — because the window puts the
/// same folder of rounds back over the same plan and must not disagree with the terminal about its
/// verdict; what lives here is the printing of it.
fn walk_campaign(
    rounds: &crate::repair::Rounds,
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Res<i32> {
    let report_at = report_option(args)?;
    if let Some(out) = &report_at {
        let mut guarded: Vec<&Path> = rounds.files().iter().map(PathBuf::as_path).collect();
        let extra: Vec<PathBuf> = option_values(args, "--revert")
            .into_iter()
            .chain(option_values(args, "--replay"))
            .map(PathBuf::from)
            .collect();
        guarded.extend(extra.iter().map(PathBuf::as_path));
        guard_report_path(out, &guarded)?;
    }
    let plan = crate::repair::campaign_plan(rounds);
    let each: Vec<String> = args
        .iter()
        .filter(|arg| *arg != "--all-files")
        .cloned()
        .collect();
    // The two modes read the codes of a single file the other way round. A write says 1 for a file it
    // had nothing left to change, so the files it did put back outvote that; a check says 1 for a file
    // that still disagrees, where one of those is enough for the campaign not to be clean. A file the
    // ledgers name but nobody can find leaves its rounds standing either way.
    let checking = each.iter().any(|arg| arg == "--verify");
    let strict = each.iter().any(|arg| arg == "--strict");
    let mut counts = crate::repair::CampaignCounts::default();
    let mut report_rows: Vec<crate::report::Row> = Vec::new();
    let notices: Vec<String> = Vec::new();
    for step in &plan {
        let Some(f) = step.at.clone() else {
            // A campaign whose outputs were archived or deleted leaves the ledger standing as the
            // record of what was done there, and which file cannot be reached is its useful half.
            let _ = writeln!(err, "skipped: {} is not there", display_path(&step.named));
            report_rows.push(crate::report::Row::new(
                display_path(&step.named),
                crate::report::Status::Refused,
                "the file the ledger names is not there",
            ));
            counts.missing += 1;
            continue;
        };
        let mut run = each.clone();
        run.push(f.display().to_string());
        match repair_one(&run, out, err, true, None, Some(rounds)) {
            Ok(one) => {
                if let Some(row) = one.row {
                    report_rows.push(row);
                }
                counts.unwritten += one.unwritten;
                // Sorted by what the file did, not by its code: under --strict a file that wrote its
                // corrections and refused one of them is not one that took nothing.
                if one.nothing {
                    counts.nothing += 1;
                } else {
                    counts.settled += 1;
                }
            }
            Err(Fail(m)) => {
                report_rows.push(crate::report::Row::new(
                    display_path(&f),
                    crate::report::Status::Refused,
                    m.clone(),
                ));
                let _ = writeln!(err, "verilume repair: {m}");
                counts.refused += 1;
            }
        }
    }
    // The engine counts the files and this prints them: a run of forty reports needs the one line that
    // says what the forty came to, and the words are the command line's own.
    let tally = Tally {
        ok: counts.settled,
        none: counts.nothing,
        gone: counts.missing,
        refused: counts.refused,
        unwritten: counts.unwritten,
        strict,
        ..Default::default()
    };
    tally.tell(out, checking, plan.len());
    if let Some(out) = &report_at {
        let report = campaign_report(args, notices, report_rows);
        write_report_pair(&report, out)?;
    }
    Ok(counts.code(checking, strict))
}

/// Applies the folder of patches a reconciliation cut: `--patch-dir DIR` pairs each patch in DIR with the
/// records file it is named for and runs that file's repair alone, which is how the three files of a
/// campaign drift are answered without handing two thousand files every patch. Each file gets the report
/// the single-file run gives it, with its name in front, because a run printing four counts lines has to
/// say which file each one counts, and the run closes with the files it asked, the ones no patch answered
/// and the ones it could not pair. A pairing the folder cannot make is refused with both sides named — two
/// patches of one name, or two records files of one name — since the wrong patch writes a real value into
/// the wrong record, which is the damage no later report undoes. A patch no file of the run answers is
/// named rather than dropped. The run exits 2 when a file could not be paired or refused what it was
/// handed, 1 when it wrote nothing or — checking — when any file it asked disagreed, and 0 otherwise.
fn repair_paired(
    dir: &Path,
    targets: &[PathBuf],
    args: &[String],
    positions: &[usize],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Res<i32> {
    let each: Vec<String> = without_opt(
        &args
            .iter()
            .enumerate()
            .filter(|(i, _)| !positions.contains(i))
            .map(|(_, arg)| arg.clone())
            .collect::<Vec<_>>(),
        "--patch-dir",
    );
    let checking = args.iter().any(|arg| arg == "--verify");
    let strict = args.iter().any(|arg| arg == "--strict");
    // The folder's patches, under the name each one answers. A patch of records is what reads as one:
    // a campaign folder left beside the records holds the notes a person wrote there too.
    let read = std::fs::read_dir(dir).map_err(|e| Fail(format!("“{}”: {e}", display_path(dir))))?;
    let mut found: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    found.sort();
    let report_at = report_option(args)?;
    if let Some(out) = &report_at {
        let mut guarded: Vec<&Path> = targets.iter().map(PathBuf::as_path).collect();
        guarded.extend(found.iter().map(PathBuf::as_path));
        guard_report_path(out, &guarded)?;
    }
    let mut holds: std::collections::HashMap<String, Vec<PathBuf>> =
        std::collections::HashMap::new();
    for p in &found {
        if let Some(stem) = p
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(patch_answers)
        {
            holds.entry(stem).or_default().push(p.clone());
        }
    }
    // How many files of the run answer one name, because a patch of that name would have to choose.
    let mut named: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for t in targets {
        *named.entry(crate::repair::patch_stem(t)).or_insert(0) += 1;
    }
    let mut tally = Tally {
        strict,
        ..Default::default()
    };
    // How many files the folder answered, because a check that asked none verified nothing, and a folder
    // that answered none is the run that asked for the wrong thing.
    let mut paired = 0;
    // Every patch the folder was asked about, paired or not, because a patch this run refused is not one
    // that no file wanted — the refusal already said what was wrong with it.
    let mut handed: Vec<PathBuf> = Vec::new();
    let mut report_rows: Vec<crate::report::Row> = Vec::new();
    for t in targets {
        let stem = crate::repair::patch_stem(t);
        let Some(patches) = holds.get(&stem) else {
            // The folder holds the patches of the files that drifted, and a file that never drifted was
            // never asked about: counting it among the files that took nothing would read as a refusal.
            report_rows.push(crate::report::Row::new(
                display_path(t),
                crate::report::Status::Cancelled,
                "no patch in this folder answers this file",
            ));
            tally.unpatched += 1;
            continue;
        };
        if patches.len() != 1 || named[&stem] != 1 {
            let both: Vec<String> = patches.iter().map(|p| display_path(p)).collect();
            // Which half of the pairing is the crowded one changes what the person has to fix, so the
            // line says the side that is: a folder holding two corrections of one name, or a run naming
            // two files that answer to one name.
            let why = if patches.len() != 1 {
                format!("{} patches answer that name", patches.len())
            } else {
                format!("{} files of this run share that name", named[&stem])
            };
            let _ = writeln!(
                err,
                "verilume repair: “{}” cannot be paired with {}: {why}, so give the run \
                 --patches for each file",
                display_path(t),
                both.join(" and ")
            );
            report_rows.push(crate::report::Row::new(
                display_path(t),
                crate::report::Status::Refused,
                format!("cannot be paired with {}: {why}", both.join(" and ")),
            ));
            tally.refused += 1;
            handed.extend(patches.iter().cloned());
            continue;
        }
        paired += 1;
        handed.push(patches[0].clone());
        let mut run = each.clone();
        run.push("--patches".to_string());
        run.push(patches[0].display().to_string());
        run.push(t.display().to_string());
        match repair_one(&run, out, err, true, None, None) {
            Ok(one) => {
                if let Some(row) = one.row {
                    report_rows.push(row);
                }
                tally.unwritten += one.unwritten;
                // Sorted by what the file did, not by its code: under --strict a file that wrote its
                // corrections and refused one of them is not one that took nothing.
                if one.nothing {
                    tally.none += 1;
                } else {
                    tally.ok += 1;
                }
            }
            Err(Fail(m)) => {
                report_rows.push(crate::report::Row::new(
                    display_path(t),
                    crate::report::Status::Refused,
                    m.clone(),
                ));
                let _ = writeln!(err, "verilume repair: {m}");
                tally.refused += 1;
            }
        }
    }
    // A patch whose file this run does not name is the answer left unwritten, and the next audit says so
    // again — so it is named, the way the ledgers' leftover files are.
    let left: Vec<String> = found
        .iter()
        .filter(|p| !handed.contains(p))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| patch_answers(n).is_some())
        })
        .map(|p| display_path(p))
        .collect();
    if !left.is_empty() {
        let _ = writeln!(err, "no file of this run answers: {}", left.join(", "));
    }
    if paired == 0 && tally.refused == 0 {
        let _ = writeln!(
            err,
            "“{}” holds no patch of a file this run names",
            display_path(dir)
        );
    }
    tally.tell(out, checking, targets.len());
    if let Some(out) = &report_at {
        let mut notices = Vec::new();
        if !left.is_empty() {
            notices.push(format!("no file of this run answers: {}", left.join(", ")));
        }
        if paired == 0 && tally.refused == 0 {
            notices.push(format!(
                "{} holds no patch of a file this run names",
                display_path(dir)
            ));
        }
        let report = campaign_report(args, notices, report_rows);
        write_report_pair(&report, out)?;
    }
    let incomplete = if checking {
        // A check that asked nothing verified nothing, which is not the same answer as a clean folder.
        tally.none > 0 || paired == 0
    } else {
        tally.ok == 0 || (strict && tally.unwritten > 0)
    };
    Ok(if tally.refused > 0 {
        2
    } else {
        i32::from(incomplete)
    })
}

/// What a run over several records files did with them, counted: the files it settled, the ones that
/// took nothing or did not agree, the ones it could not find, the ones that refused, and the
/// corrections none of them holds.
#[derive(Default)]
struct Tally {
    ok: usize,
    none: usize,
    gone: usize,
    refused: usize,
    gap: usize,
    /// The files a folder of patches was asked about and answered none — counted apart from the files
    /// that were asked and took nothing, because the first is what a campaign looks like and the second
    /// is what a round that did its work elsewhere looks like.
    unpatched: usize,
    /// The corrections the files would not take because their records disagree with the patch, summed
    /// over them, and whether the run was asked to treat one of those as a failure. A folder of a
    /// hundred files is checked for that by a line, not by reading a hundred reports.
    unwritten: usize,
    strict: bool,
}

impl Tally {
    /// The exit code said in a line, because forty per-file reports state it only by example and
    /// nobody counts forty of them by eye. A `--json` run is told nothing: its output is one record
    /// per file, and a sentence among them is a parse error.
    fn tell(&self, out: &mut dyn Write, checking: bool, total: usize) {
        if json() || total < 2 {
            return;
        }
        let (good, bad) = if checking {
            ("say what their corrections say", "do not")
        } else {
            ("took a change or already had it", "took nothing")
        };
        let mut line = format!("{total} records files: {} {good}", self.ok);
        if self.none > 0 {
            line += &format!(", {} {bad}", self.none);
        }
        if self.gone > 0 {
            line += &format!(", {} not there", self.gone);
        }
        if self.refused > 0 {
            line += &format!(", {} refused", self.refused);
        }
        if self.unpatched > 0 {
            line += &format!(", {} had no patch here", self.unpatched);
        }
        if self.gap > 0 {
            line += &format!(
                ", {} correction{} none of them holds",
                self.gap,
                if self.gap == 1 { "" } else { "s" }
            );
        }
        if self.strict && self.unwritten > 0 {
            line += &format!(
                ", {} correction{} the records would not take",
                self.unwritten,
                if self.unwritten == 1 { "" } else { "s" }
            );
        }
        let _ = writeln!(out, "{line}");
    }
}

/// The records-file name a patch file answers: `x.patch.jsonl` and `x.patch-2.jsonl` both say `x`, because
/// the `-2` is the folder's way of naming two files that share a name rather than part of either name. A
/// file that does not read as a patch of records — the records file itself, a notes file, a patch of a name
/// no file answers — says None, so the folder can hold other things beside the campaign's patches. The name
/// is kept as spelled, because a folder on a case-sensitive file system can hold `A.patch.jsonl` beside
/// `a.patch.jsonl` for two files whose records differ, and a run that matched them loosely would write one
/// file's corrections into the other.
fn patch_answers(file_name: &str) -> Option<String> {
    let stem = Path::new(file_name)
        .file_stem()?
        .to_string_lossy()
        .into_owned();
    let (base, tail) = stem.rsplit_once(".patch")?;
    let second = match tail.strip_prefix('-') {
        Some(k) => !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    };
    (!base.is_empty() && (tail.is_empty() || second)).then(|| base.to_string())
}

/// `args` without `opt` and the value it names, which is how a walk over several files hands them the
/// options that belong to a file and keeps back the one that told this run which file gets which patch.
fn without_opt(args: &[String], opt: &str) -> Vec<String> {
    let mut kept = Vec::with_capacity(args.len());
    let mut skip = false;
    for arg in args {
        if skip {
            skip = false;
            continue;
        }
        if arg == opt {
            skip = true;
            continue;
        }
        kept.push(arg.clone());
    }
    kept
}

/// Reads the ledgers a repair campaign wrote and says what each one holds, without opening the
/// records file: an audit judges a round by what it recorded, not by what the file says now. With
/// `--merge` the rounds add up into one ledger instead, which is what lets the files of a campaign
/// that finished be archived together. With `--files` the ledgers are read as a campaign rather than
/// as rounds, and each records file they name is opened and asked whether it still says what its
/// newest round left there — which is the half an audit cannot see, because a file can be edited,
/// replaced or deleted after the round that recorded it.
fn cmd_ledger(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &[
            "--merge",
            "--force",
            "--files",
            "--quiet",
            "--all-findings",
            "--merge-patch",
        ],
        &[
            "-o",
            "--output",
            "-r",
            "--recursive",
            "--names",
            "--except",
            "--patch-dir",
        ],
    )?;
    SAY_ALL.with(|s| s.set(a.flag(&["--all-findings"])));
    // The patches a walk writes are read by the repair run the report prints, so what a null of one
    // means has to be decided once, here, rather than left to whoever applies the folder.
    let merge = a.flag(&["--merge-patch"]);
    let files = file_list(
        &a.rest,
        a.opt(&["-r", "--recursive"]),
        a.opt(&["--names"]),
        a.opt(&["--except"]),
        err,
    )?;
    if files.is_empty() {
        return fail("needs LEDGER, the file --ledger wrote");
    }
    let word = |k: u64, one: &str, many: &str| {
        if k == 1 {
            one.to_string()
        } else {
            many.to_string()
        }
    };
    // Ledger stamps count milliseconds since the epoch, the clock's keys since 0000-03-01.
    let at = |ms: u64| {
        timestamp::format_key(
            ms as i64 + timestamp::days_from_civil(1970, 1, 1) * 86_400_000,
            true,
            true,
        )
    };
    let mut records = 0u64;
    if a.opt(&["--patch-dir"]).is_some() && !a.flag(&["--files"]) {
        return fail("--patch-dir writes the patches of the drift only --files finds: add --files");
    }
    if merge && a.opt(&["--patch-dir"]).is_none() {
        return fail(
            "--merge-patch writes the nulls of the patches --patch-dir writes: add --patch-dir",
        );
    }
    // A run of one ledger prints one report, and a merge prints the ledger it wrote, so there is no
    // file with nothing to report to pass by. The walk is the only shape the option means.
    if a.flag(&["--quiet"]) && !a.flag(&["--files"]) {
        return fail(
            "--quiet passes by the files of a --files walk that agree with their rounds: add --files",
        );
    }
    // The rounds of a campaign say what they left each records file saying, and a folder asks that
    // question as a whole: a hand edit, a replaced output or a deleted file after the round that
    // recorded it leaves the ledger standing as the only witness, which is what a reconciliation
    // catches and no per-file check of one round's patches can see.
    if a.flag(&["--files"]) {
        if a.flag(&["--merge"]) {
            return fail("--files reads the ledgers and --merge writes one: choose which");
        }
        if a.opt(&["-o", "--output"]).is_some() {
            return fail("-o OUT is for --merge: the file --files writes is named by --patch-dir");
        }
        // A reconciliation that ends in a finding leaves the correction to be rebuilt by hand, and the
        // rounds already hold it: every field they left each drifting record saying. So the finding can
        // come with the patch that answers it, in the same shape --patch takes.
        // --merge is refused above: a run cannot both write a ledger and read one, so the only shape
        // this option is asked in is the reconciliation of a campaign.
        let into = match a.opt(&["--patch-dir"]) {
            Some("") => {
                return fail("--patch-dir needs a folder to write the patches into");
            }
            Some(dir) => Some(PathBuf::from(dir)),
            None => None,
        };
        let force = a.flag(&["--force"]);
        // The files that agree with their rounds are the ones with nothing to say. --json is untouched
        // either way: its rows are the record of the walk rather than the report of it.
        let quiet = a.flag(&["--quiet"]);
        let got = crate::repair::campaign_state(&files).map_err(Fail)?;
        if got.files.is_empty() {
            return fail("the ledgers name no records file, so there is nothing to reconcile");
        }
        let counts = |s: &crate::repair::FileState| {
            format!(
                "“{}”: {} {}, {} {}, {} {}, {} {}",
                display_path(&s.file),
                s.rounds,
                word(s.rounds, "round", "rounds"),
                s.entries,
                word(s.entries, "entry", "entries"),
                s.records,
                word(s.records, "record", "records"),
                s.changes,
                word(s.changes, "change", "changes")
            )
        };
        let mut settled = 0usize;
        let mut drift = 0usize;
        let mut gone = 0usize;
        let mut refused = 0usize;
        let mut patched = 0usize;
        let mut unwritten = 0usize;
        // How many fields the patches of this walk take out with a null, because a folder applied by one
        // command has to be handed the command that reads those nulls, the way it is handed the key.
        let mut carried = 0usize;
        // Two records files of one campaign can share a name across folders, and one stem cannot hold
        // two patches, so the names handed out are kept for the run the way --out-dir keeps them.
        let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
        // A command a person copies has to be the command this campaign needs. The patches carry their
        // keys as the rounds spelled them, and a run reading them by `id` alone finds the wrong record —
        // or two of them, which it refuses — once a campaign was keyed by more than one field.
        let keyed = match got.key.as_slice() {
            [one] if one == crate::repair::DEFAULT_KEY => String::new(),
            fields => format!(" --key {}", fields.join(",")),
        };
        for state in &got.files {
            let where_ = counts(state);
            // Whether the file still says what its rounds left, whether what it says instead is what an
            // undo left there, and the patch that answers the drift when a folder was named to cut one
            // into. The asking is the engine's, so a window that reconciles the same campaign reads the
            // same finding rather than a second wording of it.
            let ask = crate::repair::ReconAsk {
                ledgers: &files,
                key: &got.key,
                into: into.as_deref(),
                force,
                merge,
                every: say_all(),
            };
            let found = crate::repair::reconcile_file(state, &ask, &mut used);
            let Some(target) = found.target else {
                // A campaign that archived its outputs leaves the ledger as the record of a file no
                // longer here. Saying so is the useful half of the report; the counts above it say
                // what the rounds did there.
                gone += 1;
                if json() {
                    writeln!(
                        out,
                        "{}",
                        serde_json::json!({
                            "file": display_path(&state.file),
                            "rounds": state.rounds,
                            "entries": state.entries,
                            "records": state.records,
                            "changes": state.changes,
                            "there": false,
                        })
                    )?;
                } else {
                    writeln!(out, "{where_} — the file is not there")?;
                }
                continue;
            };
            let Some(check) = found.check else {
                {
                    // A file this run cannot open is a file this run cannot vouch for, which is not
                    // the same finding as a file that says something else.
                    let why = found.refused.unwrap_or_default();
                    refused += 1;
                    if json() {
                        writeln!(
                            out,
                            "{}",
                            serde_json::json!({
                                "file": display_path(&state.file),
                                "rounds": state.rounds,
                                "entries": state.entries,
                                "records": state.records,
                                "changes": state.changes,
                                "there": true,
                                "refused": why,
                            })
                        )?;
                    } else {
                        writeln!(out, "{where_} — it cannot be read: {why}")?;
                    }
                    continue;
                }
            };
            let bad = check.wrong.len();
            let lost = check.absent.len();
            if check.is_ok() {
                settled += 1;
                if json() {
                    writeln!(
                        out,
                        "{}",
                        serde_json::json!({
                            "file": display_path(&state.file),
                            "rounds": state.rounds,
                            "entries": state.entries,
                            "records": state.records,
                            "changes": state.changes,
                            "there": true,
                            "ok": true,
                        })
                    )?;
                } else if !quiet {
                    writeln!(out, "{where_} — holds what its rounds left")?;
                }
                continue;
            }
            drift += 1;
            let undone = found.undone;
            let patch = found.patch;
            let (at, wrote, held, taken, why) = match patch.as_ref().map(Result::as_ref) {
                Some(Ok(Some(p))) => (
                    Some(display_path(&p.at).to_string()),
                    Some(p.records),
                    Some(p.held_back),
                    Some(p.removals),
                    None,
                ),
                Some(Ok(None)) => (None, None, None, None, None),
                Some(Err(w)) => (None, None, None, None, Some(w.clone())),
                None => (None, None, None, None, None),
            };
            if at.is_some() {
                patched += 1;
            }
            carried += taken.unwrap_or_default();
            // Counted apart from a file that could not be read: the file was read and its drift stands,
            // and what failed is the patch the run was asked to write into a folder that has one.
            if why.is_some() {
                unwritten += 1;
            }
            if json() {
                let mut row = serde_json::json!({
                    "file": display_path(&state.file),
                    "rounds": state.rounds,
                    "entries": state.entries,
                    "records": state.records,
                    "changes": state.changes,
                    "there": true,
                    "ok": false,
                    "undone": undone,
                    // The key the patch's records are found by, which is the half a script cannot read
                    // off the patch folder and needs to build the run the report prints.
                    "key": got.key,
                    "says_otherwise": check.wrong,
                    "drift": drift_json(&check.drifted),
                    "not_in_file": check.absent.iter().map(|f| &f.key_json).collect::<Vec<_>>(),
                });
                if let (Some(_), Some(row)) = (&into, row.as_object_mut()) {
                    row.insert("patch".into(), at.clone().into());
                    row.insert("patched".into(), serde_json::json!(wrote));
                    row.insert("patch_holds_back".into(), serde_json::json!(held));
                    row.insert("patch_removals".into(), serde_json::json!(taken));
                    if let Some(why) = why.clone() {
                        row.insert("patch_refused".into(), why.into());
                    }
                }
                writeln!(out, "{row}")?;
                continue;
            }
            // "1 record says otherwise" and "3 records say otherwise" are one sentence with two
            // endings, and a report a campaign reads aloud should read as prose.
            let says = |n: usize| {
                format!(
                    "{n} {} {} otherwise",
                    word(n as u64, "record", "records"),
                    if n == 1 { "says" } else { "say" }
                )
            };
            let parts = match (bad, lost) {
                (0, n) => format!("{n} not in the file"),
                (n, 0) => says(n),
                (n, m) => format!("{}, {m} not in the file", says(n)),
            };
            // Said as a finding about the file rather than an accusation: a campaign that was undone
            // on purpose and one whose output was replaced by an older copy look the same from here.
            let tail = if undone {
                "; it says what the rounds found there, which is what an undo leaves"
            } else {
                ""
            };
            writeln!(out, "{where_} — {parts}{tail}")?;
            let _ = named(
                check.drifted.iter().map(|d| {
                    format!(
                        "says otherwise: {} {}: {}, not {}",
                        d.key, d.field, d.says, d.meant
                    )
                }),
                bad,
                "  ",
                out,
            );
            let _ = named(
                check
                    .absent
                    .iter()
                    .map(|f| format!("not in the file: {}", f.key_json)),
                lost,
                "  ",
                out,
            );
            let found = display_path(&target);
            // A patch finds its record by key, so a record the file lost is beyond it whichever way the
            // nulls are read; a field the rounds took out is beyond an ordinary patch only, because a
            // patch of values has no way to say that a field is to go.
            let beyond = if merge {
                "a record gone"
            } else {
                "a record gone or a field taken out"
            };
            match (&at, &why) {
                (Some(p), _) => {
                    let n = wrote.unwrap_or(0);
                    // A null of a patch is the field to take out only to a run that was told, so the
                    // option that says so travels with the command the report prints, the way the key
                    // the rounds were keyed by does.
                    let merged = match taken {
                        Some(k) if k > 0 => " --merge-patch",
                        _ => "",
                    };
                    // Named as the command the merge names its undo with, because the patch is only the
                    // middle of an answer and a report a campaign reads should hand back the whole of it.
                    writeln!(
                        out,
                        "  put {} {} back with: verilume-cli repair {found} --patches \
                         {p}{merged}{keyed} --in-place",
                        n,
                        word(n as u64, "record", "records")
                    )?;
                    // A round that took a field out left nothing for a patch to say, so the patch is
                    // honest about being narrower than the round.
                    if let Some(m) = held.filter(|m| *m > 0) {
                        writeln!(
                            out,
                            "  {m} {}, which only an undo takes out again",
                            word(m as u64, "field", "fields")
                        )?;
                    }
                    // Read the other way, the same fields are the answer rather than the gap, and the
                    // report says which of them the patch carries.
                    if let Some(k) = taken.filter(|k| *k > 0) {
                        writeln!(
                            out,
                            "  {k} {}, which the patch takes out with a null",
                            word(k as u64, "field", "fields")
                        )?;
                    }
                }
                (None, Some(w)) => writeln!(out, "  no patch written: {w}")?,
                (None, None) if into.is_some() => writeln!(
                    out,
                    "  no patch to write: what the file disagrees about is {beyond}"
                )?,
                _ => {}
            }
            // Where the drift is more than this patch carries — a record the file lost, or the fields an
            // ordinary patch has no way to name — the run that answers the whole of it reads the same
            // ledger forward instead of asking a patch file.
            if held.unwrap_or_default() > 0 || lost > 0 || undone {
                let each: Vec<String> = files
                    .iter()
                    .map(|l| format!("--replay {}", display_path(l)))
                    .collect();
                writeln!(
                    out,
                    "  put back everything the rounds left with: verilume-cli repair {found} {} \
                     --in-place",
                    each.join(" ")
                )?;
            }
        }
        if got.files.len() > 1 && !json() {
            let mut line = format!(
                "{} records files: {settled} hold what their rounds left",
                got.files.len()
            );
            if drift > 0 {
                line += &format!(", {drift} do not");
            }
            if gone > 0 {
                line += &format!(", {gone} not there");
            }
            if refused > 0 {
                line += &format!(", {refused} refused");
            }
            if patched > 0 {
                line += &format!(
                    ", {patched} {}",
                    word(patched as u64, "patch written", "patches written")
                );
            }
            if unwritten > 0 {
                line += &format!(
                    ", {unwritten} {} refused",
                    word(unwritten as u64, "patch", "patches")
                );
            }
            writeln!(out, "{line}")?;
        }
        // A folder of patches is one answer to one drift, so it is applied by one command rather than by
        // copying a line per file: which patch belongs to which file is the folder's own naming, and the
        // files it answers are the run's to name, which is why the TARGETs are left to be spelled out.
        if patched > 0 && !json() {
            if let Some(into) = &into {
                // The folder is one answer read by one command, so the reading its nulls ask for is said
                // once here too rather than left to be found in the per-file lines.
                let merged = if carried > 0 { " --merge-patch" } else { "" };
                writeln!(
                    out,
                    "  put them all back with: verilume-cli repair TARGET... --patch-dir \
                     {}{merged} --in-place",
                    display_path(into)
                )?;
            }
        }
        // A patch the run would not write is an error of the run rather than a finding about the file,
        // which is the same code a file it could not read gets.
        return Ok(if refused + unwritten > 0 {
            2
        } else {
            i32::from(drift + gone > 0)
        });
    }
    if a.flag(&["--merge"]) {
        let Some(where_) = a.opt(&["-o", "--output"]) else {
            return fail("--merge writes a ledger, which -o OUT names");
        };
        let got = crate::repair::merge_ledgers(&files, Path::new(where_), a.flag(&["--force"]))
            .map_err(Fail)?;
        if json() {
            let rec = serde_json::json!({
                "merged": display_path(Path::new(where_)),
                "records": got.records,
                "changes": got.changes,
                "folded": got.folded,
                "key": got.key,
                "file": got.target.as_ref().map(|t| display_path(t)),
                "there": got.target.as_ref().is_some_and(|t| t.exists()),
                "files": got.files.iter().map(|p| display_path(p)).collect::<Vec<_>>(),
                "first_at": got.first_at,
                "last_at": got.last_at,
                "from": got.from.iter().map(|p| display_path(p)).collect::<Vec<_>>(),
            });
            writeln!(out, "{rec}")?;
            return Ok(if got.records == 0 { 1 } else { 0 });
        }
        let ledgers = got.from.len();
        writeln!(
            out,
            "“{}”: merged {ledgers} {}, {} {}, {} {}",
            display_path(Path::new(where_)),
            word(ledgers as u64, "ledger", "ledgers"),
            got.records,
            word(got.records, "record", "records"),
            got.changes,
            word(got.changes, "change", "changes")
        )?;
        let from: Vec<String> = got.from.iter().map(|p| display_path(p)).collect();
        writeln!(out, "  from: {}", from.join(", "))?;
        match &got.target {
            None => writeln!(out, "  repaired: the ledgers do not say")?,
            Some(t) => {
                let where_ = display_path(t);
                match std::fs::metadata(t) {
                    Ok(m) => writeln!(
                        out,
                        "  repaired: {where_} (there, {})",
                        human_bytes(m.len())
                    )?,
                    Err(_) => writeln!(out, "  repaired: {where_} (not found here)")?,
                }
            }
        }
        if got.key.is_empty() {
            writeln!(out, "  key: not recorded")?;
        } else {
            writeln!(out, "  key: {}", got.key.join(", "))?;
        }
        // A campaign's merged ledger can speak for a folder of records files, and the line above,
        // naming only the first, would read as though it stood for all of them. One file is not a
        // folder, and a slice past it is empty rather than absent.
        if got.files.len() > 1 {
            let more: Vec<String> = got.files[1..].iter().map(|p| display_path(p)).collect();
            writeln!(out, "  also holds the rounds of: {}", more.join(", "))?;
        }
        match (got.first_at, got.last_at) {
            (None, _) => writeln!(out, "  written: the entries carry no time")?,
            (Some(f), Some(l)) if l != f => writeln!(out, "  written: {} to {} UTC", at(f), at(l))?,
            (Some(f), _) => writeln!(out, "  written: {} UTC", at(f))?,
        }
        if got.folded > 0 {
            writeln!(
                out,
                "  folded: {} {} changed again by a later round, which the file states once",
                got.folded,
                word(got.folded, "record", "records")
            )?;
        }
        // One write puts one file back, so a merged ledger that speaks for several names the command
        // for each of them rather than one that would quietly leave the rest standing. The command
        // that walks them all is worth copying first, since a campaign usually ends as a whole. Both
        // lines end in --in-place, because a command a person copies is meant to write: without it the
        // run prints the put-back records to the console and leaves the file standing.
        if got.records > 0 {
            if got.files.len() > 1 {
                let merged = display_path(Path::new(where_));
                writeln!(
                    out,
                    "  undo all with: verilume-cli repair --revert {merged} --all-files --in-place"
                )?;
                writeln!(
                    out,
                    "  redo all with: verilume-cli repair --replay {merged} --all-files --in-place"
                )?;
            }
            for t in &got.files {
                let rounds = display_path(t);
                writeln!(
                    out,
                    "  undo with: verilume-cli repair {rounds} --revert {where_} --in-place"
                )?;
            }
        }
        return Ok(if got.records == 0 { 1 } else { 0 });
    }
    for (n, path) in files.iter().enumerate() {
        let got = crate::repair::audit(path).map_err(Fail)?;
        records += got.records;
        if json() {
            let rec = serde_json::json!({
                "ledger": display_path(path),
                "entries": got.entries,
                "records": got.records,
                "changes": got.changes,
                "key": got.key,
                "file": got.target.as_ref().map(|t| display_path(t)),
                "there": got.target.as_ref().is_some_and(|t| t.exists()),
                "files": got.files.iter().map(|p| display_path(p)).collect::<Vec<_>>(),
                "first_at": got.first_at,
                "last_at": got.last_at,
                "from_file_date": got.dated_from_file,
                "repeated": got.repeated,
                "fields": got
                    .fields
                    .iter()
                    .map(|f| {
                        serde_json::json!({ "field": f.name, "changes": f.changes,
                                            "added": f.added, "removed": f.removed })
                    })
                    .collect::<Vec<_>>(),
                "refused": got.refused.iter().take(named_limit()).collect::<Vec<_>>(),
                "refused_more": got.refused.len().saturating_sub(named_limit()),
            });
            writeln!(out, "{rec}")?;
            continue;
        }
        writeln!(
            out,
            "“{}”: {} {}, {} {}, {} {}",
            display_path(path),
            got.entries,
            word(got.entries, "entry", "entries"),
            got.records,
            word(got.records, "record", "records"),
            got.changes,
            word(got.changes, "change", "changes")
        )?;
        match &got.target {
            None => writeln!(out, "  repaired: the ledger does not say")?,
            Some(t) => {
                let where_ = display_path(t);
                match std::fs::metadata(t) {
                    Ok(m) => writeln!(
                        out,
                        "  repaired: {where_} (there, {})",
                        human_bytes(m.len())
                    )?,
                    Err(_) => writeln!(out, "  repaired: {where_} (not found here)")?,
                }
            }
        }
        // One ledger can hold the rounds of a folder of records files, which the line above, naming
        // only the first, would otherwise read as though it stood for all of them. A ledger of one file
        // has no rest to name, and an empty list reads as a folder with a blank member.
        if got.files.len() > 1 {
            let more: Vec<String> = got.files[1..].iter().map(|p| display_path(p)).collect();
            writeln!(out, "  also holds the rounds of: {}", more.join(", "))?;
        }
        if got.key.is_empty() {
            writeln!(out, "  key: not recorded")?;
        } else {
            writeln!(out, "  key: {}", got.key.join(", "))?;
        }
        match (got.first_at, got.last_at) {
            (None, _) => writeln!(out, "  written: the entries carry no time")?,
            (Some(f), Some(l)) if !got.dated_from_file && l != f => {
                writeln!(out, "  written: {} to {} UTC", at(f), at(l))?
            }
            (Some(f), _) => writeln!(out, "  written: {} UTC", at(f))?,
        }
        if got.fields.is_empty() {
            writeln!(out, "  fields: none")?;
        } else {
            let fields: Vec<String> = got
                .fields
                .iter()
                .map(|f| {
                    let how = match (f.added, f.removed) {
                        (0, 0) => String::new(),
                        (a, 0) => format!(" ({a} added)"),
                        (0, r) => format!(" ({r} removed)"),
                        (a, r) => format!(" ({a} added, {r} removed)"),
                    };
                    format!("{} {}{}", f.name, f.changes, how)
                })
                .collect();
            writeln!(out, "  fields: {}", fields.join(", "))?;
        }
        if got.repeated > 0 {
            writeln!(
                out,
                "  {} {} changed again by a later entry, which an undo takes from the oldest one",
                got.repeated,
                word(got.repeated, "record is", "records are")
            )?;
        }
        named(
            got.refused.iter().map(|line| format!("unreadable: {line}")),
            got.refused.len(),
            "  ",
            out,
        )?;
        if files.len() > 1 && n + 1 < files.len() {
            writeln!(out)?;
        }
    }
    Ok(if records == 0 { 1 } else { 0 })
}

/// Writes `range` of `buf` (with line 1 first when `header` and the range starts later): as it
/// is to a file, decoded to UTF-8 on the console.
fn write_slice(
    buf: &TextBuf,
    range: std::ops::Range<u64>,
    header: bool,
    to: Option<&str>,
    out: &mut dyn Write,
) -> Res<i32> {
    let codec = buf.codec;
    let bom = codec.bom_len as u64;
    let header = if header && range.start > bom {
        crate::filter::line_end_at(buf, bom).map(|e| bom..e)
    } else {
        None
    };
    let raw = to.is_some() || codec.enc == crate::encoding::Encoding::Utf8;
    with_output(to, out, |w| {
        if to.is_some() && bom > 0 {
            w.write_all(
                &buf.read(0..bom)
                    .ok_or_else(|| Fail("could not read the file".into()))?,
            )?;
        }
        let mut copy = |r: std::ops::Range<u64>| -> Res<()> {
            let r = r.start.max(bom)..r.end;
            let mut err = None;
            buf.for_each_chunk(r, |_, b| {
                let res = if raw {
                    w.write_all(b)
                } else {
                    w.write_all(codec.decode_lossy(b).as_bytes())
                };
                match res {
                    Ok(()) => true,
                    Err(e) => {
                        err = Some(e);
                        false
                    }
                }
            })
            .ok_or_else(|| Fail("could not read the file".into()))?;
            match err {
                Some(e) => Err(e.into()),
                None => Ok(()),
            }
        };
        if let Some(h) = header {
            copy(h)?;
        }
        copy(range.clone())
    })?;
    Ok((range.start >= range.end) as i32)
}

fn cmd_head_tail(args: &[String], out: &mut dyn Write, head: bool) -> Res<i32> {
    let a = Args::parse(args, &[], &["-n", "--lines", "-o", "--output"])?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let n: u64 = match a.opt(&["-n", "--lines"]) {
        Some(v) => v
            .parse()
            .map_err(|_| Fail(format!("-n needs a number of lines, not {v}")))?,
        None => 10,
    };
    let (buf, _) = open(Path::new(file))?;
    let buf = buf.snapshot();
    let range = if head {
        match split::line_range(&buf, 1, n.max(1), &CancelToken::new(), None) {
            Some(r) if n > 0 => r,
            _ => 0..0,
        }
    } else {
        crate::lines::last_lines_start(&buf, n)
            .ok_or_else(|| Fail("could not read the file".into()))?..buf.len()
    };
    write_slice(&buf, range, false, a.opt(&["-o", "--output"]), out)
}

fn cmd_slice(args: &[String], out: &mut dyn Write) -> Res<i32> {
    // `--header` is the name before 0.15 (the table commands' --header says a table has one),
    // kept until 2.0.
    let a = Args::parse(
        args,
        &["--with-header", "--header"],
        &["--lines", "--bytes", "--from", "--to", "-o", "--output"],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let (buf, _) = open(Path::new(file))?;
    let buf = buf.snapshot();
    let pair = |v: &str, what: &str| -> Res<(u64, u64)> {
        let (x, y) = v
            .split_once('-')
            .ok_or_else(|| Fail(format!("{what} needs A-B")))?;
        let num = |s: &str| {
            s.trim()
                .replace('_', "")
                .parse::<u64>()
                .map_err(|_| Fail(format!("{what}: “{s}” is not a number")))
        };
        let (x, y) = (num(x)?, num(y)?);
        if x > y {
            return fail(format!("{what}: {x} is after {y}"));
        }
        Ok((x, y))
    };
    let cancel = CancelToken::new();
    let range = match (
        a.opt(&["--lines"]),
        a.opt(&["--bytes"]),
        a.opt(&["--from"]),
        a.opt(&["--to"]),
    ) {
        (Some(v), None, None, None) => {
            let (x, y) = pair(v, "--lines")?;
            split::line_range(&buf, x.max(1), y.max(1), &cancel, None).unwrap_or(0..0)
        }
        (None, Some(v), None, None) => {
            // Out to whole lines.
            let (x, y) = pair(v, "--bytes")?;
            let (x, y) = (x.min(buf.len()), y.min(buf.len()));
            let s = crate::filter::line_start_at(&buf, x).unwrap_or(x);
            let e = crate::filter::line_end_at(&buf, y.saturating_sub(1).max(x)).unwrap_or(y);
            s..e.max(s)
        }
        (None, None, from, to) if from.is_some() || to.is_some() => {
            let parse =
                |t: &str| timestamp::parse_input(t).ok_or_else(|| Fail(format!("not a time: {t}")));
            let from = from.map(parse).transpose()?;
            let to = to
                .map(parse)
                .transpose()?
                .map(|t| from.map(|f| timestamp::rebase(t, f)).unwrap_or(t));
            match timestamp::time_range(&buf, from, to, &cancel) {
                Ok((s, e)) => s..e,
                Err(timestamp::TimeError::NoTimestamps) => {
                    return fail("the file has no timestamps")
                }
                Err(e) => return fail(format!("{e:?}")),
            }
        }
        _ => return fail("give one of --lines A-B, --bytes A-B, or --from (and --to)"),
    };
    write_slice(
        &buf,
        range,
        a.flag(&["--with-header", "--header"]),
        a.opt(&["-o", "--output"]),
        out,
    )
}

fn cmd_sort(args: &[String], out: &mut dyn Write, uniq: bool) -> Res<i32> {
    use crate::extsort::{Key, SortMode, SortSpec};
    let a = Args::parse(
        args,
        &["-r", "-n", "-i", "-u", "-c", "--natural", "--length"],
        &["-o", "--output", "-k", "--column", "-t", "--sep"],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let mode = match (uniq, a.flag(&["-c"]), a.flag(&["-u"])) {
        (true, true, _) => SortMode::Count,
        (true, false, _) | (false, _, true) => SortMode::Unique,
        _ => SortMode::Sort,
    };
    // One column of each line rather than the line as a whole, counted the way `sort -k` counts it and
    // cut at blanks unless a separator is given, because the columns of a listing are made of spaces.
    let column = match (a.opt(&["-k", "--column"]), a.opt(&["-t", "--sep"])) {
        (None, None) => None,
        (None, Some(v)) => {
            return fail(format!(
                "-t is only read with a field to cut: give -k, as in -k 2 -t {v}"
            ))
        }
        (Some(v), sep) => {
            let field: usize = match v.trim().parse() {
                Ok(n) if n > 0 => n,
                _ => return fail(format!("-k wants a field number from 1: {v}")),
            };
            let sep = match sep {
                None => ' ',
                Some("") => return fail("-t wants the character lines are cut at"),
                Some(s) => match s.trim() {
                    "\\t" | "tab" => '\t',
                    c => c.chars().next().unwrap_or(' '),
                },
            };
            Some(Key { field, sep })
        }
    };
    let spec = SortSpec {
        reverse: a.flag(&["-r"]),
        numeric: a.flag(&["-n"]),
        ignore_case: a.flag(&["-i"]),
        natural: a.flag(&["--natural"]),
        length: a.flag(&["--length"]),
        mode,
        counts_csv: false,
        count_label: None,
        key: column,
    };
    let (buf, det) = open(Path::new(file))?;
    let snap = buf.snapshot();
    let eol = snap
        .codec
        .encode(if det.line_ending == crate::encoding::LineEnding::CrLf {
            "\r\n"
        } else {
            "\n"
        });
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        crate::extsort::sort_to(&snap, spec, &eol, w, &CancelToken::new(), None)?;
        Ok(())
    })?;
    Ok(0)
}

/// Word frequencies of a file: each word once with how often it occurs, as
/// `count<TAB>word`, most frequent first. The words are written out one to a line and the
/// sorting engine's count mode does the rest, so a file of any size is answered without
/// ever loading it whole.
fn cmd_words(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &[], &["-o", "--output"])?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let (buf, _) = open(Path::new(file))?;
    let snap = buf.snapshot();
    let words = crate::decompress::temp_file("words.txt");
    let done = (|| -> Res<()> {
        use std::io::Write as _;
        if let Some(dir) = words.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // A megabyte at a time, cut where a line ends, so no window can split a word.
        let codec = snap.codec;
        let unit = codec.unit();
        let mut w = crate::decompress::create_guarded(&words, 1 << 20)?;
        let mut pos = 0u64;
        while pos < snap.len() {
            let end = (pos + (1 << 20)).min(snap.len());
            let bytes = snap
                .read(pos..end)
                .ok_or_else(|| Fail("could not read the file".into()))?;
            let cut = if end == snap.len() {
                bytes.len()
            } else {
                match codec.rfind_nl(&bytes, pos) {
                    Some(i) => i + unit,
                    None => return fail("one line is longer than a megabyte"),
                }
            };
            for wd in crate::textops::words_of(&codec.decode_lossy(&bytes[..cut])) {
                writeln!(w, "{wd}")?;
            }
            pos += cut as u64;
        }
        w.flush()?;
        drop(w);
        // The words file is now the document, and the counting is the engine's.
        let src = std::sync::Arc::new(crate::file::Source::open(
            &words,
            crate::file::OpenMode::Auto,
        )?);
        let len = src.len();
        let buf = crate::text::TextBuf::new(
            src,
            crate::index::LineIndex::new(len),
            crate::encoding::Codec::utf8(),
        );
        let snap = buf.snapshot();
        let spec = crate::extsort::SortSpec {
            mode: crate::extsort::SortMode::Count,
            ..Default::default()
        };
        with_output(a.opt(&["-o", "--output"]), out, |w| {
            crate::extsort::sort_to(&snap, spec, b"\n", w, &CancelToken::new(), None)?;
            Ok(())
        })
    })();
    crate::decompress::remove_temp(&words);
    done?;
    Ok(0)
}

/// Streams the whole file through a text operation.
fn text_op(file: &str, op: crate::textops::Op, to: Option<&str>, out: &mut dyn Write) -> Res<i32> {
    let (buf, _) = open(Path::new(file))?;
    let snap = buf.snapshot();
    with_output(to, out, |w| {
        crate::textops::text_op_to(
            &snap,
            0..snap.len(),
            op,
            crate::text::rows::TAB_WIDTH,
            w,
            &CancelToken::new(),
            None,
        )
        .map_err(|e| Fail(e.to_string()))?;
        Ok(())
    })?;
    Ok(0)
}

fn cmd_transform(args: &[String], out: &mut dyn Write) -> Res<i32> {
    use crate::textops::Op;
    let a = Args::parse(args, &[], &["--op", "-o", "--output"])?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let op = match a.opt(&["--op"]) {
        Some("upper") => Op::Upper,
        Some("lower") => Op::Lower,
        Some("title") => Op::TitleCase,
        Some("numbers") => Op::FillNumbers,
        Some("noblanks") => Op::DropBlankLines,
        Some("merge") => Op::MergeLines,
        Some("toggle") => Op::ToggleCase,
        Some("trim") => Op::TrimTrailing,
        Some("tabs") => Op::TabsToSpaces,
        Some("ansi") => Op::StripAnsi,
        Some("untabs") => Op::SpacesToTabs,
        Some(o) => {
            return fail(format!(
                "unknown --op {o} \
                 (upper|lower|title|numbers|noblanks|merge|toggle|trim|ansi|tabs|untabs)"
            ))
        }
        None => {
            return fail(
                "give --op upper|lower|title|numbers|noblanks|merge|toggle|trim|ansi|tabs|untabs",
            );
        }
    };
    text_op(file, op, a.opt(&["-o", "--output"]), out)
}

fn cmd_hash(args: &[String], out: &mut dyn Write) -> Res<i32> {
    use sha2::{Digest, Sha224, Sha256, Sha384, Sha512};
    let a = Args::parse(args, &[], &["--algo"])?;
    if a.rest.is_empty() {
        return fail("needs FILE...");
    }
    let algo = a.opt(&["--algo"]).unwrap_or("sha256");
    let want = |n: &str| algo == "all" || algo == n;
    let (do224, do256) = (want("sha224"), want("sha256"));
    let (do384, do512) = (want("sha384"), want("sha512"));
    if !(do224 || do256 || do384 || do512) {
        return fail(format!(
            "unknown --algo {algo} (sha224, sha256, sha384, sha512, all)"
        ));
    }
    let hex = |b: &[u8]| -> String { b.iter().map(|x| format!("{x:02x}")).collect() };
    // A megabyte at a time: the digest of a whole disk asks no more memory than one of a log.
    let mut chunk = vec![0u8; 1 << 20];
    for f in &a.rest {
        let mut file = std::fs::File::open(f).map_err(|e| Fail(format!("cannot read {f}: {e}")))?;
        let (mut h224, mut h256, mut h384, mut h512) =
            (Sha224::new(), Sha256::new(), Sha384::new(), Sha512::new());
        loop {
            let n = std::io::Read::read(&mut file, &mut chunk)
                .map_err(|e| Fail(format!("cannot read {f}: {e}")))?;
            if n == 0 {
                break;
            }
            if do224 {
                h224.update(&chunk[..n]);
            }
            if do256 {
                h256.update(&chunk[..n]);
            }
            if do384 {
                h384.update(&chunk[..n]);
            }
            if do512 {
                h512.update(&chunk[..n]);
            }
        }
        if do224 {
            let _ = writeln!(out, "{}  {f}", hex(&h224.finalize()));
        }
        if do256 {
            let _ = writeln!(out, "{}  {f}", hex(&h256.finalize()));
        }
        if do384 {
            let _ = writeln!(out, "{}  {f}", hex(&h384.finalize()));
        }
        if do512 {
            let _ = writeln!(out, "{}  {f}", hex(&h512.finalize()));
        }
    }
    Ok(0)
}

fn cmd_format(args: &[String], out: &mut dyn Write) -> Res<i32> {
    use crate::textops::Op;
    // `--json pretty|minify` is the name before 0.15, kept until 2.0 (`--json` is otherwise
    // the output format of the commands that write records).
    let a = Args::parse(args, &[], &["--style", "--json", "-o", "--output"])?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let op = match a.opt(&["--style", "--json"]) {
        Some("pretty") | None => Op::JsonPretty,
        Some("minify") => Op::JsonMinify,
        Some(o) => return fail(format!("unknown --style {o} (pretty, minify)")),
    };
    text_op(file, op, a.opt(&["-o", "--output"]), out)
}

fn cmd_diff_table(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--all", "--no-header", "--header"],
        &[
            "--on",
            "--left-on",
            "--right-on",
            "--key",
            "--key-b",
            "-o",
            "--output",
            "--skip",
            "--quote",
        ],
    )?;
    let [fa, fb] = &a.rest[..] else {
        return fail("needs A and B");
    };
    // The key columns are named as for join; `--key` and `--key-b` are the names before 0.15,
    // kept until 2.0.
    let Some(ka) = a.opt(&["--on", "--left-on", "--key"]) else {
        return fail("give --on COL (a header name or a 1-based number)");
    };
    let kb = a.opt(&["--right-on", "--key-b"]).unwrap_or(ka);
    let (ta, _) = open(Path::new(fa))?;
    let (tb, _) = open(Path::new(fb))?;
    let (ga, gb) = (table_of(&ta, fa, &a)?, table_of(&tb, fb, &a)?);
    let spec = crate::csv_diff::KeyedSpec {
        key_a: column_index(&ta, &ga, ka)?,
        key_b: column_index(&tb, &gb, kb)?,
        header: ga.header && gb.header,
        all: a.flag(&["--all"]),
    };
    let mut stats = None;
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        stats = crate::csv_diff::keyed_diff_to(
            (&ta, ga.dialect),
            (&tb, gb.dialect),
            spec,
            w,
            &CancelToken::new(),
            None,
        )?;
        Ok(())
    })?;
    Ok(stats.is_some_and(|s| s.changed + s.added + s.removed > 0) as i32)
}

/// One record of a keydiff, as the report says it: what became of it, and which fields it differs by.
fn said(f: &crate::keydiff::Finding) -> String {
    let value = |v: &str| match v.is_empty() {
        true => "(none)".to_string(),
        false => v.to_string(),
    };
    let fields = f
        .fields
        .iter()
        .map(|(name, was, now)| format!("{name}: {} → {}", value(was), value(now)))
        .collect::<Vec<_>>()
        .join("; ");
    let head = format!("{}  {}", f.status.as_str(), f.key);
    match fields.is_empty() {
        true => head,
        false => format!("{head}  {fields}"),
    }
}

fn key_values(a: &Args) -> Res<Vec<String>> {
    let key: Vec<String> = match a.opt(&["--key"]) {
        Some(k) => k
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        None => vec![crate::repair::DEFAULT_KEY.to_string()],
    };
    if key.is_empty() {
        return fail("--key wants the field records are matched on, as in --key id");
    }
    Ok(key)
}

/// How one `keydiff` pair is compared and reported.
struct KeydiffPair<'a> {
    paths: (&'a Path, &'a Path),
    key: &'a [String],
    all: bool,
    as_json: bool,
    many: bool,
    patch: Option<&'a Path>,
}

/// Compares one pair of JSON Lines files by `key` and reports it on `w`: the records either side
/// holds and what became of each. `pair.patch` writes the merge patch for the pair, and
/// `pair.many` names the file and reference as a report standing on its own in a batch does.
fn keydiff_report<W: Write + ?Sized>(
    w: &mut W,
    ta: &TextBuf,
    tb: &TextBuf,
    pair: &KeydiffPair,
) -> Res<crate::keydiff::Stats> {
    let paths = pair.paths;
    let (pa, pb) = paths;
    let (key, all, as_json, many, patch) =
        (pair.key, pair.all, pair.as_json, pair.many, pair.patch);
    let mut file = match patch {
        Some(p) => Some(
            crate::decompress::create_guarded(p, 1 << 20)
                .map_err(|e| Fail(format!("{}: {e}", display_path(p))))?,
        ),
        None => None,
    };
    let mut patched = 0usize;
    // A patch the volume refused is not a patch, and the count of records it claims to hold would
    // otherwise be the only evidence of lines nobody has.
    let mut patch_failed: Option<std::io::Error> = None;
    // The findings wait for the counts they came out of, which are only known once both files have
    // been read, and stand above them in the report.
    let mut listed: Vec<String> = Vec::new();
    let mut shown = [0usize; 4];
    let kind = |s: crate::keydiff::Status| match s {
        crate::keydiff::Status::Same => 0,
        crate::keydiff::Status::Changed => 1,
        crate::keydiff::Status::Removed => 2,
        crate::keydiff::Status::Added => 3,
    };
    let r = (|| -> Res<crate::keydiff::Stats> {
        let Some(stats) =
            crate::keydiff::compare(ta, tb, paths, key, all, &CancelToken::new(), |f| {
                let k = kind(f.status);
                if as_json {
                    let rec = if many {
                        crate::json_findings::keydiff_batch_finding_record(pa, pb, &f)
                    } else {
                        crate::json_findings::keydiff_finding_record(&f)
                    };
                    listed.push(rec.to_string());
                } else if shown[k] < named_limit() {
                    shown[k] += 1;
                    listed.push(said(&f));
                }
                let line = f.merge_patch();
                if !line.is_empty() {
                    if let Some(p) = file.as_mut() {
                        match writeln!(p, "{line}") {
                            Ok(()) => patched += 1,
                            Err(e) => {
                                patch_failed.get_or_insert(e);
                            }
                        }
                    }
                }
            })
            .map_err(Fail)?
        else {
            return fail("cancelled");
        };
        if let Some(p) = patch {
            if let Some(f) = file.as_mut() {
                f.flush()
                    .map_err(|e| Fail(format!("{}: {e}", display_path(p))))?;
            }
        }
        if let (Some(p), Some(e)) = (patch, patch_failed) {
            return fail(format!("{}: {e}", display_path(p)));
        }
        if stats.records_before + stats.records_after == 0 {
            return fail(
                "neither file holds a JSON record: keydiff wants one record on each line of both",
            );
        }
        let keys = key.join(",");
        let counts = [stats.changed, stats.removed, stats.added];
        let names = ["changed", "removed", "added"];
        let shown = &shown[1..];
        if as_json {
            for line in &listed {
                writeln!(w, "{line}")?;
            }
            writeln!(
                w,
                "{}",
                crate::json_findings::keydiff_total_record(
                    pa,
                    pb,
                    key,
                    &stats,
                    patch.map(|_| patched),
                )
            )?;
            return Ok(stats);
        }
        if many {
            writeln!(w, "file: {}", display_path(pb))?;
            writeln!(w, "against: {}", display_path(pa))?;
        }
        writeln!(
            w,
            "records: {} -> {}  keyed on {keys}",
            stats.records_before, stats.records_after
        )?;
        writeln!(
            w,
            "same {}, changed {} ({} fields), removed {}, added {}",
            stats.same, stats.changed, stats.field_changes, stats.removed, stats.added
        )?;
        if !listed.is_empty() {
            writeln!(w)?;
            for line in &listed {
                writeln!(w, "{line}")?;
            }
        }
        let more: Vec<String> = (0..3)
            .filter(|i| (counts[*i] as usize) > shown[*i])
            .map(|i| format!("{} more {}", counts[i] as usize - shown[i], names[i]))
            .collect();
        if !more.is_empty() {
            writeln!(w, "(and {}; --all-findings names them)", more.join(", "))?;
        }
        let both = |a: u64, b: u64| format!("{a} in the first file, {b} in the second");
        let mut warn = Vec::new();
        if stats.dup_before + stats.dup_after > 0 {
            warn.push(format!(
                "{} key{} held by more than one record ({}): the n-th of one is matched with the n-th of the other",
                stats.dup_before + stats.dup_after,
                if stats.dup_before + stats.dup_after == 1 {
                    ""
                } else {
                    "s"
                },
                both(stats.dup_before, stats.dup_after)
            ));
        }
        if stats.unparsed_before + stats.unparsed_after > 0 {
            warn.push(format!(
                "{} line{} read as no JSON object ({}) and took part in nothing",
                stats.unparsed_before + stats.unparsed_after,
                if stats.unparsed_before + stats.unparsed_after == 1 {
                    ""
                } else {
                    "s"
                },
                both(stats.unparsed_before, stats.unparsed_after)
            ));
        }
        if stats.keyless_before + stats.keyless_after > 0 {
            warn.push(format!(
                "{} record{} held no {keys} ({}) and so could not be matched",
                stats.keyless_before + stats.keyless_after,
                if stats.keyless_before + stats.keyless_after == 1 {
                    ""
                } else {
                    "s"
                },
                both(stats.keyless_before, stats.keyless_after)
            ));
        }
        if stats.gained_nulls > 0 {
            warn.push(format!(
                "{} field{} a record grew whose value is null, which a merge patch reads as the field to drop",
                stats.gained_nulls,
                if stats.gained_nulls == 1 { "" } else { "s" }
            ));
        }
        if !warn.is_empty() {
            writeln!(w)?;
            for x in &warn {
                writeln!(w, "warning: {x}")?;
            }
        }
        if let Some(p) = patch {
            writeln!(
                w,
                "patch: {patched} record{} to {}",
                if patched == 1 { "" } else { "s" },
                display_path(p)
            )?;
            let went = stats.removed + stats.added;
            if went > 0 {
                writeln!(
                    w,
                    "  {} record{} came or went, which a patch does not say",
                    went,
                    if went == 1 { "" } else { "s" }
                )?;
            }
        }
        if stats.findings() == 0 {
            writeln!(
                w,
                "the records agree: every key of the first file is in the second holding the same fields."
            )?;
        }
        Ok(stats)
    })();
    if r.is_err() {
        // A patch cut short corrects some of the records and reads as the whole of them.
        drop(file.take());
        if let Some(p) = patch {
            let _ = std::fs::remove_file(p);
        }
    }
    r
}

/// One `keydiff` pair, BEFORE then AFTER, with its report on the console or `-o OUT`.
fn keydiff_one(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--all-findings"],
        &["--key", "--patch", "-o", "--output"],
    )?;
    let all = a.flag(&["--all-findings"]);
    SAY_ALL.with(|s| s.set(all));
    let [first, second] = &a.rest[..] else {
        return fail("needs two files: BEFORE AFTER");
    };
    let key = key_values(&a)?;
    let (pa, pb) = (Path::new(first), Path::new(second));
    let (ta, _) = open(pa)?;
    let (tb, _) = open(pb)?;
    let patch = a.opt(&["--patch"]).map(PathBuf::from);
    let as_json = json();
    let pair = KeydiffPair {
        paths: (pa, pb),
        key: &key,
        all,
        as_json,
        many: false,
        patch: patch.as_deref(),
    };
    let mut stats = None;
    let r = with_output(a.opt(&["-o", "--output"]), out, |w| {
        stats = Some(keydiff_report(w, &ta, &tb, &pair)?);
        Ok(())
    });
    if r.is_err() {
        if let Some(p) = &patch {
            let _ = std::fs::remove_file(p);
        }
    }
    r?;
    Ok((stats.unwrap().findings() > 0) as i32)
}

/// Compares JSON Lines records by key: two files as they are, or with `--against BEFORE`,
/// every FILE or every file `-r DIR` reaches against one reference. A batch prints each
/// comparison in turn, skips Verilume work files, names a failed file while the rest
/// continue, and closes with the file and finding totals on stderr. A run that writes one
/// patch or output takes BEFORE AFTER only.
fn cmd_keydiff(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--all-findings"],
        &[
            "--key",
            "--patch",
            "-o",
            "--output",
            "--against",
            "-r",
            "--recursive",
            "--names",
            "--except",
        ],
    )?;
    let recursive = a.opt(&["-r", "--recursive"]);
    let names = a.opt(&["--names"]);
    let except = a.opt(&["--except"]);
    if (names.is_some() || except.is_some()) && recursive.is_none() {
        return fail("--names and --except go with -r DIR");
    }
    let against = a.opt(&["--against"]);
    if against.is_none() && recursive.is_none() {
        return keydiff_one(args, out);
    }
    let Some(reference) = against.map(Path::new) else {
        return fail("--against BEFORE names the records to compare each file with");
    };
    if a.opt(&["--patch"]).is_some() {
        return fail("--patch OUT writes one patch: give BEFORE AFTER instead of a batch");
    }
    if a.opt(&["-o", "--output"]).is_some() {
        return fail("-o OUT writes one comparison: give BEFORE AFTER instead of a batch");
    }
    let files = file_list(&a.rest, recursive, names, except, err)?;
    if files.is_empty() {
        return fail(match recursive {
            Some(d) => format!("{d} holds no file to check"),
            None => "needs FILE".into(),
        });
    }
    let all = a.flag(&["--all-findings"]);
    SAY_ALL.with(|s| s.set(all));
    let key = key_values(&a)?;
    let as_json = json();
    let (tref, _) = open(reference)?;
    let (mut clean, mut dirty, mut skipped, mut failed, mut listed) = (0u64, 0, 0, 0, 0u64);
    for path in &files {
        if crate::replace_files::ours(path) {
            skipped += 1;
            continue;
        }
        let tfile = match open(path) {
            Ok((buf, _)) => buf,
            Err(Fail(m)) => {
                failed += 1;
                writeln!(err, "{m}")?;
                continue;
            }
        };
        let pair = KeydiffPair {
            paths: (reference, path),
            key: &key,
            all,
            as_json,
            many: true,
            patch: None,
        };
        match keydiff_report(out, &tref, &tfile, &pair) {
            Ok(stats) => {
                let found = stats.findings();
                if found == 0 {
                    clean += 1;
                } else {
                    dirty += 1;
                    listed += found;
                }
            }
            Err(Fail(m)) => {
                failed += 1;
                let here = display_path(path);
                let named = format!("{here}: ");
                if m.starts_with(&named) {
                    writeln!(err, "{m}")?;
                } else {
                    writeln!(err, "{here}: {m}")?;
                }
            }
        }
    }
    writeln!(
        err,
        "files: {} (clean {clean}, findings {dirty}, skipped {skipped}, failed {failed})",
        files.len()
    )?;
    writeln!(err, "findings: {listed}")?;
    Ok(if failed > 0 {
        2
    } else if listed > 0 {
        1
    } else {
        0
    })
}

fn cmd_jsonl(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["-v", "--invert", "--count"],
        &["-q", "--query", "--fields", "--to", "-o", "--output"],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let q = a
        .opt(&["-q", "--query"])
        .map(crate::jsonq::FieldQuery::parse)
        .transpose()
        .map_err(Fail)?;
    let invert = a.flag(&["-v", "--invert"]);
    let fields: Vec<String> = a
        .opt(&["--fields"])
        .map(|f| {
            f.split(',')
                .map(|s| s.trim().trim_start_matches('.').to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let csv_out = match a.opt(&["--to"]).map(str::to_ascii_lowercase).as_deref() {
        None | Some("jsonl") => false,
        Some("csv") if !fields.is_empty() => true,
        Some("csv") => return fail("--to csv needs --fields"),
        Some(t) => return fail(format!("unknown --to {t} (jsonl, csv)")),
    };
    let (buf, _) = open(Path::new(file))?;
    if buf.codec.unit() != 1 {
        return fail("JSON Lines must be UTF-8");
    }
    // A web server or syslog log is queried by its columns; JSON Lines and logfmt by their keys.
    let head = buf
        .read(0..buf.len().min(4096))
        .map(|b| b.to_vec())
        .unwrap_or_default();
    let format = if head.trim_ascii_start().starts_with(b"{") {
        None
    } else {
        crate::logformat::detect(&buf)?
    };
    // A field's value: a web server or syslog log's column, a JSON key, or a logfmt key.
    let value_of = |line: &[u8], f: &str| -> Option<String> {
        if let Some(fmt) = &format {
            let mut s = crate::logformat::Splitter::new(fmt);
            if s.split(line) != crate::logformat::Split::Row {
                return None;
            }
            let i = fmt.columns.iter().position(|c| c.eq_ignore_ascii_case(f))?;
            let values = s.values(line);
            let v = values.get(i).filter(|v| !v.is_empty())?;
            Some(String::from_utf8_lossy(v).into_owned())
        } else if line.trim_ascii_start().starts_with(b"{") {
            crate::fields::find_value(line, f, crate::fields::Syntax::Json)
        } else {
            crate::fields::find_value(line, f, crate::fields::Syntax::Logfmt)
        }
    };
    let q = q.map(|q| q.for_document(format.clone(), false));
    let quote = |s: &str| {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let mut n = 0u64;
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        if csv_out {
            writeln!(
                w,
                "{}",
                fields
                    .iter()
                    .map(|f| quote(f))
                    .collect::<Vec<_>>()
                    .join(",")
            )?;
        }
        let mut r = LineReader::new(&buf);
        while let Some((_, line)) = r.next()? {
            let keep = q.as_ref().is_none_or(|q| q.matches(line)) != invert;
            if !keep || (line.trim_ascii().is_empty() && q.is_none()) {
                continue;
            }
            n += 1;
            if a.flag(&["--count"]) {
                continue;
            }
            if fields.is_empty() {
                w.write_all(line.strip_suffix(b"\r").unwrap_or(line))?;
                w.write_all(b"\n")?;
            } else if csv_out {
                let row: Vec<String> = fields
                    .iter()
                    .map(|f| quote(&value_of(line, f).unwrap_or_default()))
                    .collect();
                writeln!(w, "{}", row.join(","))?;
            } else {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|f| {
                        format!(
                            "{}:{}",
                            serde_json::Value::from(f.as_str()),
                            if line.trim_ascii_start().starts_with(b"{") {
                                crate::fields::find_raw_json(line, f)
                                    .map(|v| String::from_utf8_lossy(v).into_owned())
                            } else {
                                // Text of a log column or a logfmt key, as a JSON string.
                                value_of(line, f).map(|v| serde_json::Value::from(v).to_string())
                            }
                            .unwrap_or_else(|| "null".into())
                        )
                    })
                    .collect();
                writeln!(w, "{{{}}}", parts.join(","))?;
            }
        }
        if a.flag(&["--count"]) {
            writeln!(w, "{n}")?;
        }
        Ok(())
    })?;
    Ok(if n > 0 { 0 } else { 1 })
}

fn cmd_jsondiff(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &[], &[])?;
    let [fa, fb] = &a.rest[..] else {
        return fail("needs A and B");
    };
    let (ba, _) = open(Path::new(fa))?;
    let (bb, _) = open(Path::new(fb))?;
    let cancel = CancelToken::new();
    let pa = crate::json_diff::flatten_to_temp(&ba, "a.flat", &cancel, None)
        .map_err(Fail)?
        .ok_or_else(|| Fail("cancelled".into()))?;
    let pb = match crate::json_diff::flatten_to_temp(&bb, "b.flat", &cancel, None) {
        Ok(Some(p)) => p,
        r => {
            crate::decompress::remove_temp(&pa);
            return Err(Fail(r.err().unwrap_or_else(|| "cancelled".into())));
        }
    };
    let mut err = None;
    let r = crate::json_diff::changes(&pa, &pb, &cancel, None, |ch| {
        let line = match (&ch.old, &ch.new) {
            (Some(o), Some(n)) => format!("{}: {o} -> {n}", ch.path),
            (None, Some(n)) => format!("{}: added {n}", ch.path),
            (Some(o), None) => format!("{}: removed {o}", ch.path),
            (None, None) => return true,
        };
        if let Err(e) = writeln!(out, "{line}") {
            err = Some(e);
            return false;
        }
        true
    });
    crate::decompress::remove_temp(&pa);
    crate::decompress::remove_temp(&pb);
    if let Some(e) = err {
        return Err(e.into());
    }
    Ok(if r.map_err(Fail)?.unwrap_or(false) {
        1
    } else {
        0
    })
}

/// What -w, -b, -i, -t and --mask ignore.
fn diff_options(a: &Args) -> Res<crate::diff::DiffOptions> {
    let mask = match a.opt(&["--mask"]) {
        Some(m) => {
            Some(regex_automata::meta::Regex::new(m).map_err(|e| Fail(format!("--mask: {e}")))?)
        }
        None => None,
    };
    Ok(crate::diff::DiffOptions {
        whitespace: a.flag(&["-w", "-b"]),
        case: a.flag(&["-i"]),
        timestamps: a.flag(&["-t"]),
        mask,
    })
}

fn cmd_only_in(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["-w", "-b", "-i", "-t", "--count"],
        &["--mask", "-o", "--output"],
    )?;
    let [fa, fb] = &a.rest[..] else {
        return fail("needs A and B");
    };
    let opts = diff_options(&a)?;
    let (ba, _) = open(Path::new(fa))?;
    let (bb, _) = open(Path::new(fb))?;
    let (ba, bb) = (ba.snapshot(), bb.snapshot());
    let cancel = CancelToken::new();
    let budget = crate::setdiff::BUDGET;
    if a.flag(&["--count"]) {
        let c = crate::setdiff::only_in(&ba, &bb, &opts, budget, &cancel, None, |_| true)?
            .ok_or_else(|| Fail("cancelled".into()))?;
        writeln!(out, "{}", c.only)?;
        return Ok((c.only > 0) as i32);
    }
    let mut only = 0u64;
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        let mut err = None;
        let c = crate::setdiff::only_in(&ba, &bb, &opts, budget, &cancel, None, |off| {
            match crate::setdiff::write_line_at(&ba, off, w) {
                Ok(()) => true,
                Err(e) => {
                    err = Some(e);
                    false
                }
            }
        })?;
        if let Some(e) = err {
            return Err(e.into());
        }
        only = c.map(|c| c.only).unwrap_or(0);
        Ok(())
    })?;
    Ok((only > 0) as i32)
}

fn cmd_diff(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["-w", "-b", "-i", "-t", "-q", "-u", "--words", "--word-diff"],
        &["--mask", "-U", "--context", "-o", "--output"],
    )?;
    let [fa, fb] = &a.rest[..] else {
        return fail("needs A and B");
    };
    let opts = diff_options(&a)?;
    let context = match a.opt(&["-U", "--context"]) {
        Some(n) => n
            .parse::<u64>()
            .map_err(|_| Fail(format!("-U needs a number of lines, not {n}")))?,
        None => 3,
    };
    let (ba, _) = open(Path::new(fa))?;
    let (bb, _) = open(Path::new(fb))?;
    if a.flag(&["-q"]) {
        let mut differ = false;
        let end = crate::diff::diff_with(
            &*ba.source,
            &*bb.source,
            &opts,
            &CancelToken::new(),
            None,
            |_| {
                differ = true;
                false
            },
        );
        if matches!(
            end,
            crate::diff::DiffEnd::Failed | crate::diff::DiffEnd::Cancelled
        ) {
            return fail("could not read the files");
        }
        if differ {
            writeln!(out, "Files {fa} and {fb} differ")?;
        }
        return Ok(differ as i32);
    }
    let u = crate::unified::Unified {
        a: &*ba.source,
        b: &*bb.source,
        a_name: fa,
        b_name: fb,
        opts: &opts,
        context,
        words: a.flag(&["--words", "--word-diff"]),
    };
    let mut differ = false;
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        differ = crate::unified::write_unified(&u, w, &CancelToken::new(), None)?.unwrap_or(false);
        Ok(())
    })?;
    Ok(differ as i32)
}

/// `diff-dir A B`: the two folders compared name by name. The walk, its rules and its counts are the
/// folder compare's own, shared with the window, so that a release checked in a script and the same
/// release checked by eye answer the same question the same way.
fn cmd_dir_diff(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    use crate::folder_diff::{By, Kind, Opts, Side};
    let a = Args::parse(
        args,
        &["-q", "--csv", "--hidden", "-i", "--ignore-case"],
        &["-o", "--output", "--names", "--by"],
    )?;
    let [fa, fb] = &a.rest[..] else {
        return fail("needs A and B");
    };
    let by = match a.opt(&["--by"]) {
        None => By::Content,
        Some("size") => By::Size,
        Some("content") => By::Content,
        Some(w) => return fail(format!("--by is content or size, not {w}")),
    };
    let opts = Opts {
        by,
        hidden: a.flag(&["--hidden"]),
        patterns: crate::find_files::patterns(a.opt(&["--names"]).unwrap_or("")),
        ignore_case: a.flag(&["-i", "--ignore-case"]),
    };
    let r = crate::folder_diff::compare(
        Path::new(fa),
        Path::new(fb),
        &opts,
        &CancelToken::new(),
        None,
    )
    .map_err(|e| Fail(format!("{fa} and {fb}: {e}")))?;
    let quote = |s: &str| {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    let word = |k: Kind| -> &'static str {
        match k {
            Kind::Same => "same",
            Kind::Differ => "differ",
            Kind::OnlyA => "only-a",
            Kind::OnlyB => "only-b",
            Kind::Clash => "clash",
            Kind::Unknown => "unknown",
        }
    };
    if !a.flag(&["-q"]) {
        with_output(a.opt(&["-o", "--output"]), out, |w| {
            let w = &mut &mut *w;
            if a.flag(&["--csv"]) {
                // A folder has no size of its own here, so its cell stays empty and a 0 can only be
                // a file that holds nothing.
                let sz = |s: Option<Side>| match s {
                    Some(x) if x.dir => String::new(),
                    Some(x) => x.size.to_string(),
                    None => String::new(),
                };
                writeln!(w, "kind,path,size_a,size_b,files,bytes")?;
                for row in &r.rows {
                    writeln!(
                        w,
                        "{},{},{},{},{},{}",
                        word(row.kind),
                        quote(&row.rel.display().to_string()),
                        sz(row.a),
                        sz(row.b),
                        row.files,
                        row.bytes
                    )?;
                }
                return Ok(());
            }
            if r.rows.is_empty() {
                if r.same == 0 {
                    writeln!(w, "{fa} and {fb} have nothing to compare")?;
                    return Ok(());
                }
                writeln!(
                    w,
                    "{fa} and {fb} hold the same {} {}",
                    r.same,
                    if r.same == 1 { "name" } else { "names" }
                )?;
                return Ok(());
            }
            for row in &r.rows {
                let one = |s: Option<Side>| -> String {
                    match s {
                        Some(x) if x.dir => "folder".into(),
                        Some(x) if x.broken => "unreadable".into(),
                        Some(x) => human_bytes(x.size),
                        None => String::new(),
                    }
                };
                let tail = match row.kind {
                    // A folder one side has alone is one row for its whole subtree, which is what a
                    // copy across would move, so the row says that rather than a size of its own.
                    Kind::OnlyA | Kind::OnlyB if row.a.or(row.b).is_some_and(|s| s.dir) => {
                        let n = row.files;
                        format!(
                            "{} {}, {}",
                            n,
                            if n == 1 { "file" } else { "files" },
                            human_bytes(row.bytes)
                        )
                    }
                    // Which side is which belongs in the row: a folder against a file is the one
                    // difference no copy of either folder fixes.
                    Kind::Differ | Kind::Clash => format!("{} → {}", one(row.a), one(row.b)),
                    _ => one(row.a.or(row.b)),
                };
                writeln!(
                    w,
                    "{:<8} {}{}",
                    word(row.kind),
                    row.rel.display(),
                    if tail.is_empty() {
                        String::new()
                    } else {
                        format!("\t{tail}")
                    }
                )?;
            }
            writeln!(
                w,
                "\n{} {} the two folders do not agree about\nsame: {}, different: {}, only-a: {}, \
                 only-b: {}, clash: {}, unknown: {}",
                r.rows.len(),
                if r.rows.len() == 1 { "name" } else { "names" },
                r.same,
                r.differ,
                r.only_a,
                r.only_b,
                r.clash,
                r.unknown
            )?;
            writeln!(
                w,
                "read from both sides: {}, {} in the first, {} in the second",
                r.read,
                human_bytes(r.bytes_a),
                human_bytes(r.bytes_b)
            )?;
            Ok(())
        })?;
    }
    if r.capped {
        let _ = writeln!(
            err,
            "verilume diff-dir: the folders disagree more than the {} names it lists",
            r.rows.len()
        );
    }
    if r.too_deep > 0 {
        let _ = writeln!(
            err,
            "verilume diff-dir: {} {} deeper than the walk go{} and stay{} untold",
            r.too_deep,
            if r.too_deep == 1 {
                "folder is"
            } else {
                "folders are"
            },
            if r.too_deep == 1 { "es" } else { "" },
            if r.too_deep == 1 { "s" } else { "" }
        );
    }
    if !r.errors.is_empty() {
        let (what, why) = &r.errors[0];
        let _ = writeln!(
            err,
            "verilume diff-dir: {} {} could not be read, the first of them {} ({})",
            r.errors.len(),
            if r.errors.len() == 1 { "name" } else { "names" },
            display_path(what),
            why
        );
    }
    if r.unknown > 0 {
        let _ = writeln!(
            err,
            "verilume diff-dir: {} {} the run could not tell apart, so the folders are not said to \
             agree about {}",
            r.unknown,
            if r.unknown == 1 { "name" } else { "names" },
            if r.unknown == 1 { "it" } else { "them" }
        );
    }
    Ok(if r.rows.is_empty() { 0 } else { 1 })
}

fn cmd_diff_bytes(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &["-l", "--list"], &["--max", "-o", "--output"])?;
    let [fa, fb] = &a.rest[..] else {
        return fail("needs A and B");
    };
    let max = match a.opt(&["--max"]) {
        Some(n) => n
            .parse::<u64>()
            .map_err(|_| Fail(format!("--max needs a number, not {n}")))?,
        None => u64::MAX,
    };
    // The bytes on disk: an archive or a compressed file is not unpacked.
    let open = |p: &str| {
        Source::open(Path::new(p), OpenMode::Auto)
            .map_err(|e| Fail(format!("{}: {e}", display_path(Path::new(p)))))
    };
    let (sa, sb) = (open(fa)?, open(fb)?);
    let cancel = CancelToken::new();
    if !a.flag(&["-l", "--list"]) {
        let s = crate::bindiff::compare(&sa, &sb, &cancel, None, |_| false)
            .map_err(|_| Fail("could not read the files".into()))?;
        if s.same() {
            return Ok(0);
        }
        let first = s.first.unwrap_or(0);
        write!(
            out,
            "{fa} and {fb} differ: {} place(s), {} byte(s); the first at offset {first} (0x{first:X})",
            s.ranges, s.differing
        )?;
        if s.len_a != s.len_b {
            write!(out, "; {fa} has {} bytes, {fb} {}", s.len_a, s.len_b)?;
        }
        writeln!(out)?;
        return Ok(1);
    }
    let mut differ = false;
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        writeln!(w, "offset,length,a,b")?;
        let mut err = None;
        let mut left = max;
        let hex = |s: &Source, r: &std::ops::Range<u64>| -> io::Result<String> {
            let end = (r.start + 16).min(r.end).min(s.len());
            if r.start >= end {
                return Ok(String::new());
            }
            Ok(crate::bindiff::hex_preview(&s.read(r.start..end)?, 16))
        };
        let r = crate::bindiff::compare(&sa, &sb, &cancel, None, |r| {
            differ = true;
            if left == 0 {
                return false;
            }
            left -= 1;
            let line = hex(&sa, &r).and_then(|ha| {
                let hb = hex(&sb, &r)?;
                writeln!(w, "{},{},{ha},{hb}", r.start, r.end - r.start)
            });
            match line {
                Ok(()) => true,
                Err(e) => {
                    err = Some(e);
                    false
                }
            }
        });
        if let Some(e) = err {
            return Err(e.into());
        }
        let s = r.map_err(|_| Fail("could not read the files".into()))?;
        differ = !s.same();
        Ok(())
    })?;
    Ok(differ as i32)
}

fn cmd_derive(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--no-header", "--header"],
        &["--name", "--expr", "-o", "--output", "--skip", "--quote"],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let (name, expr) = match (a.opt(&["--name"]), a.opt(&["--expr"])) {
        (Some(n), Some(e)) => (n.to_string(), e.to_string()),
        _ => return fail("give --name NAME and --expr EXPR"),
    };
    let (buf, _) = open(Path::new(file))?;
    let g = table_of(&buf, file, &a)?;
    let mut names = Vec::new();
    if g.header {
        csv::for_each_record(&buf, g.dialect, &CancelToken::new(), None, |r| {
            names = r
                .fields
                .iter()
                .filter_map(|f| {
                    buf.read(f.clone())
                        .map(|b| csv::field_value(&buf.codec, g.dialect, &b))
                })
                .collect();
            false
        });
    }
    crate::csv_expr::Expr::compile(&expr, &names).map_err(Fail)?;
    let rw = csv::Rewrite::Derive {
        name,
        expr,
        names,
        header: g.header,
    };
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        csv::rewrite_to(
            &buf,
            g.dialect,
            &rw,
            &mut &mut *w,
            &CancelToken::new(),
            None,
        )?;
        Ok(())
    })?;
    Ok(0)
}

fn cmd_pivot(args: &[String], out: &mut dyn Write) -> Res<i32> {
    use crate::csv_pivot::{Agg, Bucket, PivotSpec};
    let a = Args::parse(
        args,
        &["--no-header", "--header"],
        &[
            "--rows", "--cols", "--value", "--agg", "--by", "-o", "--output", "--skip", "--quote",
        ],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let (buf, _) = open(Path::new(file))?;
    let g = table_of(&buf, file, &a)?;
    let col = |name: &str| -> Res<usize> {
        let c = a
            .opt(&[name])
            .ok_or_else(|| Fail(format!("give {name} COL")))?;
        column_index(&buf, &g, c)
    };
    let value = a
        .opt(&["--value"])
        .map(|c| column_index(&buf, &g, c))
        .transpose()?;
    let agg = match a.opt(&["--agg"]) {
        None if value.is_some() => Agg::Sum,
        None => Agg::Count,
        Some(n) => Agg::ALL
            .into_iter()
            .find(|x| x.name() == n.to_ascii_lowercase())
            .ok_or_else(|| Fail(format!("unknown --agg {n} (count, sum, mean, min, max)")))?,
    };
    if agg != Agg::Count && value.is_none() {
        return fail("--agg needs --value COL");
    }
    let bucket = match a.opt(&["--by"]).map(str::to_ascii_lowercase).as_deref() {
        None => Bucket::AsIs,
        Some("hour") => Bucket::Hour,
        Some("day") => Bucket::Day,
        Some("month") => Bucket::Month,
        Some(b) => return fail(format!("unknown --by {b} (hour, day, month)")),
    };
    let spec = PivotSpec {
        rows: col("--rows")?,
        cols: col("--cols")?,
        value,
        agg,
        bucket,
        header: g.header,
    };
    let p = crate::csv_pivot::pivot(&buf, g.dialect, spec, &CancelToken::new(), None)
        .map_err(|_| Fail("could not read the file".into()))?;
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        Ok(crate::csv_pivot::pivot_to_csv(&p, agg, &mut &mut *w)?)
    })?;
    Ok(0)
}

/// What repairing one file in place did: its line report and whether the file's bytes changed.
struct JsonlFixed {
    report: crate::json_fix::FixReport,
    changed: bool,
}

/// Prints one repair report. `lead` indents the report lines for a batch and `name`, when given,
/// heads it with the file the counts belong to.
fn jsonl_fix_say(
    err: &mut dyn Write,
    r: &crate::json_fix::FixReport,
    lead: &str,
    name: Option<&str>,
) -> io::Result<()> {
    if let Some(n) = name {
        writeln!(err, "{n}:")?;
    }
    writeln!(err, "{lead}{}", r.summary())?;
    if r.fixes.total() > 0 {
        writeln!(err, "{lead}fixed: {}", r.fixes.detail())?;
    }
    if !r.problems.is_empty() {
        writeln!(err, "{lead}unrepaired:")?;
        for p in &r.problems {
            writeln!(err, "{lead}  {}: {}", p.line, p.message)?;
        }
        if r.capped {
            writeln!(
                err,
                "{lead}  (the list stops at {} lines)",
                crate::json_fix::PROBLEMS_MAX
            )?;
        }
    }
    Ok(())
}

/// Repairs one file in place through a temporary copy beside it, with the same guards a save uses:
/// a read-only file and a file another program wrote while the run worked are left alone unless
/// `force` says otherwise. A file with nothing to fix is not rewritten and keeps its date.
fn jsonl_fix_in_place(path: &Path, backup: bool, force: bool) -> Res<JsonlFixed> {
    if crate::decompress::detect(path).is_some() {
        return fail(format!(
            "{}: a compressed file cannot be rewritten in place; give -o OUT",
            display_path(path)
        ));
    }
    if let Some(m) = read_only_guard(path, force) {
        return fail(m);
    }
    let (buf, _) = open(path)?;
    if buf.codec.enc != encoding::Encoding::Utf8 {
        return fail(format!(
            "{}: fixing JSON Lines needs a UTF-8 file (it is {})",
            display_path(path),
            buf.codec.enc.name()
        ));
    }
    let was = Witness::at(path);
    let temp = crate::save::temp_path_for(path);
    let temp_file =
        crate::save::create_temp(&temp, path).map_err(|e| Fail(crate::save::describe(&e, path)))?;
    let written = (|| -> Res<crate::json_fix::FixReport> {
        let mut w =
            crate::decompress::guarded(&temp, io::BufWriter::with_capacity(8 << 20, &temp_file));
        let r = crate::json_fix::fix_lines(&buf, &mut w, &CancelToken::new(), None)
            .map_err(|e| Fail(format!("{}: {e}", display_path(path))))?
            .ok_or_else(|| Fail(format!("{}: cancelled", display_path(path))))?;
        w.flush()
            .map_err(|e| Fail(format!("{}: {e}", display_path(path))))?;
        drop(w);
        temp_file
            .sync_all()
            .map_err(|e| Fail(format!("{}: {e}", display_path(path))))?;
        Ok(r)
    })();
    drop(temp_file);
    let r = match written {
        Ok(r) => r,
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            return Err(e);
        }
    };
    // The handle the old text was read through goes before its place is taken: on Windows the swap
    // refuses to work while a process still holds the file open.
    drop(buf);
    let changed = r.fixes.total() > 0;
    if changed {
        if let Some(stale) = in_place_stale(was.as_ref(), path, force) {
            let _ = std::fs::remove_file(&temp);
            return fail(in_place_words(stale, path));
        }
        crate::save::finalize(&temp, path, backup).map_err(Fail)?;
    } else {
        let _ = std::fs::remove_file(&temp);
    }
    Ok(JsonlFixed { report: r, changed })
}

/// What repairing one file would do, without writing anything. In a batch a compressed file is
/// refused as in-place repair refuses it, because that is what the run would meet.
fn jsonl_fix_preview(path: &Path, batch: bool) -> Res<crate::json_fix::FixReport> {
    if batch && crate::decompress::detect(path).is_some() {
        return fail(format!(
            "{}: a compressed file cannot be rewritten in place; give -o OUT",
            display_path(path)
        ));
    }
    let (buf, _) = open(path)?;
    if buf.codec.enc != encoding::Encoding::Utf8 {
        return fail(if batch {
            format!(
                "{}: fixing JSON Lines needs a UTF-8 file (it is {})",
                display_path(path),
                buf.codec.enc.name()
            )
        } else {
            format!(
                "fixing JSON Lines needs a UTF-8 file ({} is {})",
                display_path(path),
                buf.codec.enc.name()
            )
        });
    }
    let r = crate::json_fix::fix_lines(&buf, &mut io::sink(), &CancelToken::new(), None)
        .map_err(|e| Fail(format!("{}: {e}", display_path(path))))?
        .ok_or_else(|| Fail(format!("{}: cancelled", display_path(path))))?;
    Ok(r)
}

fn cmd_jsonl_fix(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--in-place", "--bak", "--force", "--dry-run"],
        &["-o", "--output", "-r", "--recursive", "--names", "--except"],
    )?;
    let output = a.opt(&["-o", "--output"]);
    let recursive = a.opt(&["-r", "--recursive"]);
    let names = a.opt(&["--names"]);
    let except = a.opt(&["--except"]);
    if (names.is_some() || except.is_some()) && recursive.is_none() {
        return fail("--names and --except go with -r DIR");
    }
    let flag_in_place = a.flag(&["--in-place"]);
    let dry_run = a.flag(&["--dry-run"]);
    if flag_in_place && output.is_some() {
        return fail("--in-place and -o OUT cannot be used together");
    }
    if dry_run && (flag_in_place || output.is_some()) {
        return fail("--dry-run writes nothing: drop --in-place or -o");
    }
    let files = file_list(&a.rest, recursive, names, except, err)?;
    if files.is_empty() {
        return fail(match recursive {
            Some(d) => format!("{d} holds no file to repair"),
            None => "needs FILE".into(),
        });
    }
    let batch = recursive.is_some() || files.len() > 1;
    if batch && !flag_in_place && !dry_run {
        return fail(if recursive.is_some() {
            "-r repairs the files it finds: add --in-place, or --dry-run to report"
        } else {
            "repairing several files needs --in-place or --dry-run"
        });
    }
    if batch && output.is_some() {
        return fail("-o OUT names one output: a batch repairs every file in place instead");
    }
    let same_output =
        !batch && output.is_some_and(|t| crate::repair::same_file(Path::new(t), &files[0]));
    let in_place = flag_in_place || same_output;
    let backup = a.flag(&["--bak"]);
    let force = a.flag(&["--force"]);
    if !in_place && (backup || force) {
        return fail("--bak and --force only go with --in-place");
    }
    if batch {
        let mut totals = crate::json_fix::FixReport::default();
        let (mut changed, mut unchanged, mut skipped, mut failed) = (0u64, 0, 0, 0);
        for path in &files {
            if crate::replace_files::ours(path) {
                skipped += 1;
                continue;
            }
            let outcome = if dry_run {
                jsonl_fix_preview(path, true).map(|report| JsonlFixed {
                    changed: report.fixes.total() > 0,
                    report,
                })
            } else {
                jsonl_fix_in_place(path, backup, force)
            };
            match outcome {
                Ok(done) => {
                    totals.add(&done.report);
                    if done.changed {
                        changed += 1;
                    } else {
                        unchanged += 1;
                    }
                    if done.changed || !done.report.problems.is_empty() {
                        let name = display_path(path);
                        jsonl_fix_say(err, &done.report, "  ", Some(&name))?;
                    }
                }
                Err(Fail(m)) => {
                    failed += 1;
                    writeln!(err, "{m}")?;
                }
            }
        }
        writeln!(
            err,
            "files: {} (changed {changed}, unchanged {unchanged}, skipped {skipped}, \
             failed {failed})",
            files.len()
        )?;
        writeln!(err, "{}", totals.summary())?;
        if totals.fixes.total() > 0 {
            writeln!(err, "fixed: {}", totals.fixes.detail())?;
        }
        return Ok(if failed > 0 {
            2
        } else if totals.unrepaired > 0 {
            1
        } else {
            0
        });
    }
    let path = &files[0];
    if in_place {
        let done = jsonl_fix_in_place(path, backup, force)?;
        jsonl_fix_say(err, &done.report, "", None)?;
        return Ok(if done.report.unrepaired > 0 { 1 } else { 0 });
    }
    if dry_run {
        let r = jsonl_fix_preview(path, false)?;
        jsonl_fix_say(err, &r, "", None)?;
        return Ok(if r.unrepaired > 0 { 1 } else { 0 });
    }
    let (buf, _) = open(path)?;
    if buf.codec.enc != encoding::Encoding::Utf8 {
        return fail(format!(
            "fixing JSON Lines needs a UTF-8 file ({} is {})",
            display_path(path),
            buf.codec.enc.name()
        ));
    }
    let cancel = CancelToken::new();
    let mut got = None;
    with_output(output, out, |w| {
        got = crate::json_fix::fix_lines(&buf, w, &cancel, None)?;
        Ok(())
    })?;
    let r = got.ok_or_else(|| Fail("cancelled".into()))?;
    jsonl_fix_say(err, &r, "", None)?;
    Ok(if r.unrepaired > 0 { 1 } else { 0 })
}

/// Checks one file and writes its problems to `out`. `label`, when given, prefixes every problem
/// with the file it belongs to for a batch run. Returns how many problems were listed.
fn validate_one(
    path: &Path,
    a: &Args,
    forced: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
    label: Option<&str>,
) -> Res<u64> {
    let here = display_path(path);
    let lead = label.map(|n| format!("{n}: ")).unwrap_or_default();
    let where_ = label.unwrap_or("verilume validate");
    let run = (|| -> Res<u64> {
        let (buf, _) = open(path)?;
        let kind = match forced {
            Some(k) => k,
            None if a.flag(&["--lines"]) => "jsonl",
            None if a.flag(&["--json"]) => "json",
            None => sniff_kind(&buf),
        };
        if a.flag(&["--chat"]) {
            if kind != "jsonl" {
                return fail(
                    "--chat checks JSON Lines; pass --as jsonl or convert the document first",
                );
            }
            let c = crate::chat_check::check_lines(&buf, &CancelToken::new(), None, |_| {})?
                .unwrap_or_default();
            for p in &c.problems {
                let (line, _) = buf.line_of(p.at);
                writeln!(out, "{lead}{}: {}", line + 1, p.message)?;
            }
            if c.capped {
                writeln!(
                    err,
                    "{where_}: the list stops at {} problems, so the file has more than that",
                    crate::chat_check::PROBLEMS_MAX
                )?;
            }
            return Ok(c.problems.len() as u64);
        }
        if kind == "json" || kind == "jsonl" {
            let cancel = CancelToken::new();
            let c = if kind == "jsonl" {
                crate::json_check::check_lines(&buf, &cancel, None, |_| {})?
            } else {
                crate::json_check::check_document(&buf, &cancel, None)
            }
            .unwrap_or_default();
            let (mut at, mut line) = (0u64, 0u64);
            for p in &c.problems {
                buf.for_each_chunk(at..p.at, |base, ch| {
                    line += buf.codec.count_nl(ch, base);
                    true
                })
                .ok_or_else(|| Fail("could not read the file".into()))?;
                at = p.at;
                writeln!(out, "{lead}{}: byte {}: {}", line + 1, p.at, p.message)?;
            }
            // A check that stopped counting early cannot say the file has no more to fix, and the
            // exit code says only that something was found: the difference belongs in the report.
            if c.capped {
                writeln!(
                    err,
                    "{where_}: the list stops at {} problems, so the file has more than that",
                    crate::json_check::PROBLEMS_MAX
                )?;
            }
            return Ok(c.problems.len() as u64);
        }
        let mut numeric = Vec::new();
        for n in a
            .opt(&["--numeric"])
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
        {
            match n.parse::<usize>() {
                Ok(n) if n > 0 => numeric.push(n - 1),
                _ => return fail(format!("not a column number: {n}")),
            }
        }
        let g = table_of(&buf, &here, a)?;
        let c = crate::csv_check::check(
            &buf,
            g.dialect,
            g.header,
            &numeric,
            &CancelToken::new(),
            None,
            |_| {},
        )?
        .unwrap_or_default();
        let (mut at, mut line) = (0u64, 0u64);
        for p in &c.problems {
            buf.for_each_chunk(at..p.start, |base, ch| {
                line += buf.codec.count_nl(ch, base);
                true
            })
            .ok_or_else(|| Fail("could not read the file".into()))?;
            at = p.start;
            let what = match p.kind {
                crate::csv_check::Kind::Fields { got, want } => {
                    format!("{got} fields instead of {want}")
                }
                crate::csv_check::Kind::StrayQuote { col } => {
                    format!("column {}: a stray quote", col + 1)
                }
                crate::csv_check::Kind::Unclosed { col } => {
                    format!("column {}: a quote that is never closed", col + 1)
                }
                crate::csv_check::Kind::Control { col } => {
                    format!("column {}: a control character", col + 1)
                }
                crate::csv_check::Kind::NotNumber { col } => {
                    format!("column {}: not a number", col + 1)
                }
                crate::csv_check::Kind::Huge => "longer than 64 KB, not checked".to_string(),
            };
            writeln!(out, "{lead}{}: {what}", line + 1)?;
        }
        if c.capped {
            writeln!(
                err,
                "{where_}: the list stops at {} problems, so the file has more than that",
                crate::csv_check::PROBLEMS_MAX
            )?;
        }
        Ok(c.problems.len() as u64)
    })();
    run.map_err(|Fail(m)| {
        let named = format!("{here}: ");
        if m.starts_with(&named) {
            Fail(m)
        } else {
            Fail(format!("{here}: {m}"))
        }
    })
}

fn cmd_validate(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    // `--json` and `--lines` are the names before 0.15 (`--as json`, `--as jsonl`), kept until
    // 2.0.
    let a = Args::parse(
        args,
        &["--no-header", "--header", "--json", "--lines", "--chat"],
        &[
            "--as",
            "--numeric",
            "--skip",
            "--quote",
            "-r",
            "--recursive",
            "--names",
            "--except",
        ],
    )?;
    let recursive = a.opt(&["-r", "--recursive"]);
    let names = a.opt(&["--names"]);
    let except = a.opt(&["--except"]);
    if (names.is_some() || except.is_some()) && recursive.is_none() {
        return fail("--names and --except go with -r DIR");
    }
    let forced = match a.opt(&["--as"]).map(str::to_ascii_lowercase).as_deref() {
        Some("json") => Some("json"),
        Some("jsonl") => Some("jsonl"),
        Some("csv") => Some("csv"),
        Some(o) => return fail(format!("unknown --as {o} (json, jsonl, csv)")),
        None => None,
    };
    let files = file_list(&a.rest, recursive, names, except, err)?;
    if files.is_empty() {
        return fail(match recursive {
            Some(d) => format!("{d} holds no file to check"),
            None => "needs FILE".into(),
        });
    }
    let batch = recursive.is_some() || files.len() > 1;
    if !batch {
        let n = validate_one(&files[0], &a, forced, out, err, None)?;
        return Ok(if n > 0 { 1 } else { 0 });
    }
    let (mut clean, mut problems, mut skipped, mut failed, mut listed) = (0u64, 0, 0, 0, 0u64);
    for path in &files {
        if crate::replace_files::ours(path) {
            skipped += 1;
            continue;
        }
        let name = display_path(path);
        match validate_one(path, &a, forced, out, err, Some(&name)) {
            Ok(0) => clean += 1,
            Ok(n) => {
                problems += 1;
                listed += n;
            }
            Err(Fail(m)) => {
                failed += 1;
                writeln!(err, "{m}")?;
            }
        }
    }
    writeln!(
        err,
        "files: {} (clean {clean}, problems {problems}, skipped {skipped}, failed {failed})",
        files.len()
    )?;
    writeln!(err, "problems: {listed}")?;
    Ok(if failed > 0 {
        2
    } else if problems > 0 {
        1
    } else {
        0
    })
}

/// Near-duplicates inside an evaluation set, or records it shares with a training file. The text is
/// read from the common dataset fields unless `--field` names one, and a pair is reported with the
/// estimated similarity of the two records' MinHash sketches. A folder or several EVAL files are
/// each checked in turn, with the totals on the error stream and the exit code taken from all of
/// them; a run that writes a cleaned copy names one EVAL only.
fn cmd_eval_check(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &["--json"],
        &[
            "--against",
            "--field",
            "--threshold",
            "--top",
            "--keep",
            "--keep-train",
            "-o",
            "--output",
            "-r",
            "--recursive",
            "--names",
            "--except",
        ],
    )?;
    let recursive = a.opt(&["-r", "--recursive"]);
    let names = a.opt(&["--names"]);
    let except = a.opt(&["--except"]);
    if (names.is_some() || except.is_some()) && recursive.is_none() {
        return fail("--names and --except go with -r DIR");
    }
    let files = file_list(&a.rest, recursive, names, except, err)?;
    if files.is_empty() {
        return fail(match recursive {
            Some(d) => format!("{d} holds no file to check"),
            None => "needs EVAL".into(),
        });
    }
    let batch = recursive.is_some() || files.len() > 1;
    if !batch {
        return eval_check_one(args, out, err).map(|(code, _)| code);
    }
    if a.opt(&["--keep"]).is_some()
        || a.opt(&["--keep-train"]).is_some()
        || a.opt(&["-o", "--output"]).is_some()
    {
        return fail("--keep, --keep-train and -o write one file: give one EVAL, not a folder");
    }
    // The options of the run once, without the folder flags or the files they named; each EVAL is
    // then handed the same options with only its own path on the end.
    let folder_opts = ["-r", "--recursive", "--names", "--except"];
    let mut each = Vec::with_capacity(args.len());
    let mut skip_value = false;
    for (i, arg) in args.iter().enumerate() {
        if skip_value {
            skip_value = false;
            continue;
        }
        if a.positions.contains(&i) {
            continue;
        }
        if folder_opts.contains(&arg.as_str()) {
            skip_value = true;
            continue;
        }
        each.push(arg.clone());
    }
    let (mut clean, mut dirty, mut skipped, mut failed, mut matches) = (0u64, 0, 0, 0, 0u64);
    for path in &files {
        if crate::replace_files::ours(path) {
            skipped += 1;
            continue;
        }
        let mut run = each.clone();
        run.push(path.display().to_string());
        match eval_check_one(&run, out, err) {
            Ok((0, _)) => clean += 1,
            Ok((_, n)) => {
                dirty += 1;
                matches += n as u64;
            }
            Err(Fail(m)) => {
                failed += 1;
                writeln!(err, "{m}")?;
            }
        }
    }
    writeln!(
        err,
        "files: {} (clean {clean}, findings {dirty}, skipped {skipped}, failed {failed})",
        files.len()
    )?;
    writeln!(err, "findings: {matches}")?;
    Ok(if failed > 0 {
        2
    } else if matches > 0 {
        1
    } else {
        0
    })
}

/// Checks one EVAL, returning its exit code and how many matches it found.
fn eval_check_one(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<(i32, usize)> {
    let a = Args::parse(
        args,
        &[],
        &[
            "--against",
            "--field",
            "--threshold",
            "--top",
            "--keep",
            "--keep-train",
            "-o",
            "--output",
        ],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs EVAL");
    };
    let threshold = match a.opt(&["--threshold"]) {
        Some(t) => match t.parse::<f64>() {
            Ok(v) if v.is_finite() && (0.0..=1.0).contains(&v) => v,
            _ => return fail(format!("not a threshold between 0 and 1: {t}")),
        },
        None => crate::near_dup::DEFAULT_THRESHOLD,
    };
    let top = match a.opt(&["--top"]) {
        Some(t) => Some(
            t.parse::<usize>()
                .map_err(|_| Fail(format!("not a count: {t}")))?,
        ),
        None => None,
    };
    let field = match a.opt(&["--field"]) {
        Some(f) if !f.trim().is_empty() => Some(f.to_string()),
        Some(_) => return fail("--field needs a field name"),
        None => None,
    };
    let keep_arg = match a.opt(&["--keep"]) {
        Some("") => return fail("--keep needs a file name"),
        other => other,
    };
    let keep_train_arg = match a.opt(&["--keep-train"]) {
        Some("") => return fail("--keep-train needs a file name"),
        other => other,
    };
    let opts = crate::near_dup::Options {
        field: field.clone(),
        threshold,
    };
    let eval = Path::new(file);
    let train = a.opt(&["--against"]).map(Path::new);
    let keep = keep_arg.map(Path::new);
    let keep_train = keep_train_arg.map(Path::new);
    if keep.is_some() && keep_train.is_some() {
        return fail("--keep and --keep-train cannot be used together");
    }
    if keep_train.is_some() && train.is_none() {
        return fail("--keep-train needs --against TRAIN");
    }
    let report_target = a.opt(&["-o", "--output"]);
    let report_path = report_target.map(Path::new);
    if let Some(keep) = keep {
        for other in [Some(eval), train, report_path].into_iter().flatten() {
            if crate::repair::same_file(keep, other) {
                return fail(format!("--keep would write over {}", display_path(other)));
            }
        }
    }
    if let Some(keep_train) = keep_train {
        for other in [Some(eval), train, report_path].into_iter().flatten() {
            if crate::repair::same_file(keep_train, other) {
                return fail(format!(
                    "--keep-train would write over {}",
                    display_path(other)
                ));
            }
        }
    }
    if let Some(report) = report_path {
        for other in [Some(eval), train].into_iter().flatten() {
            if crate::repair::same_file(report, other) {
                return fail(format!("--output would write over {}", display_path(other)));
            }
        }
    }
    let (eval_buf, _) = open(eval)?;
    let cancel = CancelToken::new();
    let as_json = json();
    // A sweep lists every pair unless asked to stop; the text report names ten, which is already
    // the story a person reads.
    let shown = if as_json {
        top.unwrap_or(usize::MAX)
    } else {
        top.unwrap_or(10)
    };
    let check_report = |report: &crate::near_dup::Report| -> Res<()> {
        if report.scanned.records == 0 {
            return fail(format!("{}: no JSON Lines records", display_path(eval)));
        }
        if report.scanned.used == 0 {
            return fail(format!(
                "{}: no record held text to compare; --field names the field",
                display_path(eval)
            ));
        }
        if let (Some(train), Some(corpus)) = (train, &report.corpus) {
            if corpus.records == 0 {
                return fail(format!("{}: no JSON Lines records", display_path(train)));
            }
            if corpus.used == 0 {
                return fail(format!(
                    "{}: no record held text to compare; --field names the field",
                    display_path(train)
                ));
            }
        }
        Ok(())
    };
    #[derive(Clone, Copy)]
    enum CleanSide {
        Eval,
        Train,
    }
    let render = |w: &mut dyn WriteSeek,
                  report: &crate::near_dup::Report,
                  clean: Option<(CleanSide, &Path, u64, u64)>|
     -> Res<()> {
        if as_json {
            for f in report.findings.iter().take(shown) {
                let rec = crate::json_findings::eval_check_finding_record(eval, train, f);
                writeln!(w, "{rec}")?;
            }
            let mut rec = crate::json_findings::eval_check_total_record(eval, train, &opts, report);
            if let Some((side, path, kept, dropped)) = clean {
                let key = match side {
                    CleanSide::Eval => "clean",
                    CleanSide::Train => "clean_train",
                };
                rec[key] = serde_json::json!({
                    "out": display_path(path),
                    "kept": kept,
                    "dropped": dropped,
                });
            }
            writeln!(w, "{rec}")?;
            return Ok(());
        }
        writeln!(w, "eval: {}", display_path(eval))?;
        if let Some(train) = train {
            writeln!(w, "against: {}", display_path(train))?;
        }
        if let Some(f) = &field {
            writeln!(w, "field: {f}")?;
        }
        if let Some(stats) = &report.corpus {
            writeln!(
                w,
                "against records: {} (used {}, without text {}, not JSON {})",
                stats.records, stats.used, stats.missing, stats.bad
            )?;
        }
        let s = &report.scanned;
        writeln!(
            w,
            "records: {} (used {}, without text {}, not JSON {})",
            s.records, s.used, s.missing, s.bad
        )?;
        writeln!(w, "threshold: {threshold}")?;
        let total = report.findings.len();
        writeln!(
            w,
            "{total} {}",
            if total == 1 { "match" } else { "matches" }
        )?;
        for f in report.findings.iter().take(shown) {
            if train.is_some() {
                writeln!(
                    w,
                    "  eval line {} ~ train line {}: similarity {:.2}",
                    f.left, f.right, f.similarity
                )?;
            } else {
                writeln!(
                    w,
                    "  line {} ~ line {}: similarity {:.2}",
                    f.left, f.right, f.similarity
                )?;
            }
        }
        if total > shown {
            writeln!(w, "  (+{} more; raise --top to list them)", total - shown)?;
        }
        if let Some((side, path, kept, dropped)) = clean {
            let label = match side {
                CleanSide::Eval => "clean",
                CleanSide::Train => "clean train",
            };
            let lines = if kept == 1 { "line" } else { "lines" };
            let records = if dropped == 1 { "record" } else { "records" };
            writeln!(
                w,
                "{label}: {} ({kept} {lines} kept, {dropped} {records} dropped)",
                display_path(path)
            )?;
        }
        Ok(())
    };
    let mut report = None;
    let clean_copy = match (keep, keep_train) {
        (Some(path), _) => Some((keep_arg.unwrap(), path, CleanSide::Eval)),
        (_, Some(path)) => Some((keep_train_arg.unwrap(), path, CleanSide::Train)),
        _ => None,
    };
    if let Some((target_s, target, side)) = clean_copy {
        with_output(Some(target_s), &mut io::sink(), |w| {
            let cleaned = match side {
                CleanSide::Eval => match train {
                    Some(train) => {
                        let (train_buf, _) = open(train)?;
                        crate::near_dup::clean_against(
                            &eval_buf, &train_buf, w, &opts, &cancel, None,
                        )
                    }
                    None => crate::near_dup::clean_within(&eval_buf, w, &opts, &cancel, None),
                },
                CleanSide::Train => {
                    let Some(train) = train else {
                        return Err(Fail("--keep-train needs --against TRAIN".into()));
                    };
                    let (train_buf, _) = open(train)?;
                    crate::near_dup::clean_train(&eval_buf, &train_buf, w, &opts, &cancel, None)
                }
            }
            .map_err(|e| Fail(e.to_string()))?
            .ok_or_else(|| Fail("cancelled".into()))?;
            check_report(&cleaned.report)?;
            with_output(report_target, out, |rw| {
                render(
                    rw,
                    &cleaned.report,
                    Some((side, target, cleaned.kept, cleaned.dropped)),
                )
            })?;
            report = Some(cleaned.report);
            Ok(())
        })?;
    } else {
        let checked = match train {
            Some(train) => {
                let (train_buf, _) = open(train)?;
                crate::near_dup::check_against(&eval_buf, &train_buf, &opts, &cancel, None)
            }
            None => crate::near_dup::check_within(&eval_buf, &opts, &cancel, None),
        }
        .map_err(|e| Fail(e.to_string()))?
        .ok_or_else(|| Fail("cancelled".into()))?;
        check_report(&checked)?;
        with_output(report_target, out, |w| render(w, &checked, None))?;
        report = Some(checked);
    }
    let report = report.unwrap();
    if report.capped {
        writeln!(
            err,
            "verilume eval-check: the list stops at {} matches, so there are more than that",
            crate::near_dup::FINDINGS_MAX
        )?;
    }
    let found = report.findings.len();
    Ok((if found == 0 { 0 } else { 1 }, found))
}

/// What the records of a JSON file disagree about their shape being: the fields not every record
/// has, the ones that hold more than one kind of value, and the names that read as each other
/// misspelled. It is the question a campaign asks before it writes patches, and the one it asks
/// afterwards to see that its own field names did not grow.
/// Reads one file's records and writes its shape census to `out`. Returns how many findings it has.
fn schema_one<W: Write + ?Sized>(path: &Path, top: usize, many: bool, out: &mut W) -> Res<usize> {
    let here = display_path(path);
    let run = (|| -> Res<usize> {
        let (buf, _) = open(path)?;
        let f = crate::json_fields::field_stats(&buf, &CancelToken::new(), None)
            .map_err(Fail)?
            .unwrap_or_default();
        if f.records == 0 {
            return fail(format!("{here}: no JSON records"));
        }
        let d = f.drift();
        if json() {
            let rec = crate::json_findings::schema_record(path, &f, &d, top);
            writeln!(out, "{rec}")?;
            return Ok(d.findings());
        }
        let list = |w: &mut W, what: &str, items: &[String]| -> Res<()> {
            let shown: Vec<&str> = items.iter().map(String::as_str).take(top).collect();
            let more = items.len() - shown.len();
            write!(w, "  {what}: {}", shown.join(", "))?;
            if more > 0 {
                write!(w, " (+{more} more)")?;
            }
            writeln!(w)?;
            Ok(())
        };
        if many {
            writeln!(out, "file: {here}")?;
        }
        writeln!(out, "records: {}", f.records)?;
        if f.skipped > 0 {
            writeln!(out, "lines that were not records: {}", f.skipped)?;
        }
        writeln!(out, "fields: {}", f.stats.len())?;
        if f.capped {
            writeln!(
                out,
                "fields: more than {} were counted",
                crate::json_fields::PATHS_MAX
            )?;
        }
        if !d.missing.is_empty() {
            let items: Vec<String> = d
                .missing
                .iter()
                .map(|(p, seen)| format!("{p} ({seen} of {})", f.records))
                .collect();
            list(out, "not in every record", &items)?;
        }
        if !d.mixed.is_empty() {
            let items: Vec<String> = d.mixed.iter().map(|(p, t)| format!("{p} ({t})")).collect();
            list(out, "more than one kind of value", &items)?;
        }
        if !d.clashes.is_empty() {
            let items: Vec<String> = d
                .clashes
                .iter()
                .map(|(a, b, e)| format!("{a}, {b} ({e} edits)"))
                .collect();
            list(out, "names that read as each other misspelled", &items)?;
        }
        Ok(d.findings())
    })();
    run.map_err(|Fail(m)| {
        let named = format!("{here}: ");
        if m.starts_with(&named) {
            Fail(m)
        } else {
            Fail(format!("{here}: {m}"))
        }
    })
}

fn cmd_schema(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &[],
        &[
            "-o",
            "--output",
            "--top",
            "-r",
            "--recursive",
            "--names",
            "--except",
        ],
    )?;
    let recursive = a.opt(&["-r", "--recursive"]);
    let names = a.opt(&["--names"]);
    let except = a.opt(&["--except"]);
    if (names.is_some() || except.is_some()) && recursive.is_none() {
        return fail("--names and --except go with -r DIR");
    }
    let top = match a.opt(&["--top"]) {
        Some(n) => n
            .parse::<usize>()
            .map_err(|_| Fail(format!("not a count: {n}")))?,
        None => 10,
    };
    let files = file_list(&a.rest, recursive, names, except, err)?;
    if files.is_empty() {
        return fail(match recursive {
            Some(d) => format!("{d} holds no file to check"),
            None => "needs FILE".into(),
        });
    }
    let batch = recursive.is_some() || files.len() > 1;
    let (mut found, mut clean, mut dirty, mut skipped, mut failed) = (0usize, 0u64, 0, 0, 0);
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        for path in &files {
            if batch && crate::replace_files::ours(path) {
                skipped += 1;
                continue;
            }
            match schema_one(path, top, batch, w) {
                Ok(0) => clean += 1,
                Ok(n) => {
                    dirty += 1;
                    found += n;
                }
                Err(Fail(m)) => {
                    if !batch {
                        return Err(Fail(m));
                    }
                    failed += 1;
                    writeln!(err, "{m}")?;
                }
            }
        }
        if batch {
            writeln!(
                err,
                "files: {} (clean {clean}, findings {dirty}, skipped {skipped}, failed {failed})",
                files.len()
            )?;
            writeln!(err, "findings: {found}")?;
        }
        Ok(())
    })?;
    Ok(if failed > 0 {
        2
    } else if found > 0 {
        1
    } else {
        0
    })
}

/// How the shape of one JSON file differs from the shape of another: the fields the second one no
/// longer has, the ones it grew, the kinds that moved and the field that stopped being held by every
/// record. It is the check a repaired file passes after a round, where `jsondiff` compares two
/// documents rather than two corpora and has nothing to say about a corpus of records.
/// Reads one file's shape census for `shapediff`; a file with no JSON records is an error.
fn shapediff_shape(path: &Path) -> Res<crate::json_fields::Fields> {
    let here = display_path(path);
    let run = (|| -> Res<crate::json_fields::Fields> {
        let (buf, _) = open(path)?;
        let f = crate::json_fields::field_stats(&buf, &CancelToken::new(), None)
            .map_err(Fail)?
            .unwrap_or_default();
        if f.records == 0 {
            return fail(format!("{here}: no JSON records"));
        }
        Ok(f)
    })();
    run.map_err(|Fail(m)| {
        let named = format!("{here}: ");
        if m.starts_with(&named) {
            Fail(m)
        } else {
            Fail(format!("{here}: {m}"))
        }
    })
}

/// The human report of one `shapediff` pair, without naming the files.
fn shapediff_text<W: Write + ?Sized>(
    w: &mut W,
    before: &crate::json_fields::Fields,
    after: &crate::json_fields::Fields,
    d: &crate::json_fields::ShapeDiff,
    top: usize,
) -> Res<()> {
    writeln!(w, "records: {} -> {}", before.records, after.records)?;
    writeln!(w, "fields: {} -> {}", before.stats.len(), after.stats.len())?;
    fn list<W: Write + ?Sized>(w: &mut W, what: &str, items: &[String], top: usize) -> Res<()> {
        let shown: Vec<&str> = items.iter().map(String::as_str).take(top).collect();
        let more = items.len() - shown.len();
        write!(w, "  {what}: {}", shown.join(", "))?;
        if more > 0 {
            write!(w, " (+{more} more)")?;
        }
        writeln!(w)?;
        Ok(())
    }
    let items: Vec<String> = d
        .dropped
        .iter()
        .map(|(p, (s, r))| format!("{p} ({s} of {r})"))
        .collect();
    if !items.is_empty() {
        list(w, "only in the first file", &items, top)?;
    }
    let items: Vec<String> = d
        .added
        .iter()
        .map(|(p, (s, r))| format!("{p} ({s} of {r})"))
        .collect();
    if !items.is_empty() {
        list(w, "only in the second file", &items, top)?;
    }
    let items: Vec<String> = d
        .kinds
        .iter()
        .map(|(p, x, y)| format!("{p}: {x} -> {y}"))
        .collect();
    if !items.is_empty() {
        list(w, "kinds that changed", &items, top)?;
    }
    let items: Vec<String> = d
        .optional
        .iter()
        .map(|(p, x, y)| format!("{p}: {} of {}, {} of {}", x.0, x.1, y.0, y.1))
        .collect();
    if !items.is_empty() {
        list(w, "held by every record in one file only", &items, top)?;
    }
    if d.findings() == 0 {
        writeln!(w, "shapes agree: the same fields, kinds and coverage.")?;
    }
    Ok(())
}

/// Compares JSON record shapes: two files as they are, or with `--against REF`, every FILE or
/// every file `-r DIR` reaches against one reference shape. A batch prints each comparison in
/// turn, skips Verilume work files, names a failed file while the rest continue, and closes with
/// the file and finding totals on stderr. A run that names one output file takes BEFORE AFTER only.
fn cmd_shapediff(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &[],
        &[
            "-o",
            "--output",
            "--top",
            "--against",
            "-r",
            "--recursive",
            "--names",
            "--except",
        ],
    )?;
    let recursive = a.opt(&["-r", "--recursive"]);
    let names = a.opt(&["--names"]);
    let except = a.opt(&["--except"]);
    if (names.is_some() || except.is_some()) && recursive.is_none() {
        return fail("--names and --except go with -r DIR");
    }
    let against = a.opt(&["--against"]);
    if against.is_none() && recursive.is_none() {
        return shapediff_one(args, out);
    }
    let Some(reference) = against.map(Path::new) else {
        return fail("--against REF names the shape to compare each file with");
    };
    if a.opt(&["-o", "--output"]).is_some() {
        return fail("-o OUT writes one comparison: give BEFORE AFTER instead of a batch");
    }
    let files = file_list(&a.rest, recursive, names, except, err)?;
    if files.is_empty() {
        return fail(match recursive {
            Some(d) => format!("{d} holds no file to check"),
            None => "needs FILE".into(),
        });
    }
    let top = match a.opt(&["--top"]) {
        Some(n) => n
            .parse::<usize>()
            .map_err(|_| Fail(format!("not a count: {n}")))?,
        None => 10,
    };
    let reference_shape = shapediff_shape(reference)?;
    let as_json = json();
    let (mut clean, mut dirty, mut skipped, mut failed, mut listed) = (0u64, 0, 0, 0, 0u64);
    for path in &files {
        if crate::replace_files::ours(path) {
            skipped += 1;
            continue;
        }
        match shapediff_shape(path) {
            Ok(after) => {
                let d = reference_shape.shape_diff(&after);
                if as_json {
                    let rec = crate::json_findings::shapediff_record(
                        reference,
                        path,
                        &reference_shape,
                        &after,
                        &d,
                        top,
                    );
                    writeln!(out, "{rec}")?;
                } else {
                    writeln!(out, "file: {}", display_path(path))?;
                    writeln!(out, "against: {}", display_path(reference))?;
                    shapediff_text(out, &reference_shape, &after, &d, top)?;
                }
                let found = d.findings();
                if found == 0 {
                    clean += 1;
                } else {
                    dirty += 1;
                    listed += found as u64;
                }
            }
            Err(Fail(m)) => {
                failed += 1;
                writeln!(err, "{m}")?;
            }
        }
    }
    writeln!(
        err,
        "files: {} (clean {clean}, findings {dirty}, skipped {skipped}, failed {failed})",
        files.len()
    )?;
    writeln!(err, "findings: {listed}")?;
    Ok(if failed > 0 {
        2
    } else if listed > 0 {
        1
    } else {
        0
    })
}

/// One `shapediff` pair, BEFORE then AFTER, with its report on the console or `-o OUT`.
fn shapediff_one(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &[], &["-o", "--output", "--top"])?;
    let [first, second] = &a.rest[..] else {
        return fail("needs two files: BEFORE AFTER");
    };
    let top = match a.opt(&["--top"]) {
        Some(n) => n
            .parse::<usize>()
            .map_err(|_| Fail(format!("not a count: {n}")))?,
        None => 10,
    };
    let pa = PathBuf::from(first);
    let before = shapediff_shape(&pa)?;
    let pb = PathBuf::from(second);
    let after = shapediff_shape(&pb)?;
    let d = before.shape_diff(&after);
    let as_json = json();
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        if as_json {
            let rec = crate::json_findings::shapediff_record(&pa, &pb, &before, &after, &d, top);
            writeln!(w, "{rec}")?;
            return Ok(());
        }
        shapediff_text(w, &before, &after, &d, top)
    })?;
    Ok(if d.findings() == 0 { 0 } else { 1 })
}

fn cmd_extract(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &[
            "-i",
            "--ignore-case",
            "-w",
            "--word",
            "-E",
            "--regex",
            "--count",
        ],
        &["-g", "--group", "-o", "--output"],
    )?;
    let [pattern, file] = &a.rest[..] else {
        return fail("needs PATTERN and FILE");
    };
    let group = a
        .opt(&["-g", "--group"])
        .map(|g| {
            g.parse::<usize>()
                .map_err(|_| Fail(format!("not a group number: {g}")))
        })
        .transpose()?
        .unwrap_or(0);
    let (buf, _) = open(Path::new(file))?;
    let m = Matcher::new(&query(&a, pattern), buf.codec).map_err(Fail)?;
    if group > crate::search::group_names(&m).len() {
        return fail(format!("the pattern has no group {group}"));
    }
    let cancel = CancelToken::new();
    let mut n = 0;
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        if a.flag(&["--count"]) {
            let t = crate::extract::count(&buf, &m, group, 0..buf.len(), &cancel, None)?
                .unwrap_or_default();
            for (v, c) in &t.values {
                writeln!(w, "{c}\t{v}")?;
            }
            n = t.matches;
        } else {
            n = crate::extract::write_values_to(
                &buf,
                &m,
                group,
                0..buf.len(),
                &mut &mut *w,
                &cancel,
                None,
            )?
            .unwrap_or(0);
        }
        Ok(())
    })?;
    Ok(if n > 0 { 0 } else { 1 })
}

fn cmd_patterns(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &["--rare"], &["--top", "-o", "--output"])?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let top = a
        .opt(&["--top"])
        .map(|n| {
            n.parse::<usize>()
                .map_err(|_| Fail(format!("not a number: {n}")))
        })
        .transpose()?;
    let (buf, _) = open(Path::new(file))?;
    let mut p =
        crate::patterns::build(&buf, None, &CancelToken::new(), None, |_| {})?.unwrap_or_default();
    crate::patterns::sort(&mut p.templates, a.flag(&["--rare"]));
    if let Some(n) = top {
        p.templates.truncate(n);
    }
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        Ok(crate::patterns::to_csv(&p.templates, &mut &mut *w)?)
    })?;
    Ok(0)
}

/// The lines from the time of option `from` up to (not including) that of `to`, so adjacent
/// ranges share no line (the whole file without them).
fn range_between(a: &Args, buf: &TextBuf, from: &str, to: &str) -> Res<(u64, u64)> {
    let (f, t) = (a.opt(&[from]), a.opt(&[to]));
    if f.is_none() && t.is_none() {
        return Ok((0, buf.len()));
    }
    let parse = |t: Option<&str>| {
        t.map(|t| timestamp::parse_input(t).ok_or_else(|| Fail(format!("not a time: {t}"))))
            .transpose()
    };
    crate::log_compare::time_span(buf, parse(f)?, parse(t)?, &CancelToken::new())
        .map_err(|_| Fail("the file has no timestamps".into()))
}

fn cmd_compare_logs(args: &[String], out: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(
        args,
        &[],
        &[
            "--a-from", "--a-to", "--b-from", "--b-to", "--top", "-o", "--output",
        ],
    )?;
    let (fa, fb) = match &a.rest[..] {
        [x] => (x, x),
        [x, y] => (x, y),
        _ => return fail("needs A [B]: two logs, or one with --a-to and --b-from"),
    };
    let top = a
        .opt(&["--top"])
        .map(|n| {
            n.parse::<usize>()
                .map_err(|_| Fail(format!("not a number: {n}")))
        })
        .transpose()?
        .unwrap_or(20);
    let (ba, _) = open(Path::new(fa))?;
    let other = (fb != fa).then(|| open(Path::new(fb))).transpose()?;
    let bb = other.as_ref().map_or(&ba, |x| &x.0);
    let ra = range_between(&a, &ba, "--a-from", "--a-to")?;
    let rb = range_between(&a, bb, "--b-from", "--b-to")?;
    let c = crate::log_compare::compare(
        &crate::log_compare::Side {
            buf: &ba,
            range: ra,
        },
        &crate::log_compare::Side { buf: bb, range: rb },
        &CancelToken::new(),
        None,
    )?
    .unwrap_or_default();
    let name = |f: &str, r: (u64, u64), len: u64| {
        let n = Path::new(f)
            .file_name()
            .map_or_else(|| f.to_string(), |n| n.to_string_lossy().into_owned());
        if r == (0, len) {
            n
        } else {
            format!("{n} (bytes {}–{})", r.0, r.1)
        }
    };
    let md = c.markdown(
        &name(fa, ra, ba.len()),
        &name(fb, rb, bb.len()),
        top,
        &|s| s.to_string(),
    );
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        Ok(w.write_all(md.as_bytes())?)
    })?;
    Ok(0)
}

fn cmd_case(args: &[String], out: &mut dyn Write) -> Res<i32> {
    use crate::case::{self, Case, EvidenceState, SourceState};
    let a = Args::parse(
        args,
        &["--relocate"],
        &["--lines", "--note", "--title", "-o", "--output", "--report"],
    )?;
    let (file, action, more) = match &a.rest[..] {
        [f] => (f, "show", &[][..]),
        [f, act, more @ ..] => (f, act.as_str(), more),
        _ => return fail("needs CASE [show | check | report | add FILE:LINE]"),
    };
    let path = std::path::absolute(file).unwrap_or_else(|_| PathBuf::from(file));
    let dir = path.parent().map(Path::to_path_buf);
    let load = || Case::load(&path).map_err(Fail);
    let where_ = |c: &Case, ev: &case::Evidence| {
        format!("{}:{}", c.source_name(ev.source), ev.line_span().0)
    };
    match (action, more) {
        ("show", []) => {
            let c = load()?;
            let title = if c.title.is_empty() {
                "(no title)"
            } else {
                &c.title
            };
            let n = |k: usize, one: &str, many: &str| {
                format!("{k} {}", if k == 1 { one } else { many })
            };
            writeln!(
                out,
                "{title} ({}, {})",
                n(c.sources.len(), "source", "sources"),
                n(c.evidence.len(), "piece of evidence", "pieces of evidence")
            )?;
            if !c.summary.trim().is_empty() {
                writeln!(out, "{}", c.summary.trim())?;
            }
            writeln!(out, "Sources:")?;
            for s in &c.sources {
                let member = s
                    .member
                    .as_deref()
                    .map(|m| format!(" › {m}"))
                    .unwrap_or_default();
                writeln!(
                    out,
                    "  {}  {}{member}  {}  {}",
                    s.id,
                    s.path,
                    human_bytes(s.size),
                    s.modified.as_deref().unwrap_or("")
                )?;
            }
            writeln!(out, "Evidence:")?;
            for (i, ev) in c.evidence.iter().enumerate() {
                let mut time = ev.time.clone().unwrap_or_default();
                if let Some(z) = ev.zone.as_deref().filter(|z| !time.ends_with(*z)) {
                    time = format!("{time} {z}");
                }
                writeln!(
                    out,
                    "  {}  {}  {time}  {}",
                    i + 1,
                    where_(&c, ev),
                    ev.note.trim()
                )?;
                let first = ev.text.lines().next().unwrap_or_default();
                let shown: String = first.chars().take(160).collect();
                writeln!(out, "     {shown}")?;
            }
            Ok(0)
        }
        ("report", []) => {
            let c = load()?;
            if let Some(chosen) = a.opt(&["--report"]) {
                if a.opt(&["-o", "--output"]).is_some() {
                    return fail("use either -o or --report");
                }
                let chosen = PathBuf::from(chosen);
                guard_report_path(&chosen, &[path.as_path()])?;
                let (md_text, json_text) = case::report_pair(&c, None, &|t| t.to_string());
                write_text_pair(&chosen, &md_text, &json_text)?;
                return Ok(0);
            }
            let md = case::markdown(&c, None, &|t| t.to_string());
            with_output(a.opt(&["-o", "--output"]), out, |w| {
                Ok(w.write_all(md.as_bytes())?)
            })?;
            Ok(0)
        }
        ("check", []) => {
            let mut c = load()?;
            let mut r = case::check(&c, &mut |s| case::open_source(s, dir.as_deref()));
            let mut moved = Vec::new();
            if a.flag(&["--relocate"]) {
                for s in c.sources.clone() {
                    let lost: Vec<usize> = (0..c.evidence.len())
                        .filter(|&i| {
                            c.evidence[i].source == s.id
                                && matches!(
                                    r.evidence[i],
                                    EvidenceState::Changed | EvidenceState::OutOfRange
                                )
                        })
                        .collect();
                    if lost.is_empty() {
                        continue;
                    }
                    let before = moved.len();
                    let Ok(o) = case::open_source(&s, dir.as_deref()) else {
                        continue;
                    };
                    // Exact line numbers for a local file; a remote one is not read twice.
                    let buf = case::buffer_of(o.source.clone(), !o.source.is_remote())?;
                    for i in lost {
                        let Some(to) = case::relocate(&buf, &c.evidence[i], &CancelToken::new())
                        else {
                            continue;
                        };
                        let ev = &mut c.evidence[i];
                        let (n, exact) = buf.line_of(to.start);
                        ev.start = to.start;
                        ev.end = to.end;
                        ev.line = n + 1;
                        ev.line_exact = exact;
                        moved.push(i);
                    }
                    if moved.len() > before {
                        // The source as it is now: the next check finds it unchanged.
                        if let Ok(fresh) = case::source_ref(
                            &s.path,
                            s.member.clone(),
                            s.unpacked,
                            &o.source,
                            o.modified,
                            &s.encoding,
                            dir.as_deref(),
                        ) {
                            if let Some(x) = c.sources.iter_mut().find(|x| x.id == s.id) {
                                *x = case::SourceRef {
                                    id: s.id,
                                    rel: fresh.rel.or(x.rel.take()),
                                    ..fresh
                                };
                            }
                        }
                    }
                }
                if !moved.is_empty() {
                    c.save(&path)
                        .map_err(|e| Fail(format!("{}: {e}", display_path(&path))))?;
                    r = case::check(&c, &mut |s| case::open_source(s, dir.as_deref()));
                }
            }
            for s in &c.sources {
                let st = r
                    .source_state(s.id)
                    .cloned()
                    .unwrap_or(SourceState::NotChecked);
                let why = match &st {
                    SourceState::Missing(e) => format!(": {e}"),
                    _ => String::new(),
                };
                writeln!(
                    out,
                    "source {} {}: {}{why}",
                    s.id,
                    s.path,
                    case::source_state_text(&st).to_lowercase()
                )?;
            }
            for (i, ev) in c.evidence.iter().enumerate() {
                let st = r.evidence[i];
                let note = if moved.contains(&i) {
                    " (moved here, saved)"
                } else {
                    ""
                };
                writeln!(
                    out,
                    "evidence {} {}: {}{note}",
                    i + 1,
                    where_(&c, ev),
                    case::evidence_state_text(st).to_lowercase()
                )?;
            }
            writeln!(
                out,
                "{} of {} in place, {} changed, {} past the end, {} not checked",
                r.count(EvidenceState::Ok),
                c.evidence.len(),
                r.count(EvidenceState::Changed),
                r.count(EvidenceState::OutOfRange),
                r.count(EvidenceState::Unchecked)
            )?;
            Ok(if r.all_ok() { 0 } else { 1 })
        }
        ("add", [target]) => {
            let (fpath, line) = target
                .rsplit_once(':')
                .and_then(|(f, l)| Some((f, l.parse::<u64>().ok().filter(|&n| n > 0)?)))
                .ok_or_else(|| Fail(format!("not FILE:LINE: {target}")))?;
            let count = a
                .opt(&["--lines"])
                .map(|n| {
                    n.parse::<u64>()
                        .ok()
                        .filter(|&n| n > 0)
                        .ok_or_else(|| Fail(format!("not a number of lines: {n}")))
                })
                .transpose()?
                .unwrap_or(1);
            let mut c = if path.exists() {
                load()?
            } else {
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Case::new(&stem)
            };
            if let Some(t) = a.opt(&["--title"]) {
                c.title = t.trim().to_string();
            }
            let fpath = std::path::absolute(fpath).unwrap_or_else(|_| PathBuf::from(fpath));
            let unpacked = crate::decompress::detect(&fpath).is_some();
            let (buf, det) = open(&fpath)?;
            let src = buf.source.clone();
            let buf = TextBuf::new(
                src.clone(),
                crate::index::build_blocking(&src, det.codec),
                det.codec,
            );
            let mut buf = buf;
            buf.blocking = true;
            // A last line break ends the last line; it does not start one.
            let nl = buf.codec.nl_unit();
            let ends_nl = buf.len() >= nl.len() as u64
                && buf
                    .read(buf.len() - nl.len() as u64..buf.len())
                    .is_some_and(|b| &b[..] == nl);
            let total = buf.line_count().0 - u64::from(ends_nl);
            if line > total.max(1) {
                return fail(format!(
                    "{} has {total} lines, not {line}",
                    display_path(&fpath)
                ));
            }
            let start = buf.line_start(line - 1).map_or(0, |x| x.0);
            let end = buf
                .line_start(line - 1 + count)
                .map_or(buf.len(), |x| x.0)
                .max(start + 1)
                .min(buf.len());
            let mut ev = case::capture(&buf, start..end).map_err(|e| {
                Fail(match e {
                    case::CaptureError::TooLong => "more than 1 MB of lines".to_string(),
                    case::CaptureError::Empty => format!("line {line} is empty"),
                    case::CaptureError::Read => "the lines could not be read".to_string(),
                })
            })?;
            ev.note = a.opt(&["--note"]).unwrap_or_default().trim().to_string();
            let modified = std::fs::metadata(&fpath).and_then(|m| m.modified()).ok();
            let sr = case::source_ref(
                &display_path(&fpath),
                None,
                unpacked,
                &src,
                modified,
                det.codec.enc.name(),
                dir.as_deref(),
            )?;
            let i = c.add(sr, &src, ev);
            if let Some(d) = &dir {
                std::fs::create_dir_all(d)?;
            }
            c.save(&path)
                .map_err(|e| Fail(format!("{}: {e}", display_path(&path))))?;
            writeln!(
                out,
                "evidence {} {} in {}",
                i + 1,
                where_(&c, &c.evidence[i]),
                display_path(&path)
            )?;
            Ok(0)
        }
        _ => fail(format!(
            "unknown action {action}: show, check, report or add FILE:LINE"
        )),
    }
}

fn cmd_traces(args: &[String], out: &mut dyn Write) -> Res<i32> {
    use crate::trace::{self, Sort};
    let a = Args::parse(args, &[], &["--sort", "--top", "--grep"])?;
    let (file, id) = match &a.rest[..] {
        [f] => (f, None),
        [f, id] => (f, Some(id.as_str())),
        _ => return fail("needs FILE [TRACE_ID]"),
    };
    let sort = match a.opt(&["--sort"]).unwrap_or("slowest") {
        "slowest" => Sort::Slowest,
        "errors" => Sort::Errors,
        "spans" => Sort::Spans,
        "start" => Sort::Start,
        s => {
            return fail(format!(
                "--sort is slowest, errors, spans or start, not {s}"
            ))
        }
    };
    let top = match a.opt(&["--top"]) {
        Some(n) => Some(
            n.parse::<usize>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| Fail(format!("not a number: {n}")))?,
        ),
        None => None,
    };
    let (buf, _) = open(Path::new(file))?;
    let tr = trace::read(&buf, &CancelToken::new(), None)
        .map_err(|e| Fail(format!("{file}: {e}")))?
        .unwrap_or_default();
    if tr.traces.is_empty() {
        if tr.log_lines > 0 {
            eprintln!(
                "no spans: {} JSON lines have trace and span ids but no duration or end time \
                 (log lines written inside spans; filter --any by the id to follow one)",
                tr.log_lines
            );
        } else {
            eprintln!("no spans (OTLP JSON, Jaeger, Zipkin or JSON lines with trace ids)");
        }
        return Ok(1);
    }
    if tr.dropped > 0 {
        eprintln!(
            "only the first {} spans were read; {} more were left out",
            trace::SPANS_MAX,
            tr.dropped
        );
    }
    if let Some(id) = id {
        let Some(t) = tr.find(id) else {
            eprintln!("no trace {id} in {file}");
            return Ok(1);
        };
        out.write_all(tr.waterfall_text(t).as_bytes())?;
        return Ok(0);
    }
    let mut order = tr.sorted(sort, a.opt(&["--grep"]).unwrap_or(""));
    if let Some(n) = top {
        order.truncate(n);
    }
    tr.to_csv(&order, &mut &mut *out)?;
    Ok(if order.is_empty() { 1 } else { 0 })
}

fn cmd_parquet(args: &[String], out: &mut dyn Write) -> Res<i32> {
    use crate::columnar::{self, Options, Output};
    let a = Args::parse(
        args,
        &["--rows", "--jsonl", "--json"],
        &["--columns", "--head", "-o", "--output"],
    )?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let path = Path::new(file);
    std::fs::metadata(path).map_err(|e| Fail(format!("{file}: {e}")))?;
    let Some(kind) = columnar::detect(path) else {
        return fail(format!("{file} is not a Parquet or Arrow IPC file"));
    };
    if !columnar::AVAILABLE {
        return fail(columnar::NOT_BUILT);
    }
    let head = match a.opt(&["--head"]) {
        Some(n) => Some(
            n.parse::<u64>()
                .map_err(|_| Fail(format!("not a number: {n}")))?,
        ),
        None => None,
    };
    let columns: Option<Vec<String>> = a.opt(&["--columns"]).map(|c| {
        c.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    });
    let jsonl = a.flag(&["--jsonl"]);
    if !(a.flag(&["--rows"]) || jsonl || columns.is_some() || head.is_some()) {
        let info = columnar::info(path, kind).map_err(|e| Fail(format!("{file}: {e}")))?;
        if a.flag(&["--json"]) {
            let v = serde_json::to_string_pretty(&info).map_err(|e| Fail(e.to_string()))?;
            writeln!(out, "{v}")?;
        } else {
            let name = path
                .file_name()
                .map_or(file.clone(), |n| n.to_string_lossy().into_owned());
            out.write_all(info.text(&name).as_bytes())?;
        }
        return Ok(0);
    }
    let opts = Options {
        columns,
        limit: head,
        output: if jsonl { Output::Jsonl } else { Output::Csv },
    };
    with_output(a.opt(&["-o", "--output"]), out, |w| {
        columnar::write_rows(path, kind, &opts, w, &CancelToken::new(), None)
            .map_err(|e| Fail(format!("{file}: {e}")))?;
        Ok(())
    })?;
    Ok(0)
}

fn cmd_gaps(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let a = Args::parse(args, &["--bursts"], &["--min", "--top"])?;
    let [file] = &a.rest[..] else {
        return fail("needs FILE");
    };
    let min = a.opt(&["--min"]).unwrap_or("30s");
    let min_ms = crate::gaps::parse_duration(min)
        .ok_or_else(|| Fail(format!("not a duration: {min} (30s, 5m or 5min, 1h)")))?;
    let top = match a.opt(&["--top"]) {
        Some(n) => n
            .parse::<usize>()
            .map_err(|_| Fail(format!("not a count: {n}")))?,
        None => usize::MAX,
    };
    let bursts = a.flag(&["--bursts"]);
    let (buf, _) = open(Path::new(file))?;
    let g = crate::gaps::scan(&buf, min_ms, &CancelToken::new(), None, |_| {})?.unwrap_or_default();
    // Line numbers, counted forward from gap to gap.
    let (mut at, mut line) = (0u64, 0u64);
    let mut line_of = |off: u64| -> Res<u64> {
        buf.for_each_chunk(at..off, |base, c| {
            line += buf.codec.count_nl(c, base);
            true
        })
        .ok_or_else(|| Fail("could not read the file".into()))?;
        at = off;
        Ok(line + 1)
    };
    // The times as the file writes them, as values and log → CSV give them.
    let time = |at: u64, k: i64| {
        timestamp::stamp_text_at(&buf, at)
            .unwrap_or_else(|| timestamp::format_key(k, g.dated, true))
    };
    // The other half of the same scan: a burst is a stretch of lines rather than the seam between
    // two of them, so a row gives where the storm opened and how long it took, and --min, which
    // only decides what counts as a gap, has no part in it.
    if bursts {
        for x in g.bursts.iter().take(top) {
            let (a1, a2) = (line_of(x.start)?, line_of(x.end)?);
            writeln!(
                out,
                "{a1}-{a2}: {} lines in {} at {}",
                x.lines,
                timestamp::format_span(x.ms),
                time(x.start, x.from)
            )?;
        }
        if let Some(more) = g.bursts.len().checked_sub(top) {
            if more > 0 {
                writeln!(
                    err,
                    "verilume gaps: … and {more} more of {} bursts",
                    g.bursts.len()
                )?;
            }
        }
        if g.burst_capped {
            writeln!(
                err,
                "verilume gaps: the scan stops listing at {} bursts, so the file has more than \
                 that",
                crate::gaps::BURSTS_MAX
            )?;
        }
        return Ok(if g.bursts.is_empty() { 1 } else { 0 });
    }
    for x in g.gaps.iter().take(top) {
        let (a1, a2) = (line_of(x.before)?, line_of(x.after)?);
        writeln!(
            out,
            "{a1}-{a2}: {} ({} -> {})",
            timestamp::format_delta(x.ms()),
            time(x.before, x.from),
            time(x.after, x.to)
        )?;
    }
    // A list cut short is a sample, and a sample that does not say so reads as a census: the count
    // left out is how big the trouble is, and the operator deciding whether to dig needs it.
    if let Some(more) = g.gaps.len().checked_sub(top) {
        if more > 0 {
            writeln!(
                err,
                "verilume gaps: … and {more} more of {} gaps",
                g.gaps.len()
            )?;
        }
    }
    if g.capped {
        writeln!(
            err,
            "verilume gaps: the scan stops listing at {} gaps, so the file has more than that",
            crate::gaps::GAPS_MAX
        )?;
    }
    Ok(if g.gaps.is_empty() { 1 } else { 0 })
}

/// Runs a command; returns the exit code. `args` start with the command name.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let code = run_command(args, out, err);
    // The inputs are closed by now: their unpacked copies can go.
    for t in TEMPS.with(|v| std::mem::take(&mut *v.borrow_mut())) {
        crate::decompress::remove_temp(&t);
    }
    code
}

/// The files a command reads: `positionals` with `*` and `?` expanded and `-r DIR` searched for
/// `--names` and cleared of `--except`, as the search commands do, with a file that came twice — by
/// its own name and by a pattern — kept once. A campaign's rounds are a folder of files, and reading
/// one ledger twice would count its round twice.
fn file_list(
    positionals: &[String],
    dir: Option<&str>,
    names: Option<&str>,
    except: Option<&str>,
    err: &mut dyn Write,
) -> Res<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut held = std::collections::HashSet::new();
    for one in expand_inputs(
        positionals,
        dir,
        names,
        except,
        crate::find_files::MAX_FILES,
        err,
    )? {
        let path = Path::new(&one);
        let same = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if held.insert(same) {
            out.push(path.to_path_buf());
        }
    }
    Ok(out)
}

/// The files a name pattern reaches, folder by folder: `*` and `?` match within one name the way the
/// side bar's filter does, and `**` stands for any number of folders, hidden ones excepted as a folder
/// listing excepts them. A campaign kept a folder per round is named by `rounds/*/*.jsonl` and a tree
/// of corpora by `data/**/rec.jsonl`, which is more than a shell on Windows promises, and the `*` of a
/// folder used to be left as a literal name that no file carried. A name with no folder in front of it
/// reaches the files beside the command and comes back without the `./` the listing had to start from.
fn expand_pattern(path: &Path, cancel: &CancelToken, max: usize) -> io::Result<Vec<PathBuf>> {
    let parts: Vec<String> = path
        .iter()
        .map(|c| c.to_string_lossy().into_owned())
        .collect();
    let mut base = PathBuf::new();
    let mut rest = parts.as_slice();
    while let Some((head, tail)) = rest.split_first() {
        if head.contains(['*', '?']) {
            break;
        }
        base.push(head);
        rest = tail;
    }
    // The folder the pattern stands in has to be there: a name whose folder is missing is a mistake
    // worth hearing in the words the operating system uses, while a folder the pattern *reaches* but
    // cannot read is only a folder with nothing to give.
    let here = if base.as_os_str().is_empty() {
        Path::new(".")
    } else {
        &base
    };
    std::fs::read_dir(here)?;
    let mut out = Vec::new();
    walk(&mut out, here, rest, cancel, max);
    // The listing of the folder a bare pattern stands in has to start somewhere, and that starting
    // point is not part of any name: `L*.jsonl` gives `L1.jsonl`, the way the command was typed, so
    // the same file reached by two spellings is one file rather than two.
    for f in &mut out {
        let cut = f.strip_prefix(".").ok().map(PathBuf::from);
        if let Some(one) = cut {
            *f = one;
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// The files under `dir` the remaining parts of a pattern name, with `**` taken as this folder and
/// every folder below it that is not hidden. `max` is how many names the whole walk may carry,
/// which is what its caller has to know in order to say when the answer came back short.
fn walk(out: &mut Vec<PathBuf>, dir: &Path, parts: &[String], cancel: &CancelToken, max: usize) {
    if cancel.is_cancelled() || out.len() >= max {
        return;
    }
    let Some((head, rest)) = parts.split_first() else {
        // Nothing left but what `**` asked for: every file below here, as a folder listing shows them.
        let left = max - out.len();
        if let Ok(mut under) = crate::find_files::list_files_upto(dir, &[], &[], true, cancel, left)
        {
            out.append(&mut under.files);
        }
        return;
    };
    if head == "**" {
        walk(out, dir, rest, cancel, max);
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && !e.file_name().to_string_lossy().starts_with('.') {
                walk(out, &e.path(), parts, cancel, max);
            }
        }
        return;
    }
    let last = rest.is_empty();
    if !head.contains(['*', '?']) {
        // A folder named outright is entered even when it is hidden, because the pattern asked for it
        // by name rather than reaching past it.
        let next = dir.join(head);
        if last {
            if next.is_file() && out.len() < max {
                out.push(next);
            }
        } else {
            walk(out, &next, rest, cancel, max);
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(t) = e.file_type() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        if !crate::find_files::wildcard(head, &name) {
            continue;
        }
        let next = e.path();
        if last {
            if t.is_file() && out.len() < max {
                out.push(next);
            }
        } else if t.is_dir() && (head.starts_with('.') || !name.starts_with('.')) {
            // A folder whose name begins with a dot is not one `*` reaches, which is what a shell and
            // the side bar's listing both do; `.*` or the folder's own name is how a person asks.
            walk(out, &next, rest, cancel, max);
        }
    }
}

/// The files of `positionals` (with `*` and `?` expanded, as Windows shells do not, and reaching into
/// folders — see `expand_pattern`) and of `-r DIR` limited to `--names` and cleared of `--except`.
///
/// The leaving-out rule belongs to the walk and not to the spelling: a name written out in a pattern
/// was asked for by hand, while `-r DIR` stands for everything in a folder whether anyone meant it or
/// not. So `logs/**/*.log --except secret.log` reaches the file it names, and `-r logs --names
/// '*.log' --except secret.log` does not.
///
/// A rule that took nothing is said on stderr, because a folder whose name was typed one letter wrong
/// leaves the whole tree in the answer, and the answer looks like a folder that was skipped by choice.
/// The note is a warning rather than a refusal: a standing rule over a folder that holds nothing of the
/// kind is a rule kept for the day it is needed.
fn expand_inputs(
    positionals: &[String],
    dir: Option<&str>,
    names: Option<&str>,
    except: Option<&str>,
    max: usize,
    err: &mut dyn Write,
) -> Res<Vec<String>> {
    let cancel = CancelToken::new();
    let mut out = Vec::new();
    for p in positionals {
        let path = Path::new(p);
        let named = path
            .iter()
            .any(|c| c.to_string_lossy().chars().any(|ch| ch == '*' || ch == '?'));
        if named && !path.exists() {
            let mut found =
                expand_pattern(path, &cancel, max).map_err(|e| Fail(format!("{p}: {e}")))?;
            if found.is_empty() {
                return fail(format!("no files match {p}"));
            }
            // The pattern reached as many names as the walk may carry, so the run works on a part
            // of the folder while looking as though it named the whole of it.
            if found.len() >= max {
                let _ = writeln!(
                    err,
                    "{p}: only the first {max} file names are taken, more may be left out"
                );
            }
            found.sort();
            out.extend(found.into_iter().map(|f| f.to_string_lossy().into_owned()));
        } else {
            out.push(p.clone());
        }
    }
    if let Some(d) = dir {
        let pats = names.map(crate::find_files::patterns).unwrap_or_default();
        let skip = except.map(crate::find_files::patterns).unwrap_or_default();
        let found =
            crate::find_files::list_files_upto(Path::new(d), &pats, &skip, true, &cancel, max)
                .map_err(|e| Fail(format!("{d}: {e}")))?;
        for (p, taken) in skip.iter().zip(&found.excluded) {
            if *taken == 0 {
                let _ = writeln!(err, "--except '{p}' took nothing away in {d}");
            }
        }
        if found.capped {
            let _ = writeln!(
                err,
                "{d}: only the first {max} file names are taken, more may be left out"
            );
        }
        let mut found = found.files;
        found.sort();
        out.extend(found.into_iter().map(|f| f.to_string_lossy().into_owned()));
    }
    Ok(out)
}

/// `filter`, `count`, `levels` and `grep` over several files (or a folder): each file's
/// output with its name in front (`file:12:line` for grep, `file: N` and a total for count),
/// or one output per file in `--out-dir`. The exit code is 2 if a file failed, else 0 if any
/// matched, else 1. `None` when it is a plain single-file run.
fn run_batch(cmd: &str, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Option<i32> {
    let filter_flags = [
        &[
            "-v",
            "--invert",
            "-i",
            "--ignore-case",
            "-w",
            "--word",
            "-E",
            "--regex",
            "--any",
        ][..],
        &CONTEXT_FLAGS,
    ]
    .concat();
    let (flags, opts): (Vec<&str>, Vec<&str>) = match cmd {
        "filter" | "count" | "grep" => (
            filter_flags,
            [
                &["-o", "--output", "-e", "--pattern", "--not"][..],
                &CONTEXT_OPTS,
            ]
            .concat(),
        ),
        "levels" => (
            CONTEXT_FLAGS.to_vec(),
            [&["-o", "--output"][..], &CONTEXT_OPTS].concat(),
        ),
        _ => return None,
    };
    const BATCH: [&str; 5] = ["-r", "--recursive", "--names", "--except", "--out-dir"];
    // Split the arguments into the command's own and the positionals.
    let (mut own, mut positionals) = (Vec::new(), Vec::new());
    let (mut dir, mut names, mut except, mut out_dir) = (None, None, None, None);
    let mut it = rest.iter();
    while let Some(x) = it.next() {
        if x == "--" {
            positionals.extend(it.cloned());
            break;
        }
        if BATCH.contains(&x.as_str()) {
            let v = it.next().cloned();
            match x.as_str() {
                "--names" => names = v,
                "--except" => except = v,
                "--out-dir" => out_dir = v,
                _ => dir = v,
            }
        } else if flags.contains(&x.as_str()) {
            own.push(x.clone());
        } else if opts.contains(&x.as_str()) {
            own.push(x.clone());
            own.extend(it.next().cloned());
        } else if x.starts_with('-') && x.len() > 1 && x.parse::<f64>().is_err() {
            // An unknown option: the command's own parser reports it, once.
            return None;
        } else {
            positionals.push(x.clone());
        }
    }
    // A pattern (or levels) first, unless the patterns come with -e and the first is a file.
    let with_e = own.iter().any(|o| o == "-e" || o == "--pattern");
    let lead = if cmd != "levels"
        && with_e
        && positionals.first().is_some_and(|p| Path::new(p).exists())
    {
        0
    } else {
        1
    };
    if positionals.len() < lead {
        return None;
    }
    let files = match expand_inputs(
        &positionals[lead..],
        dir.as_deref(),
        names.as_deref(),
        except.as_deref(),
        crate::find_files::MAX_FILES,
        err,
    ) {
        Ok(f) => f,
        Err(Fail(e)) => {
            let _ = writeln!(err, "verilume {cmd}: {e}");
            return Some(2);
        }
    };
    if cmd != "grep"
        && files.len() <= 1
        && dir.is_none()
        && out_dir.is_none()
        && files.len() + lead == positionals.len()
    {
        return None;
    }
    let single = if cmd == "grep" { "filter" } else { cmd };
    let json = JSON.with(|j| j.get());
    if files.len() > 1 && own.iter().any(|o| o == "-o" || o == "--output") {
        let _ = writeln!(
            err,
            "verilume {cmd}: -o writes one file; with several input files use --out-dir DIR \
             (a NAME.filtered.EXT per file)"
        );
        return Some(2);
    }
    if let Some(d) = &out_dir {
        if let Err(e) = std::fs::create_dir_all(d) {
            let _ = writeln!(err, "verilume {cmd}: {d}: {e}");
            return Some(2);
        }
    }
    let mut used_names = std::collections::HashSet::new();
    let (mut matched, mut failed, mut total) = (false, false, 0u64);
    for f in &files {
        let mut a: Vec<String> = vec![single.to_string()];
        a.extend(own.iter().cloned());
        if json {
            a.push("--json".into());
        }
        if cmd == "grep" && !own.iter().any(|o| o == "-n" || o == "--line-numbers") {
            a.push("-n".into());
        }
        a.extend(positionals[..lead].iter().cloned());
        a.push(f.clone());
        if let Some(d) = &out_dir {
            let p = Path::new(f);
            let inner = match crate::decompress::detect(p) {
                Some(_) => crate::decompress::inner_name(p),
                None => p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            };
            let q = Path::new(&inner);
            let stem = q
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let ext = q.extension().map(|e| format!(".{}", e.to_string_lossy()));
            let ext = ext.unwrap_or_default();
            // Two inputs of the same name (from two folders, or x.log and x.log.gz) get
            // NAME.filtered.EXT and NAME.filtered-2.EXT instead of one overwriting the other.
            let mut name = format!("{stem}.filtered{ext}");
            let mut k = 2;
            while !used_names.insert(name.to_lowercase()) {
                name = format!("{stem}.filtered-{k}{ext}");
                k += 1;
            }
            a.push("-o".into());
            a.push(Path::new(d).join(name).to_string_lossy().into_owned());
        }
        let mut buf = Vec::new();
        let mut ebuf = Vec::new();
        let code = run_command(&a, &mut buf, &mut ebuf);
        let _ = err.write_all(&ebuf);
        match code {
            0 => matched = true,
            1 => {}
            _ => failed = true,
        }
        let name = display_path(Path::new(f));
        if json {
            // The records name their file already.
            if cmd == "count" {
                let n = serde_json::from_slice::<serde_json::Value>(&buf)
                    .ok()
                    .and_then(|v| v["count"].as_u64())
                    .unwrap_or(0);
                total += n;
            }
            let _ = out.write_all(&buf);
        } else if cmd == "count" {
            let n: u64 = String::from_utf8_lossy(&buf).trim().parse().unwrap_or(0);
            total += n;
            let _ = writeln!(out, "{name}: {n}");
        } else {
            for line in buf.split_inclusive(|&b| b == b'\n') {
                let _ = out.write_all(format!("{name}:").as_bytes());
                let _ = out.write_all(line);
            }
        }
    }
    if cmd == "count" && json {
        let _ = writeln!(out, "{}", serde_json::json!({ "total": total }));
    } else if cmd == "count" {
        let _ = writeln!(out, "total: {total}");
    }
    Some(if failed {
        2
    } else if matched {
        0
    } else {
        1
    })
}

fn run_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(cmd) = args.first().map(|c| c.trim_start_matches('-').to_string()) else {
        let _ = write!(err, "{USAGE}");
        return 2;
    };
    // --json anywhere: records; errors as {"error": …}. Only for the commands that write
    // records; for the others (format and validate have a --json option of their own) it is
    // passed on, and a command without it says so.
    let json = matches!(
        cmd.as_str(),
        "filter"
            | "grep"
            | "count"
            | "levels"
            | "stats"
            | "schema"
            | "eval-check"
            | "shapediff"
            | "keydiff"
            | "replace"
            | "repair"
            | "ledger"
            | "saved"
            | "csv"
            | "workspace"
    ) && args.iter().any(|a| a == "--json");
    JSON.with(|j| j.set(json));
    // A refusal of the patch set is told once per run, so the run starts with none told.
    REFUSED.with(|r| *r.borrow_mut() = None);
    let mut rest: Vec<String> = args[1..]
        .iter()
        .filter(|a| !json || *a != "--json")
        .cloned()
        .collect();
    if matches!(cmd.as_str(), "filter" | "count" | "grep") {
        match with_saved(&rest) {
            Ok(r) => rest = r,
            Err(Fail(e)) => {
                if json {
                    let _ = writeln!(out, "{}", serde_json::json!({"error": e}));
                } else {
                    let _ = writeln!(err, "verilume {cmd}: {e}");
                }
                return 2;
            }
        }
    }
    let rest = &rest[..];
    if let Some(code) = run_batch(&cmd, rest, out, err) {
        return code;
    }
    let r = match cmd.as_str() {
        "filter" | "grep" => cmd_filter(rest, out, false),
        "count" => cmd_filter(rest, out, true),
        "levels" => cmd_levels(rest, out),
        "split" => cmd_split(rest, out),
        "redact" => cmd_redact(rest, out),
        "stats" => cmd_stats(rest, out),
        "merge" => cmd_merge(rest, out),
        "convert" => cmd_convert(rest, out, err),
        "report" => cmd_report(rest, out),
        "print" => cmd_print(rest, out, err),
        "sqldump" => cmd_sqldump(rest, out),
        "sqlite" => cmd_sqlite(rest, out),
        "values" => cmd_values(rest, out),
        "gaps" => cmd_gaps(rest, out, err),
        "traces" => cmd_traces(rest, out),
        "parquet" => cmd_parquet(rest, out),
        "patterns" => cmd_patterns(rest, out),
        "compare-logs" => cmd_compare_logs(rest, out),
        "case" => cmd_case(rest, out),
        "extract" => cmd_extract(rest, out),
        "validate" => cmd_validate(rest, out, err),
        "jsonl-fix" => cmd_jsonl_fix(rest, out, err),
        "eval-check" => cmd_eval_check(rest, out, err),
        "schema" => cmd_schema(rest, out, err),
        "shapediff" => cmd_shapediff(rest, out, err),
        "repair" => cmd_repair(rest, out, err),
        "ledger" => cmd_ledger(rest, out, err),
        "join" => cmd_join(rest, out),
        "pivot" => cmd_pivot(rest, out),
        "derive" => cmd_derive(rest, out),
        "jsonl" | "query" => cmd_jsonl(rest, out),
        "jsondiff" => cmd_jsondiff(rest, out),
        "diff" => cmd_diff(rest, out),
        "diff-bytes" => cmd_diff_bytes(rest, out),
        "diff-dir" => cmd_dir_diff(rest, out, err),
        "only-in" => cmd_only_in(rest, out),
        "diff-table" => cmd_diff_table(rest, out),
        "keydiff" => cmd_keydiff(rest, out, err),
        "transform" => cmd_transform(rest, out),
        "hash" => cmd_hash(rest, out),
        "dupes" => cmd_dupes(rest, out, err),
        "workspace" => cmd_workspace(rest, out, err),
        "replace" => cmd_replace(rest, out, err),
        "rename" => cmd_rename(rest, out, err),
        "csv" => cmd_csv(rest, out, err),
        "saved" => cmd_saved(rest, out),
        "ask" => cmd_ask(rest, out, err),
        "mcp" => Ok(crate::mcp::command(rest, out, err)),
        "head" => cmd_head_tail(rest, out, true),
        "tail" => cmd_head_tail(rest, out, false),
        "slice" => cmd_slice(rest, out),
        "sort" => cmd_sort(rest, out, false),
        "uniq" => cmd_sort(rest, out, true),
        "words" => cmd_words(rest, out),
        "format" => cmd_format(rest, out),
        "help" | "h" => {
            let _ = write!(out, "{USAGE}");
            return 0;
        }
        _ => fail(format!("unknown command {cmd}")),
    };
    let _ = out.flush();
    match r {
        Ok(code) => code,
        Err(Fail(m)) if m == HELP => {
            let _ = write!(out, "{}", command_help(&cmd).unwrap_or_default());
            0
        }
        Err(Fail(m)) if json => {
            let _ = writeln!(out, "{}", serde_json::json!({"error": m}));
            2
        }
        Err(Fail(m)) => {
            let _ = writeln!(err, "verilume {cmd}: {m}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database whose schema and committed rows are in the log beside it and not yet in the file.
    const WAL: &[u8] = include_bytes!("../tests/sqlite/wal.sqlite");
    const WAL_LOG: &[u8] = include_bytes!("../tests/sqlite/wal.sqlite-wal");

    fn run_args(args: &[&str]) -> (i32, String, String) {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(&args, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    fn file(dir: &tempfile::TempDir, name: &str, text: &[u8]) -> String {
        let p = dir.path().join(name);
        std::fs::write(&p, text).unwrap();
        p.to_string_lossy().into_owned()
    }

    /// Stand in `dir` for the length of `f` and stand back afterwards, which a name with no folder in
    /// front of it needs to be checked at all: the process's own folder is the one such a name means.
    fn in_dir<T>(dir: &Path, f: impl FnOnce() -> T) -> T {
        let back = std::env::current_dir().unwrap();
        std::env::set_current_dir(dir).unwrap();
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        std::env::set_current_dir(back).unwrap();
        done.unwrap_or_else(|p| std::panic::resume_unwind(p))
    }

    /// The one JSON record a command with --json printed.
    fn json_of(args: &[&str]) -> serde_json::Value {
        let (_, out, _) = run_args(args);
        serde_json::from_str(out.trim()).unwrap_or_else(|e| panic!("{}: {e}", out.trim()))
    }

    #[test]
    fn ask_runs_the_steps_and_prints_the_answer() {
        use crate::ai::fake::{FakeReply, FakeServer};
        let dir = tempfile::tempdir().unwrap();
        let log = file(
            &dir,
            "app.log",
            b"2024-05-01 10:00:00 INFO start\n2024-05-01 10:00:01 ERROR db timeout\n",
        );
        let none = file(&dir, "none.txt", b"# none\n");
        let server = FakeServer::start(vec![
            FakeReply::openai_tool("levels", r#"{"levels":["error"]}"#),
            FakeReply::openai_text("1 error line: L2."),
            FakeReply::openai_tool("count", r#"{"pattern":"INFO"}"#),
        ])
        .unwrap();
        // The app's settings: this provider, with tool calling on.
        let settings = file(
            &dir,
            "state.txt",
            format!("ai_provider=custom\nai_conf=custom|1|fake|{}\n", server.url).as_bytes(),
        );
        let (code, out, err) = run_args(&[
            "ask",
            &log,
            "find",
            "all",
            "errors",
            "--settings",
            &settings,
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out.trim(), "1 error line: L2.", "{err}");
        assert!(err.contains("levels"), "{err}");
        assert!(err.contains("on this computer"), "{err}");
        let body = server.requests()[0].json();
        assert!(body["tools"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["function"]["name"] != "replace_all"));
        let (code, out, _) = run_args(&[
            "ask",
            &log,
            "how many INFO lines?",
            "--plan",
            "--provider",
            "custom",
            "--url",
            &server.url,
            "--model",
            "fake",
            "--settings",
            &settings,
        ]);
        assert_eq!(code, 0);
        assert_eq!(out.trim(), r#"count {"pattern":"INFO"}"#);
        let (code, _, err) = run_args(&["ask", &log, "x", "--settings", &none]);
        assert_eq!(code, 2);
        assert!(err.contains("no AI provider is set up"), "{err}");
        let (code, _, err) =
            run_args(&["ask", &log, "x", "--provider", "nope", "--settings", &none]);
        assert_eq!(code, 2);
        assert!(err.contains("the providers are: anthropic"), "{err}");
    }

    #[test]
    fn an_address_on_its_own_never_connects() {
        // Being set up means a chosen provider. A settings file that remembers an address, or a
        // `--url` on the command line, is not one: the provider line is the switch, and the
        // question here is whether anything reaches the network with the switch off.
        use crate::ai::fake::FakeServer;
        let dir = tempfile::tempdir().unwrap();
        let log = file(
            &dir,
            "app.log",
            b"10:00:00 ERROR db timeout\n10:00:01 INFO up\n",
        );
        let off = file(
            &dir,
            "state.txt",
            b"ai_conf=custom|1|fake|http://127.0.0.1:9/v1\nai_opts=limit:8192\n",
        );
        let server = FakeServer::start(vec![]).unwrap();
        let (code, out, err) = run_args(&[
            "ask",
            &log,
            "how many errors",
            "--settings",
            &off,
            "--url",
            &server.url,
            "--model",
            "fake",
        ]);
        assert_eq!(code, 2, "{out}{err}");
        assert!(err.contains("no AI provider is set up"), "{err}");
        assert!(out.is_empty(), "it answered anyway: {out}");
        assert!(
            server.requests().is_empty(),
            "it connected anyway: {:?}",
            server.requests()
        );
    }

    #[test]
    fn asking_from_the_command_line_never_changes_a_file() {
        // The window has an Apply button and the command line does not, so a step that would
        // change the file has to be refused here rather than previewed: a preview the user can
        // neither accept nor reject only lets the model report an edit that never happened.
        use crate::ai::fake::{FakeReply, FakeServer};
        let dir = tempfile::tempdir().unwrap();
        let log = file(
            &dir,
            "app.log",
            b"10:00:00 ERROR db timeout\n10:00:01 INFO up\n",
        );
        let before = std::fs::read(&log).unwrap();
        let server = FakeServer::start(vec![
            FakeReply::openai_tool(
                "replace_all",
                r#"{"pattern":"db timeout","replacement":"database timeout"}"#,
            ),
            FakeReply::openai_text("1 error line, and nothing was changed."),
        ])
        .unwrap();
        let settings = file(
            &dir,
            "state.txt",
            format!("ai_provider=custom\nai_conf=custom|1|fake|{}\n", server.url).as_bytes(),
        );
        let (code, out, err) =
            run_args(&["ask", &log, "rename db timeout", "--settings", &settings]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            out.trim(),
            "1 error line, and nothing was changed.",
            "{err}"
        );
        assert_eq!(std::fs::read(&log).unwrap(), before, "the file changed");
        let body = server.requests()[1].json();
        let told: Vec<&str> = body["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == "tool")
            .filter_map(|m| m["content"].as_str())
            .collect();
        assert!(
            told.iter().any(|t| t.contains("never changes a file")),
            "the model was told {told:?}"
        );
    }

    #[test]
    fn sizes_are_binary_with_or_without_i() {
        assert_eq!(parse_size("100MB"), Some(100 << 20));
        assert_eq!(parse_size("100M"), Some(100 << 20));
        assert_eq!(parse_size("100MiB"), Some(100 << 20));
        assert_eq!(parse_size("1.5GiB"), Some(3 << 29));
        assert_eq!(parse_size("64kib"), Some(64 << 10));
        assert_eq!(parse_size("512"), Some(512));
        assert_eq!(parse_size("MiB"), None);
        assert_eq!(parse_size("0MB"), None);
    }

    #[test]
    fn the_windowed_program_takes_commands_with_two_dashes() {
        assert!(is_command("--filter"));
        assert!(is_command("--diff-table"));
        // A bare name is a file there (`verilume sort` opens a file named sort).
        assert!(!is_command("sort"));
        assert!(!is_command("-sort"));
        assert!(!is_command("--nope"));
        // verilume-cli takes both.
        let d = tempfile::tempdir().unwrap();
        let f = file(&d, "a.log", b"b\na\n");
        assert_eq!(run_args(&["sort", &f]).1, "a\nb\n");
        assert_eq!(run_args(&["--sort", &f]).1, "a\nb\n");
    }

    #[test]
    fn filter_count_and_exit_codes() {
        let d = tempfile::tempdir().unwrap();
        let log = file(
            &d,
            "app.log",
            b"10:00:00 INFO a\r\n10:00:01 ERROR b\r\n10:00:02 error c\r\n",
        );
        assert_eq!(
            run_args(&["filter", "ERROR", &log]),
            (0, "10:00:01 ERROR b\n".into(), String::new())
        );
        assert_eq!(
            run_args(&["--filter", "-i", "error", &log]).1,
            "10:00:01 ERROR b\n10:00:02 error c\n"
        );
        assert_eq!(
            run_args(&["filter", "-v", "-E", "ERROR|INFO", &log]).1,
            "10:00:02 error c\n"
        );
        assert_eq!(run_args(&["filter", "NOPE", &log]).0, 1);
        assert_eq!(
            run_args(&["count", "-i", "error", &log]),
            (0, "2\n".into(), String::new())
        );
        assert_eq!(run_args(&["levels", "error", &log]).1, "10:00:01 ERROR b\n");
        // To a file, in the file's own form (CRLF kept).
        let out = d.path().join("errors.log");
        assert_eq!(
            run_args(&["filter", "ERROR", &log, "-o", &out.to_string_lossy()]).0,
            0
        );
        assert_eq!(std::fs::read(&out).unwrap(), b"10:00:01 ERROR b\r\n");
        // Errors.
        let (code, _, err) =
            run_args(&["filter", "x", &d.path().join("missing").to_string_lossy()]);
        assert_eq!(code, 2);
        assert!(err.starts_with("verilume filter: "), "{err}");
        assert_eq!(run_args(&["filter", "--bogus", "x", &log]).0, 2);
        assert_eq!(run_args(&["frobnicate"]).0, 2);
        assert_eq!(run_args(&["filter", "-E", "(", &log]).0, 2);
        assert!(is_command("--stats") && !is_command("merge") && !is_command("--follow"));
    }

    #[test]
    fn context_options() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "app.log", b"2024-05-01 10:00:00 INFO a\n2024-05-01 10:00:01 ERROR b\n\tat x.Y(Y.java:1)\n2024-05-01 10:00:02 INFO c\n2024-05-01 10:00:03 INFO d\n2024-05-01 10:00:04 ERROR e\n");
        let (code, out, _) = run_args(&["filter", "-n", "-B", "1", "ERROR", &log]);
        assert_eq!(code, 0);
        assert_eq!(out, "1-2024-05-01 10:00:00 INFO a\n2:2024-05-01 10:00:01 ERROR b\n--\n5-2024-05-01 10:00:03 INFO d\n6:2024-05-01 10:00:04 ERROR e\n");
        assert_eq!(
            run_args(&["levels", "--entries", "error", &log]).1,
            "2024-05-01 10:00:01 ERROR b\n\tat x.Y(Y.java:1)\n--\n2024-05-01 10:00:04 ERROR e\n"
        );
        assert_eq!(
            run_args(&["filter", "-C", "1", "c$", &log, "-E"])
                .1
                .lines()
                .count(),
            3
        );
        assert_eq!(run_args(&["count", "-C", "3", "ERROR", &log]).1, "2\n");
        let o = d.path().join("o.log");
        run_args(&[
            "filter",
            "-n",
            "-A",
            "1",
            "ERROR",
            &log,
            "-o",
            &o.to_string_lossy(),
        ]);
        assert_eq!(std::fs::read_to_string(&o).unwrap(), "2:2024-05-01 10:00:01 ERROR b\n3-\tat x.Y(Y.java:1)\n--\n6:2024-05-01 10:00:04 ERROR e\n");
        assert_eq!(run_args(&["filter", "-A", "x", "ERROR", &log]).0, 2);
    }

    #[test]
    fn convert_json_and_logfmt() {
        let d = tempfile::tempdir().unwrap();
        let j = file(
            &d,
            "a.json",
            b"{\"n\": 2, \"events\": [ {\"id\": 1}, {\"id\": 2} ]}",
        );
        assert_eq!(
            run_args(&["convert", &j, "--to", "jsonl"]).1,
            "{\"id\":1}\n{\"id\":2}\n"
        );
        assert_eq!(
            run_args(&["convert", &j, "--to", "jsonl", "--path", "$.events[1]"]).0,
            2
        );
        let l = file(&d, "a.jsonl", b"{\"id\":1}\n{\"id\":2}\n");
        assert_eq!(
            run_args(&["convert", &l, "--to", "json"]).1,
            "[\n{\"id\":1},\n{\"id\":2}\n]\n"
        );
        let f = file(
            &d,
            "a.log",
            b"level=info msg=ok\nlevel=error msg=\"bad x\"\n",
        );
        assert_eq!(
            run_args(&["convert", &f, "--to", "csv"]).1,
            "level,msg\ninfo,ok\nerror,bad x\n"
        );
        assert_eq!(run_args(&["convert", &f, "--to", "json"]).0, 2);
        // --kind reads it as another kind; --from is the name before 0.15.
        let as_csv = run_args(&["convert", &f, "--to", "jsonl", "--kind", "csv"]);
        assert_eq!(as_csv.0, 0);
        assert_eq!(
            as_csv,
            run_args(&["convert", &f, "--to", "jsonl", "--from", "csv"])
        );
    }

    #[test]
    fn convert_json_array_to_csv_however_it_is_laid_out() {
        let d = tempfile::tempdir().unwrap();
        let rows = "a,b\n1,\"x, y\"\n2,\n";
        for (name, text) in [
            // On one line, as tools and APIs write it; after white space or a byte order mark.
            ("one.json", &b"[{\"a\":1,\"b\":\"x, y\"},{\"a\":2}]"[..]),
            ("space.json", b" \n [{\"a\":1,\"b\":\"x, y\"},{\"a\":2}]\n"),
            (
                "bom.json",
                b"\xEF\xBB\xBF[{\"a\":1,\"b\":\"x, y\"},{\"a\":2}]",
            ),
            // Pretty-printed: an item per line, or each over several.
            (
                "pretty.json",
                b"[\n  {\"a\": 1, \"b\": \"x, y\"},\n  {\"a\": 2}\n]\n",
            ),
            (
                "deep.json",
                b"[\n  {\n    \"a\": 1,\n    \"b\": \"x, y\"\n  },\n  {\n    \"a\": 2\n  }\n]\n",
            ),
        ] {
            let f = file(&d, name, text);
            assert_eq!(
                run_args(&["convert", &f, "--to", "csv"]),
                (0, rows.into(), String::new()),
                "{name}"
            );
        }
        // The array at --path.
        let o = file(
            &d,
            "o.json",
            b"{\"n\": 2, \"events\": [{\"a\":1,\"b\":\"x, y\"},{\"a\":2}]}",
        );
        assert_eq!(
            run_args(&["convert", &o, "--to", "csv", "--path", "$.events"]).1,
            rows
        );
        // A broken array is an error, not an empty table.
        let bad = file(&d, "bad.json", b"[{\"a\":1} {\"a\":2}]");
        let (code, _, err) = run_args(&["convert", &bad, "--to", "csv"]);
        assert_eq!(code, 2);
        assert!(err.starts_with("verilume convert: expected ','"), "{err}");
    }

    #[test]
    fn convert_detects_the_table() {
        let d = tempfile::tempdir().unwrap();
        let t = file(&d, "t.csv", b"sep=;\n# note\nk;v\nx;1\n");
        assert_eq!(
            run_args(&["convert", &t, "--to", "jsonl"]).1,
            "{\"k\":\"x\",\"v\":\"1\"}\n"
        );
        let n = file(&d, "n.csv", b"1,2\n3,4\n5,6\n");
        assert_eq!(
            run_args(&["convert", &n, "--to", "jsonl"]).1.lines().next(),
            Some("{\"column1\":\"1\",\"column2\":\"2\"}")
        );
        assert_eq!(
            run_args(&["convert", &n, "--to", "jsonl", "--header"])
                .1
                .lines()
                .next(),
            Some("{\"1\":\"3\",\"2\":\"4\"}")
        );
        let q = file(&d, "q.csv", b"a,b\n'x,y',2\n");
        assert_eq!(
            run_args(&["convert", &q, "--to", "jsonl", "--quote", "'"]).1,
            "{\"a\":\"x,y\",\"b\":\"2\"}\n"
        );
    }

    #[test]
    fn json_lines_queries() {
        let d = tempfile::tempdir().unwrap();
        let f = file(&d, "e.jsonl", b"{\"level\":\"error\",\"ms\":700,\"u\":{\"id\":1}}\n{\"level\":\"info\",\"ms\":20}\n{\"level\":\"error\",\"ms\":5,\"msg\":\"a, b\"}\n");
        assert_eq!(
            run_args(&["jsonl", &f, "-q", ".level == error and .ms > 500"]).1,
            "{\"level\":\"error\",\"ms\":700,\"u\":{\"id\":1}}\n"
        );
        assert_eq!(
            run_args(&["jsonl", &f, "-q", ".level = error", "--count"]).1,
            "2\n"
        );
        assert_eq!(
            run_args(&[
                "jsonl",
                &f,
                "-q",
                ".level = error",
                "-v",
                "--fields",
                "level,ms"
            ])
            .1,
            "{\"level\":\"info\",\"ms\":20}\n"
        );
        assert_eq!(
            run_args(&["jsonl", &f, "--fields", "ms,u.id,msg", "--to", "csv"]).1,
            "ms,u.id,msg\n700,1,\n20,,\n5,,\"a, b\"\n"
        );
        assert_eq!(run_args(&["jsonl", &f, "-q", ".nope exists"]).0, 1);
        assert_eq!(run_args(&["jsonl", &f, "-q", "level"]).0, 2);
    }

    #[test]
    fn derived_column() {
        let d = tempfile::tempdir().unwrap();
        let t = file(&d, "s.csv", b"price,qty\r\n2.5,4\r\n1,\"x\"\r\n");
        assert_eq!(
            run_args(&["derive", &t, "--name", "total", "--expr", "{price} * {qty}"]).1,
            "price,qty,total\r\n2.5,4,10\r\n1,\"x\",\r\n"
        );
        assert_eq!(
            run_args(&["derive", &t, "--name", "x", "--expr", "{nope}"]).0,
            2
        );
    }

    #[test]
    fn pivot_tables() {
        let d = tempfile::tempdir().unwrap();
        let t = file(
            &d,
            "s.csv",
            b"city,product,qty\nT,tea,3\nB,tea,5\nT,rice,7\n",
        );
        assert_eq!(
            run_args(&["pivot", &t, "--rows", "city", "--cols", "product"]).1,
            "city,rice,tea,total\nT,1,1,2\nB,0,1,1\n"
        );
        assert_eq!(
            run_args(&["pivot", &t, "--rows", "1", "--cols", "2", "--value", "qty"]).1,
            "city,rice,tea,total\nT,7,3,10\nB,,5,5\n"
        );
        assert_eq!(
            run_args(&["pivot", &t, "--rows", "city", "--cols", "product", "--agg", "mean"]).0,
            2
        );
    }

    #[test]
    fn join_tables() {
        let d = tempfile::tempdir().unwrap();
        let o = file(&d, "o.csv", b"order,user\n1,u1\n2,u3\n");
        let u = file(&d, "u.csv", b"id,name\nu1,Ann\nu2,Bob\n");
        assert_eq!(
            run_args(&["join", &o, &u, "--left-on", "user", "--right-on", "id"]).1,
            "order,user,name\n1,u1,Ann\n2,u3,\n"
        );
        assert_eq!(
            run_args(&[
                "join",
                &o,
                &u,
                "--left-on",
                "2",
                "--right-on",
                "1",
                "--inner"
            ])
            .1,
            "order,user,name\n1,u1,Ann\n"
        );
        assert_eq!(run_args(&["join", &o, &u, "--on", "nope"]).0, 2);
    }

    #[test]
    fn line_diff() {
        let d = tempfile::tempdir().unwrap();
        let a = file(
            &d,
            "a.log",
            b"10:00:01 start req=a1\n10:00:02 Working\n10:00:03 end\n",
        );
        let b = file(
            &d,
            "b.log",
            b"11:20:01 start req=f9\n11:20:02 working\n11:20:03 end\nextra\n",
        );
        let (code, out, _) = run_args(&["diff", &a, &b]);
        assert_eq!(code, 1);
        assert!(
            out.starts_with(&format!(
                "--- {a}\n+++ {b}\n@@ -1,3 +1,4 @@\n-10:00:01 start req=a1\n"
            )),
            "{out}"
        );
        assert!(out.ends_with("+11:20:03 end\n+extra\n"), "{out}");
        let masked = ["diff", &a, &b, "-t", "-i", "--mask", "req=[0-9a-f]+"];
        let (code, out, _) = run_args(&masked);
        let body = |out: &str| out.lines().skip(2).map(String::from).collect::<Vec<_>>();
        assert_eq!(
            (code, body(&out)),
            (
                1,
                vec![
                    "@@ -1,3 +1,4 @@".into(),
                    " 10:00:01 start req=a1".into(),
                    " 10:00:02 Working".into(),
                    " 10:00:03 end".into(),
                    "+extra".into()
                ]
            )
        );
        let (_, out, _) = run_args(&[&masked[..], &["-U", "0"]].concat());
        assert_eq!(body(&out), vec!["@@ -3,0 +4,1 @@", "+extra"]);
        assert_eq!(
            run_args(&["diff", &a, &b, "-q"]),
            (1, format!("Files {a} and {b} differ\n"), String::new())
        );
        let o = d.path().join("out.diff").to_string_lossy().into_owned();
        assert_eq!(run_args(&["diff", &a, &b, "-o", &o]).1, "");
        assert!(std::fs::read_to_string(&o).unwrap().contains("+extra\n"));
        assert_eq!(
            run_args(&["diff", &a, &a]),
            (0, String::new(), String::new())
        );
        assert_eq!(run_args(&["diff", &a, &a, "-q"]).0, 0);
        assert_eq!(run_args(&["diff", &a, &b, "--mask", "("]).0, 2);
    }

    #[test]
    fn word_diff_marks_the_words_that_moved() {
        let d = tempfile::tempdir().unwrap();
        let old = "keep\nThe quick brown fox\n这个函数处理请求并且返回结果\n";
        let new = "keep\nThe slow brown fox\n这个函数处理请求并返回结果\n";
        let a = file(&d, "a.txt", old.as_bytes());
        let b = file(&d, "b.txt", new.as_bytes());
        let (code, out, _) = run_args(&["diff", &a, &b, "--words"]);
        assert_eq!(code, 1);
        assert!(out.contains("\nThe [-quick-]{+slow+} brown fox\n"), "{out}");
        assert!(
            out.contains("这个函数处理请求并[-且-]返回结果\n"),
            "not split by character: {out}"
        );
        assert!(out.starts_with(&format!("--- {a}\n+++ {b}\n@@ ")), "{out}");
        // The other name of the same option, and the plain form without it.
        assert_eq!(run_args(&["diff", &a, &b, "--word-diff"]).1, out);
        let (_, plain, _) = run_args(&["diff", &a, &b]);
        assert!(
            plain.contains("-The quick brown fox\n") && plain.contains("+The slow brown fox\n"),
            "{plain}"
        );
        assert!(!plain.contains("[-"), "{plain}");
        // Quiet has nothing to mark, and a misspelling of the option is an error.
        assert_eq!(
            run_args(&["diff", &a, &b, "-q", "--words"]).1,
            format!("Files {a} and {b} differ\n")
        );
        assert_eq!(run_args(&["diff", &a, &b, "--word"]).0, 2);
    }

    #[test]
    fn lines_only_in_one_file() {
        let d = tempfile::tempdir().unwrap();
        let a = file(
            &d,
            "a.log",
            b"09:00:01 start job=1\n09:00:02 load\n09:00:03 crash\n09:00:04 load\n",
        );
        let b = file(&d, "b.log", b"10:15:00 load\n10:15:01 start job=7\n");
        assert_eq!(
            run_args(&["only-in", &a, &b]),
            (
                1,
                "09:00:01 start job=1\n09:00:02 load\n09:00:03 crash\n09:00:04 load\n".into(),
                String::new()
            )
        );
        let masked = ["only-in", &a, &b, "-t", "--mask", "job=[0-9]+"];
        assert_eq!(
            run_args(&masked),
            (1, "09:00:03 crash\n".into(), String::new())
        );
        assert_eq!(
            run_args(&[&masked[..], &["--count"]].concat()),
            (1, "1\n".into(), String::new())
        );
        assert_eq!(
            run_args(&["only-in", &b, &a, "-t", "--mask", "job=[0-9]+"]),
            (0, String::new(), String::new())
        );
    }

    #[test]
    fn table_diff_by_key() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.csv", b"id,name,qty\n1,apple,5\n2,banana,7\n");
        let b = file(
            &d,
            "b.csv",
            b"qty,name,id\n6,apple,1\n7,banana,2\n1,fig,9\n",
        );
        assert_eq!(
            run_args(&["diff-table", &a, &b, "--on", "id"]),
            (
                1,
                "status,id,changed,name,qty\nchanged,1,qty,apple,5 → 6\nadded,9,,fig,1\n".into(),
                String::new()
            )
        );
        assert_eq!(
            run_args(&[
                "diff-table",
                &a,
                &b,
                "--left-on",
                "1",
                "--right-on",
                "3",
                "--all"
            ])
            .1
            .lines()
            .nth(2),
            Some("same,2,,banana,7")
        );
        // The names before 0.15 still work.
        assert_eq!(
            run_args(&["diff-table", &a, &b, "--key", "1", "--key-b", "3", "--all"]).1,
            run_args(&[
                "diff-table",
                &a,
                &b,
                "--on",
                "1",
                "--right-on",
                "3",
                "--all"
            ])
            .1
        );
        assert_eq!(run_args(&["diff-table", &a, &a, "--key", "id"]).0, 0);
        assert_eq!(run_args(&["diff-table", &a, &b]).0, 2);
    }

    #[test]
    fn keydiff_names_the_fields_and_writes_a_patch_that_closes_the_round() {
        let d = tempfile::tempdir().unwrap();
        let a = file(
            &d,
            "before.jsonl",
            b"{\"id\":1,\"answer\":5,\"note\":\"x\"}\n{\"id\":2,\"answer\":7}\n{\"id\":3}\n",
        );
        let b = file(
            &d,
            "after.jsonl",
            b"{\"id\":3}\n{\"id\":2,\"answer\":7}\n{\"id\":1,\"answer\":6,\"src\":\"exam\"}\n",
        );
        let (code, out, _) = run_args(&["keydiff", &a, &b]);
        assert_eq!(code, 1);
        assert_eq!(
            out,
            "records: 3 -> 3  keyed on id\nsame 2, changed 1 (3 fields), removed 0, added 0\n\nchanged  {\"id\":1}  answer: 5 → 6; note: \"x\" → (none); src: (none) → \"exam\"\n"
        );
        // The patch is the whole of the difference: applying it leaves nothing to diff.
        let patch = d.path().join("fix.jsonl").to_string_lossy().into_owned();
        let (code, out, _) = run_args(&["keydiff", &a, &b, "--patch", &patch]);
        assert_eq!(code, 1);
        assert!(out.contains("patch: 1 record to "), "{out}");
        assert_eq!(
            std::fs::read_to_string(&patch).unwrap(),
            "{\"id\":1,\"answer\":6,\"note\":null,\"src\":\"exam\"}\n"
        );
        let fixed = d.path().join("fixed.jsonl").to_string_lossy().into_owned();
        assert_eq!(
            run_args(&[
                "repair",
                &a,
                "--patches",
                &patch,
                "--merge-patch",
                "-o",
                &fixed
            ])
            .0,
            0
        );
        let (code, out, _) = run_args(&["keydiff", &fixed, &b]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("the records agree"), "{out}");
        // A record only one file has, and a file with nothing else in it.
        let only = file(&d, "only.jsonl", b"{\"id\":9,\"v\":1}\n");
        let none = file(&d, "none.jsonl", b"");
        let (code, out, _) = run_args(&["keydiff", &only, &none]);
        assert_eq!(
            (code, out.lines().nth(1)),
            (1, Some("same 0, changed 0 (0 fields), removed 1, added 0")),
            "{out}"
        );
        // The findings and the counts, as records a run can read.
        let (code, out, _) = run_args(&["keydiff", &a, &b, "--json"]);
        assert_eq!(code, 1);
        let said: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(said.len(), 2);
        assert_eq!(said[0]["status"], "changed");
        assert_eq!(
            said[0]["changes"],
            serde_json::json!([
                {"field": "answer", "op": "changed", "from": 5, "to": 6},
                {"field": "note", "op": "dropped", "from": "x"},
                {"field": "src", "op": "added", "to": "exam"}
            ])
        );
        assert_eq!(
            said[0]["patch"],
            "{\"id\":1,\"answer\":6,\"note\":null,\"src\":\"exam\"}"
        );
        assert_eq!(
            (
                said[1]["status"].clone(),
                said[1]["changed"].clone(),
                said[1]["findings"].clone()
            ),
            (
                serde_json::json!("total"),
                serde_json::json!(1),
                serde_json::json!(1),
            )
        );
        // The whole record can be keyed on more than one field.
        let (code, out, _) = run_args(&["keydiff", &a, &b, "--key", "id,note"]);
        assert_eq!((code, out.contains("keyed on id,note")), (1, true), "{out}");
        // The verbosity dial names the records the plain report only counts.
        let out = run_args(&["keydiff", &a, &b, "--all-findings"]).1;
        assert!(out.contains("same  {\"id\":2}"), "{out}");
        assert!(out.contains("same  {\"id\":3}"), "{out}");
        // Past the first 20 of a kind the report counts the rest and says where they are.
        let records = |v: usize| {
            (1..=25)
                .map(|i| format!("{{\"id\":{i},\"v\":{v}}}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let big_a = file(&d, "big-a.jsonl", records(1).as_bytes());
        let big_b = file(&d, "big-b.jsonl", records(2).as_bytes());
        let out = run_args(&["keydiff", &big_a, &big_b]).1;
        assert_eq!(
            out.lines().filter(|l| l.starts_with("changed ")).count(),
            20,
            "{out}"
        );
        assert!(
            out.contains("(and 5 more changed; --all-findings names them)"),
            "{out}"
        );
        let all = run_args(&["keydiff", &big_a, &big_b, "--all-findings"]).1;
        assert_eq!(
            all.lines().filter(|l| l.starts_with("changed ")).count(),
            25,
            "{all}"
        );
        assert!(!all.contains("names them"), "{all}");
        // What a diff of poor files has to say about them.
        let dup = file(&d, "dup.jsonl", b"{\"id\":1}\n{\"id\":1}\n{\"id\":2}\n");
        let bad = file(&d, "bad.jsonl", b"{\"id\":1}\nnot a record\n{\"id\":4}\n");
        let (code, out, _) = run_args(&["keydiff", &dup, &bad]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("1 key held by more than one record"), "{out}");
        assert!(out.contains("1 line read as no JSON object"), "{out}");
        // A field a record grew to null is the one thing a merge patch cannot say.
        let grew = file(&d, "grew.jsonl", b"{\"id\":1,\"v\":null}\n");
        let out = run_args(&["keydiff", &a, &grew]).1;
        assert!(
            out.contains("1 field a record grew whose value is null"),
            "{out}"
        );
        // A packed corpus reads as the records it holds.
        let z = d.path().join("after.jsonl.gz");
        let mut w = crate::decompress::Packer::new(
            std::fs::File::create(&z).unwrap(),
            crate::decompress::target_kind(&z),
        )
        .unwrap();
        let _ = std::io::Write::write_all(&mut w, &std::fs::read(&b).unwrap());
        let _ = w.finish();
        let gz = z.to_string_lossy().into_owned();
        assert_eq!(
            run_args(&["keydiff", &a, &gz]).1,
            run_args(&["keydiff", &a, &b]).1
        );
        assert_eq!(run_args(&["keydiff", &a]).0, 2);
        assert_eq!(run_args(&["keydiff", &a, &b, "--nope"]).0, 2);
    }

    #[test]
    fn keydiff_batch_compares_a_folder_against_a_reference() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("corpus");
        std::fs::create_dir_all(&dir).unwrap();
        let reference = file(
            &d,
            "ref.jsonl",
            b"{\"id\":1,\"answer\":5}\n{\"id\":2,\"answer\":7}\n{\"id\":3}\n",
        );
        let clean = file(
            &d,
            "corpus/clean.jsonl",
            b"{\"id\":3}\n{\"id\":2,\"answer\":7}\n{\"id\":1,\"answer\":5}\n",
        );
        let changed = file(
            &d,
            "corpus/changed.jsonl",
            b"{\"id\":1,\"answer\":6}\n{\"id\":2,\"answer\":7}\n{\"id\":3}\n",
        );
        let bad = file(&d, "corpus/bad.jsonl", b"\xFF\xFE{\x00}\x00");
        let skip = file(&d, "corpus/skip.jsonl", b"{\"id\":9}\n");
        let temp = file(&d, "corpus/clean.jsonl.verilume.tmp", b"{\"id\":1}\n");
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "keydiff",
            "-r",
            &dir_s,
            "--against",
            &reference,
            "--names",
            "*",
            "--except",
            "skip.jsonl",
        ]);
        assert_eq!(code, 2, "{err}");
        let ref_s = display_path(Path::new(&reference));
        let clean_s = display_path(Path::new(&clean));
        let changed_s = display_path(Path::new(&changed));
        let clean_block = format!(
            concat!(
                "file: {}\nagainst: {}\n",
                "records: 3 -> 3  keyed on id\n",
                "same 3, changed 0 (0 fields), removed 0, added 0\n",
                "the records agree: every key of the first file is in the second ",
                "holding the same fields.\n",
            ),
            clean_s, ref_s
        );
        let changed_block = format!(
            concat!(
                "file: {}\nagainst: {}\n",
                "records: 3 -> 3  keyed on id\n",
                "same 2, changed 1 (1 fields), removed 0, added 0\n\n",
                "changed  {{\"id\":1}}  answer: 5 → 6\n",
            ),
            changed_s, ref_s
        );
        assert!(out.contains(&clean_block), "{out}");
        assert!(out.contains(&changed_block), "{out}");
        assert!(!out.contains(&display_path(Path::new(&skip))), "{out}");
        assert!(!out.contains(&display_path(Path::new(&temp))), "{out}");
        assert!(!out.contains(&display_path(Path::new(&bad))), "{out}");
        assert!(err.contains(&display_path(Path::new(&bad))), "{err}");
        assert!(
            err.ends_with("files: 4 (clean 1, findings 1, skipped 1, failed 1)\nfindings: 1\n"),
            "{err}"
        );
        let (code, out, err) = run_args(&[
            "keydiff",
            "-r",
            &dir_s,
            "--against",
            &reference,
            "--names",
            "*",
            "--except",
            "skip.jsonl",
            "--json",
        ]);
        assert_eq!(code, 2, "{err}");
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 3, "{out}");
        assert!(recs.iter().all(|r| r["first"] == serde_json::json!(ref_s)));
        assert!(recs.iter().any(|r| {
            r["status"] == "changed"
                && r["second"] == serde_json::json!(changed_s)
                && r["changes"][0]["field"] == "answer"
        }));
        assert!(recs.iter().any(|r| {
            r["status"] == "total"
                && r["second"] == serde_json::json!(clean_s)
                && r["findings"] == 0
        }));
        assert!(recs.iter().any(|r| {
            r["status"] == "total"
                && r["second"] == serde_json::json!(changed_s)
                && r["findings"] == 1
        }));
        assert!(
            err.ends_with("files: 4 (clean 1, findings 1, skipped 1, failed 1)\nfindings: 1\n"),
            "{err}"
        );
        assert_eq!(std::fs::read(&skip).unwrap(), b"{\"id\":9}\n");
        assert_eq!(std::fs::read(&temp).unwrap(), b"{\"id\":1}\n");
    }

    #[test]
    fn keydiff_batch_guards_folder_options() {
        let d = tempfile::tempdir().unwrap();
        let reference = file(&d, "ref.jsonl", b"{\"id\":1,\"answer\":5}\n");
        let clean = file(&d, "clean.jsonl", b"{\"id\":1,\"answer\":5}\n");
        let dir = d.path().join("corpus");
        std::fs::create_dir_all(&dir).unwrap();
        file(&d, "corpus/one.jsonl", b"{\"id\":1,\"answer\":5}\n");
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&["keydiff", "-r", &dir_s]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("--against"), "{err}");
        let (code, out, err) = run_args(&["keydiff", &reference, &clean, "--names", "*.jsonl"]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("go with -r"), "{err}");
        let empty = d.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let empty_s = empty.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "keydiff",
            "-r",
            &empty_s,
            "--against",
            &reference,
            "--names",
            "*",
        ]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("holds no file"), "{err}");
        let (code, out, err) = run_args(&["keydiff", "--against", &reference]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("needs FILE"), "{err}");
        let kept = d.path().join("kept.jsonl");
        let kept_s = kept.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "keydiff",
            "-r",
            &dir_s,
            "--against",
            &reference,
            "--patch",
            &kept_s,
        ]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("BEFORE AFTER"), "{err}");
        assert!(!kept.exists());
        let (code, out, err) = run_args(&[
            "keydiff",
            "-r",
            &dir_s,
            "--against",
            &reference,
            "-o",
            &kept_s,
        ]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("BEFORE AFTER"), "{err}");
        assert!(!kept.exists());
        let (code, out, err) = run_args(&["keydiff", "--against", &reference, &clean]);
        assert_eq!(code, 0, "{err}");
        let ref_s = display_path(Path::new(&reference));
        let clean_s = display_path(Path::new(&clean));
        assert!(
            out.starts_with(&format!("file: {clean_s}\nagainst: {ref_s}\n")),
            "{out}"
        );
        assert!(out.contains("the records agree"), "{out}");
        assert_eq!(
            err,
            "files: 1 (clean 1, findings 0, skipped 0, failed 0)\nfindings: 0\n"
        );
        let missing = d
            .path()
            .join("missing.jsonl")
            .to_string_lossy()
            .into_owned();
        let (code, out, err) = run_args(&["keydiff", "--against", &missing, &clean]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains(&display_path(Path::new(&missing))), "{err}");
    }

    #[test]
    fn diff_bytes_compares_at_the_same_offsets() {
        let d = tempfile::tempdir().unwrap();
        let a = file(
            &d,
            "a.bin",
            b"\x7FELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x03\x00",
        );
        let b = file(
            &d,
            "b.bin",
            b"\x7FELF\x01\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x03\x00\xAA\xBB",
        );
        let (code, out, err) = run_args(&["diff-bytes", &a, &b]);
        assert_eq!((code, err.as_str()), (1, ""));
        assert!(
            out.contains("2 place(s), 3 byte(s); the first at offset 4 (0x4)"),
            "{out}"
        );
        assert!(out.contains("has 18 bytes"), "{out}");
        assert_eq!(
            run_args(&["diff-bytes", "-l", &a, &b]).1,
            "offset,length,a,b\n4,1,02,01\n18,2,,AA BB\n"
        );
        assert_eq!(
            run_args(&["diff-bytes", &a, &b, "--list", "--max", "1"]).1,
            "offset,length,a,b\n4,1,02,01\n"
        );
        // The same bytes: nothing printed, exit code 0; a .gz is compared as it is on disk.
        assert_eq!(
            run_args(&["diff-bytes", &a, &a]),
            (0, String::new(), String::new())
        );
        let gz = file(&d, "a.gz", b"\x1F\x8B\x08\x00");
        assert_eq!(run_args(&["diff-bytes", &gz, &gz]).0, 0);
        assert_eq!(run_args(&["diff-bytes", &a]).0, 2);
        assert_eq!(run_args(&["diff-bytes", &a, &b, "--max", "x"]).0, 2);
    }

    #[test]
    fn csv_column_tools() {
        let d = tempfile::tempdir().unwrap();
        let t = file(
            &d,
            "s.csv",
            b"id,city,amount\n1,Tashkent,120\n2,Bukhara,80\n3,Tashkent,40\n",
        );
        assert_eq!(
            run_args(&["csv", &t, "cut", "amount,id"]).1,
            "amount,id\n120,1\n80,2\n40,3\n"
        );
        assert_eq!(
            run_args(&["csv", &t, "drop", "2"]).1,
            "id,amount\n1,120\n2,80\n3,40\n"
        );
        assert_eq!(
            run_args(&["csv", &t, "sort", "--by", "amount", "--desc"]).1,
            "id,city,amount\n1,Tashkent,120\n2,Bukhara,80\n3,Tashkent,40\n"
        );
        assert_eq!(
            run_args(&["csv", &t, "sort", "amount"]).1.lines().nth(1),
            Some("3,Tashkent,40")
        );
        assert_eq!(
            run_args(&["csv", &t, "where", "city=Tashkent", "amount>50"]).1,
            "id,city,amount\n1,Tashkent,120\n"
        );
        assert_eq!(
            run_args(&["csv", &t, "where", "amount", "lt", "100"]).1,
            "id,city,amount\n2,Bukhara,80\n3,Tashkent,40\n"
        );
        assert_eq!(run_args(&["csv", &t, "where", "city~zzz"]).0, 1);
        let st = run_args(&["csv", &t, "stats", "amount"]).1;
        assert!(
            st.contains("rows: 3\n") && st.contains("sum: 240\n") && st.contains("mean: 80\n"),
            "{st}"
        );
        let (code, gr, note) = run_args(&["csv", &t, "group", "city", "--sum", "amount"]);
        assert!(
            gr.starts_with("city,rows,sum") || gr.contains("Tashkent"),
            "{gr}"
        );
        // A column well inside the count is not reported as a truncated one.
        assert_eq!((code, note.as_str()), (0, ""), "{note}");
        let (code, _, err) = run_args(&["csv", &t, "cut", "nope"]);
        assert!(
            code == 2 && err.contains("the columns are id, city, amount"),
            "{err}"
        );
        let semi = file(&d, "p.txt", b"a|b\n1|2\n");
        assert_eq!(
            run_args(&["csv", &semi, "cut", "b", "--delimiter", "|"]).1,
            "b\n2\n"
        );
    }

    /// An open quote hides the rows after it, and a row count on its own reads as a fact about the
    /// data rather than about the file's quoting. Both reports say what was cut open, in the one
    /// sentence, and name the command that finds the row.
    #[test]
    fn csv_stats_and_group_notice_an_open_quote() {
        let d = tempfile::tempdir().unwrap();
        let t = file(
            &d,
            "q.csv",
            b"city,qty\nTashkent,3\nBukhara,\"5\nTashkent,7\n",
        );
        let (code, out, err) = run_args(&["csv", &t, "stats", "city"]);
        assert_eq!(code, 0);
        assert!(out.contains("rows: 2\n"), "{out}");
        assert!(err.contains("quoted field runs to the end"), "{err}");
        assert!(err.contains("csv validate"), "{err}");
        let (code, _, err) = run_args(&["csv", &t, "group", "city"]);
        assert_eq!(
            (code, err.contains("quoted field runs to the end")),
            (0, true),
            "{err}"
        );
        let (_, js, _) = run_args(&["csv", &t, "stats", "city", "--json"]);
        assert!(js.contains("\"unclosed_quote\":true"), "{js}");
    }

    #[test]
    fn csv_replace_in_one_column() {
        let d = tempfile::tempdir().unwrap();
        let t = file(
            &d,
            "s.csv",
            b"id,city,amount\n1,Tashkent,120\n2,Bukhara,80\n3,,40\n",
        );
        // One column's values, the rest of the table as it was written.
        assert_eq!(
            run_args(&["csv", &t, "replace", "city", "Tashkent", "Tash"]),
            (
                0,
                "id,city,amount\n1,Tash,120\n2,Bukhara,80\n3,,40\n".into(),
                String::new(),
            )
        );
        // A pattern that finds the column in no row is said, not left to read as work done.
        let (code, out, err) = run_args(&["csv", &t, "replace", "city", "zz", "yy"]);
        assert_eq!(code, 1);
        assert!(out.contains("1,Tashkent,120"), "{out}");
        assert!(err.contains("no value of city"), "{err}");
        // The header names the column instead of being one of its rows.
        let (code, out, _) = run_args(&["csv", &t, "replace", "id", "id", "X"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.starts_with("id,city,amount\n"), "{out}");
        // An empty cell takes a fill, and `^` / `$` are the value's own ends rather than the
        // line's, which is what a row's third field being empty would otherwise hide.
        assert_eq!(
            run_args(&["csv", &t, "replace", "city", "^$", "NOWHERE", "-E"]).1,
            "id,city,amount\n1,Tashkent,120\n2,Bukhara,80\n3,NOWHERE,40\n"
        );
        // Case, and a group of the cell's own match.
        assert_eq!(
            run_args(&["csv", &t, "replace", "city", "TASHKENT", "T", "-i"]).1,
            "id,city,amount\n1,T,120\n2,Bukhara,80\n3,,40\n"
        );
        let names = file(&d, "n.csv", b"name\nann tson\nbo cov\n");
        assert_eq!(
            run_args(&[
                "csv",
                &names,
                "replace",
                "name",
                r"(\w+)\s+(\w+)",
                "$2 $1",
                "-E"
            ])
            .1,
            "name\ntson ann\ncov bo\n"
        );
        // Whole word, of the value: a longer word beside it is not reached into.
        let words = file(&d, "w.csv", b"t\nhitting hit\n");
        assert_eq!(
            run_args(&["csv", &words, "replace", "t", "hit", "X", "-w"]).1,
            "t\nhitting X\n"
        );
        // A changed cell is spelled from its value again, so a comma in the replacement cannot
        // divide the record, and the cell beside it keeps the bytes it had.
        let q = file(&d, "q.csv", b"a,b\nx,\"y, z\"\n");
        assert_eq!(
            run_args(&["csv", &q, "replace", "a", "x", "p,q"]).1,
            "a,b\n\"p,q\",\"y, z\"\n"
        );
        // A number counts the columns from 1, and --no-header makes the first row a row.
        let h = file(&d, "h.csv", b"1,a\n2,b\n");
        assert_eq!(
            run_args(&["csv", &h, "replace", "2", "b", "B", "--no-header"]).1,
            "1,a\n2,B\n"
        );
        let semi = file(&d, "p.txt", b"a|b\n1|2\n");
        assert_eq!(
            run_args(&["csv", &semi, "replace", "b", "2", "9", "--delimiter", "|"]).1,
            "a|b\n1|9\n"
        );
        // What the command refuses: the wrong number of words, and a column the file does not have.
        assert_eq!(run_args(&["csv", &t, "replace", "city", "only"]).0, 2);
        let (code, _, err) = run_args(&["csv", &t, "replace", "nope", "a", "b"]);
        assert!(
            code == 2 && err.contains("the columns are id, city, amount"),
            "{err}"
        );
    }

    #[test]
    fn dupes_names_the_copies_and_what_they_cost() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let same = b"0123456789".repeat(9);
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(root.join(".dot")).unwrap();
        std::fs::write(root.join("a.bin"), &same).unwrap();
        std::fs::write(root.join("sub").join("a2.bin"), &same).unwrap();
        std::fs::write(root.join(".dot").join("a3.bin"), &same).unwrap();
        std::fs::write(root.join("only.bin"), b"a file on its own").unwrap();
        let dir = root.to_string_lossy().into_owned();

        let (code, out, err) = run_args(&["dupes", &dir]);
        assert_eq!((code, err.as_str()), (0, ""), "{err}");
        assert!(out.contains("1 copy in 1 group, 90 B reclaimable"), "{out}");
        assert!(
            out.contains(&format!("sub{}a2.bin", std::path::MAIN_SEPARATOR)),
            "{out}"
        );
        // A dot folder is a tree of copies by design, so it is not in the answer until asked for.
        assert!(!out.contains("a3.bin"), "{out}");
        assert_eq!(out.matches("keep").count(), 1, "{out}");

        // The machine's form: one row per name, the one a sweep keeps marked, and the hash of the
        // bytes every row of a group stands on.
        let csv = run_args(&["dupes", &dir, "--csv"]).1;
        let rows: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
        assert_eq!(rows[0], ["hash", "size", "names", "keep", "path"]);
        assert_eq!(rows.len(), 3, "{csv}");
        assert_eq!(rows[1][1..4], ["90", "2", "true"], "{csv}");
        assert_eq!(rows[2][1..4], ["90", "2", "false"], "{csv}");
        assert_eq!(rows[1][0], rows[2][0], "{csv}");
        assert_eq!(rows[1][0].len(), 64, "{csv}");
        assert!(
            rows[1][0].chars().all(|c| c.is_ascii_hexdigit()),
            "{}",
            rows[1][0]
        );

        // --hidden takes the dot folder back in, which is a third name on the same bytes.
        let hid = run_args(&["dupes", &dir, "--csv", "--hidden"]).1;
        assert!(hid.contains(",90,3,true,"), "{hid}");
        assert_eq!(hid.lines().count(), 4, "{hid}");

        // What the run looked at is said, because a folder whose files were never compared is not a
        // folder without copies.
        let (code, out, _) = run_args(&["dupes", &dir, "--min", "4KB"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("left out: 3 under 4.00 KB"), "{out}");
        assert!(out.contains("0 copies in 0 groups"), "{out}");
        // A name mask that holds only the file on its own answers that nothing repeats.
        assert_eq!(run_args(&["dupes", &dir, "--names", "only.bin"]).0, 1);
        assert_eq!(run_args(&["dupes", &dir, "--names", "*.bin"]).0, 0);
        // --top cuts the list and says the list was cut.
        let many = tempfile::tempdir().unwrap();
        for i in 0..3 {
            std::fs::write(
                many.path().join(format!("x{i}")),
                b"k".repeat(50 + i as usize).as_slice(),
            )
            .unwrap();
            std::fs::write(
                many.path().join(format!("y{i}")),
                b"k".repeat(50 + i as usize).as_slice(),
            )
            .unwrap();
        }
        let m = many.path().to_string_lossy().into_owned();
        let cut = run_args(&["dupes", &m, "--top", "1"]).1;
        assert!(cut.contains("3 copies in 3 groups"), "{cut}");
        assert!(cut.contains("not every group is here (1 of 3)"), "{cut}");
        assert_eq!(
            run_args(&["dupes", &m, "--csv", "--top", "1"])
                .1
                .lines()
                .count(),
            3
        );

        // Refusals, so a mistyped run is not read as a clean folder.
        assert_eq!(run_args(&["dupes"]).0, 2);
        assert_eq!(run_args(&["dupes", &dir, "--min", "wide"]).0, 2);
        assert_eq!(run_args(&["dupes", &dir, "--top", "x"]).0, 2);
        let one = root.join("only.bin");
        let (code, _, err) = run_args(&["dupes", &one.to_string_lossy()]);
        assert!(code == 2 && err.contains("not a folder"), "{err}");
        assert_eq!(run_args(&["dupes", &dir, "--json"]).0, 2);
    }

    #[test]
    fn diff_dir_tells_where_two_folders_part_company() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mk = |name: &str| {
            let p = root.join(name);
            std::fs::create_dir_all(&p).unwrap();
            p
        };
        let a = mk("A");
        let b = mk("B");
        std::fs::create_dir_all(a.join("src/clash")).unwrap();
        std::fs::create_dir_all(b.join("src")).unwrap();
        std::fs::create_dir_all(b.join("sub")).unwrap();
        std::fs::create_dir_all(a.join(".git")).unwrap();
        std::fs::write(a.join(".git/config"), b"[core]\n").unwrap();
        // Twelve bytes each way, so only the bytes can tell these apart.
        std::fs::write(a.join("README.md"), b"# the one #\n").unwrap();
        std::fs::write(b.join("README.md"), b"# the two #\n").unwrap();
        std::fs::write(a.join("onlyA.txt"), b"aaa\n").unwrap();
        std::fs::write(b.join("onlyB.txt"), b"bbb\n").unwrap();
        std::fs::write(a.join("src/a.c"), b"int main(){}\n").unwrap();
        std::fs::write(b.join("src/a.c"), b"int main(){}\n").unwrap();
        std::fs::write(b.join("src/clash"), b"2\n").unwrap();
        std::fs::write(b.join("sub/deep.txt"), b"deep\n").unwrap();
        let sa = a.to_string_lossy().into_owned();
        let sb = b.to_string_lossy().into_owned();

        let (code, out, err) = run_args(&["diff-dir", &sa, &sb]);
        assert_eq!((code, err.as_str()), (1, ""), "{err}");
        assert_eq!(
            out.lines()
                .find(|l| l.starts_with("differ"))
                .unwrap_or_default(),
            "differ   README.md\t12 B → 12 B"
        );
        assert_eq!(
            out.lines()
                .find(|l| l.starts_with("clash"))
                .unwrap_or_default(),
            format!(
                "clash    {}\tfolder → 2 B",
                Path::new("src").join("clash").display()
            )
        );
        assert!(out.contains("only-a   onlyA.txt\t4 B"), "{out}");
        // A folder one side has is one row for everything under it, not a row per file.
        assert!(out.contains("only-b   sub\t1 file, 5 B"), "{out}");
        assert!(!out.contains("deep.txt"), "{out}");
        // A name both folders hold with the same bytes is not in the answer at all.
        assert!(!out.contains("a.c"), "{out}");
        assert!(
            out.contains("5 names the two folders do not agree about"),
            "{out}"
        );
        assert!(
            out.contains("same: 1, different: 1, only-a: 1, only-b: 2, clash: 1, unknown: 0"),
            "{out}"
        );
        assert!(out.contains("read from both sides: 2,"), "{out}");
        // A dot folder is someone else's business until it is asked for.
        assert!(!out.contains(".git"), "{out}");

        // The machine's form: one row per name, and a folder leaves its size blank because the
        // subtree columns are what count it, so a 0 can only ever be a file holding nothing.
        let csv = run_args(&["diff-dir", &sa, &sb, "--csv"]).1;
        let rows: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
        assert_eq!(
            rows[0],
            ["kind", "path", "size_a", "size_b", "files", "bytes"]
        );
        assert_eq!(rows.len(), 6, "{csv}");
        let at = |kind: &str, path: &str| -> Vec<&str> {
            rows.iter()
                .find(|r| r.first() == Some(&kind) && r.get(1) == Some(&path))
                .cloned()
                .unwrap_or_default()
        };
        assert_eq!(
            at("differ", "README.md"),
            ["differ", "README.md", "12", "12", "0", "0"]
        );
        assert_eq!(
            at("only-a", "onlyA.txt"),
            ["only-a", "onlyA.txt", "4", "", "0", "0"]
        );
        assert_eq!(at("only-b", "sub"), ["only-b", "sub", "", "", "1", "5"]);
        let clash = Path::new("src").join("clash");
        let clash = clash.to_string_lossy().into_owned();
        assert_eq!(
            at("clash", &clash),
            ["clash", clash.as_str(), "", "2", "0", "0"]
        );
        assert!(!csv.contains("a.c"), "{csv}");

        // Length alone settles the run, which is the only way two huge trees answer in seconds.
        let by_size = run_args(&["diff-dir", &sa, &sb, "--by", "size"]).1;
        assert!(by_size.contains("same: 2, different: 0"), "{by_size}");
        assert!(by_size.contains("read from both sides: 0"), "{by_size}");
        assert!(
            !by_size.lines().any(|l| l.starts_with("differ")),
            "{by_size}"
        );

        let quiet = run_args(&["diff-dir", &sa, &sb, "-q"]);
        assert_eq!(
            (quiet.0, quiet.1.as_str(), quiet.2.as_str()),
            (1, "", ""),
            "{quiet:?}"
        );
        let agreed = run_args(&["diff-dir", &sa, &sa, "-q"]);
        assert_eq!((agreed.0, agreed.1.as_str()), (0, ""), "{agreed:?}");
        let two_empty = {
            let e = mk("E");
            let f = mk("F");
            run_args(&["diff-dir", &e.to_string_lossy(), &f.to_string_lossy()])
        };
        assert_eq!(two_empty.0, 0);
        assert!(
            two_empty.1.contains("have nothing to compare"),
            "{two_empty:?}"
        );

        // Names that differ only in capitals are one file on the machines that cannot tell them.
        std::fs::write(a.join("Notes.md"), b"one\n").unwrap();
        std::fs::write(b.join("notes.md"), b"two\n").unwrap();
        let split = run_args(&["diff-dir", &sa, &sb]).1;
        assert!(
            split.contains("only-a   Notes.md") && split.contains("only-b   notes.md"),
            "{split}"
        );
        let paired = run_args(&["diff-dir", &sa, &sb, "-i"]).1;
        assert!(paired.contains("differ   Notes.md"), "{paired}");
        assert!(!paired.contains("only-a   Notes.md"), "{paired}");

        // The same masks cut the same names out of both sides, so a file the run was told to
        // ignore is never called missing.
        let masked = run_args(&["diff-dir", &sa, &sb, "--names", "*.md"]).1;
        assert!(masked.contains("differ   README.md"), "{masked}");
        assert!(!masked.contains("onlyA.txt"), "{masked}");
        assert!(!masked.contains("onlyB.txt"), "{masked}");
        assert!(!masked.contains("deep.txt"), "{masked}");

        let shown = run_args(&["diff-dir", &sa, &sb, "--hidden"]);
        assert_eq!(shown.0, 1);
        assert!(
            shown.1.contains("only-a   .git\t1 file, 7 B"),
            "{:?}",
            shown.1
        );

        // Refusals, so a mistyped run is not read as folders that agree.
        assert_eq!(run_args(&["diff-dir", &sa]).0, 2);
        let one = a.join("onlyA.txt");
        let (code, _, err) = run_args(&["diff-dir", &one.to_string_lossy(), &sb]);
        assert!(code == 2 && err.contains("not a folder"), "{err}");
        assert_eq!(run_args(&["diff-dir", &sa, &sb, "--by", "hash"]).0, 2);
        assert_eq!(run_args(&["diff-dir", &sa, &sb, "--by", "hash"]).0, 2);
        assert_eq!(run_args(&["diff-dir", &sa, &sb, "--json"]).0, 2);
    }

    #[test]
    fn rename_plans_the_batch_before_it_writes() {
        let d = tempfile::tempdir().unwrap();
        let shots = d.path().join("shots");
        std::fs::create_dir_all(shots.join("in")).unwrap();
        std::fs::write(shots.join("IMG_1.JPG"), b"one").unwrap();
        std::fs::write(shots.join("IMG_2.JPG"), b"two").unwrap();
        std::fs::write(shots.join("taken.txt"), b"hold").unwrap();
        std::fs::write(shots.join("in").join("a.md"), b"deep").unwrap();
        let s = shots.to_string_lossy().into_owned();
        let at = |p: &str| shots.join(p).to_string_lossy().into_owned();

        // The plan is the answer, and a folder that was only looked at keeps every name it had.
        let (code, out, err) = run_args(&["rename", "-r", &s, "--case", "lower", "--whole"]);
        assert_eq!((code, err.as_str()), (0, ""), "{err}");
        assert!(out.contains("IMG_1.JPG → img_1.jpg"), "{out}");
        assert!(
            out.contains("2 names to rename, 2 are already right"),
            "{out}"
        );
        // A name that is already what the rule asks for is not news, so it is counted and not listed.
        assert!(!out.contains("taken.txt\n"), "{out}");
        assert!(
            shots.join("IMG_1.JPG").is_file(),
            "a preview wrote to the folder"
        );

        // The machine's form: every name of the batch, the one it would take, and why it may not.
        let csv = run_args(&["rename", "-r", &s, "--case", "lower", "--whole", "--csv"]).1;
        let rows: Vec<Vec<&str>> = csv.lines().map(|l| l.split(',').collect()).collect();
        assert_eq!(rows[0], ["path", "new", "why"]);
        assert_eq!(rows.len(), 5, "{csv}");
        let row = |end: &str| -> Vec<&str> {
            rows.iter()
                .skip(1)
                .find(|r| r.first().is_some_and(|p| p.ends_with(end)))
                .cloned()
                .unwrap_or_default()
        };
        assert_eq!(row("IMG_1.JPG")[1..], ["img_1.jpg", ""], "{csv}");
        assert_eq!(row("taken.txt")[1..], ["taken.txt", "same"], "{csv}");
        assert_eq!(row("a.md")[1..], ["a.md", "same"], "{csv}");

        // A name the folder holds for something the batch does not move away is refused by name and
        // left alone, which is the difference between a run and a loss.
        let (code, out, _) = run_args(&[
            "rename",
            &at("IMG_1.JPG"),
            &at("taken.txt"),
            "--whole",
            "--take-out",
            "IMG_1.JPG",
            "--put-in",
            "taken.txt",
        ]);
        assert_eq!(code, 1, "{out}");
        assert!(
            out.contains("→ taken.txt: the folder holds that name for something else"),
            "{out}"
        );
        assert!(
            out.contains("0 names to rename, 1 name the folder cannot take"),
            "{out}"
        );
        assert!(shots.join("IMG_1.JPG").is_file(), "{out}");
        // The same refusal, said once on stderr where no listing carries it.
        let hidden = run_args(&[
            "rename",
            &at("IMG_1.JPG"),
            &at("taken.txt"),
            "--whole",
            "--take-out",
            "IMG_1.JPG",
            "--put-in",
            "taken.txt",
            "-q",
            "--csv",
        ]);
        assert_eq!(hidden.1, "");
        assert!(
            hidden.2.contains("1 of these 2 names could not be moved"),
            "{}",
            hidden.2
        );

        // Counting: with no rule beside it the number goes after the name, and {n} puts it inside one.
        let counted = run_args(&["rename", "-r", &s, "--names", "*.JPG", "--number", "1,2,4"]).1;
        assert!(counted.contains("IMG_1.JPG → IMG_10001.JPG"), "{counted}");
        assert!(counted.contains("IMG_2.JPG → IMG_20003.JPG"), "{counted}");
        // An empty field is an empty box in the window, which keeps its own default rather than
        // pulling the next one down: 1,,3 counts by 1 and writes three digits.
        let blank = run_args(&["rename", "-r", &s, "--names", "*.JPG", "--number", "1,,3"]).1;
        assert!(blank.contains("IMG_1.JPG → IMG_1001.JPG"), "{blank}");
        assert!(blank.contains("IMG_2.JPG → IMG_2002.JPG"), "{blank}");
        let filled = run_args(&[
            "rename",
            "-r",
            &s,
            "--names",
            "*.JPG",
            "--number",
            "10,5",
            "--take-out",
            "IMG_",
            "--put-in",
            "shot{n}_",
        ])
        .1;
        assert!(filled.contains("IMG_1.JPG → shot10_1.JPG"), "{filled}");
        assert!(filled.contains("IMG_2.JPG → shot15_2.JPG"), "{filled}");
        // The groups of the pattern go back in any order, which is the reason the option is there.
        let swapped = run_args(&[
            "rename",
            &at("IMG_1.JPG"),
            "-E",
            "--whole",
            "--take-out",
            r"IMG_(\d+)\.(JPG)",
            "--put-in",
            "$2-$1",
        ])
        .1;
        assert!(swapped.contains("IMG_1.JPG → JPG-1"), "{swapped}");

        let quiet = run_args(&["rename", "-r", &s, "--case", "lower", "--whole", "-q"]);
        assert_eq!(
            (quiet.0, quiet.1.as_str(), quiet.2.as_str()),
            (0, "", ""),
            "{quiet:?}"
        );
        assert!(shots.join("IMG_1.JPG").is_file(), "-q wrote to the folder");

        // --apply is the word that writes, and the count line changes tense to say so. This rule moves
        // letters rather than capitals, because a folder that cannot tell the two would read a
        // case-only rename as nothing having happened.
        let (code, out, _) = run_args(&[
            "rename",
            "-r",
            &s,
            "--names",
            "*.JPG",
            "--take-out",
            "IMG",
            "--put-in",
            "shot",
            "--apply",
        ]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("2 names renamed"), "{out}");
        assert!(
            shots.join("shot_1.JPG").is_file() && shots.join("shot_2.JPG").is_file(),
            "{out}"
        );
        assert!(!shots.join("IMG_1.JPG").exists(), "{out}");
        // A run over what the last one finished has nothing left to write.
        let again = run_args(&[
            "rename",
            "-r",
            &s,
            "--names",
            "*.JPG",
            "--take-out",
            "IMG",
            "--put-in",
            "shot",
            "--apply",
        ]);
        assert_eq!(again.0, 1);
        assert!(again.1.contains("0 names renamed"), "{:?}", again.1);

        // A folder in the batch carries what is inside it along, so a row below it is read against the
        // place the rename left rather than the one the plan was asked about.
        let (code, out, _) = run_args(&[
            "rename",
            &at("in"),
            &at("in/a.md"),
            "--prefix",
            "x-",
            "--apply",
        ]);
        assert_eq!(code, 0, "{out}");
        assert!(shots.join("x-in").join("x-a.md").is_file(), "{out}");
        assert!(!shots.join("in").exists(), "{out}");

        // Refusals, so a run with no rule or a mistyped one is not read as a folder with nothing to do.
        assert_eq!(run_args(&["rename", &s]).0, 2);
        assert_eq!(run_args(&["rename", &s, "--take-out", "IMG"]).0, 2);
        assert_eq!(run_args(&["rename", &s, "--case", "fat"]).0, 2);
        assert_eq!(run_args(&["rename", &s, "--number", "wide"]).0, 2);
        assert_eq!(run_args(&["rename", &s, "--number", "1,2,3,4"]).0, 2);
        // A field that is not a number is refused rather than read as the default it stands beside.
        assert_eq!(run_args(&["rename", &s, "--number", "1,x"]).0, 2);
        assert_eq!(run_args(&["rename", &s, "--number", "1,2,999"]).0, 2);
        let gone = d.path().join("nope.txt").to_string_lossy().into_owned();
        let (code, _, err) = run_args(&["rename", &gone, "--case", "lower"]);
        assert!(code == 2 && err.contains("is not there"), "{err}");
        assert_eq!(run_args(&["rename", "--case", "lower"]).0, 2);
        assert_eq!(run_args(&["rename", &s, "--case", "lower", "--json"]).0, 2);
    }

    #[test]
    fn json_replace_and_saved_searches() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "a.log", b"ok\r\nERROR one\r\nERROR two\r\n");
        let (code, out, _) = run_args(&["filter", "ERROR", &log, "--json"]);
        assert_eq!(code, 0);
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(
            (
                recs.len(),
                recs[0]["line"].as_u64(),
                recs[0]["offset"].as_u64(),
                recs[1]["text"].as_str()
            ),
            (2, Some(2), Some(4), Some("ERROR two"))
        );
        let c: serde_json::Value =
            serde_json::from_str(run_args(&["count", "ERROR", &log, "--json"]).1.trim()).unwrap();
        assert_eq!(c["count"], 2);
        let st: serde_json::Value =
            serde_json::from_str(run_args(&["stats", &log, "--json"]).1.trim()).unwrap();
        assert_eq!(
            (st["lines"].as_u64(), st["crlf"].as_u64()),
            (Some(3), Some(3))
        );
        let no_saved = file(&d, "state.txt", b"# Verilume session state\nfont_size=14\n");
        let e: serde_json::Value = serde_json::from_str(
            run_args(&[
                "count",
                "x",
                "--saved",
                "nope",
                "--settings",
                &no_saved,
                "--json",
            ])
            .1
            .trim(),
        )
        .unwrap();
        assert!(e["error"].as_str().unwrap().contains("nope"));
        // Replace to stdout, then in place with a backup.
        assert_eq!(
            run_args(&["replace", "-E", "ERROR (\\w+)", "E[$1]", &log]).1,
            "ok\r\nE[one]\r\nE[two]\r\n"
        );
        assert_eq!(
            run_args(&["replace", "ERROR", "Error", &log, "--in-place", "--bak"]),
            (0, "2 replaced\n".into(), String::new())
        );
        assert_eq!(
            std::fs::read(&log).unwrap(),
            b"ok\r\nError one\r\nError two\r\n"
        );
        assert!(std::path::Path::new(&format!("{log}.bak")).exists());
        assert_eq!(
            run_args(&["replace", "nothing", "x", &log, "--in-place"]).0,
            1
        );
        // A saved search from a settings file.
        let settings = file(
            &d,
            "settings.txt",
            b"saved=Errors|i|0||error\nsaved=Not ok|c|1||ok\n",
        );
        assert_eq!(
            run_args(&["saved", "--settings", &settings]).1,
            "Errors\terror\nNot ok\tok  (c)  (lines without)\n"
        );
        assert_eq!(
            run_args(&["count", "--saved", "Errors", "--settings", &settings, &log]).1,
            "2\n"
        );
        assert_eq!(
            run_args(&["filter", "--saved", "Not ok", "--settings", &settings, &log]).1,
            "Error one\nError two\n"
        );
    }

    /// The seam behind `replace --in-place`: the file must still be the one the command read, and
    /// a script that means to write anyway says so with `--force`.
    #[test]
    fn in_place_checks_the_file_it_read_first() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "app.log", b"ERROR one\nERROR two\n");
        let path = std::path::PathBuf::from(&log);
        let was = Witness::at(&path).unwrap();
        std::fs::write(&path, b"ERROR one\nERROR two\n").unwrap();
        assert_eq!(
            in_place_stale(Some(&was), &path, false),
            None,
            "the same bytes are no hazard"
        );
        std::fs::write(&path, b"ERROR one\nERROR two\nERROR three\n").unwrap();
        assert_eq!(
            in_place_stale(Some(&was), &path, false),
            Some(Stale::Appended { by: 12 }),
            "the log grew while the command worked"
        );
        assert_eq!(
            in_place_stale(Some(&was), &path, true),
            None,
            "--force answers the question"
        );
        for stale in [Stale::Replaced, Stale::Rewritten] {
            let words = in_place_words(stale, &path);
            assert!(words.contains("--force"), "{stale:?}: {words}");
        }
    }

    #[test]
    fn replace_in_a_folder_writes_every_file_that_holds_a_match() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let a = file(&d, "a.log", b"ERROR one\nERROR two\n");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let b = root.join("sub/b.log");
        std::fs::write(&b, b"quiet\nERROR three\n").unwrap();
        let q = file(&d, "quiet.log", b"nothing here\n");
        let (code, out, err) = run_args(&[
            "replace",
            "ERROR",
            "WARN",
            "-r",
            &root.to_string_lossy(),
            "--names",
            "*.log",
            "--in-place",
        ]);
        assert_eq!((code, err), (0, String::new()));
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert!(lines[0].starts_with("2 replaced in "), "{lines:?}");
        assert!(lines[1].starts_with("1 replaced in "), "{lines:?}");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "WARN one\nWARN two\n");
        assert_eq!(
            std::fs::read_to_string(&b).unwrap(),
            "quiet\nWARN three\n",
            "a folder the walk reached is part of the folder"
        );
        // A file without a match is left alone: no write, no backup, nothing new beside it.
        assert_eq!(std::fs::read_to_string(&q).unwrap(), "nothing here\n");
        assert_eq!(std::fs::read_dir(root).unwrap().count(), 3);
    }

    #[test]
    fn replace_from_a_pair_list_writes_the_lines_of_the_list() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "t.log", b"alice: 1\nbob: 2\ncarol: 3\n");
        let list = file(&d, "p.txt", "alice\tANN\nbob\tBOB\n".as_bytes());
        let (code, out, err) = run_args(&["replace", "--pairs", &list, &log]);
        assert_eq!((code, err), (0, String::new()));
        assert_eq!(out, "ANN: 1\nBOB: 2\ncarol: 3\n");
        // The list is read as any file here is: a UTF-16 list of Chinese arrives whole.
        std::fs::write(&log, "carol: 3\n".as_bytes()).unwrap();
        let mut wide: Vec<u8> = vec![0xff, 0xfe];
        for u in "carol\t凯洛".encode_utf16() {
            wide.extend_from_slice(&u.to_le_bytes());
        }
        let wide = file(&d, "w.txt", &wide);
        let (code, out, err) = run_args(&["replace", "--pairs", &wide, &log, "--in-place"]);
        assert_eq!(
            (code, err, out),
            (0, String::new(), "1 replaced\n".to_string())
        );
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            "凯洛: 3\n",
            "a list of another encoding still names the text of this one"
        );
    }

    #[test]
    fn a_kept_case_writes_each_replacement_in_the_case_of_its_match() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "t.log", b"THE cat\nThe cat\nthe cat\n");
        // A case-blind sweep without the option gathers every match into the shape it was typed in.
        assert_eq!(
            run_args(&["replace", "-i", "the", "their", &log]).1,
            "their cat\ntheir cat\ntheir cat\n"
        );
        // With it, each writing wears the case of the text it answered.
        assert_eq!(
            run_args(&["replace", "-i", "-k", "the", "their", &log]).1,
            "THEIR cat\nTheir cat\ntheir cat\n"
        );
        // The option decides the writing alone: the sweep it sits on is the sweep without it, so a
        // run that does not ignore case still finds only the one line it always found.
        assert_eq!(
            run_args(&["replace", "-k", "the", "their", &log]).1,
            "THE cat\nThe cat\ntheir cat\n"
        );
        // The short form is the long form, and it reaches the file rather than only the report.
        let (code, out, err) =
            run_args(&["replace", "-i", "-k", "the", "their", &log, "--in-place"]);
        assert_eq!((code, out, err), (0, "3 replaced\n".into(), String::new()));
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            "THEIR cat\nTheir cat\ntheir cat\n"
        );
        // Where the replacement typed a case marker of its own, that marker keeps its say.
        let cat = file(&d, "cat.log", b"CAT\ncat\nCat\n");
        assert_eq!(
            run_args(&["replace", "-i", "-E", "-k", "cat", r"\ldog", &cat]).1,
            "dOG\ndog\ndog\n"
        );
        // The pair list is asked the same way as a single search is.
        let list = file(&d, "p.txt", b"the\ttheir\n");
        let three = file(&d, "three.log", b"THE cat\nThe cat\nthe cat\n");
        assert_eq!(
            run_args(&["replace", "-i", "-k", "--pairs", &list, &three]).1,
            "THEIR cat\nTheir cat\ntheir cat\n"
        );
    }

    #[test]
    fn a_plain_pair_line_finds_the_text_and_not_a_pattern() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "t.log", b"1.5 and 1x5\nERROR one\n");
        let list = file(&d, "p.txt", b"1.5\tONE\n");
        // A plain line is the text it was typed as, dots included, and it is read with care for case.
        assert_eq!(
            run_args(&["replace", "--pairs", &list, &log]).1,
            "ONE and 1x5\nERROR one\n"
        );
        // Asked as a pattern, the same line reaches the place a literal would not.
        assert_eq!(
            run_args(&["replace", "-E", "--pairs", &list, &log]).1,
            "ONE and ONE\nERROR one\n"
        );
        let folded = file(&d, "i.txt", b"error\tWARN\n");
        assert_eq!(
            run_args(&["replace", "-i", "--pairs", &folded, &log]).1,
            "1.5 and 1x5\nWARN one\n",
            "-i is asked of every line of the list"
        );
        assert_eq!(
            run_args(&["replace", "--pairs", &folded, &log]).0,
            1,
            "without -i the list finds nothing, which is what exit code 1 says"
        );
    }

    #[test]
    fn a_pair_list_of_regexes_names_its_own_groups() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "t.log", b"hi alice and bob\n");
        let list = file(&d, "p.txt", b"(alice|bob)\t[$1]\n");
        let (code, out, err) = run_args(&["replace", "-E", "--pairs", &list, &log]);
        assert_eq!((code, err), (0, String::new()));
        assert_eq!(out, "hi [alice] and [bob]\n");
        // Without -E the same list writes the text it was typed as, references and marks included.
        let plain = file(&d, "q.txt", b"alice\t[$1]\\u\n");
        let (code, out, err) = run_args(&["replace", "--pairs", &plain, &log]);
        assert_eq!((code, err), (0, String::new()));
        assert_eq!(out, "hi [$1]\\u and bob\n");
    }

    #[test]
    fn an_earlier_line_of_a_pair_list_answers_where_two_reach_one_place() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "t.log", b"about\n");
        let list = file(&d, "p.txt", b"ab\tXX\nabout\tZZ\n");
        assert_eq!(
            run_args(&["replace", "--pairs", &list, &log]).1,
            "XXout\n",
            "the list is worked from its top, and the file is written once"
        );
        // Bounded as words, the short line no longer reaches inside the longer one's match.
        assert_eq!(
            run_args(&["replace", "-w", "--pairs", &list, &log]).1,
            "ZZ\n"
        );
    }

    #[test]
    fn a_pair_list_is_refused_before_it_writes() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "t.log", b"ERROR\n");
        let list = file(&d, "p.txt", b"ERROR\tWARN\n");
        // The list stands for the pair, so the command line carries the file only.
        let (code, out, err) = run_args(&["replace", "--pairs", &list, "x", "y", &log]);
        assert_eq!((code, out.is_empty()), (2, true));
        assert!(err.contains("one FILE"), "{err}");
        // A list with no pair in it is a mistake rather than a run that changed nothing at all.
        let none = file(&d, "e.txt", b"# only a note about the list\n\n");
        let (code, _, err) = run_args(&["replace", "--pairs", &none, &log]);
        assert_eq!(code, 2);
        assert!(err.contains("pair"), "{err}");
        // A line that finds nothing would replace everywhere.
        let hole = file(&d, "h.txt", b"\tNOTHING\n");
        let (code, _, err) = run_args(&["replace", "--pairs", &hole, &log]);
        assert_eq!(code, 2);
        assert!(err.contains("finds nothing"), "{err}");
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            "ERROR\n",
            "a refused run leaves the file as it was"
        );
        // A list that is not there is said as its own mistake.
        let gone = d.path().join("nope.txt");
        let (code, _, err) = run_args(&["replace", "--pairs", &gone.to_string_lossy(), &log]);
        assert_eq!((code, err.contains("nope.txt")), (2, true));
    }

    #[test]
    fn a_pair_list_sweeps_a_folder_in_one_pass_per_file() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let a = file(&d, "a.log", b"ERROR one\nalice\n");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        let b = root.join("sub/b.log");
        std::fs::write(&b, b"quiet\ncannot open alice\n").unwrap();
        let list = file(&d, "p.txt", b"ERROR\tWARN\nalice\tANN\ncannot\tCAN\n");
        let (code, out, err) = run_args(&[
            "replace",
            "--pairs",
            &list,
            "-r",
            &root.to_string_lossy(),
            "--names",
            "*.log",
            "--in-place",
        ]);
        assert_eq!((code, err), (0, String::new()));
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert!(lines[0].starts_with("2 replaced in "), "{lines:?}");
        assert!(lines[1].starts_with("2 replaced in "), "{lines:?}");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "WARN one\nANN\n");
        assert_eq!(
            std::fs::read_to_string(&b).unwrap(),
            "quiet\nCAN open ANN\n",
            "the lines of the list share one pass over the file"
        );
        // The list of a sweep needs no file of its own named beside it.
        let (code, _, err) = run_args(&[
            "replace",
            "--pairs",
            &list,
            "x",
            "-r",
            &root.to_string_lossy(),
            "--in-place",
        ]);
        assert_eq!((code, err.contains("--pairs")), (2, true));
    }

    #[test]
    fn replace_in_a_folder_is_told_twice_before_it_writes() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let a = file(&d, "a.log", b"ERROR\n");
        // Looking over a folder is grep's job. A run that changes a hundred files has to say so.
        let (code, out, err) =
            run_args(&["replace", "ERROR", "WARN", "-r", &root.to_string_lossy()]);
        assert_eq!(
            (code, out.as_str(), err.contains("--in-place")),
            (2, "", true)
        );
        // One output for a hundred files has nowhere useful to go.
        let out_file = root.join("o.txt");
        let (code, _, err) = run_args(&[
            "replace",
            "ERROR",
            "WARN",
            "-r",
            &root.to_string_lossy(),
            "--in-place",
            "-o",
            &out_file.to_string_lossy(),
        ]);
        assert_eq!((code, err.contains("-o OUT")), (2, true));
        // Names that fit nothing are said, rather than answered with a clean run over no file.
        let (code, _, err) = run_args(&[
            "replace",
            "ERROR",
            "WARN",
            "-r",
            &root.to_string_lossy(),
            "--names",
            "*.csv",
            "--in-place",
        ]);
        assert_eq!((code, err.contains("no file")), (2, true));
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "ERROR\n");
        assert!(!out_file.exists());
    }

    #[test]
    fn a_folder_run_reports_each_file_in_json_and_leaves_an_archive_be() {
        use std::io::Write;
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let a = file(&d, "a.log", b"ERROR\n");
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(b"ERROR packed\n").unwrap();
        let gz = file(&d, "old.log.gz", &e.finish().unwrap());
        let packed = std::fs::read(&gz).unwrap();
        let (code, out, err) = run_args(&[
            "replace",
            "ERROR",
            "WARN",
            "-r",
            &root.to_string_lossy(),
            "--in-place",
            "--bak",
            "--json",
        ]);
        assert_eq!((code, err), (0, String::new()));
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 2, "{out}");
        assert_eq!(recs[0]["replaced"].as_u64(), Some(1));
        assert_eq!(recs[1]["passed"].as_str(), Some("packed"));
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "WARN\n");
        assert_eq!(
            std::fs::read_to_string(format!("{a}.bak")).unwrap(),
            "ERROR\n",
            "--bak keeps what the folder held before the run"
        );
        assert_eq!(
            std::fs::read(&gz).unwrap(),
            packed,
            "the archive the walk reached is the archive it left"
        );
    }

    #[test]
    fn saved_tells_a_wrong_file_from_settings_without_searches() {
        let d = tempfile::tempdir().unwrap();
        // The app's own file without saved searches: nothing, exit code 1.
        let state = file(
            &d,
            "state.txt",
            b"# Verilume session state\r\nfont_size=14\r\n",
        );
        assert_eq!(
            run_args(&["saved", "--settings", &state]),
            (1, String::new(), String::new())
        );
        // Anything else is an error that names the file.
        let not = "not a Verilume settings file (the app's state.txt, or one from Help → Export \
             settings)";
        for (name, text) in [
            (
                "app.log",
                &b"2024-05-01 10:00:00 INFO start\n2024-05-01 10:00:01 ERROR x\n"[..],
            ),
            ("t.csv", b"name,count\nsaved,3\n"),
            ("a.json", b"[{\"saved\":1},{\"saved\":2}]"),
            ("b.bin", b"\x00\x01\x02\xFF\xFE\x00garbage"),
            ("logfmt.log", b"level=info msg=ok\nlevel=error msg=bad\n"),
            // A saved session is not the settings either.
            (
                "work.session",
                b"# Verilume session\ntab=0|0|0||a.log\npinned=0\n",
            ),
            ("empty.txt", b""),
        ] {
            let f = file(&d, name, text);
            let shown = display_path(Path::new(&f));
            assert_eq!(
                run_args(&["saved", "--settings", &f]),
                (
                    2,
                    String::new(),
                    format!("verilume saved: {shown}: {not}\n")
                ),
                "{name}"
            );
            if name == "app.log" {
                assert_eq!(
                    run_args(&["saved", "--json", "--settings", &f]),
                    (
                        2,
                        format!(
                            "{}\n",
                            serde_json::json!({"error": format!("{shown}: {not}")})
                        ),
                        String::new()
                    )
                );
                assert_eq!(
                    run_args(&["count", "--saved", "Errors", "--settings", &f, &f]),
                    (
                        2,
                        String::new(),
                        format!("verilume count: {shown}: {not}\n")
                    )
                );
            }
        }
        // A missing file, as other commands report one.
        let missing = d.path().join("missing.txt");
        let shown = display_path(&missing);
        let (code, out, err) = run_args(&["saved", "--settings", &missing.to_string_lossy()]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(
            err.starts_with(&format!("verilume saved: {shown}: ")) && !err.contains(not),
            "{err}"
        );
        // An exported file (after a byte order mark, with a hand edit in another encoding).
        let exported = file(
            &d,
            "my.settings",
            b"\xEF\xBB\xBF# Verilume settings\nfont=Caf\xE9\nsaved=Errors|i|0||error\n",
        );
        assert_eq!(
            run_args(&["saved", "--settings", &exported]),
            (0, "Errors\terror\n".into(), String::new())
        );
    }

    #[test]
    fn many_files_folders_and_compressed_inputs() {
        use std::io::Write as _;
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("old");
        std::fs::create_dir(&sub).unwrap();
        let a = file(&d, "a.log", b"ok\nERROR one\n");
        let _b = file(&d, "b.log", b"fine\n");
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(b"ERROR packed\nok\n").unwrap();
        std::fs::write(sub.join("c.log.gz"), gz.finish().unwrap()).unwrap();
        let star = d.path().join("*.log").to_string_lossy().into_owned();
        let (code, out, _) = run_args(&["count", "ERROR", &star]);
        assert_eq!(code, 0);
        assert!(
            out.contains("a.log: 1\n") && out.contains("b.log: 0\n") && out.ends_with("total: 1\n"),
            "{out}"
        );
        let dir = d.path().to_string_lossy().into_owned();
        let (code, out, _) = run_args(&["grep", "ERROR", "-r", &dir, "--names", "*.log;*.gz"]);
        assert_eq!(code, 0);
        assert!(
            out.contains("a.log:2:ERROR one\n") && out.contains("c.log.gz:1:ERROR packed\n"),
            "{out}"
        );
        // The same walk told to leave a folder alone does not enter it, which is the only way a
        // campaign's `--except vendor` keeps a tree out of a sweep rather than merely quiet about it.
        let (code, out, _) = run_args(&[
            "grep",
            "ERROR",
            "-r",
            &dir,
            "--names",
            "*.log;*.gz",
            "--except",
            "old",
        ]);
        assert_eq!(code, 0);
        assert!(
            out.contains("a.log:2:ERROR one\n") && !out.contains("c.log.gz"),
            "{out}"
        );
        // A rule that fits nothing is said on stderr: the answer otherwise looks like a folder the run
        // walked and chose to skip, rather than one whose name it was told a letter wrong.
        let (code, out, err) = run_args(&["grep", "ERROR", "-r", &dir, "--except", "vendr"]);
        assert_eq!(code, 0);
        assert!(out.contains("c.log.gz:1:ERROR packed\n"), "{out}");
        assert!(
            err.contains("--except 'vendr' took nothing away"),
            "no warning: {err}"
        );
        // A rule that did take something is quiet, because the note is for the mistake and not for the
        // work — a campaign that prints its own skips one per file is a campaign that stops reading.
        let (code, _, err) = run_args(&["grep", "ERROR", "-r", &dir, "--except", "old"]);
        assert_eq!(code, 0);
        assert!(err.is_empty(), "{err}");
        assert_eq!(run_args(&["grep", "nothing", &a]).0, 1);
        // One output per input.
        let outdir = d.path().join("out");
        std::fs::create_dir(&outdir).unwrap();
        let (code, _, _) = run_args(&[
            "filter",
            "ERROR",
            &star,
            "--out-dir",
            &outdir.to_string_lossy(),
        ]);
        assert_eq!(code, 0);
        assert_eq!(
            std::fs::read_to_string(outdir.join("a.filtered.log")).unwrap(),
            "ERROR one\n"
        );
        // A compressed input on its own.
        assert_eq!(
            run_args(&["filter", "packed", &sub.join("c.log.gz").to_string_lossy()]).1,
            "ERROR packed\n"
        );
        assert_eq!(
            run_args(&["count", "ERROR", &d.path().join("*.txt").to_string_lossy()]).0,
            2
        );
    }

    /// The walk that stops with names still in the folder says so on stderr. Over a tree of a
    /// hundred thousand files the answer otherwise reads as the whole of the folder, and a
    /// campaign that repairs what it was shown repairs a part of the data thinking it was all.
    #[test]
    fn a_short_file_listing_says_the_walk_stopped() {
        let d = tempfile::tempdir().unwrap();
        for n in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(d.path().join(n), "x\n").unwrap();
        }
        let dir = d.path().to_string_lossy().into_owned();
        // `Fail` carries the refusal's words only, so a test that wants them reads them out
        // with a message instead of unwrapping.
        let mut err = Vec::new();
        let got = expand_inputs(&[], Some(&dir), None, None, 2, &mut err)
            .unwrap_or_else(|Fail(e)| panic!("the walk refused: {e}"));
        assert_eq!(got.len(), 2);
        let said = String::from_utf8(err).unwrap();
        assert!(said.contains("only the first 2"), "no note: {said}");
        // A walk that carried every name is quiet: the note is for the cut, not for the work.
        let mut quiet = Vec::new();
        let all = expand_inputs(&[], Some(&dir), None, None, 3, &mut quiet)
            .unwrap_or_else(|Fail(e)| panic!("the walk refused: {e}"));
        assert_eq!(all.len(), 3);
        assert!(quiet.is_empty(), "a whole walk said something: {quiet:?}");
        // The same limit on the name-pattern side, which reaches the folder through `**`.
        let star = d.path().join("**.txt").to_string_lossy().into_owned();
        let mut perr = Vec::new();
        let hit = expand_inputs(&[star], None, None, None, 2, &mut perr)
            .unwrap_or_else(|Fail(e)| panic!("the walk refused: {e}"));
        assert_eq!(hit.len(), 2);
        assert!(
            String::from_utf8(perr)
                .unwrap()
                .contains("only the first 2"),
            "the pattern walk was quiet"
        );
    }

    #[test]
    fn head_tail_slice() {
        let d = tempfile::tempdir().unwrap();
        let log: String = (0..100)
            .map(|i| format!("2024-05-01 10:{:02}:{:02} line {i}\n", i / 60, i % 60))
            .collect();
        let f = file(&d, "t.log", log.as_bytes());
        let lines = |s: &str| s.lines().map(String::from).collect::<Vec<_>>();
        assert_eq!(
            lines(&run_args(&["head", "-n", "2", &f]).1),
            ["2024-05-01 10:00:00 line 0", "2024-05-01 10:00:01 line 1"]
        );
        assert_eq!(
            lines(&run_args(&["tail", "-n", "1", &f]).1),
            ["2024-05-01 10:01:39 line 99"]
        );
        assert_eq!(run_args(&["tail", &f]).1.lines().count(), 10);
        assert_eq!(
            lines(&run_args(&["slice", &f, "--lines", "3-4"]).1),
            ["2024-05-01 10:00:02 line 2", "2024-05-01 10:00:03 line 3"]
        );
        // Bytes widen to whole lines.
        assert_eq!(
            run_args(&["slice", &f, "--bytes", "5-40"])
                .1
                .lines()
                .count(),
            2
        );
        let (code, out, _) = run_args(&[
            "slice",
            &f,
            "--from",
            "2024-05-01 10:01:00",
            "--to",
            "10:01:02",
        ]);
        assert_eq!(
            (code, lines(&out)),
            (
                0,
                vec![
                    "2024-05-01 10:01:00 line 60".to_string(),
                    "2024-05-01 10:01:01 line 61".into(),
                    "2024-05-01 10:01:02 line 62".into()
                ]
            )
        );
        assert_eq!(
            run_args(&["slice", &f, "--from", "2024-05-02 00:00:00"]).0,
            1
        );
        let csv = file(&d, "t.csv", b"id,v\n1,a\n2,b\n3,c\n");
        assert_eq!(
            run_args(&["slice", &csv, "--lines", "3-3", "--with-header"]).1,
            "id,v\n2,b\n"
        );
        // The name before 0.15 still works.
        assert_eq!(
            run_args(&["slice", &csv, "--lines", "3-3", "--header"]).1,
            "id,v\n2,b\n"
        );
        assert_eq!(run_args(&["slice", &f]).0, 2);
    }

    #[test]
    fn words_counts_each_word_and_leads_with_the_most_frequent() {
        let d = tempfile::tempdir().unwrap();
        let f = file(&d, "w.txt", b"The cat, the dog\nthe CAT don't\n");
        assert_eq!(
            run_args(&["words", &f]).1,
            "3\tthe\n2\tcat\n1\tdog\n1\tdon't\n"
        );
        // -o takes the listing to a file the same way sort's does.
        let o = d.path().join("out.tsv");
        let o = o.to_string_lossy().into_owned();
        assert_eq!(run_args(&["words", &f, "-o", &o]).1, "");
        assert_eq!(
            std::fs::read_to_string(&o).unwrap(),
            "3\tthe\n2\tcat\n1\tdog\n1\tdon't\n"
        );
        // Numbers with their grouping commas, dashes inside a word, and no FILE at all.
        let n = file(&d, "n.txt", b"10,000 10,000 state-of-the-art x\n");
        assert_eq!(
            run_args(&["words", &n]).1,
            "2\t10,000\n1\tstate-of-the-art\n1\tx\n"
        );
        assert_eq!(run_args(&["words"]).0, 2);
    }

    #[test]
    fn sort_and_uniq() {
        let d = tempfile::tempdir().unwrap();
        let f = file(&d, "s.txt", b"pear\napple\n10\n9\napple\n");
        assert_eq!(run_args(&["sort", &f]).1, "10\n9\napple\napple\npear\n");
        assert_eq!(
            run_args(&["sort", "-n", "-r", &f]).1.lines().next(),
            Some("10")
        );
        assert_eq!(run_args(&["sort", "-u", &f]).1, "10\n9\napple\npear\n");
        // By the count of characters, the whole line settling equal counts, reversed or not.
        assert_eq!(
            run_args(&["sort", "--length", &f]).1,
            "9\n10\npear\napple\napple\n"
        );
        assert_eq!(
            run_args(&["sort", "--length", "-r", &f]).1,
            "apple\napple\npear\n10\n9\n"
        );
        assert_eq!(
            run_args(&["uniq", "-c", &f]).1,
            "2\tapple\n1\t10\n1\t9\n1\tpear\n"
        );
        // One column of each line, with the separator given and, for a listing, without one.
        let t = file(&d, "c.txt", b"bob,3,x\nann,10,y\ncid,1,z\n");
        assert_eq!(
            run_args(&["sort", "-k", "2", "-t", ",", &t]).1,
            "cid,1,z\nann,10,y\nbob,3,x\n"
        );
        assert_eq!(
            run_args(&["sort", "-k", "2", "-t", ",", "-n", &t]).1,
            "cid,1,z\nbob,3,x\nann,10,y\n"
        );
        let w = file(&d, "w.txt", b"   30  beta\n    9  alpha\n");
        assert_eq!(
            run_args(&["sort", "-k", "1", "-n", &w]).1,
            "    9  alpha\n   30  beta\n"
        );
        // With a column, -u reads the lines by that column's value: the second 3 goes, the line
        // without the column stands, and two spellings of one value are one value only under -i.
        let u = file(
            &d,
            "u.txt",
            b"bob,3,x\nann,3,y\ncid,1,z\nno_comma\nzz,1,w\n",
        );
        assert_eq!(
            run_args(&["sort", "-u", "-k", "2", "-t", ",", &u]).1,
            "cid,1,z\nann,3,y\nno_comma\n"
        );
        let v = file(&d, "v.txt", b"1,Ann,x\n2,ann,y\n");
        assert_eq!(
            run_args(&["sort", "-u", "-k", "2", "-t", ",", "-i", &v]).1,
            "1,Ann,x\n"
        );
        assert_eq!(
            run_args(&["sort", "-u", "-k", "2", "-t", ",", &v]).1,
            "1,Ann,x\n2,ann,y\n"
        );
        // --natural reads every run of digits for the number it is written with, which is the one
        // order under which a listing of versions and of `rel 2` beside `rel 10` comes out the
        // order the names are said in. Byte order puts 10 with the 1s.
        let n = file(
            &d,
            "n.txt",
            b"v1.10.0.txt\nv1.2.10.txt\nv1.2.9.txt\nrel 2\nrel 10\n",
        );
        assert_eq!(
            run_args(&["sort", &n]).1,
            "rel 10\nrel 2\nv1.10.0.txt\nv1.2.10.txt\nv1.2.9.txt\n"
        );
        assert_eq!(
            run_args(&["sort", "--natural", &n]).1,
            "rel 2\nrel 10\nv1.2.9.txt\nv1.2.10.txt\nv1.10.0.txt\n"
        );
        // The same reading reaches the named column, where it answers what -n answers for a field
        // that is nothing but a number, and settles the text around the numbers the way the whole
        // line does.
        assert_eq!(
            run_args(&["sort", "-k", "2", "-t", ",", "--natural", &t]).1,
            "cid,1,z\nbob,3,x\nann,10,y\n"
        );
        // A field counted from zero, a separator with nothing in it and a column asked for on its own
        // are refused rather than guessed at.
        for bad in [
            vec!["sort", "-k", "0", "-t", ",", &t],
            vec!["sort", "-k", "x", &t],
            vec!["sort", "-t", ",", &t],
            vec!["sort", "-k", "2", "-t", "", &t],
        ] {
            assert_eq!(run_args(&bad).0, 2, "{bad:?}");
        }
    }

    #[test]
    fn transform_and_format() {
        let d = tempfile::tempdir().unwrap();
        let t = file(&d, "t.log", b"Hello\tworld  \nSecond\n");
        assert_eq!(
            run_args(&["transform", "--op", "upper", &t]).1,
            "HELLO\tWORLD  \nSECOND\n"
        );
        assert_eq!(
            run_args(&["transform", "--op", "trim", &t]).1,
            "Hello\tworld\nSecond\n"
        );
        assert_eq!(
            run_args(&["transform", "--op", "tabs", &t]).1,
            "Hello   world  \nSecond\n"
        );
        // Numbers fills a series that rises from the first line's own.
        let n = file(&d, "n.txt", b"task 1: a\ntask 1: b\ntask 1: c\n");
        assert_eq!(
            run_args(&["transform", "--op", "numbers", &n]).1,
            "task 1: a\ntask 2: b\ntask 3: c\n"
        );
        // Noblanks drops the empty and whitespace-only lines a paste leaves behind.
        let l = file(&d, "l.txt", b"a\n\n  \nb\n");
        assert_eq!(run_args(&["transform", "--op", "noblanks", &l]).1, "a\nb\n");
        // Toggle swaps every letter's case, the fourth corner of the Convert family.
        assert_eq!(
            run_args(&["transform", "--op", "toggle", &t]).1,
            "hELLO\tWORLD  \nsECOND\n"
        );
        assert_eq!(run_args(&["transform", "--op", "sort", &t]).0, 2);
        // Merge turns every break into a single space: the paragraph a paste broke up, whole.
        // The spaces-only line keeps its own spaces between the breaks that became spaces.
        assert_eq!(run_args(&["transform", "--op", "merge", &l]).1, "a     b");
        let j = file(&d, "j.json", b"{\"a\": [1, {\"b\": null}]}\n");
        assert_eq!(
            run_args(&["format", &j, "--style", "minify"]).1,
            "{\"a\":[1,{\"b\":null}]}\n"
        );
        // The name before 0.15 still works.
        assert_eq!(
            run_args(&["format", &j, "--json", "minify"]).1,
            "{\"a\":[1,{\"b\":null}]}\n"
        );
        assert_eq!(run_args(&["format", &j, "--style", "tight"]).0, 2);
        assert_eq!(
            run_args(&["format", &j]).1,
            "{\n  \"a\": [\n    1,\n    {\n      \"b\": null\n    }\n  ]\n}\n"
        );
        let bad = file(&d, "bad.json", b"[1, 2");
        assert_eq!(run_args(&["format", &bad]).0, 2);
    }

    #[test]
    fn hash_prints_the_shasum_line() {
        let d = tempfile::tempdir().unwrap();
        let t = file(&d, "abc.txt", b"abc");
        // The FIPS 180-4 digest of `abc`, quoted from the standard rather than recomputed.
        let sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(run_args(&["hash", &t]).1, format!("{sha256}  {t}\n"));
        let (_, allout, _) = run_args(&["hash", "--algo", "all", &t]);
        let all: Vec<&str> = allout.lines().collect();
        assert_eq!(all.len(), 4, "{all:?}");
        assert!(
            all[0].starts_with("23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7"),
            "{:?}",
            all[0]
        );
        assert!(all[1].starts_with(sha256));
        assert!(all[2].starts_with("cb00753f45a35e8bb5a03d699ac65007272c32ab"));
        assert!(all[3].starts_with("ddaf35a193617abacc417349ae20413112e6fa4e"));
        assert!(all[3].ends_with(&format!("  {t}")));
        assert_eq!(run_args(&["hash", "--algo", "md5", &t]).0, 2);
        assert_eq!(run_args(&["hash"]).0, 2);
        assert_eq!(run_args(&["hash", "/no/such/file"]).0, 2);
    }

    #[test]
    fn print_cuts_the_file_into_pages_a_spooler_can_take() {
        let d = tempfile::tempdir().unwrap();
        let t = file(&d, "log.txt", b"1\n2\n3\n4\n5\n");
        // Four rows a page over five lines: two sheets, cut where a queue cuts its own.
        let (code, out, err) = run_args(&["print", "--rows", "4", "--cols", "10", &t]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "1\n2\n3\n4\n\x0c5\n");
        assert!(
            err.contains("2 pages, 2 of them printed to the console"),
            "{err}"
        );
        // The bands and the numbers are the caller's, and {pages} is answered by a pass of its own.
        let (code, out, err) = run_args(&[
            "print",
            "--rows",
            "4",
            "--cols",
            "20",
            "--numbers",
            "--header",
            "= {page} of {pages}",
            "--footer",
            "- {page} -",
            &t,
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            out,
            "= 1 of 2\n\n  1 1\n  2 2\n  3 3\n  4 4\n\n- 1 -\n\
             \x0c= 2 of 2\n\n  5 5\n\n- 2 -\n"
        );
        // One page of the file, or pages the file does not have: the second is what 1 means.
        assert_eq!(
            run_args(&["print", "--rows", "4", "--pages", "2", &t]).1,
            "5\n"
        );
        let (code, out, _) = run_args(&["print", "--rows", "4", "--pages", "9", &t]);
        assert_eq!((code, out.as_str()), (1, ""));
        // A cut-off line, and a wide character that takes the two places it is drawn in.
        let long = file(&d, "wide.txt", b"abcdefgh\n");
        let (code, out, _) = run_args(&["print", "--cols", "3", "--no-wrap", &long]);
        assert_eq!(code, 0);
        assert_eq!(out, "abc\n");
        let (_, out, _) = run_args(&["print", "--cols", "3", &long]);
        assert_eq!(out, "abc\ndef\ngh\n");
        let cjk = file(&d, "han.txt", "中文中文\n".as_bytes());
        let (_, out, _) = run_args(&["print", "--cols", "5", "--rows", "40", &cjk]);
        assert_eq!(out, "中文\n中文\n");
        // Refused before a sheet is cut.
        assert_eq!(run_args(&["print", "--paper", "FOOLSCAP", &t]).0, 2);
        assert_eq!(run_args(&["print", "--pages", "2-1", &t]).0, 2);
        assert_eq!(run_args(&["print", "--rows", "0", &t]).0, 2);
        assert_eq!(run_args(&["print"]).0, 2);
    }

    #[test]
    fn print_writes_its_own_file_and_a_sheet_for_the_browser() {
        let d = tempfile::tempdir().unwrap();
        let t = file(&d, "a.txt", b"x\ny\n");
        let o = d.path().join("job.ps");
        let os = o.to_string_lossy().into_owned();
        let (code, out, _) = run_args(&["print", "--rows", "1", "-o", &os, &t]);
        assert_eq!(code, 0);
        assert_eq!(out, "");
        assert_eq!(std::fs::read_to_string(&o).unwrap(), "x\n\x0cy\n");
        // The HTML says where its sheets end and escapes what would end the text early.
        let h = d.path().join("a.html");
        let hs = h.to_string_lossy().into_owned();
        let marks = file(&d, "b.txt", b"a<b>&c\n");
        let (code, _, _) = run_args(&["print", "--html", "-o", &hs, &marks]);
        assert_eq!(code, 0);
        let text = std::fs::read_to_string(&h).unwrap();
        assert!(
            text.contains("@page { size: A4 portrait; margin: 20mm; }"),
            "{text}"
        );
        assert!(text.contains("a&lt;b&gt;&amp;c"), "{text}");
        // The sheet the caller names, in the spelling a driver's list uses, turned the other way.
        let (code, _, _) = run_args(&[
            "print",
            "--html",
            "--paper",
            "us-letter",
            "--landscape",
            "-o",
            &hs,
            &marks,
        ]);
        assert_eq!(code, 0);
        let text = std::fs::read_to_string(&h).unwrap();
        assert!(text.contains("size: LETTER landscape"), "{text}");
    }

    #[test]
    fn print_sets_a_pdf_in_a_face_the_reader_can_read() {
        let Some(path) = crate::pdf::system_font() else {
            eprintln!("no TrueType font installed, so there is no sheet to set in one");
            return;
        };
        let d = tempfile::tempdir().unwrap();
        let t = file(&d, "han.txt", "中文行 1\nlog line\n".as_bytes());
        let o = d.path().join("job.pdf");
        let os = o.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&["print", "--pdf", "-o", &os, &t]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "", "the sheet is a file, not console text");
        let pdf = std::fs::read(&o).unwrap();
        assert!(
            pdf.starts_with(b"%PDF-1."),
            "{}",
            String::from_utf8_lossy(&pdf[..8])
        );
        assert!(pdf.windows(5).any(|w| w == b"%%EOF"), "no trailer");
        assert!(
            pdf.windows(10).any(|w| w == b"/FontFile2"),
            "no face inside"
        );
        assert!(
            pdf.windows(10).any(|w| w == b"/ToUnicode"),
            "no way to read it back"
        );
        assert!(
            pdf.windows(14).any(|w| w == b"/Identity-H /D"),
            "not a CID font"
        );
        // One shape only, and a file that is not a face is refused before a sheet is cut.
        assert_eq!(run_args(&["print", "--html", "--pdf", "-o", &os, &t]).0, 2);
        assert_eq!(
            run_args(&["print", "--pdf", "--font", "/etc/hostname", "-o", &os, &t]).0,
            2
        );
        assert_eq!(
            run_args(&["print", "--font", &path.to_string_lossy(), &t]).0,
            2
        );
        // The face the sheet was set in can be named, and a page of it still holds the file.
        let (code, _, _) = run_args(&[
            "print",
            "--pdf",
            "--font",
            &path.to_string_lossy(),
            "--rows",
            "1",
            "-o",
            &os,
            &t,
        ]);
        assert_eq!(code, 0, "one row a page over two lines");
        assert!(std::fs::metadata(&o).unwrap().len() > 1000);
    }

    #[test]
    fn json_diff() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.json", b"{\"x\": 1, \"y\": [1, 2]}");
        let b = file(&d, "b.json", b"{\n  \"y\": [1, 3],\n  \"x\": 1\n}");
        assert_eq!(
            run_args(&["jsondiff", &a, &b]),
            (1, "$.y[1]: 2 -> 3\n".into(), String::new())
        );
        let c = file(&d, "c.json", b"{\"y\":[1,2],\"x\":1}");
        assert_eq!(run_args(&["jsondiff", &a, &c]).0, 0);
    }

    #[test]
    fn validate_json() {
        let d = tempfile::tempdir().unwrap();
        let j = file(&d, "a.json", b"{\n  \"a\": [1, 2,]\n}\n");
        assert_eq!(
            run_args(&["validate", &j]),
            (
                1,
                "2: byte 15: a comma before a closing bracket (a trailing comma)\n".into(),
                String::new()
            )
        );
        let l = file(&d, "a.jsonl", b"{\"a\":1}\n{\"a\":}\n{\"b\":2}\n");
        assert_eq!(
            run_args(&["validate", &l]).1,
            "2: byte 13: a value is missing after the key\n"
        );
        let ok = file(&d, "ok.json", b"[1, {\"x\": null}]");
        assert_eq!(run_args(&["validate", &ok]).0, 0);
        // --as gives the kind; --lines and --json are the names before 0.15.
        let t = file(&d, "lines.txt", b"{\"a\":1}\n{\"a\":}\n");
        let jsonl_problem = "2: byte 13: a value is missing after the key\n";
        assert_eq!(
            run_args(&["validate", &t, "--as", "jsonl"]).1,
            jsonl_problem
        );
        assert_eq!(run_args(&["validate", &t, "--lines"]).1, jsonl_problem);
        assert_eq!(run_args(&["validate", &t, "--as", "json"]).0, 1);
        let braces = file(&d, "braces.csv", b"{a},b\n1,2\n");
        assert_eq!(run_args(&["validate", &braces]).0, 1);
        assert_eq!(run_args(&["validate", &braces, "--as", "csv"]).0, 0);
        assert_eq!(run_args(&["validate", &ok, "--as", "xml"]).0, 2);
    }

    #[test]
    fn jsonl_fix_repairs_dirt_and_lists_unrepaired_lines() {
        let d = tempfile::tempdir().unwrap();
        let original: &[u8] = b"{\"a\":1,}\n[1, 2,]\n{\"ok\":true}\n{\"a\":}\n{\"b\":\"x\ty\"}\n";
        let dirty = file(&d, "dirty.jsonl", original);
        let fixed: &[u8] = b"{\"a\":1}\n[1, 2]\n{\"ok\":true}\n{\"a\":}\n{\"b\":\"x\\ty\"}\n";
        let (code, out, err) = run_args(&["jsonl-fix", &dirty]);
        assert_eq!(code, 1);
        assert_eq!(out.as_bytes(), fixed);
        assert_eq!(
            err,
            concat!(
                "lines: 5 (already valid 1, repaired 3, unrepaired 1)\n",
                "fixed: trailing comma 2, control character 1\n",
                "unrepaired:\n",
                "  4: a value is missing after the key\n",
            )
        );
        assert_eq!(std::fs::read(&dirty).unwrap(), original);
        // -o writes the repaired copy; stdout keeps only the JSON Lines.
        let clean = d.path().join("clean.jsonl");
        let clean_s = clean.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&["jsonl-fix", &dirty, "-o", &clean_s]);
        assert_eq!((code, out.as_str()), (1, ""));
        assert_eq!(std::fs::read(&clean).unwrap(), fixed);
        assert!(err.starts_with("lines: 5"), "{err}");
        // A clean file passes bytes through, CRLF and all, and exits 0.
        let ok = file(&d, "ok.jsonl", b"{\"a\":1}\r\n[2]\r\n");
        let (code, out, err) = run_args(&["jsonl-fix", &ok]);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (
                0,
                "{\"a\":1}\r\n[2]\r\n",
                "lines: 2 (already valid 2, repaired 0, unrepaired 0)\n"
            )
        );
        // Rewriting the file in place is allowed and goes through a temporary copy.
        let (code, out, _) = run_args(&["jsonl-fix", &dirty, "-o", &dirty]);
        assert_eq!((code, out.as_str()), (1, ""));
        assert_eq!(std::fs::read(&dirty).unwrap(), fixed);
        // JSON Lines are UTF-8; another encoding is refused rather than half repaired.
        let latin = file(&d, "latin.jsonl", b"{\"s\":\"caf\xe9\"}\n");
        let (code, _, err) = run_args(&["jsonl-fix", &latin]);
        assert_eq!(code, 2);
        assert!(err.contains("needs a UTF-8 file"), "{err}");
    }

    #[test]
    fn jsonl_fix_in_place_guards_the_file_it_rewrites() {
        let d = tempfile::tempdir().unwrap();
        let original: &[u8] = b"{'a': 1,}\n{\"ok\": true}\n";
        let dirty = file(&d, "dirty.jsonl", original);
        let (code, out, err) = run_args(&["jsonl-fix", &dirty, "--in-place", "--bak"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "");
        assert!(err.starts_with("lines: 2"), "{err}");
        assert_eq!(
            std::fs::read(&dirty).unwrap(),
            b"{\"a\": 1}\n{\"ok\": true}\n"
        );
        assert_eq!(
            std::fs::read(format!("{dirty}.bak")).unwrap(),
            original,
            "--bak keeps the file as it was"
        );
        // A clean file is not rewritten, so no backup appears beside it.
        let ok = file(&d, "ok.jsonl", b"{\"a\":1}\n");
        let (code, _, err) = run_args(&["jsonl-fix", &ok, "--in-place", "--bak"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(std::fs::read(&ok).unwrap(), b"{\"a\":1}\n");
        assert!(!Path::new(&format!("{ok}.bak")).exists());
        // Repaired lines are written even when another line stays invalid, and the exit code says
        // the run was not whole.
        let partial = file(&d, "partial.jsonl", b"{'a':1,}\n{\"bad\": }\n");
        let (code, _, err) = run_args(&["jsonl-fix", &partial, "--in-place"]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(
            std::fs::read(&partial).unwrap(),
            b"{\"a\":1}\n{\"bad\": }\n"
        );
        // One output mode at a time, and nothing else takes --bak or --force.
        for args in [
            vec!["jsonl-fix", &dirty, "--in-place", "-o", &dirty],
            vec!["jsonl-fix", &dirty, "--bak"],
            vec!["jsonl-fix", &dirty, "--force"],
        ] {
            let (code, _, err) = run_args(&args);
            assert_eq!(code, 2, "{args:?}: {err}");
        }
        // A file the system marks read-only is left alone until --force asks otherwise.
        let ro = file(&d, "ro.jsonl", b"{'a': 1}\n");
        let mut p = std::fs::metadata(&ro).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&ro, p).unwrap();
        let (code, _, err) = run_args(&["jsonl-fix", &ro, "--in-place"]);
        assert_eq!(code, 2);
        assert!(err.contains("read-only"), "{err}");
        assert_eq!(std::fs::read(&ro).unwrap(), b"{'a': 1}\n");
        let (code, _, err) = run_args(&["jsonl-fix", &ro, "--in-place", "--force"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(std::fs::read(&ro).unwrap(), b"{\"a\": 1}\n");
    }

    #[test]
    fn jsonl_fix_batch_repairs_a_folder_and_reports_totals() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("corpus");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let a = file(&d, "corpus/a.jsonl", b"{'a': 1,}\n{\"ok\": true}\n");
        let b = file(&d, "corpus/sub/b.jsonl", b"{'b': True}\n");
        let clean = file(&d, "corpus/clean.jsonl", b"{\"c\":3}\n");
        let skip = file(&d, "corpus/sub/skip.jsonl", b"{'d': 4,}\n");
        let notes = file(&d, "corpus/notes.txt", b"not json\n");
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "jsonl-fix",
            "-r",
            &dir_s,
            "--names",
            "*.jsonl",
            "--except",
            "skip.jsonl",
            "--in-place",
            "--bak",
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "");
        assert_eq!(std::fs::read(&a).unwrap(), b"{\"a\": 1}\n{\"ok\": true}\n");
        assert_eq!(
            std::fs::read(format!("{a}.bak")).unwrap(),
            b"{'a': 1,}\n{\"ok\": true}\n"
        );
        assert_eq!(std::fs::read(&b).unwrap(), b"{\"b\": true}\n");
        assert_eq!(std::fs::read(format!("{b}.bak")).unwrap(), b"{'b': True}\n");
        assert_eq!(std::fs::read(&clean).unwrap(), b"{\"c\":3}\n");
        assert!(!Path::new(&format!("{clean}.bak")).exists());
        assert_eq!(std::fs::read(&skip).unwrap(), b"{'d': 4,}\n");
        assert_eq!(std::fs::read(&notes).unwrap(), b"not json\n");
        assert!(
            err.contains(&format!("{}:\n  lines: 2", display_path(Path::new(&a)))),
            "{err}"
        );
        assert!(
            err.contains(&format!("{}:\n  lines: 1", display_path(Path::new(&b)))),
            "{err}"
        );
        assert!(
            err.ends_with(concat!(
                "files: 3 (changed 2, unchanged 1, skipped 0, failed 0)\n",
                "lines: 4 (already valid 2, repaired 2, unrepaired 0)\n",
                "fixed: trailing comma 1, python literal 1, single-quoted string 2\n",
            )),
            "{err}"
        );
        // A folder that reaches one file is still a folder run: the totals say what it did.
        let one = d.path().join("one");
        std::fs::create_dir_all(&one).unwrap();
        let only = file(&d, "one/only.jsonl", b"{'x': 1}\n");
        let one_s = one.to_string_lossy().into_owned();
        let (code, _, err) = run_args(&["jsonl-fix", "-r", &one_s, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(std::fs::read(&only).unwrap(), b"{\"x\": 1}\n");
        assert!(
            err.ends_with(concat!(
                "files: 1 (changed 1, unchanged 0, skipped 0, failed 0)\n",
                "lines: 1 (already valid 0, repaired 1, unrepaired 0)\n",
                "fixed: single-quoted string 1\n",
            )),
            "{err}"
        );
    }

    #[test]
    fn jsonl_fix_batch_needs_one_clear_output_mode() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.jsonl", b"{'a': 1}\n");
        let b = file(&d, "b.jsonl", b"{'b': 1}\n");
        let dir_s = d.path().to_string_lossy().into_owned();
        let out_s = d.path().join("out.jsonl").to_string_lossy().into_owned();
        for args in [
            vec!["jsonl-fix", &a, &b],
            vec!["jsonl-fix", "-r", &dir_s, "--names", "*.jsonl"],
            vec!["jsonl-fix", "-r", &dir_s, "--in-place", "-o", &out_s],
            vec!["jsonl-fix", &a, &b, "--in-place", "-o", &out_s],
            vec!["jsonl-fix", &a, "--names", "*.jsonl"],
            vec!["jsonl-fix", &a, "--except", "b.jsonl"],
        ] {
            let (code, out, err) = run_args(&args);
            assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
        }
        assert_eq!(std::fs::read(&a).unwrap(), b"{'a': 1}\n");
        assert_eq!(std::fs::read(&b).unwrap(), b"{'b': 1}\n");
        assert!(!Path::new(&out_s).exists());
        // An empty folder has nothing to repair and says so rather than succeeding quietly.
        let empty = d.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let empty_s = empty.to_string_lossy().into_owned();
        let (code, _, err) = run_args(&[
            "jsonl-fix",
            "-r",
            &empty_s,
            "--names",
            "*.jsonl",
            "--in-place",
        ]);
        assert_eq!(code, 2);
        assert!(err.contains("holds no file"), "{err}");
    }

    #[test]
    fn jsonl_fix_batch_continues_past_failures_and_counts_them() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.jsonl", b"{'a': 1,}\n");
        let ro = file(&d, "ro.jsonl", b"{'r': 1,}\n");
        let mut p = std::fs::metadata(&ro).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&ro, p).unwrap();
        let latin = file(&d, "latin.jsonl", b"{\"s\":\"caf\xe9\"}\n");
        let z = file(&d, "z.jsonl", b"{'z': True}\n");
        let dir_s = d.path().to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "jsonl-fix",
            "-r",
            &dir_s,
            "--names",
            "*.jsonl",
            "--in-place",
        ]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert_eq!(std::fs::read(&a).unwrap(), b"{\"a\": 1}\n");
        assert_eq!(std::fs::read(&z).unwrap(), b"{\"z\": true}\n");
        assert_eq!(std::fs::read(&ro).unwrap(), b"{'r': 1,}\n");
        assert_eq!(std::fs::read(&latin).unwrap(), b"{\"s\":\"caf\xe9\"}\n");
        assert!(err.contains("read-only"), "{err}");
        assert!(err.contains("needs a UTF-8 file"), "{err}");
        assert!(
            err.ends_with(concat!(
                "files: 4 (changed 2, unchanged 0, skipped 0, failed 2)\n",
                "lines: 2 (already valid 0, repaired 2, unrepaired 0)\n",
                "fixed: trailing comma 1, python literal 1, single-quoted string 2\n",
            )),
            "{err}"
        );
        // --force goes past the read-only mark; a UTF-8 refusal stays a refusal.
        let (code, _, err) = run_args(&[
            "jsonl-fix",
            "-r",
            &dir_s,
            "--names",
            "*.jsonl",
            "--in-place",
            "--force",
        ]);
        assert_eq!(code, 2, "{err}");
        assert_eq!(std::fs::read(&ro).unwrap(), b"{\"r\": 1}\n");
        assert_eq!(std::fs::read(&latin).unwrap(), b"{\"s\":\"caf\xe9\"}\n");
        assert!(
            err.ends_with(concat!(
                "files: 4 (changed 1, unchanged 2, skipped 0, failed 1)\n",
                "lines: 3 (already valid 2, repaired 1, unrepaired 0)\n",
                "fixed: trailing comma 1, single-quoted string 1\n",
            )),
            "{err}"
        );
    }

    #[test]
    fn jsonl_fix_batch_reports_unrepaired_and_skips_work_files() {
        let d = tempfile::tempdir().unwrap();
        let partial = file(&d, "partial.jsonl", b"{'a':1,}\n{\"bad\": }\n");
        let fine = file(&d, "fine.jsonl", b"{\"ok\":1}\n");
        let temp = file(&d, "fine.jsonl.verilume.tmp", b"{'t': 1}\n");
        let bak = file(&d, "old.jsonl.bak", b"{'b': 1}\n");
        let (code, out, err) = run_args(&["jsonl-fix", &partial, &fine, &temp, &bak, "--in-place"]);
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        assert_eq!(
            std::fs::read(&partial).unwrap(),
            b"{\"a\":1}\n{\"bad\": }\n"
        );
        assert_eq!(std::fs::read(&fine).unwrap(), b"{\"ok\":1}\n");
        assert_eq!(std::fs::read(&temp).unwrap(), b"{'t': 1}\n");
        assert_eq!(std::fs::read(&bak).unwrap(), b"{'b': 1}\n");
        assert!(
            err.contains(concat!(
                "  lines: 2 (already valid 0, repaired 1, unrepaired 1)\n",
                "  fixed: trailing comma 1, single-quoted string 1\n",
                "  unrepaired:\n",
                "    2: a value is missing after the key\n",
            )),
            "{err}"
        );
        assert!(
            !err.contains(&format!("{}:", display_path(Path::new(&fine)))),
            "{err}"
        );
        assert!(
            !err.contains(&format!("{}:", display_path(Path::new(&temp)))),
            "{err}"
        );
        assert!(
            err.ends_with(concat!(
                "files: 4 (changed 1, unchanged 1, skipped 2, failed 0)\n",
                "lines: 3 (already valid 1, repaired 1, unrepaired 1)\n",
                "fixed: trailing comma 1, single-quoted string 1\n",
            )),
            "{err}"
        );
    }

    #[test]
    fn jsonl_fix_dry_run_reports_without_writing() {
        let d = tempfile::tempdir().unwrap();
        let original: &[u8] = b"{\"a\":1,}\n[1, 2,]\n{\"ok\":true}\n{\"a\":}\n{\"b\":\"x\ty\"}\n";
        let dirty = file(&d, "dirty.jsonl", original);
        let (code, out, err) = run_args(&["jsonl-fix", &dirty, "--dry-run"]);
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        assert_eq!(
            err,
            concat!(
                "lines: 5 (already valid 1, repaired 3, unrepaired 1)\n",
                "fixed: trailing comma 2, control character 1\n",
                "unrepaired:\n",
                "  4: a value is missing after the key\n",
            )
        );
        assert_eq!(std::fs::read(&dirty).unwrap(), original);
        assert!(!Path::new(&format!("{dirty}.bak")).exists());
        // A clean file has nothing to write and still says what it holds.
        let ok = file(&d, "ok.jsonl", b"{\"a\":1}\r\n");
        let (code, out, err) = run_args(&["jsonl-fix", &ok, "--dry-run"]);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (
                0,
                "",
                "lines: 1 (already valid 1, repaired 0, unrepaired 0)\n"
            )
        );
        assert_eq!(std::fs::read(&ok).unwrap(), b"{\"a\":1}\r\n");
        // A dry run writes nothing, so it cannot be told to write a copy or the file itself.
        let copy = d.path().join("copy.jsonl");
        let copy_s = copy.to_string_lossy().into_owned();
        for args in [
            vec!["jsonl-fix", &dirty, "--dry-run", "-o", &copy_s],
            vec!["jsonl-fix", &dirty, "--dry-run", "--in-place"],
            vec!["jsonl-fix", &dirty, "--dry-run", "--bak"],
            vec!["jsonl-fix", &dirty, "--dry-run", "--force"],
        ] {
            let (code, out, err) = run_args(&args);
            assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
        }
        assert!(!copy.exists());
        assert_eq!(std::fs::read(&dirty).unwrap(), original);
        // Another encoding is refused without writing too.
        let latin = file(&d, "latin.jsonl", b"{\"s\":\"caf\xe9\"}\n");
        let (code, out, err) = run_args(&["jsonl-fix", &latin, "--dry-run"]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("needs a UTF-8 file"), "{err}");
        assert_eq!(std::fs::read(&latin).unwrap(), b"{\"s\":\"caf\xe9\"}\n");
    }

    #[test]
    fn jsonl_fix_dry_run_previews_a_folder_without_writing() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("corpus");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let a = file(&d, "corpus/a.jsonl", b"{'a': 1,}\n{\"ok\": true}\n");
        let b = file(&d, "corpus/sub/b.jsonl", b"{'b': True}\n");
        let clean = file(&d, "corpus/clean.jsonl", b"{\"c\":3}\n");
        let skip = file(&d, "corpus/sub/skip.jsonl", b"{'d': 4,}\n");
        let temp = file(&d, "corpus/sub/w.jsonl.verilume.tmp", b"{'t': 1}\n");
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "jsonl-fix",
            "-r",
            &dir_s,
            "--names",
            "*.jsonl*",
            "--except",
            "skip.jsonl",
            "--dry-run",
        ]);
        assert_eq!((code, out.as_str()), (0, ""), "{err}");
        assert_eq!(std::fs::read(&a).unwrap(), b"{'a': 1,}\n{\"ok\": true}\n");
        assert_eq!(std::fs::read(&b).unwrap(), b"{'b': True}\n");
        assert_eq!(std::fs::read(&clean).unwrap(), b"{\"c\":3}\n");
        assert_eq!(std::fs::read(&skip).unwrap(), b"{'d': 4,}\n");
        assert_eq!(std::fs::read(&temp).unwrap(), b"{'t': 1}\n");
        for p in [&a, &b, &clean, &skip, &temp] {
            assert!(!Path::new(&format!("{p}.bak")).exists());
        }
        assert!(
            err.contains(&format!(
                "{}:\n  lines: 2 (already valid 1, repaired 1, unrepaired 0)\n  \
                 fixed: trailing comma 1, single-quoted string 1\n",
                display_path(Path::new(&a))
            )),
            "{err}"
        );
        assert!(
            err.contains(&format!(
                "{}:\n  lines: 1 (already valid 0, repaired 1, unrepaired 0)\n  \
                 fixed: python literal 1, single-quoted string 1\n",
                display_path(Path::new(&b))
            )),
            "{err}"
        );
        assert!(
            err.ends_with(concat!(
                "files: 4 (changed 2, unchanged 1, skipped 1, failed 0)\n",
                "lines: 4 (already valid 2, repaired 2, unrepaired 0)\n",
                "fixed: trailing comma 1, python literal 1, single-quoted string 2\n",
            )),
            "{err}"
        );
    }

    #[test]
    fn jsonl_fix_dry_run_counts_a_folder_failure_and_keeps_going() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("corpus");
        std::fs::create_dir_all(&dir).unwrap();
        let a = file(&d, "corpus/a.jsonl", b"{'a': 1}\n");
        let latin = file(&d, "corpus/latin.jsonl", b"{\"s\":\"caf\xe9\"}\n");
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) =
            run_args(&["jsonl-fix", "-r", &dir_s, "--names", "*.jsonl", "--dry-run"]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("needs a UTF-8 file"), "{err}");
        assert!(
            err.ends_with(concat!(
                "files: 2 (changed 1, unchanged 0, skipped 0, failed 1)\n",
                "lines: 1 (already valid 0, repaired 1, unrepaired 0)\n",
                "fixed: single-quoted string 1\n",
            )),
            "{err}"
        );
        assert_eq!(std::fs::read(&a).unwrap(), b"{'a': 1}\n");
        assert_eq!(std::fs::read(&latin).unwrap(), b"{\"s\":\"caf\xe9\"}\n");
    }

    #[test]
    fn validate_chat_records() {
        let d = tempfile::tempdir().unwrap();
        let good = concat!(
            "{\"messages\":[{\"role\":\"user\",\"content\":\"hi\"},",
            "{\"role\":\"assistant\",\"content\":\"hello\"}]}\n",
            "{\"prompt\":\"q\",\"completion\":\"a\"}\n",
        );
        let path = file(&d, "good.jsonl", good.as_bytes());
        let (code, out, err) = run_args(&["validate", &path, "--chat"]);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
        let bad = concat!(
            "{\"messages\":[{\"role\":\"user\",\"content\":\"hi\"}]}\n",
            "{\"messages\":[{\"role\":\"wizard\",\"content\":\"x\"}]}\n",
        );
        let path = file(&d, "bad.jsonl", bad.as_bytes());
        let (code, out, _) = run_args(&["validate", &path, "--chat"]);
        assert_eq!(code, 1);
        assert!(
            out.contains("1: messages has no assistant message"),
            "{out}"
        );
        assert!(
            out.contains("2: messages[0].role has unknown role"),
            "{out}"
        );
        let array = file(
            &d,
            "array.json",
            b"[{\"prompt\":\"q\",\"completion\":\"a\"}]",
        );
        assert_eq!(run_args(&["validate", &array, "--chat"]).0, 2);
    }

    #[test]
    fn eval_check_names_near_duplicates_and_leakage() {
        let d = tempfile::tempdir().unwrap();
        let eval_text = concat!(
            "{\"question\":\"What is the capital of France?\",\"answer\":\"Paris\"}\n",
            "{\"question\":\"What is the capital of France?\",\"answer\":\"Lyon\"}\n",
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Banana\"}\n",
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Mango\"}\n",
        );
        let eval = file(&d, "eval.jsonl", eval_text.as_bytes());
        let train_text = concat!(
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Banana\"}\n",
            "{\"question\":\"How many legs does a spider have?\",\"answer\":\"Eight\"}\n",
        );
        let train = file(&d, "train.jsonl", train_text.as_bytes());

        let (code, out, err) = run_args(&["eval-check", &eval]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(
            out,
            format!(
                concat!(
                    "eval: {eval}\n",
                    "records: 4 (used 4, without text 0, not JSON 0)\n",
                    "threshold: 0.8\n2 matches\n",
                    "  line 2 ~ line 1: similarity 1.00\n",
                    "  line 4 ~ line 3: similarity 1.00\n"
                ),
                eval = eval
            )
        );
        assert_eq!(err, "");

        let (code, out, _) = run_args(&["eval-check", &eval, "--top", "1"]);
        assert_eq!(code, 1);
        assert_eq!(
            out,
            format!(
                concat!(
                    "eval: {eval}\n",
                    "records: 4 (used 4, without text 0, not JSON 0)\n",
                    "threshold: 0.8\n2 matches\n",
                    "  line 2 ~ line 1: similarity 1.00\n",
                    "  (+1 more; raise --top to list them)\n"
                ),
                eval = eval
            )
        );

        let (code, out, _) = run_args(&["eval-check", &eval, "--field", "question"]);
        assert_eq!(code, 1);
        assert!(out.contains("field: question\nrecords: 4"), "{out}");
        let (code, out, _) = run_args(&["eval-check", &eval, "--field", "answer"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.ends_with("\nthreshold: 0.8\n0 matches\n"), "{out}");

        let (code, out, err) = run_args(&["eval-check", &eval, "--against", &train]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(
            out,
            format!(
                concat!(
                    "eval: {eval}\nagainst: {train}\n",
                    "against records: 2 (used 2, without text 0, not JSON 0)\n",
                    "records: 4 (used 4, without text 0, not JSON 0)\n",
                    "threshold: 0.8\n2 matches\n",
                    "  eval line 3 ~ train line 1: similarity 1.00\n",
                    "  eval line 4 ~ train line 1: similarity 1.00\n"
                ),
                eval = eval,
                train = train
            )
        );

        let (code, out, _) = run_args(&["eval-check", &eval, "--against", &train, "--json"]);
        assert_eq!(code, 1);
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 3, "{out}");
        let third_at = eval_text.find("{\"question\":\"Name").unwrap() as u64;
        assert_eq!(
            recs[0],
            serde_json::json!({
                "status": "leak",
                "eval": eval,
                "eval_line": 3,
                "eval_at": third_at,
                "against": train,
                "match_line": 1,
                "match_at": 0,
                "similarity": 1.0,
            })
        );
        assert_eq!(recs[1]["status"], "leak");
        assert_eq!(recs[1]["eval_line"], 4);
        assert_eq!(
            recs[2],
            serde_json::json!({
                "status": "total",
                "eval": eval,
                "against": train,
                "field": null,
                "threshold": 0.8,
                "records": {
                    "eval": {"records": 4, "used": 4, "missing": 0, "bad": 0},
                    "against": {"records": 2, "used": 2, "missing": 0, "bad": 0},
                },
                "matches": 2,
                "capped": false,
            })
        );
        let (code, out, _) = run_args(&["eval-check", &eval, "--json", "--top", "1"]);
        assert_eq!(code, 1);
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 2, "{out}");
        assert_eq!(recs[0]["status"], "duplicate");
        assert_eq!(recs[0]["against"], serde_json::Value::Null);
        assert_eq!(recs[1]["matches"], 2);

        let (code, _, err) = run_args(&["eval-check", &eval, "--field", "missing"]);
        assert_eq!(code, 2);
        assert!(err.contains("no record held text to compare"), "{err}");
        let empty = file(&d, "empty.jsonl", b"");
        let (code, _, err) = run_args(&["eval-check", &empty]);
        assert_eq!(code, 2);
        assert!(err.contains("no JSON Lines records"), "{err}");
        let (code, _, err) = run_args(&["eval-check", &eval, "--against", &empty]);
        assert_eq!(code, 2);
        assert!(err.contains(&empty), "{err}");
        assert_eq!(run_args(&["eval-check"]).0, 2);
        assert_eq!(run_args(&["eval-check", &eval, "--field", ""]).0, 2);
        assert_eq!(run_args(&["eval-check", &eval, "--threshold", "1.5"]).0, 2);
        assert_eq!(run_args(&["eval-check", &eval, "--threshold", "nan"]).0, 2);
        assert_eq!(run_args(&["eval-check", &eval, "--top", "x"]).0, 2);
        let log = file(&d, "app.log", b"2024-05-01 10:00:00 INFO start\n");
        assert_eq!(run_args(&["eval-check", &log]).0, 2);
    }

    #[test]
    fn eval_check_batch_checks_a_folder_and_reports_totals() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("evals");
        std::fs::create_dir_all(&dir).unwrap();
        let dup_text = concat!(
            "{\"question\":\"What is the capital of France?\",\"answer\":\"Paris\"}\n",
            "{\"question\":\"What is the capital of France?\",\"answer\":\"Lyon\"}\n",
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Banana\"}\n",
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Mango\"}\n",
        );
        let dup = file(&d, "evals/dup.jsonl", dup_text.as_bytes());
        let clean = file(
            &d,
            "evals/clean.jsonl",
            concat!(
                "{\"question\":\"How many legs does a spider have?\",",
                "\"answer\":\"Eight\"}\n",
                "{\"question\":\"Which gas do plants take in?\",",
                "\"answer\":\"Carbon dioxide\"}\n",
            )
            .as_bytes(),
        );
        let bad = file(&d, "evals/bad.jsonl", b"");
        let skip = file(&d, "evals/skip.jsonl", dup_text.as_bytes());
        let temp = file(
            &d,
            "evals/dup.jsonl.verilume.tmp",
            b"{\"question\":\"A?\"}\n{\"question\":\"A?\"}\n",
        );
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "eval-check",
            "-r",
            &dir_s,
            "--names",
            "*",
            "--except",
            "skip.jsonl",
        ]);
        assert_eq!(code, 2, "{err}");
        let dup_s = display_path(Path::new(&dup));
        let clean_s = display_path(Path::new(&clean));
        assert!(
            out.contains(&format!(
                concat!(
                    "eval: {}\n",
                    "records: 4 (used 4, without text 0, not JSON 0)\n",
                    "threshold: 0.8\n2 matches\n"
                ),
                dup_s
            )),
            "{out}"
        );
        assert!(
            out.contains(&format!(
                concat!(
                    "eval: {}\n",
                    "records: 2 (used 2, without text 0, not JSON 0)\n",
                    "threshold: 0.8\n0 matches\n"
                ),
                clean_s
            )),
            "{out}"
        );
        assert!(!out.contains(&display_path(Path::new(&skip))), "{out}");
        assert!(!out.contains(&display_path(Path::new(&temp))), "{out}");
        assert!(!out.contains(&display_path(Path::new(&bad))), "{out}");
        assert!(
            err.contains(&display_path(Path::new(&bad))) && err.contains("no JSON Lines records"),
            "{err}"
        );
        assert!(
            err.ends_with("files: 4 (clean 1, findings 1, skipped 1, failed 1)\nfindings: 2\n"),
            "{err}"
        );
        let (code, out, err) = run_args(&[
            "eval-check",
            "-r",
            &dir_s,
            "--names",
            "*",
            "--except",
            "skip.jsonl",
            "--json",
        ]);
        assert_eq!(code, 2, "{err}");
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 4, "{out}");
        let totals = recs.iter().filter(|r| r["status"] == "total").count();
        assert_eq!(totals, 2, "{out}");
        assert!(recs
            .iter()
            .any(|r| { r["status"] == "duplicate" && r["eval"] == serde_json::json!(dup_s) }));
        assert!(recs.iter().all(|r| {
            r["eval"] == serde_json::json!(dup_s) || r["eval"] == serde_json::json!(clean_s)
        }));
        assert!(
            err.ends_with("files: 4 (clean 1, findings 1, skipped 1, failed 1)\nfindings: 2\n"),
            "{err}"
        );
        assert_eq!(std::fs::read(&skip).unwrap(), dup_text.as_bytes());
        assert_eq!(
            std::fs::read(&temp).unwrap(),
            b"{\"question\":\"A?\"}\n{\"question\":\"A?\"}\n"
        );
    }

    #[test]
    fn eval_check_batch_guards_folder_options() {
        let d = tempfile::tempdir().unwrap();
        let good = file(
            &d,
            "good.jsonl",
            b"{\"question\":\"How many legs does a spider have?\",\"answer\":\"Eight\"}\n",
        );
        let dir = d.path().join("evals");
        std::fs::create_dir_all(&dir).unwrap();
        let clean = file(
            &d,
            "evals/clean.jsonl",
            b"{\"question\":\"How many legs does a spider have?\",\"answer\":\"Eight\"}\n",
        );
        let train = file(
            &d,
            "train.jsonl",
            b"{\"question\":\"How many legs does a spider have?\",\"answer\":\"Eight\"}\n",
        );
        let dir_s = dir.to_string_lossy().into_owned();
        for args in [
            vec!["eval-check", &good, "--names", "*.jsonl"],
            vec!["eval-check", &good, "--except", "x.jsonl"],
        ] {
            let (code, out, err) = run_args(&args);
            assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
        }
        let (code, out, err) = run_args(&["eval-check", "-r", &dir_s, "--names", "clean.jsonl"]);
        assert_eq!(code, 0, "{err}");
        let clean_s = display_path(Path::new(&clean));
        assert!(
            out.starts_with(&format!("eval: {clean_s}\n")) && out.contains("0 matches\n"),
            "{out}"
        );
        assert_eq!(
            err,
            "files: 1 (clean 1, findings 0, skipped 0, failed 0)\nfindings: 0\n"
        );
        let empty = d.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let empty_s = empty.to_string_lossy().into_owned();
        let (code, _, err) = run_args(&["eval-check", "-r", &empty_s, "--names", "*.jsonl"]);
        assert_eq!(code, 2);
        assert!(err.contains("holds no file"), "{err}");
        let kept = d.path().join("kept.jsonl");
        let kept_s = kept.to_string_lossy().into_owned();
        for args in [
            vec!["eval-check", "-r", &dir_s, "--keep", &kept_s],
            vec![
                "eval-check",
                "-r",
                &dir_s,
                "--against",
                &train,
                "--keep-train",
                &kept_s,
            ],
            vec!["eval-check", "-r", &dir_s, "-o", &kept_s],
        ] {
            let (code, out, err) = run_args(&args);
            assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
            assert!(err.contains("one EVAL"), "{args:?}: {err}");
            assert!(!kept.exists(), "{args:?}");
        }
    }

    #[test]
    fn eval_check_keep_writes_a_cleaned_copy_without_touching_the_input() {
        let d = tempfile::tempdir().unwrap();
        let eval_text = concat!(
            "{\"question\":\"What is the capital of France?\",\"answer\":\"Paris\"}\n",
            "{\"question\":\"What is the capital of France?\",\"answer\":\"Lyon\"}\n",
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Banana\"}\n",
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Mango\"}\n",
        );
        let eval = file(&d, "eval.jsonl", eval_text.as_bytes());
        let train_text = concat!(
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Banana\"}\n",
            "{\"question\":\"How many legs does a spider have?\",\"answer\":\"Eight\"}\n",
        );
        let train = file(&d, "train.jsonl", train_text.as_bytes());
        let kept = d.path().join("kept.jsonl");
        let kept_s = kept.to_str().unwrap();

        let (code, out, err) = run_args(&["eval-check", &eval, "--keep", kept_s]);
        assert_eq!(code, 1, "{err}");
        assert!(out.ends_with(&format!(
            "clean: {kept_s} (2 lines kept, 2 records dropped)\n"
        )));
        assert_eq!(
            std::fs::read_to_string(&kept).unwrap(),
            concat!(
                "{\"question\":\"What is the capital of France?\",\"answer\":\"Paris\"}\n",
                "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Banana\"}\n",
            )
        );
        assert_eq!(std::fs::read_to_string(&eval).unwrap(), eval_text);

        let leaked = d.path().join("leaked.jsonl");
        let leaked_s = leaked.to_str().unwrap();
        let (code, out, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep",
            leaked_s,
            "--json",
        ]);
        assert_eq!(code, 1, "{err}");
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 3, "{out}");
        assert_eq!(
            recs[2]["clean"],
            serde_json::json!({"out": leaked_s, "kept": 2, "dropped": 2})
        );
        assert_eq!(
            std::fs::read_to_string(&leaked).unwrap(),
            concat!(
                "{\"question\":\"What is the capital of France?\",\"answer\":\"Paris\"}\n",
                "{\"question\":\"What is the capital of France?\",\"answer\":\"Lyon\"}\n",
            )
        );
        assert_eq!(std::fs::read_to_string(&train).unwrap(), train_text);

        let report = d.path().join("report.txt");
        let nested = d.path().join("nested.jsonl");
        let nested_s = nested.to_str().unwrap();
        let (code, out, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep",
            nested_s,
            "-o",
            report.to_str().unwrap(),
        ]);
        assert_eq!(code, 1, "{err}");
        assert!(out.is_empty(), "{out}");
        let text = std::fs::read_to_string(&report).unwrap();
        assert!(
            text.ends_with(&format!(
                "clean: {nested_s} (2 lines kept, 2 records dropped)\n"
            )),
            "{text}"
        );
        assert_eq!(
            std::fs::read_to_string(&nested).unwrap(),
            concat!(
                "{\"question\":\"What is the capital of France?\",\"answer\":\"Paris\"}\n",
                "{\"question\":\"What is the capital of France?\",\"answer\":\"Lyon\"}\n",
            )
        );
        assert_eq!(std::fs::read_to_string(&eval).unwrap(), eval_text);

        let same = d.path().join("same.jsonl");
        let same_s = same.to_str().unwrap();
        let (code, out, err) =
            run_args(&["eval-check", &eval, "--field", "answer", "--keep", same_s]);
        assert_eq!(code, 0, "{err}");
        assert!(out.ends_with(&format!(
            "clean: {same_s} (4 lines kept, 0 records dropped)\n"
        )));
        assert_eq!(std::fs::read_to_string(&same).unwrap(), eval_text);

        let (code, _, err) = run_args(&["eval-check", &eval, "--keep", &eval]);
        assert_eq!(code, 2);
        assert!(
            err.contains(&format!("--keep would write over {eval}")),
            "{err}"
        );
        let (code, _, err) =
            run_args(&["eval-check", &eval, "--against", &train, "--keep", &train]);
        assert_eq!(code, 2);
        assert!(
            err.contains(&format!("--keep would write over {train}")),
            "{err}"
        );
        let (code, _, err) = run_args(&["eval-check", &eval, "--keep", same_s, "-o", same_s]);
        assert_eq!(code, 2);
        assert!(err.contains("--keep would write over"), "{err}");
        let other = d.path().join("other.jsonl");
        let (code, _, err) = run_args(&[
            "eval-check",
            &eval,
            "--keep",
            other.to_str().unwrap(),
            "-o",
            &eval,
        ]);
        assert_eq!(code, 2);
        assert!(err.contains("--output would write over"), "{err}");
        assert!(!other.exists());
        assert_eq!(run_args(&["eval-check", &eval, "--keep", ""]).0, 2);
        assert_eq!(std::fs::read_to_string(&eval).unwrap(), eval_text);

        let bom_eval = d.path().join("bom.jsonl");
        let bom_text: &[u8] = b"\xEF\xBB\xBF{\"question\":\"What is the capital of France?\"}\r\n\
            {\"question\":\"What is the capital of France?\"}\r\n";
        std::fs::write(&bom_eval, bom_text).unwrap();
        let bom_keep = d.path().join("bom-kept.jsonl");
        let (code, out, err) = run_args(&[
            "eval-check",
            bom_eval.to_str().unwrap(),
            "--keep",
            bom_keep.to_str().unwrap(),
        ]);
        assert_eq!(code, 1, "{err}");
        assert!(out.contains("1 record dropped"), "{out}");
        assert_eq!(
            std::fs::read(&bom_keep).unwrap(),
            b"\xEF\xBB\xBF{\"question\":\"What is the capital of France?\"}\r\n"
        );

        let empty = file(&d, "empty.jsonl", b"");
        let none = d.path().join("none.jsonl");
        let (code, _, err) = run_args(&["eval-check", &empty, "--keep", none.to_str().unwrap()]);
        assert_eq!(code, 2);
        assert!(err.contains("no JSON Lines records"), "{err}");
        assert!(!none.exists());
    }

    #[test]
    fn eval_check_keep_train_cleans_the_training_copy_without_touching_the_inputs() {
        let d = tempfile::tempdir().unwrap();
        let eval_text = concat!(
            "{\"question\":\"What is the capital of France?\",\"answer\":\"Paris\"}\n",
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Banana\"}\n",
        );
        let train_text = concat!(
            "{\"question\":\"What is the capital of France?\",\"answer\":\"Lyon\"}\n",
            "{\"question\":\"How many legs does a spider have?\",\"answer\":\"Eight\"}\n",
            "{\"question\":\"Name a yellow tropical fruit.\",\"answer\":\"Mango\"}\n",
            "{\"question\":\"What is the tallest mountain?\",\"answer\":\"Everest\"}\n",
        );
        let clean_text = concat!(
            "{\"question\":\"How many legs does a spider have?\",\"answer\":\"Eight\"}\n",
            "{\"question\":\"What is the tallest mountain?\",\"answer\":\"Everest\"}\n",
        );
        let eval = file(&d, "eval.jsonl", eval_text.as_bytes());
        let train = file(&d, "train.jsonl", train_text.as_bytes());
        let clean = d.path().join("clean-train.jsonl");
        let clean_s = clean.to_str().unwrap();

        let (code, out, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep-train",
            clean_s,
        ]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(err, "");
        assert_eq!(
            out,
            format!(
                concat!(
                    "eval: {eval}\n",
                    "against: {train}\n",
                    "against records: 4 (used 4, without text 0, not JSON 0)\n",
                    "records: 2 (used 2, without text 0, not JSON 0)\n",
                    "threshold: 0.8\n2 matches\n",
                    "  eval line 1 ~ train line 1: similarity 1.00\n",
                    "  eval line 2 ~ train line 3: similarity 1.00\n",
                    "clean train: {clean} (2 lines kept, 2 records dropped)\n"
                ),
                eval = eval,
                train = train,
                clean = clean_s
            )
        );
        assert_eq!(std::fs::read_to_string(&clean).unwrap(), clean_text);
        assert_eq!(std::fs::read_to_string(&eval).unwrap(), eval_text);
        assert_eq!(std::fs::read_to_string(&train).unwrap(), train_text);

        let json_out = d.path().join("clean-train-json.jsonl");
        let json_s = json_out.to_str().unwrap();
        let (code, out, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep-train",
            json_s,
            "--json",
        ]);
        assert_eq!(code, 1, "{err}");
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 3, "{out}");
        assert_eq!(
            (
                recs[0]["status"].as_str(),
                recs[0]["eval_line"].as_u64(),
                recs[0]["match_line"].as_u64(),
                recs[0]["eval_at"].as_u64(),
                recs[0]["match_at"].as_u64(),
            ),
            (Some("leak"), Some(1), Some(1), Some(0), Some(0))
        );
        assert_eq!(
            (
                recs[1]["eval_line"].as_u64(),
                recs[1]["match_line"].as_u64()
            ),
            (Some(2), Some(3))
        );
        assert_eq!(recs[2]["records"]["eval"]["records"], 2);
        assert_eq!(recs[2]["records"]["against"]["records"], 4);
        assert_eq!(
            recs[2]["clean_train"],
            serde_json::json!({"out": json_s, "kept": 2, "dropped": 2})
        );
        assert!(recs[2].get("clean").is_none(), "{}", recs[2]);
        assert_eq!(std::fs::read_to_string(&json_out).unwrap(), clean_text);

        let report = d.path().join("report.txt");
        let nested = d.path().join("nested-train.jsonl");
        let nested_s = nested.to_str().unwrap();
        let (code, out, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep-train",
            nested_s,
            "-o",
            report.to_str().unwrap(),
        ]);
        assert_eq!(code, 1, "{err}");
        assert!(out.is_empty(), "{out}");
        let text = std::fs::read_to_string(&report).unwrap();
        assert!(
            text.ends_with(&format!(
                "clean train: {nested_s} (2 lines kept, 2 records dropped)\n"
            )),
            "{text}"
        );
        assert_eq!(std::fs::read_to_string(&nested).unwrap(), clean_text);

        let all = d.path().join("all-train.jsonl");
        let all_s = all.to_str().unwrap();
        let (code, out, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--field",
            "answer",
            "--keep-train",
            all_s,
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(out.ends_with(&format!(
            "clean train: {all_s} (4 lines kept, 0 records dropped)\n"
        )));
        assert_eq!(std::fs::read_to_string(&all).unwrap(), train_text);

        let bom_train = d.path().join("bom-train.jsonl");
        let bom_text: &[u8] = b"\xEF\xBB\xBF\
            {\"question\":\"What is the capital of France?\",\"answer\":\"Lyon\"}\r\n\
            {\"question\":\"What is the tallest mountain?\",\"answer\":\"Everest\"}\r\n";
        std::fs::write(&bom_train, bom_text).unwrap();
        let bom_clean = d.path().join("bom-clean-train.jsonl");
        let (code, out, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            bom_train.to_str().unwrap(),
            "--keep-train",
            bom_clean.to_str().unwrap(),
        ]);
        assert_eq!(code, 1, "{err}");
        assert!(
            out.ends_with(&format!(
                "clean train: {} (1 line kept, 1 record dropped)\n",
                bom_clean.to_str().unwrap()
            )),
            "{out}"
        );
        assert_eq!(
            std::fs::read(&bom_clean).unwrap(),
            b"\xEF\xBB\xBF\
              {\"question\":\"What is the tallest mountain?\",\"answer\":\"Everest\"}\r\n"
        );

        let both = d.path().join("both.jsonl");
        let both_s = both.to_str().unwrap();
        let (code, _, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep",
            both_s,
            "--keep-train",
            both_s,
        ]);
        assert_eq!(code, 2);
        assert!(
            err.contains("--keep and --keep-train cannot be used together"),
            "{err}"
        );
        assert!(!both.exists());

        let alone = d.path().join("alone.jsonl");
        let alone_s = alone.to_str().unwrap();
        let (code, _, err) = run_args(&["eval-check", &eval, "--keep-train", alone_s]);
        assert_eq!(code, 2);
        assert!(err.contains("--keep-train needs --against TRAIN"), "{err}");
        assert!(!alone.exists());

        let (code, _, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep-train",
            &eval,
        ]);
        assert_eq!(code, 2);
        assert!(
            err.contains(&format!("--keep-train would write over {eval}")),
            "{err}"
        );
        let (code, _, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep-train",
            &train,
        ]);
        assert_eq!(code, 2);
        assert!(
            err.contains(&format!("--keep-train would write over {train}")),
            "{err}"
        );
        let sentinel = d.path().join("sentinel.jsonl");
        let sentinel_s = sentinel.to_str().unwrap();
        let (code, _, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep-train",
            sentinel_s,
            "-o",
            sentinel_s,
        ]);
        assert_eq!(code, 2);
        assert!(err.contains("--keep-train would write over"), "{err}");
        let other = d.path().join("other-train.jsonl");
        let (code, _, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &train,
            "--keep-train",
            other.to_str().unwrap(),
            "-o",
            &eval,
        ]);
        assert_eq!(code, 2);
        assert!(err.contains("--output would write over"), "{err}");
        assert!(!sentinel.exists());
        assert!(!other.exists());
        assert_eq!(
            run_args(&["eval-check", &eval, "--against", &train, "--keep-train", ""]).0,
            2
        );

        let empty = file(&d, "empty.jsonl", b"");
        let unwanted = d.path().join("unwanted.jsonl");
        let (code, _, err) = run_args(&[
            "eval-check",
            &eval,
            "--against",
            &empty,
            "--keep-train",
            unwanted.to_str().unwrap(),
        ]);
        assert_eq!(code, 2);
        assert!(err.contains("no JSON Lines records"), "{err}");
        assert!(err.contains(&empty), "{err}");
        assert!(!unwanted.exists());
        assert_eq!(std::fs::read_to_string(&eval).unwrap(), eval_text);
        assert_eq!(std::fs::read_to_string(&train).unwrap(), train_text);
    }

    /// The list has a limit, and a file that reached it has more to fix than the report can hold:
    /// the count of printed problems is not the count of problems, and only the run knows which.
    #[test]
    fn validate_says_when_its_list_stops_early() {
        let d = tempfile::tempdir().unwrap();
        let bad = "{oops}\n".repeat(crate::json_check::PROBLEMS_MAX + 1);
        let path = file(&d, "many.jsonl", bad.as_bytes());
        let (code, out, err) = run_args(&["validate", &path, "--as", "jsonl"]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(
            out.lines().count(),
            crate::json_check::PROBLEMS_MAX,
            "{err}"
        );
        assert!(
            err.contains("the list stops at 10000 problems"),
            "the run says its own limit: {err}"
        );
    }

    #[test]
    fn validate_a_table() {
        let d = tempfile::tempdir().unwrap();
        let t = file(&d, "t.csv", b"id,qty\n1,2\n2\n3,x\n");
        assert_eq!(
            run_args(&["validate", "--numeric", "2", &t]),
            (
                1,
                "3: 1 fields instead of 2\n4: column 2: not a number\n".into(),
                String::new()
            )
        );
        let ok = file(&d, "ok.csv", b"a,b\n1,2\n");
        assert_eq!(run_args(&["validate", &ok]).0, 0);
    }

    #[test]
    fn validate_batch_checks_a_folder_and_reports_totals() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("corpus");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let a = file(&d, "corpus/a.jsonl", b"{\"a\":1}\n{\"a\":}\n");
        let clean = file(&d, "corpus/clean.jsonl", b"{\"a\":1}\n{\"b\":2}\n");
        let skip = file(&d, "corpus/skip.jsonl", b"{\"s\":}\n{\"t\":}\n");
        let temp = file(&d, "corpus/a.jsonl.verilume.tmp", b"{\"t\":}\n{\"u\":}\n");
        let csv = file(&d, "corpus/sub/b.csv", b"id,qty\n1,2\n2\n3,x\n");
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "validate",
            "-r",
            &dir_s,
            "--names",
            "*",
            "--except",
            "skip.jsonl",
            "--numeric",
            "2",
        ]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(
            out,
            format!(
                concat!(
                    "{}: 2: byte 13: a value is missing after the key\n",
                    "{}: 3: 1 fields instead of 2\n",
                    "{}: 4: column 2: not a number\n",
                ),
                display_path(Path::new(&a)),
                display_path(Path::new(&csv)),
                display_path(Path::new(&csv)),
            ),
            "{err}"
        );
        assert_eq!(
            err,
            "files: 4 (clean 1, problems 2, skipped 1, failed 0)\nproblems: 3\n"
        );
        assert_eq!(std::fs::read(&clean).unwrap(), b"{\"a\":1}\n{\"b\":2}\n");
        assert_eq!(std::fs::read(&skip).unwrap(), b"{\"s\":}\n{\"t\":}\n");
        assert_eq!(std::fs::read(&temp).unwrap(), b"{\"t\":}\n{\"u\":}\n");
    }

    #[test]
    fn validate_batch_continues_past_failures_and_checks_chat() {
        let d = tempfile::tempdir().unwrap();
        let bad = file(&d, "bad.jsonl", b"{\"a\":1}\n{\"a\":}\n");
        let missing = d.path().join("missing.jsonl");
        let missing_s = missing.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&["validate", &bad, &missing_s]);
        assert_eq!(code, 2, "{err}");
        assert_eq!(
            out,
            format!(
                "{}: 2: byte 13: a value is missing after the key\n",
                display_path(Path::new(&bad))
            )
        );
        assert!(
            err.contains(&display_path(&missing)),
            "the failed file is named: {err}"
        );
        assert!(
            err.ends_with("files: 2 (clean 0, problems 1, skipped 0, failed 1)\nproblems: 1\n"),
            "{err}"
        );
        // Chat checking runs over a folder the same way, with each file named in front.
        let chat = d.path().join("chat");
        std::fs::create_dir_all(&chat).unwrap();
        let good = file(
            &d,
            "chat/good.jsonl",
            concat!(
                "{\"messages\":[{\"role\":\"user\",\"content\":\"hi\"},",
                "{\"role\":\"assistant\",\"content\":\"hello\"}]}\n",
                "{\"prompt\":\"q\",\"completion\":\"a\"}\n",
            )
            .as_bytes(),
        );
        let bad_chat = file(
            &d,
            "chat/bad.jsonl",
            concat!(
                "{\"messages\":[{\"role\":\"user\",\"content\":\"hi\"}]}\n",
                "{\"messages\":[{\"role\":\"wizard\",\"content\":\"x\"},",
                "{\"role\":\"assistant\",\"content\":\"ok\"}]}\n",
            )
            .as_bytes(),
        );
        let chat_s = chat.to_string_lossy().into_owned();
        let (code, out, err) =
            run_args(&["validate", "-r", &chat_s, "--names", "*.jsonl", "--chat"]);
        assert_eq!(code, 1, "{err}");
        let who = display_path(Path::new(&bad_chat));
        assert!(
            out.contains(&format!("{who}: 1: messages has no assistant message")),
            "{out}"
        );
        assert!(
            out.contains(&format!("{who}: 2: messages[0].role has unknown role")),
            "{out}"
        );
        assert!(!out.contains(&display_path(Path::new(&good))), "{out}");
        assert_eq!(
            err,
            "files: 2 (clean 1, problems 1, skipped 0, failed 0)\nproblems: 4\n"
        );
    }

    #[test]
    fn validate_batch_guards_folder_options() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.jsonl", b"{\"a\":1}\n{\"b\":2}\n");
        for args in [
            vec!["validate", &a, "--names", "*.jsonl"],
            vec!["validate", &a, "--except", "b.jsonl"],
        ] {
            let (code, out, err) = run_args(&args);
            assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
        }
        let empty = d.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let empty_s = empty.to_string_lossy().into_owned();
        let (code, _, err) = run_args(&["validate", "-r", &empty_s, "--names", "*.jsonl"]);
        assert_eq!(code, 2);
        assert!(err.contains("holds no file"), "{err}");
    }

    /// The whole loop from the command side: a patch by key, the ledger that makes the repair
    /// undoable, and the counts a reader decides on.
    #[test]
    fn repair_records_by_key() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let original = "{\"id\": 1, \"q\": \"old\"}\n{\"id\": 2, \"q\": \"x\"}\n";
        let repaired = "{\"id\": 1, \"q\": \"old\"}\n{\"id\": 2, \"q\": \"y\", \"z\": [1]}\n";
        let rec = file(&d, "rec.jsonl", original.as_bytes());
        let patch = file(&d, "p.jsonl", b"{\"id\": 2, \"q\": \"y\", \"z\": [1]}\n");
        // A dry run says what it would do and leaves the file as it was.
        let would = concat!(
            "would repair 1 record of 2 (0 already said so, 0 not found, 0 of several records)\n",
            "  +z in 1 record\n  2 q: \"x\" -> \"y\", +z=[1]\n"
        );
        assert_eq!(
            run_args(&["repair", &rec, "--patches", &patch, "--dry-run"]),
            (0, would.into(), String::new())
        );
        assert_eq!(read("rec.jsonl"), original);
        // -o writes the repaired file next to it and --json says the change as one record.
        let out = format!("{}/out.jsonl", d.path().display());
        let (code, report, err) =
            run_args(&["repair", &rec, "--patches", &patch, "-o", &out, "--json"]);
        assert_eq!(code, 0, "{err}");
        let v: serde_json::Value = serde_json::from_str(report.trim()).unwrap();
        assert_eq!(
            (
                v["records"].as_u64(),
                v["repaired"].as_u64(),
                v["verified"].as_bool()
            ),
            (Some(2), Some(1), Some(true)),
            "{v}"
        );
        assert_eq!(v["changes"][0]["line"], 2);
        assert_eq!(v["changes"][0]["fields"][1]["field"], "z");
        // The run says the shape it moved, not only the values it wrote: `z` is a field the record
        // did not have, and the ones it held are marked as kept.
        assert_eq!(
            v["added_fields"],
            serde_json::json!([{"field": "z", "records": 1}]),
            "{v}"
        );
        assert_eq!(v["removed_fields"], serde_json::json!([]));
        assert_eq!(
            v["changes"][0]["fields"][0]["added"],
            serde_json::json!(false)
        );
        assert_eq!(
            v["changes"][0]["fields"][1]["added"],
            serde_json::json!(true)
        );
        assert_eq!(read("rec.jsonl"), original, "-o does not write the target");
        assert_eq!(read("out.jsonl"), repaired);
        // --in-place swaps the file and keeps the change in a ledger, which is the way back.
        let led = format!("{}/led.jsonl", d.path().display());
        assert_eq!(
            run_args(&[
                "repair",
                &rec,
                "--patches",
                &patch,
                "--in-place",
                "--ledger",
                &led
            ])
            .0,
            0
        );
        assert_eq!(read("rec.jsonl"), repaired);
        // Asking again finds the correction already there, so nothing new is written or logged.
        assert_eq!(
            run_args(&["repair", &rec, "--patches", &patch, "--in-place"]).1,
            "repaired 0 records of 2 (1 already said so, 0 not found, 0 of several records, verified)\n"
        );
        assert_eq!(read("led.jsonl").lines().count(), 1);
        let restored = concat!(
            "restored 1 record of 2 (0 already said so, 0 not found, ",
            "0 of several records, verified)\n",
            "  -z in 1 record\n  2 q: \"y\" -> \"x\", -z\n"
        );
        assert_eq!(
            run_args(&["repair", "--revert", &led, "--in-place"]).1,
            restored
        );
        assert_eq!(read("rec.jsonl"), original, "the ledger undoes the repair");
    }

    /// One patch set commonly corrects a folder of corpora, so a run names several records files and
    /// each of them gets its own write, its own counts line and its own rounds in the ledger the
    /// campaign shares. The undo of such a ledger guesses at no file: the rounds of one of them belong
    /// to that file, and a run standing in for several writes them into none of the others.
    #[test]
    fn repair_takes_several_records_files_at_once() {
        let d = tempfile::tempdir().unwrap();
        let path = |name: &str| format!("{}/{}", d.path().display(), name);
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let was = "{\"id\": 1, \"a\": \"A\"}\n{\"id\": 2, \"a\": \"B\"}\n";
        let one = file(&d, "one.jsonl", was.as_bytes());
        let two = file(&d, "two.jsonl", b"{\"id\": 7, \"a\": \"C\"}\n");
        let three = file(&d, "three.jsonl", b"{\"id\": 1, \"a\": \"E\"}\n");
        let p = file(
            &d,
            "p.jsonl",
            b"{\"id\": 1, \"a\": \"FIXED\"}\n{\"id\": 7, \"a\": \"SEVEN\"}\n",
        );
        let (code, report, err) = run_args(&["repair", &one, &two, "--patches", &p, "--dry-run"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            report,
            format!(
                concat!(
                    "{one}: would repair 1 record of 2 (0 already said so, 1 not found, 0 of several records)\n",
                    "  1 a: \"A\" -> \"FIXED\"\n",
                    "{two}: would repair 1 record of 1 (0 already said so, 1 not found, 0 of several records)\n",
                    "  1 a: \"C\" -> \"SEVEN\"\n",
                    "2 records files: 2 took a change or already had it\n",
                ),
                one = one,
                two = two,
            )
        );
        // A key one file of the run does not hold is a sibling's record rather than this file's news, so
        // no report names it: the run answers for the folder at once, and here every correction reaches
        // some file of it, which leaves nothing for that answer to say.
        assert!(!err.contains("not found:"), "{err}");
        assert!(
            !report.contains("no file of this run holds"),
            "a key a sibling holds is not a gap: {report}"
        );
        assert_eq!(read("one.jsonl"), was, "a dry run writes nothing");
        // The campaign itself: three files, one pass, one ledger holding the rounds of each.
        let camp = path("camp.jsonl");
        let (code, report, err) = run_args(&[
            "repair",
            &one,
            &two,
            &three,
            "--patches",
            &p,
            "--in-place",
            "--ledger",
            &camp,
            "--bak",
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(
            report.contains("3 records files: 3 took a change or already had it"),
            "{report}"
        );
        assert_eq!(
            read("one.jsonl"),
            "{\"id\": 1, \"a\": \"FIXED\"}\n{\"id\": 2, \"a\": \"B\"}\n"
        );
        assert_eq!(read("two.jsonl"), "{\"id\": 7, \"a\": \"SEVEN\"}\n");
        assert_eq!(read("three.jsonl"), "{\"id\": 1, \"a\": \"FIXED\"}\n");
        assert!(
            std::path::Path::new(&format!("{one}.bak")).exists()
                && std::path::Path::new(&format!("{three}.bak")).exists(),
            "--bak is per file, as every other part of the run is"
        );
        let held = read("camp.jsonl");
        for named in [&one, &two, &three] {
            let at = serde_json::to_string(named).unwrap();
            assert!(held.contains(&format!("\"file\":{at}")), "{held}");
        }
        // Checking a folder asks whether each file contradicts the corrections it holds, which is the
        // question a patch written across a folder can be answered by; one file named keeps being asked
        // whether every correction reached it.
        let (code, report, err) =
            run_args(&["repair", &one, &two, &three, "--patches", &p, "--verify"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            report
                .matches("nothing here disagrees with its correction")
                .count(),
            3,
            "{report}"
        );
        assert!(
            report.contains("3 records files: 3 say what their corrections say"),
            "{report}"
        );
        // A correction no file of the run holds is the one thing each of these reports cannot say
        // about itself, so the misses a folder shares are not listed in every report — they are named
        // once, by the run, and they are why the run does not exit 0 on files that each agree.
        let ghost = file(&d, "ghost.jsonl", b"{\"id\": 99, \"a\": \"GONE\"}\n");
        let (code, report, err) = run_args(&[
            "repair",
            &one,
            &two,
            &three,
            "--patches",
            &ghost,
            "--verify",
        ]);
        assert_eq!(code, 1, "{err}");
        assert!(
            report.contains("no file of this run holds: {\"id\":99}"),
            "{report}"
        );
        assert!(
            report.contains("3 records files: 3 say what their corrections say, 1 correction none of them holds"),
            "{report}"
        );
        assert_eq!(report.matches("not in the file").count(), 0, "{report}");
        assert_eq!(
            run_args(&["repair", &one, "--patches", &p, "--verify"]).0,
            1
        );
        // Two of the three, so the run names the one it leaves standing.
        let (code, _, err) = run_args(&["repair", &one, &two, "--revert", &camp, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert!(
            err.contains(&format!(
                "left alone: the ledgers hold the rounds of {three} as well"
            )),
            "{err}"
        );
        assert_eq!(read("one.jsonl"), was);
        assert_eq!(
            read("three.jsonl"),
            "{\"id\": 1, \"a\": \"FIXED\"}\n",
            "the file the run did not name keeps its repair"
        );
        assert_eq!(
            run_args(&["repair", &three, "--revert", &camp, "--in-place"]).0,
            0
        );
        assert_eq!(read("three.jsonl"), "{\"id\": 1, \"a\": \"E\"}\n");
        // A ledger holding the rounds of exactly one file answers for that file however it is spelled,
        // which is how a renamed copy of a round is put back — as long as the run asks about one file.
        let lone = path("lone.jsonl");
        assert_eq!(
            run_args(&[
                "repair",
                &two,
                "--patches",
                &p,
                "--in-place",
                "--ledger",
                &lone
            ])
            .0,
            0
        );
        std::fs::copy(d.path().join("two.jsonl"), d.path().join("four.jsonl")).unwrap();
        let four = path("four.jsonl");
        assert_eq!(
            run_args(&["repair", &four, "--revert", &lone, "--in-place"]).0,
            0
        );
        assert_eq!(read("four.jsonl"), "{\"id\": 7, \"a\": \"C\"}\n");
        // Asked about two files, the same ledger answers for the one its rounds name and is refused for
        // the other, because writing the rounds of one file into a second is the damage no later read
        // points out.
        let (code, report, err) =
            run_args(&["repair", &two, &one, "--revert", &lone, "--in-place"]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("none of those is"), "{err}");
        assert!(
            report.contains("2 records files: 1 took a change or already had it, 1 refused"),
            "{report}"
        );
        assert_eq!(read("one.jsonl"), was, "refused means untouched");
        assert_eq!(read("two.jsonl"), "{\"id\": 7, \"a\": \"C\"}\n");
        // One file among several that contradicts its correction is the run's own reason to exit 1,
        // which the closing line says in a count rather than in a report the reader must scan.
        let (code, _, err) =
            run_args(&["repair", &one, &two, &three, "--patches", &p, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        std::fs::write(
            d.path().join("three.jsonl"),
            b"{\"id\": 1, \"a\": \"WRONG\"}\n",
        )
        .unwrap();
        let (code, report, err) =
            run_args(&["repair", &one, &two, &three, "--patches", &p, "--verify"]);
        assert_eq!(code, 1, "{err}");
        assert!(
            report.contains("3 records files: 2 say what their corrections say, 1 do not"),
            "{report}"
        );
        // `*` and `?` reach the files of a folder the way they do the patch files of a campaign, and a
        // file two names both match is repaired once, which is a single-file report rather than a
        // campaign line with a name on it.
        let (code, report, err) =
            run_args(&["repair", &path("t*.jsonl"), "--patches", &p, "--dry-run"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(report.matches(": would repair").count(), 2, "{report}");
        let (code, report, err) = run_args(&[
            "repair",
            &path("o*e.jsonl"),
            &one,
            "--patches",
            &p,
            "--dry-run",
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(report.starts_with("would repair"), "{report}");
        assert!(
            !report.contains("records files"),
            "a file two names both match is one file, not a campaign: {report}"
        );
        // A machine reading one record per file is handed no sentence between them.
        let (code, report, err) =
            run_args(&["repair", &one, &two, "--patches", &p, "--dry-run", "--json"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(report.matches("\"file\":").count(), 2, "{report}");
        assert!(!report.contains("records files"), "{report}");
        // What one output cannot do for several files is refused before any of them is touched.
        let out = path("out.jsonl");
        let (code, _, err) = run_args(&["repair", &one, &two, "--patches", &p, "-o", &out]);
        assert_eq!(
            (code, err.contains("drop -o and use --in-place")),
            (2, true),
            "{err}"
        );
        let (code, _, err) = run_args(&["repair", &one, &two, "--patches", &p]);
        assert_eq!(
            (code, err.contains("--in-place, --dry-run or --verify")),
            (2, true),
            "{err}"
        );
        let held = read("one.jsonl");
        let (code, _, err) = run_args(&[
            "repair",
            &one,
            &path("nope.jsonl"),
            "--patches",
            &p,
            "--in-place",
        ]);
        assert_eq!(
            (code, err.contains("no records file to repair")),
            (2, true),
            "{err}"
        );
        assert_eq!(
            read("one.jsonl"),
            held,
            "a name that is not there is said first"
        );
        assert!(!std::path::Path::new(&out).exists());
    }

    /// A records file the person keeps packed is repaired where it stands: the container is read
    /// through and written back, so keeping the archive costs the repair nothing and the undo of a
    /// campaign of packed files still comes back packed.
    #[test]
    fn repair_keeps_a_packed_file_packed() {
        let d = tempfile::tempdir().unwrap();
        let raw = |name: &str| std::fs::read(d.path().join(name)).unwrap();
        let path = |name: &str| format!("{}/{}", d.path().display(), name);
        // Both directions of the container go through `flate2`, which shares no code with the
        // packer: a file verilume calls a gzip that nothing else can open, or a gzip verilume
        // cannot
        // read, fails here rather than in the read the repair does of its own output.
        let pack = |name: &str, body: &str| {
            let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            std::io::Write::write_all(&mut e, body.as_bytes()).unwrap();
            std::fs::write(d.path().join(name), e.finish().unwrap()).unwrap();
        };
        let unpack = |name: &str| {
            let mut out = Vec::new();
            std::io::Read::read_to_end(
                &mut flate2::read::GzDecoder::new(
                    std::fs::File::open(d.path().join(name)).unwrap(),
                ),
                &mut out,
            )
            .unwrap();
            out
        };
        let is_gz = |name: &str| raw(name).starts_with(b"\x1f\x8b");
        let gz = path("r.jsonl.gz");
        let repaired = "{\"id\": 1, \"q\": \"old\"}\n{\"id\": 2, \"q\": \"y\", \"z\": [1]}\n";
        let rec = file(
            &d,
            "rec.jsonl",
            b"{\"id\": 1, \"q\": \"old\"}\n{\"id\": 2, \"q\": \"x\"}\n",
        );
        let p1 = file(&d, "p1.jsonl", b"{\"id\": 2, \"q\": \"y\", \"z\": [1]}\n");
        // The packed file arrives the way one usually does: an output the run was told to pack.
        assert_eq!(
            run_args(&["repair", &rec, "--patches", &p1, "-o", &gz]).0,
            0
        );
        assert!(is_gz("r.jsonl.gz"), "a name ending .gz gets its container");
        assert_eq!(unpack("r.jsonl.gz"), repaired.as_bytes());
        // A run that read only the bytes of the container would find no record agreeing with the
        // patch, so a `--verify` that answers at all is the proof of the read.
        let (code, report, err) = run_args(&["repair", &gz, "--patches", &p1, "--verify"]);
        assert_eq!(code, 0, "{err}");
        assert!(
            report.contains("1 correction checked against")
                && report.ends_with("the file says what every correction says\n"),
            "{report}"
        );
        // The repair in place writes the file back packed, and the ledger holds the round.
        let p2 = file(&d, "p2.jsonl", b"{\"id\": 1, \"q\": \"new\"}\n");
        let led = path("led.jsonl");
        assert_eq!(
            run_args(&["repair", &gz, "--patches", &p2, "--in-place", "--ledger", &led]).1,
            "repaired 1 record of 2 (0 already said so, 0 not found, 0 of several records, verified)\n  1 q: \"old\" -> \"new\"\n"
        );
        assert!(is_gz("r.jsonl.gz"), "the repair packed what it wrote");
        assert_eq!(
            unpack("r.jsonl.gz"),
            b"{\"id\": 1, \"q\": \"new\"}\n{\"id\": 2, \"q\": \"y\", \"z\": [1]}\n",
            "and wrote the record it was told to hold"
        );
        // A patch kept packed is read through its container too, which shows up as a correction the
        // file already says rather than as a record nobody can find.
        pack("p2.jsonl.gz", "{\"id\": 1, \"q\": \"new\"}\n");
        assert_eq!(
            run_args(&[
                "repair",
                &gz,
                "--patches",
                &path("p2.jsonl.gz"),
                "--dry-run"
            ])
            .1,
            "would repair 0 records of 2 (1 already said so, 0 not found, 0 of several records)\n"
        );
        // The ledger puts the round back without unpacking the file.
        assert_eq!(
            run_args(&["repair", "--revert", &led, "--in-place"]).1,
            "restored 1 record of 2 (0 already said so, 0 not found, 0 of several records, verified)\n  1 q: \"new\" -> \"old\"\n"
        );
        assert!(is_gz("r.jsonl.gz"), "an undo restores the file packed");
        assert_eq!(unpack("r.jsonl.gz"), repaired.as_bytes());
        // A ledger is appended to, so a packed name would bury the newer rounds past its trailer;
        // the refusal costs the records file nothing.
        let p4 = file(&d, "p4.jsonl", b"{\"id\": 2, \"q\": \"y\", \"z\": [2]}\n");
        let (code, _, err) = run_args(&[
            "repair",
            &gz,
            "--patches",
            &p4,
            "--in-place",
            "--ledger",
            &path("led.jsonl.gz"),
        ]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("packed file"), "{err}");
        assert!(!std::path::Path::new(&path("led.jsonl.gz")).exists());
        assert_eq!(
            unpack("r.jsonl.gz"),
            repaired.as_bytes(),
            "refused means untouched"
        );
        // A name that promises no container unpacks on the way out, and a run with no output prints
        // the records plain rather than the bytes of the file it read.
        let flat = path("flat.jsonl");
        assert_eq!(
            run_args(&["repair", &gz, "--patches", &p1, "-o", &flat]).0,
            0
        );
        assert_eq!(raw("flat.jsonl"), repaired.as_bytes());
        let (code, printed, err) = run_args(&["repair", &gz, "--patches", &p4]);
        assert_eq!(code, 0, "{err}");
        assert!(
            printed.starts_with(
                "{\"id\": 1, \"q\": \"old\"}\n{\"id\": 2, \"q\": \"y\", \"z\": [2]}\n"
            ),
            "{printed}"
        );
        // A campaign of two packed files, undone by the one command that walks them.
        pack("two.jsonl.gz", "{\"id\": 1, \"q\": \"c\"}\n");
        let p3 = file(&d, "p3.jsonl", b"{\"id\": 1, \"q\": \"z\"}\n");
        let campaign = path("campaign.jsonl");
        for target in [&gz, &path("two.jsonl.gz")] {
            assert_eq!(
                run_args(&[
                    "repair",
                    target,
                    "--patches",
                    &p3,
                    "--in-place",
                    "--bak",
                    "--ledger",
                    &campaign
                ])
                .0,
                0,
                "{target}"
            );
        }
        assert!(
            is_gz("r.jsonl.gz.bak"),
            "the copy of the old file is the old file"
        );
        assert_eq!(unpack("r.jsonl.gz.bak"), repaired.as_bytes());
        assert_eq!(
            unpack("r.jsonl.gz"),
            b"{\"id\": 1, \"q\": \"z\"}\n{\"id\": 2, \"q\": \"y\", \"z\": [1]}\n"
        );
        let (code, report, err) =
            run_args(&["repair", "--revert", &campaign, "--all-files", "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert!(
            report.contains("r.jsonl.gz: restored 1 record")
                && report.contains("two.jsonl.gz: restored 1 record"),
            "{report}"
        );
        assert_eq!(unpack("r.jsonl.gz"), repaired.as_bytes());
        assert_eq!(unpack("two.jsonl.gz"), b"{\"id\": 1, \"q\": \"c\"}\n");
        assert!(is_gz("r.jsonl.gz") && is_gz("two.jsonl.gz"), "{report}");
    }

    /// The difference between a field the record never held and one that held `null` is invisible
    /// once both are written as JSON null, and it is the difference between a correction and a new
    /// column. The run is asked to say it, and the ledger's undo reports the same move in reverse.
    #[test]
    fn repair_tells_a_new_field_from_one_that_held_null() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(
            &d,
            "rec.jsonl",
            b"{\"id\": 1, \"q\": null}\n{\"id\": 2, \"q\": null}\n",
        );
        let patch = file(
            &d,
            "p.jsonl",
            b"{\"id\": 1, \"q\": \"set\", \"note\": \"new\"}\n{\"id\": 2, \"note\": \"new\"}\n",
        );
        let led = format!("{}/led.jsonl", d.path().display());
        let (code, report, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--in-place",
            "--ledger",
            &led,
            "--json",
        ]);
        assert_eq!(code, 0, "{err}");
        let v: serde_json::Value = serde_json::from_str(report.trim()).unwrap();
        let first = &v["changes"][0]["fields"];
        let moved = |at: usize| (first[at]["before"].is_null(), first[at]["added"].as_bool());
        assert_eq!(
            moved(0),
            (true, Some(false)),
            "q held null, which is a value the record had: {v}"
        );
        assert_eq!(
            moved(1),
            (true, Some(true)),
            "note was nowhere in the record: {v}"
        );
        assert_eq!(
            v["added_fields"],
            serde_json::json!([{"field": "note", "records": 2}]),
            "{v}"
        );

        // Undoing the round takes the column back out, which is a move the other way.
        let (code, text, err) = run_args(&["repair", "--revert", &led, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert!(text.contains("  -note in 2 records\n"), "{text}");
    }

    /// The round a campaign cannot see coming: two fields added to one record come out again as one
    /// gap between the survivors, and an undo that read them as two cuts crossing left the
    /// repaired file standing with no way back and a verification error for company.
    #[test]
    fn repair_undoes_a_round_that_added_two_fields_to_a_record() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let rec = file(
            &d,
            "rec.jsonl",
            b"{\"id\":1,\"q\":\"x\"}\n{\"id\":2,\"q\":\"y\",\"keep\":1}\n",
        );
        let patch = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"a\":\"1\",\"b\":\"2\"}\n{\"id\":2,\"a\":\"1\",\"b\":\"2\"}\n",
        );
        let led = format!("{}/led.jsonl", d.path().display());
        let (code, _out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--in-place",
            "--ledger",
            &led,
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            read("rec.jsonl"),
            "{\"id\":1,\"q\":\"x\",\"a\":\"1\",\"b\":\"2\"}\n\
             {\"id\":2,\"q\":\"y\",\"keep\":1,\"a\":\"1\",\"b\":\"2\"}\n"
        );
        let (code, text, err) = run_args(&["repair", "--revert", &led, "--in-place"]);
        assert_eq!(code, 0, "{err}: {text}");
        assert_eq!(
            read("rec.jsonl"),
            "{\"id\":1,\"q\":\"x\"}\n{\"id\":2,\"q\":\"y\",\"keep\":1}\n",
            "the undo takes both added fields out"
        );
    }

    /// An undo has no patch file to name, so a record that went away since its round is said by the
    /// ledger line that holds its old values — the file a person can open and read.
    #[test]
    fn a_revert_names_the_ledger_of_the_record_it_cannot_find() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(
            &d,
            "rec.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n",
        );
        let patch = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"q\":\"A\"}\n{\"id\":2,\"q\":\"B\"}\n",
        );
        let led = format!("{}/led.jsonl", d.path().display());
        let (code, _, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--in-place",
            "--ledger",
            &led,
        ]);
        assert_eq!(code, 0, "{err}");
        std::fs::write(d.path().join("rec.jsonl"), "{\"id\":2,\"q\":\"B\"}\n").unwrap();
        let (code, out, err) = run_args(&["repair", "--revert", &led, "--in-place"]);
        assert_eq!(code, 0, "{err}: {out}");
        assert_eq!(err, format!("not found: {{\"id\":1}} (line 1 of {led})\n"));
        assert!(out.contains(", 1 not found,"), "{out}");
    }

    /// A record that names the corrected field twice is neither already right nor changed, so the
    /// report counts it: a run that did nothing has to look like one that did nothing.
    #[test]
    fn repair_counts_a_record_that_named_a_field_twice() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(&d, "rec.jsonl", b"{\"id\":1,\"q\":\"a\",\"q\":\"b\"}\n");
        let patch = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"c\"}\n");
        let report = concat!(
            "would repair 0 records of 1 (0 already said so, 0 not found, ",
            "0 of several records, 1 record named a field twice)\n"
        );
        assert_eq!(
            run_args(&["repair", &rec, "--patches", &patch, "--dry-run"]),
            (1, report.into(), String::new())
        );
    }

    /// The report of a campaign is read on a terminal, and a patch set built against the wrong
    /// column names keys the corpus has never seen by the thousand. Twenty of a kind say what the
    /// rest are, and the count of what was left out is the number that decides what to read next.
    #[test]
    fn repair_names_twenty_of_each_kind_and_counts_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(&d, "rec.jsonl", b"{\"id\":1,\"q\":\"x\"}\n");
        let mut patch = String::new();
        for id in 2..27 {
            patch.push_str(&format!("{{\"id\":{id},\"q\":\"late\"}}\n"));
        }
        patch.push_str("{\"id\":1");
        for name in 0..30 {
            patch.push_str(&format!(", \"f{name}\":1"));
        }
        patch.push_str("}\n");
        let patch = file(&d, "p.jsonl", patch.as_bytes());
        let (_code, _out, err) =
            run_args(&["repair", &rec, "--patches", &patch, "--no-add", "--dry-run"]);
        assert_eq!(err.matches("not found:").count(), 20, "{err}");
        assert!(err.contains("… and 5 more"), "{err}");
        assert_eq!(err.matches("refused:").count(), 20, "{err}");
        assert!(err.contains("… and 10 more"), "{err}");
    }

    /// A patch that renames a column by mistake adds a name to every record it touched, so the
    /// report groups the move by name and stops naming them once the count carries the point.
    #[test]
    fn repair_names_the_fields_it_grew_and_not_all_of_them() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(&d, "rec.jsonl", b"{\"id\": 1, \"q\": \"x\"}\n");
        let mut patch = String::from("{\"id\": 1");
        for name in ["a", "b", "c", "d", "e", "f", "g", "h"] {
            patch.push_str(&format!(", \"{name}\": 1"));
        }
        patch.push_str("}\n");
        let patch = file(&d, "p.jsonl", patch.as_bytes());
        let (_code, text, _err) = run_args(&["repair", &rec, "--patches", &patch, "--in-place"]);
        assert!(
            text.contains(concat!(
                "  +a in 1 record, +b in 1 record, +c in 1 record, ",
                "+d in 1 record, +e in 1 record, +f in 1 record, +2 more\n"
            )),
            "{text}"
        );
        assert!(
            !text.contains("+g in 1 record"),
            "the seventh name is left to the count: {text}"
        );
    }

    /// What a campaign asks once its rounds are merged: does the file still say what the
    /// corrections say? The audit reads the file and writes nothing anywhere, and the exit code
    /// answers for a script.
    #[test]
    fn repair_verify_audits_a_file_without_writing_it() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let original = "{\"id\": 1, \"q\": \"a\"}\n{\"id\": 2, \"q\": \"b\"}\n";
        let rec = file(&d, "rec.jsonl", original.as_bytes());
        let patch = file(
            &d,
            "p.jsonl",
            b"{\"id\": 1, \"q\": \"z\"}\n{\"id\": 9, \"q\": \"c\"}\n",
        );
        // Before the repair: one record disagrees and one key is nowhere in the file.
        assert_eq!(
            run_args(&["repair", &rec, "--patches", &patch, "--verify"]),
            (
                1,
                format!(
                    "2 corrections checked against {rec}\n  still disagrees: {{\"id\":1}}\n  not in the file: {{\"id\":9}} (line 2 of {patch})\n"
                ),
                String::new(),
            )
        );
        assert_eq!(read("rec.jsonl"), original, "--verify writes nothing");
        // After it, only the key the file never held is left to report.
        let led = format!("{}/led.jsonl", d.path().display());
        assert_eq!(
            run_args(&[
                "repair",
                &rec,
                "--patches",
                &patch,
                "--in-place",
                "--ledger",
                &led
            ])
            .0,
            0
        );
        assert_eq!(
            run_args(&["repair", &rec, "--patches", &patch, "--verify"]),
            (
                1,
                format!("2 corrections checked against {rec}\n  not in the file: {{\"id\":9}} (line 2 of {patch})\n"),
                String::new(),
            )
        );
        let v: serde_json::Value = serde_json::from_str(
            run_args(&["repair", &rec, "--patches", &patch, "--verify", "--json"])
                .1
                .trim(),
        )
        .unwrap();
        assert_eq!(
            (
                v["ok"].as_bool(),
                v["checked"].as_u64(),
                v["wrong"].as_array().map(|w| w.len()),
                v["drift"].as_array().map(|w| w.len()),
                v["absent"][0]["key"]["id"].as_u64(),
                v["absent"][0]["was_there"].as_bool(),
            ),
            (Some(false), Some(2), Some(0), Some(0), Some(9), Some(false)),
            "{v}"
        );
        // A file that holds every correction is what exit code 0 means.
        let held = file(&d, "held.jsonl", b"{\"id\": 1, \"q\": \"z\"}\n");
        let one = file(&d, "one.jsonl", b"{\"id\": 1, \"q\": \"z\"}\n");
        assert_eq!(
            run_args(&["repair", &held, "--patches", &one, "--verify"]),
            (
                0,
                format!("1 correction checked against {held}\nthe file says what every correction says\n"),
                String::new(),
            )
        );
        // The ledger is a correction file too: which is how an audit finds a record that went away
        // after the repair that wrote it.
        let cut = file(&d, "cut.jsonl", b"{\"id\": 2, \"q\": \"b\"}\n");
        assert_eq!(
            run_args(&["repair", &cut, "--revert", &led, "--verify"]),
            (
                1,
                format!(
                    "1 correction checked against {cut}\n  the record its ledger says was there is gone: {{\"id\":1}}\n"
                ),
                String::new(),
            )
        );
        // A check answers no question about a file it is also writing.
        // A check answers no question about a file it is also writing.
        let out = format!("{}/out.jsonl", d.path().display());
        for extra in [
            &["--in-place"][..],
            &["--dry-run"][..],
            &["-o", &out][..],
            &["--ledger", &led][..],
        ] {
            let mut args = vec!["repair", &rec, "--patches", &patch, "--verify"];
            args.extend_from_slice(extra);
            let (code, _, err) = run_args(&args);
            assert_eq!(
                (code, err.contains("--verify writes nothing")),
                (2, true),
                "{extra:?}: {err}"
            );
        }
    }

    /// A campaign writes its corrections in rounds. Naming the rounds at once reads and writes the
    /// records file once instead of once per round, and one revert from the round ledgers puts the
    /// bytes back that the campaign started with.
    #[test]
    fn repair_merges_the_rounds_of_a_campaign_into_one_pass() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let original = "{\"id\":1,\"q\":\"a\",\"n\":1}\n{\"id\":2,\"q\":\"b\"}\n";
        let rec = file(&d, "rec.jsonl", original.as_bytes());
        let one = file(&d, "p1.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let two = file(
            &d,
            "p2.jsonl",
            b"{\"id\":1,\"n\":2}\n{\"id\":2,\"q\":\"B\"}\n",
        );
        let led = format!("{}/led.jsonl", d.path().display());
        let (code, out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &one,
            "--patches",
            &two,
            "--in-place",
            "--ledger",
            &led,
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(
            out.contains("repaired 2 records of 2"),
            "both rounds land together: {out}"
        );
        assert_eq!(
            read("rec.jsonl"),
            "{\"id\":1,\"q\":\"A\",\"n\":2}\n{\"id\":2,\"q\":\"B\"}\n"
        );
        assert_eq!(
            read("led.jsonl").lines().count(),
            2,
            "one ledger line per record changed, whatever patch it came from"
        );
        // The audit reads both rounds too, and says which files it checked them from.
        let v = json_of(&[
            "repair",
            &rec,
            "--patches",
            &one,
            "--patches",
            &two,
            "--verify",
            "--json",
        ]);
        assert_eq!(
            (
                v["ok"].as_bool(),
                v["checked"].as_u64(),
                v["patches"].as_array().map(|p| p.len())
            ),
            (Some(true), Some(2), Some(2)),
            "{v}"
        );
        // Two rounds kept apart leave two ledgers, and naming both undoes both with one write.
        std::fs::write(d.path().join("rec.jsonl"), original.as_bytes()).unwrap();
        let l1 = format!("{}/l1.jsonl", d.path().display());
        let l2 = format!("{}/l2.jsonl", d.path().display());
        for (patch, ledger) in [(&one, &l1), (&two, &l2)] {
            assert_eq!(
                run_args(&[
                    "repair",
                    &rec,
                    "--patches",
                    patch,
                    "--in-place",
                    "--ledger",
                    ledger
                ])
                .0,
                0,
                "{patch}"
            );
        }
        assert_eq!(
            read("rec.jsonl"),
            "{\"id\":1,\"q\":\"A\",\"n\":2}\n{\"id\":2,\"q\":\"B\"}\n"
        );
        assert_eq!(
            run_args(&[
                "repair",
                &rec,
                "--revert",
                &l1,
                "--revert",
                &l2,
                "--in-place"
            ])
            .0,
            0
        );
        assert_eq!(read("rec.jsonl"), original, "the campaign is undone whole");
        // Rounds that contradict each other are refused before the file is opened for writing.
        let third = file(&d, "p3.jsonl", b"{\"id\":1,\"q\":\"other\"}\n");
        let (code, _, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &one,
            "--patches",
            &third,
            "--in-place",
        ]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("two different ways"), "{err}");
        assert!(err.contains("p1.jsonl"), "{err}");
        assert!(err.contains("p3.jsonl"), "{err}");
        assert_eq!(
            read("rec.jsonl"),
            original,
            "a refused merge writes nothing"
        );
    }

    /// What a repair will not guess about: a key it cannot find and a key two records share.
    #[test]
    fn repair_says_what_it_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(
            &d,
            "rec.jsonl",
            b"{\"id\": 1, \"q\": \"a\"}\n{\"id\": 2, \"q\": \"b\"}\n",
        );
        let gone = file(&d, "gone.jsonl", b"{\"id\": 9, \"q\": \"c\"}\n");
        // A key the file does not hold is counted in the report and named in --json.
        let (code, out, _) = run_args(&["repair", &rec, "--patches", &gone, "--dry-run"]);
        assert_eq!(
            (code, out.as_str()),
            (
                1,
                "would repair 0 records of 2 (0 already said so, 1 not found, 0 of several records)\n"
            )
        );
        // The miss names the round that asked for it, because a campaign reading six patch files at
        // once is deciding which of them has gone stale, not whether one record is missing.
        let (code, _, err) = run_args(&["repair", &rec, "--patches", &gone, "--dry-run"]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(err, format!("not found: {{\"id\":9}} (line 1 of {gone})\n"));
        let v = json_of(&["repair", &rec, "--patches", &gone, "--dry-run", "--json"]);
        assert_eq!(
            v["missing"],
            serde_json::json!([{"key": {"id": 9}, "patch_line": 1, "patch": gone}]),
            "{v}"
        );
        let dup = file(
            &d,
            "dup.jsonl",
            b"{\"id\": 1, \"q\": \"a\"}\n{\"id\": 1, \"q\": \"b\"}\n",
        );
        let one = file(&d, "one.jsonl", b"{\"id\": 1, \"q\": \"c\"}\n");
        let (code, out, _) = run_args(&["repair", &dup, "--patches", &one, "--dry-run"]);
        assert_eq!(
            (code, out.as_str()),
            (
                1,
                "would repair 0 records of 2 (0 already said so, 0 not found, 1 of several records)\n"
            )
        );
        let v = json_of(&["repair", &dup, "--patches", &one, "--dry-run", "--json"]);
        assert_eq!(v["ambiguous"], serde_json::json!(["{\"id\":1}"]), "{v}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("dup.jsonl")).unwrap(),
            "{\"id\": 1, \"q\": \"a\"}\n{\"id\": 1, \"q\": \"b\"}\n"
        );
        // A composite key is every field named by --key, and the lines that are not records, or
        // empty, are copied and counted apart.
        let two = file(
            &d,
            "two.jsonl",
            b"{\"a\":1,\"b\":1,\"q\":\"x\"}\n\nnot a record\n{\"a\":1,\"b\":2,\"q\":\"y\"}\n",
        );
        let p = file(
            &d,
            "p.jsonl",
            b"{\"a\":1,\"b\":2,\"q\":\"Y\"}\n{\"a\":2,\"b\":1,\"q\":\"Z\"}\n",
        );
        let (code, out, err) = run_args(&[
            "repair",
            &two,
            "--patches",
            &p,
            "--key",
            "a,b",
            "--in-place",
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            out,
            "repaired 1 record of 2 (0 already said so, 1 not found, 0 of several records, verified)\n  4 q: \"y\" -> \"Y\"\n"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("two.jsonl")).unwrap(),
            "{\"a\":1,\"b\":1,\"q\":\"x\"}\n\nnot a record\n{\"a\":1,\"b\":2,\"q\":\"Y\"}\n"
        );
    }

    /// `--no-add` is how a run answers a misspelling in its own patch: the field is refused and named
    /// with the file and line that made it and the field the record does have beside it, the fields
    /// the record has are still repaired, and the verification afterwards is asked under the same
    /// rule so a run cannot fail its own file.
    /// The shape check reads a file the way a campaign has to: the field that appears once, which is
    /// the misspelling, comes first; the field that changed kind and the pair of names are named
    /// beside it; `--top` keeps the list short; and a file with no JSON records is an error rather
    /// than a clean bill of health.
    #[test]
    fn schema_names_where_the_records_disagree() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(
            &d,
            "rec.jsonl",
            b"{\"id\":1,\"answer\":\"a\",\"explanation\":\"e\",\"score\":1,\"user\":{\"name\":\"n\"}}\n{\"id\":2,\"answer\":\"b\",\"explaintion\":\"f\",\"score\":\"high\",\"user\":{\"name\":\"m\"}}\n{\"id\":3,\"answer\":\"c\",\"explanation\":\"g\",\"score\":3}\n",
        );
        let (code, out, _) = run_args(&["schema", &rec]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(
            out,
            "records: 3\nfields: 7\n  not in every record: explaintion (1 of 3), explanation (2 of 3), user (2 of 3)\n  more than one kind of value: score (string | number)\n  names that read as each other misspelled: explanation, explaintion (2 edits)\n"
        );
        let (code, out, _) = run_args(&["schema", &rec, "--top", "1"]);
        assert_eq!(code, 1);
        assert_eq!(
            out,
            "records: 3\nfields: 7\n  not in every record: explaintion (1 of 3) (+2 more)\n  more than one kind of value: score (string | number)\n  names that read as each other misspelled: explanation, explaintion (2 edits)\n"
        );
        let v = json_of(&["schema", &rec, "--json"]);
        assert_eq!(
            v,
            serde_json::json!({
                "file": rec, "records": 3, "fields": 7, "skipped": 0, "capped": false,
                "missing": [
                    {"path": "explaintion", "records": 1},
                    {"path": "explanation", "records": 2},
                    {"path": "user", "records": 2},
                ],
                "mixed": [{"path": "score", "types": "string | number"}],
                "clashes": [{"a": "explanation", "b": "explaintion", "edits": 2}],
                "findings": 5,
            }),
            "{v}"
        );
        // Records that agree say nothing beyond their counts.
        let same = file(
            &d,
            "same.jsonl",
            b"{\"id\":1,\"a\":1}\n{\"id\":2,\"a\":2}\n",
        );
        let (code, out, _) = run_args(&["schema", &same]);
        assert_eq!((code, out.as_str()), (0, "records: 2\nfields: 2\n"));
        // A file the census cannot read records from is the run's error, not an empty report.
        let log = file(&d, "app.log", b"2024-05-01 10:00:00 INFO start\n");
        let (code, _, err) = run_args(&["schema", &log]);
        assert_eq!(code, 2);
        assert!(err.contains("no JSON records"), "{err}");
        // Several files keep their own names in front of their own counts.
        let (code, out, _) = run_args(&["schema", &same, &rec]);
        assert_eq!(code, 1);
        assert_eq!(
            out,
            format!("file: {same}\nrecords: 2\nfields: 2\nfile: {rec}\nrecords: 3\nfields: 7\n  not in every record: explaintion (1 of 3), explanation (2 of 3), user (2 of 3)\n  more than one kind of value: score (string | number)\n  names that read as each other misspelled: explanation, explaintion (2 edits)\n")
        );
        let both = run_args(&["schema", &same, &rec, "--json"]).1;
        let lines: Vec<&str> = both.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(lines[1].trim_end()).unwrap()["findings"],
            serde_json::json!(5)
        );
        assert_eq!(run_args(&["schema"]).0, 2);
        assert_eq!(run_args(&["schema", &rec, "--top", "x"]).0, 2);
    }

    #[test]
    fn schema_batch_audits_a_folder_and_reports_totals() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("corpus");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let a = file(
            &d,
            "corpus/a.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"r\":\"b\"}\n",
        );
        let clean = file(
            &d,
            "corpus/sub/clean.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n",
        );
        let skip = file(&d, "corpus/skip.jsonl", b"{\"s\":}\n{\"t\":}\n");
        let temp = file(&d, "corpus/a.jsonl.verilume.tmp", b"{\"x\":1}\n{\"y\":2}\n");
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "schema",
            "-r",
            &dir_s,
            "--names",
            "*",
            "--except",
            "skip.jsonl",
        ]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(
            out,
            format!(
                concat!(
                    "file: {}\nrecords: 2\nfields: 3\n",
                    "  not in every record: q (1 of 2), r (1 of 2)\n",
                    "file: {}\nrecords: 2\nfields: 2\n",
                ),
                display_path(Path::new(&a)),
                display_path(Path::new(&clean)),
            ),
            "{err}"
        );
        assert_eq!(
            err,
            "files: 3 (clean 1, findings 1, skipped 1, failed 0)\nfindings: 2\n"
        );
        let (code, out, err) = run_args(&[
            "schema",
            "-r",
            &dir_s,
            "--names",
            "*",
            "--except",
            "skip.jsonl",
            "--json",
        ]);
        assert_eq!(code, 1, "{err}");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(lines[0]).unwrap()["file"],
            serde_json::json!(display_path(Path::new(&a)))
        );
        assert_eq!(
            err,
            "files: 3 (clean 1, findings 1, skipped 1, failed 0)\nfindings: 2\n"
        );
        assert_eq!(std::fs::read(&skip).unwrap(), b"{\"s\":}\n{\"t\":}\n");
        assert_eq!(std::fs::read(&temp).unwrap(), b"{\"x\":1}\n{\"y\":2}\n");
    }

    #[test]
    fn schema_batch_continues_past_failures_and_guards_options() {
        let d = tempfile::tempdir().unwrap();
        let clean = file(
            &d,
            "clean.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n",
        );
        let drift = file(
            &d,
            "drift.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"r\":\"b\"}\n",
        );
        let log = file(&d, "app.log", b"2024-05-01 INFO start\n");
        let (code, out, err) = run_args(&["schema", &clean, &log, &drift]);
        assert_eq!(code, 2, "{err}");
        assert!(
            out.contains(&format!(
                "file: {}\nrecords: 2\nfields: 2\n",
                display_path(Path::new(&clean))
            )),
            "{out}"
        );
        assert!(
            out.contains(&format!(
                "file: {}\nrecords: 2\nfields: 3\n",
                display_path(Path::new(&drift))
            )),
            "{out}"
        );
        assert!(
            err.contains(&display_path(Path::new(&log))) && err.contains("no JSON records"),
            "{err}"
        );
        assert!(
            err.ends_with("files: 3 (clean 1, findings 1, skipped 0, failed 1)\nfindings: 2\n"),
            "{err}"
        );
        for args in [
            vec!["schema", &clean, "--names", "*.jsonl"],
            vec!["schema", &clean, "--except", "x.jsonl"],
        ] {
            let (code, out, err) = run_args(&args);
            assert_eq!((code, out.as_str()), (2, ""), "{args:?}: {err}");
        }
        let empty = d.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let empty_s = empty.to_string_lossy().into_owned();
        let (code, _, err) = run_args(&["schema", "-r", &empty_s, "--names", "*.jsonl"]);
        assert_eq!(code, 2);
        assert!(err.contains("holds no file"), "{err}");
    }

    /// The check a round passes: the field it lost and the one it invented are named with the records
    /// that held them, a kind that moved and a field that stopped being universal are named too, and
    /// a file compared with itself says the shapes agree.
    #[test]
    fn shapediff_compares_the_shape_of_two_corpora() {
        let d = tempfile::tempdir().unwrap();
        let before = file(
            &d,
            "before.jsonl",
            b"{\"id\":1,\"answer\":\"a\",\"score\":1,\"tags\":[\"x\"],\"user\":{\"name\":\"n\",\"age\":3}}\n{\"id\":2,\"answer\":\"b\",\"score\":2,\"tags\":[],\"user\":{\"name\":\"m\"}}\n{\"id\":3,\"answer\":\"c\",\"score\":3,\"tags\":[\"y\"],\"user\":{\"name\":\"k\"}}\n",
        );
        let after = file(
            &d,
            "after.jsonl",
            b"{\"id\":1,\"score\":\"1\",\"tags\":[\"x\"],\"user\":{\"name\":\"n\"}}\n{\"id\":2,\"score\":2,\"user\":{\"name\":\"m\"}}\n{\"id\":3,\"score\":3,\"tags\":[\"y\"],\"user\":{\"name\":\"k\"},\"explaintion\":\"z\"}\n",
        );
        let (code, out, _) = run_args(&["shapediff", &before, &after]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(
            out,
            "records: 3 -> 3\nfields: 8 -> 7\n  only in the first file: answer (3 of 3), user.age (1 of 3)\n  only in the second file: explaintion (1 of 3)\n  kinds that changed: score: number -> string | number\n  held by every record in one file only: tags: 3 of 3, 2 of 3\n"
        );
        let (code, out, _) = run_args(&["shapediff", &before, &after, "--top", "1"]);
        assert_eq!(code, 1);
        assert_eq!(
            out,
            "records: 3 -> 3\nfields: 8 -> 7\n  only in the first file: answer (3 of 3) (+1 more)\n  only in the second file: explaintion (1 of 3)\n  kinds that changed: score: number -> string | number\n  held by every record in one file only: tags: 3 of 3, 2 of 3\n"
        );
        let v = json_of(&["shapediff", &before, &after, "--json"]);
        assert_eq!(
            v,
            serde_json::json!({
                "first": before, "second": after,
                "records": {"first": 3, "second": 3},
                "fields": {"first": 8, "second": 7},
                "dropped": [
                    {"path": "answer", "seen": 3, "records": 3},
                    {"path": "user.age", "seen": 1, "records": 3},
                ],
                "added": [{"path": "explaintion", "seen": 1, "records": 3}],
                "kinds": [{"path": "score", "from": "number", "to": "string | number"}],
                "optional": [{"path": "tags", "from": [3, 3], "to": [2, 3]}],
                "findings": 5,
            }),
            "{v}"
        );
        // The same file against itself is the pass a script wants.
        let (code, out, _) = run_args(&["shapediff", &before, &before]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(
            out,
            "records: 3 -> 3\nfields: 8 -> 8\nshapes agree: the same fields, kinds and coverage.\n"
        );
        // Two files are needed, and a file with no records is an error, not an empty comparison.
        let (code, _, err) = run_args(&["shapediff", &before]);
        assert_eq!(code, 2);
        assert!(err.contains("two files"), "{err}");
        let log = file(&d, "app.log", b"2024-05-01 10:00:00 INFO start\n");
        let (code, _, err) = run_args(&["shapediff", &before, &log]);
        assert_eq!(code, 2);
        assert!(err.contains("no JSON records"), "{err}");
        assert_eq!(run_args(&["shapediff", &before, &after, "--top", "x"]).0, 2);
    }

    #[test]
    fn shapediff_batch_compares_a_folder_against_a_reference() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("corpus");
        std::fs::create_dir_all(&dir).unwrap();
        let reference = file(
            &d,
            "ref.jsonl",
            concat!(
                "{\"id\":1,\"answer\":\"a\",\"score\":1}\n",
                "{\"id\":2,\"answer\":\"b\",\"score\":2}\n",
            )
            .as_bytes(),
        );
        let clean = file(
            &d,
            "corpus/clean.jsonl",
            concat!(
                "{\"id\":1,\"answer\":\"a\",\"score\":1}\n",
                "{\"id\":2,\"answer\":\"b\",\"score\":2}\n",
            )
            .as_bytes(),
        );
        let drift = file(
            &d,
            "corpus/drift.jsonl",
            concat!(
                "{\"id\":1,\"score\":\"1\",\"explaintion\":\"z\"}\n",
                "{\"id\":2,\"score\":2}\n",
            )
            .as_bytes(),
        );
        let bad = file(&d, "corpus/bad.jsonl", b"");
        let skip = file(&d, "corpus/skip.jsonl", b"{\"other\":1}\n{\"other\":2}\n");
        let temp = file(&d, "corpus/clean.jsonl.verilume.tmp", b"{\"x\":1}\n");
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "shapediff",
            "-r",
            &dir_s,
            "--against",
            &reference,
            "--names",
            "*",
            "--except",
            "skip.jsonl",
        ]);
        assert_eq!(code, 2, "{err}");
        let ref_s = display_path(Path::new(&reference));
        let clean_s = display_path(Path::new(&clean));
        let drift_s = display_path(Path::new(&drift));
        let clean_block = format!(
            concat!(
                "file: {}\nagainst: {}\n",
                "records: 2 -> 2\nfields: 3 -> 3\n",
                "shapes agree: the same fields, kinds and coverage.\n",
            ),
            clean_s, ref_s
        );
        let drift_block = format!(
            concat!(
                "file: {}\nagainst: {}\n",
                "records: 2 -> 2\nfields: 3 -> 3\n",
                "  only in the first file: answer (2 of 2)\n",
                "  only in the second file: explaintion (1 of 2)\n",
                "  kinds that changed: score: number -> string | number\n",
            ),
            drift_s, ref_s
        );
        assert!(out.contains(&clean_block), "{out}");
        assert!(out.contains(&drift_block), "{out}");
        assert!(!out.contains(&display_path(Path::new(&skip))), "{out}");
        assert!(!out.contains(&display_path(Path::new(&temp))), "{out}");
        assert!(!out.contains(&display_path(Path::new(&bad))), "{out}");
        assert!(
            err.contains(&display_path(Path::new(&bad))) && err.contains("the file is empty"),
            "{err}"
        );
        assert!(
            err.ends_with("files: 4 (clean 1, findings 1, skipped 1, failed 1)\nfindings: 3\n"),
            "{err}"
        );
        let (code, out, err) = run_args(&[
            "shapediff",
            "-r",
            &dir_s,
            "--against",
            &reference,
            "--names",
            "*",
            "--except",
            "skip.jsonl",
            "--json",
        ]);
        assert_eq!(code, 2, "{err}");
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 2, "{out}");
        assert!(recs.iter().all(|r| r["first"] == serde_json::json!(ref_s)));
        assert!(recs
            .iter()
            .any(|r| r["second"] == serde_json::json!(clean_s) && r["findings"] == 0));
        assert!(recs
            .iter()
            .any(|r| r["second"] == serde_json::json!(drift_s) && r["findings"] == 3));
        assert!(
            err.ends_with("files: 4 (clean 1, findings 1, skipped 1, failed 1)\nfindings: 3\n"),
            "{err}"
        );
        assert_eq!(
            std::fs::read(&skip).unwrap(),
            b"{\"other\":1}\n{\"other\":2}\n"
        );
        assert_eq!(std::fs::read(&temp).unwrap(), b"{\"x\":1}\n");
    }

    #[test]
    fn shapediff_batch_guards_folder_options() {
        let d = tempfile::tempdir().unwrap();
        let reference = file(&d, "ref.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let clean = file(&d, "clean.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let dir = d.path().join("corpus");
        std::fs::create_dir_all(&dir).unwrap();
        file(&d, "corpus/one.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let dir_s = dir.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&["shapediff", "-r", &dir_s]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("--against"), "{err}");
        let (code, out, err) = run_args(&["shapediff", &reference, &clean, "--names", "*.jsonl"]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("go with -r"), "{err}");
        let empty = d.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let empty_s = empty.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "shapediff",
            "-r",
            &empty_s,
            "--against",
            &reference,
            "--names",
            "*",
        ]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("holds no file"), "{err}");
        let (code, out, err) = run_args(&["shapediff", "--against", &reference]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("needs FILE"), "{err}");
        let kept = d.path().join("kept.txt");
        let kept_s = kept.to_string_lossy().into_owned();
        let (code, out, err) = run_args(&[
            "shapediff",
            "-r",
            &dir_s,
            "--against",
            &reference,
            "-o",
            &kept_s,
        ]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(err.contains("BEFORE AFTER"), "{err}");
        assert!(!kept.exists());
        let (code, out, err) = run_args(&["shapediff", "--against", &reference, &clean]);
        assert_eq!(code, 0, "{err}");
        let ref_s = display_path(Path::new(&reference));
        let clean_s = display_path(Path::new(&clean));
        assert!(
            out.starts_with(&format!("file: {clean_s}\nagainst: {ref_s}\n")),
            "{out}"
        );
        assert!(out.contains("shapes agree"), "{out}");
        assert_eq!(
            err,
            "files: 1 (clean 1, findings 0, skipped 0, failed 0)\nfindings: 0\n"
        );
        let blank = file(&d, "blank.jsonl", b"");
        let (code, out, err) = run_args(&["shapediff", "-r", &dir_s, "--against", &blank]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        assert!(
            err.contains(&blank) && err.contains("the file is empty"),
            "{err}"
        );
    }

    #[test]
    fn repair_can_refuse_a_field_a_record_does_not_have() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(
            &d,
            "rec.jsonl",
            b"{\"id\":1,\"q\":\"old\",\"explanation\":\"e\"}\n{\"id\":2,\"q\":\"keep\"}\n",
        );
        let patch = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"q\":\"new\",\"explaintion\":\"oops\"}\n{\"id\":2,\"answer\":\"none\"}\n",
        );
        let led = file(&d, "led.jsonl", b"");
        // Without the rule the patch decides the schema of the records file, which is the damage.
        let grew = format!("{}/grew.jsonl", d.path().display());
        let (code, _, err) = run_args(&["repair", &rec, "--patches", &patch, "-o", &grew]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            std::fs::read_to_string(&grew).unwrap(),
            "{\"id\":1,\"q\":\"new\",\"explanation\":\"e\",\"explaintion\":\"oops\"}\n{\"id\":2,\"q\":\"keep\",\"answer\":\"none\"}\n"
        );
        let (code, out, err) =
            run_args(&["repair", &rec, "--patches", &patch, "--no-add", "--dry-run"]);
        assert_eq!(code, 0, "{err}");
        let stopped = concat!(
            "would repair 1 record of 2 (0 already said so, 0 not found, ",
            "0 of several records, 2 fields refused)\n  1 q: \"old\" -> \"new\"\n"
        );
        assert_eq!(out, stopped);
        // Each refusal is named with the patch file and line that asked for it and the field the
        // record has that it is close to, on the channel that never spoils the records.
        assert_eq!(
            err,
            format!(
                "refused: {{\"id\":1}} has no field explaintion (line 1 of {patch}), and the record has explanation\nrefused: {{\"id\":2}} has no field answer (line 2 of {patch})\n"
            )
        );
        let v = json_of(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--no-add",
            "--dry-run",
            "--json",
        ]);
        assert_eq!(
            v["refused"],
            serde_json::json!([
                {
                    "key": {"id": 1}, "field": "explaintion", "patch_line": 1,
                    "patch": patch, "near": "explanation"
                },
                {
                    "key": {"id": 2}, "field": "answer", "patch_line": 2,
                    "patch": patch, "near": null
                },
            ]),
            "{v}"
        );
        assert_eq!(
            v["changes"],
            serde_json::json!([{"line": 1, "key": {"id": 1}, "fields": [
                {"field": "q", "before": "old", "after": "new", "added": false, "removed": false}
            ]}]),
            "{v}"
        );
        // A field the round refused is not a move the records made, so the shape stays as it was.
        assert_eq!(v["added_fields"], serde_json::json!([]), "{v}");
        let (code, out, _) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--no-add",
            "--in-place",
        ]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("rec.jsonl")).unwrap(),
            "{\"id\":1,\"q\":\"new\",\"explanation\":\"e\"}\n{\"id\":2,\"q\":\"keep\"}\n",
            "the record keeps the fields it has and gains none"
        );
        let (code, _, err) =
            run_args(&["repair", &rec, "--patches", &patch, "--no-add", "--verify"]);
        assert_eq!(code, 0, "{err}");
        // Asked without the rule, the same file disagrees about both fields, which is what makes the
        // pairing worth having: the rule of the run is the rule of the check after it.
        let (code, out, _) = run_args(&["repair", &rec, "--patches", &patch, "--verify"]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(
            out,
            format!(
                "2 corrections checked against {rec}\n  still disagrees: {{\"id\":1}}\n  still disagrees: {{\"id\":2}}\n"
            )
        );
        // An undo writes back values the file really did hold, so the rule about patches says
        // nothing about it, and a run given both cannot say what the caller meant.
        let (code, _, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--no-add",
            "--revert",
            &led,
        ]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("--no-add speaks of a patch"), "{err}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("rec.jsonl")).unwrap(),
            "{\"id\":1,\"q\":\"new\",\"explanation\":\"e\"}\n{\"id\":2,\"q\":\"keep\"}\n",
            "a refused run writes nothing"
        );
    }

    /// `--protect` is how a campaign says a column is a person's to decide: the answer key of a
    /// paper is not what a generated round gets to rewrite, and the run names the lines that tried.
    #[test]
    fn repair_protects_the_fields_a_campaign_decided() {
        let d = tempfile::tempdir().unwrap();
        let was = concat!(
            "{\"id\":1,\"q\":\"old\",\"answer\":\"A\"}\n",
            "{\"id\":2,\"q\":\"keep\",\"answer\":\"B\"}\n",
        );
        let rec = file(&d, "rec.jsonl", was.as_bytes());
        let patch = file(
            &d,
            "p.jsonl",
            concat!(
                "{\"id\":1,\"q\":\"new\",\"answer\":\"C\"}\n",
                "{\"id\":2,\"answer\":\"D\"}\n",
            )
            .as_bytes(),
        );
        let led = format!("{}/l.jsonl", d.path().display());
        let (code, out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--protect",
            "answer",
            "--in-place",
            "--ledger",
            &led,
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(
            out.contains(", 2 fields protected, verified)"),
            "the summary counts what the rule kept back: {out}"
        );
        let one = format!("kept: {{\"id\":1}} holds answer as it is (line 1 of {patch})");
        let two = format!("kept: {{\"id\":2}} holds answer as it is (line 2 of {patch})");
        assert_eq!(err, format!("{one}\n{two}\n"));
        assert_eq!(
            std::fs::read_to_string(d.path().join("rec.jsonl")).unwrap(),
            concat!(
                "{\"id\":1,\"q\":\"new\",\"answer\":\"A\"}\n",
                "{\"id\":2,\"q\":\"keep\",\"answer\":\"B\"}\n",
            ),
            "the wording is repaired and the key is left to the person who decides it"
        );
        // A ledger records what the file held before a run wrote it, and a protected field was
        // never written, so an undo holds no old value of one to leak back into the file.
        let wrote = std::fs::read_to_string(d.path().join("l.jsonl")).unwrap();
        assert!(!wrote.contains("answer"), "{wrote}");
        let (code, out, _) = run_args(&[
            "repair",
            "--revert",
            &led,
            "--in-place",
            "--protect",
            "answer",
        ]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(std::fs::read_to_string(&rec).unwrap(), was);
        // The check after a run is asked under the same rule, or it blames the file for the very
        // field the run was told to leave alone. Here the undo went further than the check knew.
        let (code, out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--protect",
            "answer",
            "--verify",
        ]);
        assert_eq!(
            code, 1,
            "the repaired question was restored, so only it disagrees: {out} {err}"
        );
        assert!(out.contains("{\"id\":1}"), "{out}");
        assert!(!out.contains("{\"id\":2}"), "{out}");
        let (code, out, _) = run_args(&["repair", &rec, "--patches", &patch, "--verify"]);
        assert_eq!(code, 1, "{out}");
        let head = format!("2 corrections checked against {rec}");
        let both = "  still disagrees: {\"id\":1}\n  still disagrees: {\"id\":2}\n";
        assert_eq!(out, format!("{head}\n{both}"));
        let v = json_of(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--protect",
            "answer, answer",
            "--dry-run",
            "--json",
        ]);
        assert_eq!(v["protect"], serde_json::json!(["answer"]), "{v}");
        assert_eq!(v["refused"], serde_json::json!([]), "{v}");
        assert_eq!(
            v["protected"],
            serde_json::json!([
                {"key": {"id": 1}, "field": "answer", "patch_line": 1, "patch": patch},
                {"key": {"id": 2}, "field": "answer", "patch_line": 2, "patch": patch},
            ]),
            "{v}"
        );
        assert_eq!(
            v["changes"],
            serde_json::json!([{"line": 1, "key": {"id": 1}, "fields": [
                {"field": "q", "before": "old", "after": "new", "added": false, "removed": false}
            ]}]),
            "a protected field is a refusal and never a change"
        );
    }

    /// `--strict` is how a campaign says a round that wrote less than it was handed is a round that
    /// failed: the report has always said so, and a nightly job needs to be told in its code.
    #[test]
    fn repair_a_strict_run_fails_on_the_corrections_it_could_not_write() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(
            &d,
            "rec.jsonl",
            concat!(
                "{\"id\":1,\"q\":\"old\",\"explanation\":\"e\"}\n",
                "{\"id\":2,\"q\":\"keep\"}\n",
            )
            .as_bytes(),
        );
        // One line of this patch misspells a field the record has, and one names a record the file
        // does not hold at all.
        let patch = file(
            &d,
            "p.jsonl",
            concat!(
                "{\"id\":1,\"q\":\"new\",\"explaintion\":\"typo\"}\n",
                "{\"id\":9,\"q\":\"never there\"}\n",
            )
            .as_bytes(),
        );
        let (code, _, err) = run_args(&["repair", &rec, "--patches", &patch, "--dry-run"]);
        assert_eq!(code, 0, "{err}");
        assert!(err.contains("not found: {\"id\":9}"), "{err}");
        // Without the rule the misspelling would be written as a new column, so the key the file
        // lacks is the only finding this run has — and one finding is enough under --strict.
        let (code, _, err) =
            run_args(&["repair", &rec, "--patches", &patch, "--dry-run", "--strict"]);
        assert_eq!(code, 1, "a key the file does not hold: {err}");
        // The pairing a campaign wants: --no-add makes the typo a refusal rather than a column none
        // of the records ever had, and --strict makes the refusal fail the job.
        let (code, _, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--no-add",
            "--dry-run",
            "--strict",
        ]);
        assert_eq!(code, 1, "{err}");
        assert!(
            err.contains("refused: {\"id\":1} has no field explaintion"),
            "{err}"
        );
        // A field the run was told to hold back is not a finding, because holding it is what the run
        // was asked to do; the same patch under --protect is a clean round.
        let held = file(
            &d,
            "held.jsonl",
            "{\"id\":1,\"q\":\"new\",\"answer\":\"C\"}\n{\"id\":2,\"q\":\"keep\"}\n".as_bytes(),
        );
        let (code, _, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &held,
            "--protect",
            "answer",
            "--dry-run",
            "--strict",
        ]);
        assert_eq!(
            code, 0,
            "a protected field is the rule, not the patch: {err}"
        );
        assert!(err.contains("kept: {\"id\":1} holds answer"), "{err}");
        // A round that answers every correction is clean under strict, and it writes.
        let led = format!("{}/l.jsonl", d.path().display());
        let good = file(
            &d,
            "good.jsonl",
            "{\"id\":1,\"q\":\"new\"}\n{\"id\":2,\"q\":\"changed\"}\n".as_bytes(),
        );
        let (code, out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &good,
            "--in-place",
            "--ledger",
            &led,
            "--strict",
        ]);
        assert_eq!(code, 0, "{out} {err}");
        // The same ledger put back over a file that lost a record since: the undo writes the half it
        // can and says nothing else did, which is the silence strict is for.
        file(&d, "rec.jsonl", "{\"id\":2,\"q\":\"changed\"}\n".as_bytes());
        let (code, out, err) = run_args(&["repair", &rec, "--revert", &led, "--in-place"]);
        assert_eq!(code, 0, "{out} {err}");
        assert!(out.contains("1 not found"), "{out}");
        let (code, out, err) =
            run_args(&["repair", &rec, "--revert", &led, "--in-place", "--strict"]);
        assert_eq!(code, 1, "{out} {err}");
    }

    /// Several files asked the same question are one run: a key a sibling holds is nothing this file
    /// is to be blamed for, and a correction no file of the run holds is the run's own finding.
    #[test]
    fn repair_a_strict_run_across_a_folder_blames_only_the_files_that_refused() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.jsonl", "{\"id\":1,\"q\":\"old\"}\n".as_bytes());
        let b = file(&d, "b.jsonl", "{\"id\":2,\"q\":\"old\"}\n".as_bytes());
        // Every key of the patch lives in one of the two files, so no file of the run refused a thing.
        let both = file(
            &d,
            "both.jsonl",
            "{\"id\":1,\"q\":\"new\"}\n{\"id\":2,\"q\":\"fixed\"}\n".as_bytes(),
        );
        let camp = format!("{}/camp.jsonl", d.path().display());
        let (code, out, err) = run_args(&[
            "repair",
            &a,
            &b,
            "--patches",
            &both,
            "--in-place",
            "--ledger",
            &camp,
            "--strict",
        ]);
        assert_eq!(code, 0, "{out} {err}");
        assert!(
            out.contains("2 records files: 2 took a change or already had it"),
            "{out}"
        );
        // One field of one file is refused this time, which is a finding for the run even though the
        // folder was put back otherwise.
        let typo = file(
            &d,
            "typo.jsonl",
            "{\"id\":1,\"q\":\"x\",\"explaintion\":\"e\"}\n{\"id\":2,\"q\":\"y\"}\n".as_bytes(),
        );
        let (code, out, err) = run_args(&[
            "repair",
            &a,
            &b,
            "--patches",
            &typo,
            "--no-add",
            "--in-place",
            "--strict",
        ]);
        assert_eq!(code, 1, "{out} {err}");
        assert!(
            out.contains(", 1 correction the records would not take"),
            "{out}"
        );
        // A campaign put back the way it was written: the whole folder from the one ledger, with the
        // same rule about what counts as a finding.
        let (code, out, err) = run_args(&[
            "repair",
            "--revert",
            &camp,
            "--all-files",
            "--in-place",
            "--strict",
        ]);
        assert_eq!(code, 0, "{out} {err}");
        assert!(out.contains("2 records files:"), "{out}");
    }

    /// A campaign folder of records files where nothing needed changing says so once per file, and the
    /// findings the run has are what a person reads afterwards. `--quiet` keeps the report of a file that
    /// wrote a correction or found one to complain about and says nothing of the rest, while the run still
    /// names the correction no file of it holds and moves no exit code.
    #[test]
    fn repair_a_quiet_run_says_nothing_about_a_file_that_had_nothing_to_say() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let one = file(
            &d,
            "one.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n",
        );
        let two = file(&d, "two.jsonl", b"{\"id\":3,\"q\":\"c\"}\n");
        let three = file(&d, "three.jsonl", b"{\"id\":4,\"q\":\"d\"}\n");
        let patch = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"q\":\"A\"}\n{\"id\":3,\"q\":\"C\"}\n{\"id\":9,\"q\":\"Z\"}\n",
        );
        // Every file of the folder is read, so every one of them reports — the third included, which holds
        // none of the keys and so had nothing to change.
        let (code, out, err) = run_args(&[
            "repair",
            &one,
            &two,
            &three,
            "--patches",
            &patch,
            "--dry-run",
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains(&format!("{three}: would repair")), "{out}");
        assert!(
            out.contains("no file of this run holds: {\"id\":9}"),
            "a key no file of the run holds is the run's own finding: {out}"
        );
        // Quiet is the same run with the no-op left out of it: the two files with a change to describe
        // speak, the one without is passed over, and the run still answers once for the key it has no
        // record of anywhere.
        let (code, out, err) = run_args(&[
            "repair",
            &one,
            &two,
            &three,
            "--patches",
            &patch,
            "--dry-run",
            "--quiet",
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(
            out.contains(&format!("{one}: would repair 1 record")),
            "{out}"
        );
        assert!(
            out.contains(&format!("{two}: would repair 1 record")),
            "{out}"
        );
        assert!(!out.contains(&format!("{three}:")), "{out}");
        assert!(out.contains("no file of this run holds"), "{out}");
        assert!(out.contains("3 records files:"), "{out}");
        // A correction written by no file of the run is a correction the round left unwritten, which is
        // what --strict exists to fail on, and quiet has no bearing on the code.
        let (code, out, err) = run_args(&[
            "repair",
            &one,
            &two,
            &three,
            "--patches",
            &patch,
            "--dry-run",
            "--quiet",
            "--strict",
        ]);
        assert_eq!(code, 1, "a correction written nowhere: {out} {err}");
        assert!(out.contains(", 1 correction none of them holds"), "{out}");
        // A machine record is not a report, so --json answers for every file of the run whatever quiet was
        // asked of the same run.
        let (code, out, _) = run_args(&[
            "repair",
            &one,
            &two,
            &three,
            "--patches",
            &patch,
            "--dry-run",
            "--json",
            "--quiet",
        ]);
        assert_eq!(code, 0);
        assert_eq!(out.matches("\"file\":").count(), 3, "{out}");
        // One file keeps the same rule, and the two halves of it show here: a file that already says what
        // its correction says is silent, and a file that lacks a key no sibling holds still says so.
        let done = file(&d, "done.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let small = file(&d, "small.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let (code, out, err) =
            run_args(&["repair", &done, "--patches", &small, "--dry-run", "--quiet"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "", "a file that agrees has nothing to say: {out}");
        let (code, out, err) =
            run_args(&["repair", &one, "--patches", &patch, "--dry-run", "--quiet"]);
        assert_eq!(code, 0, "{err}");
        assert!(
            out.contains("2 not found"),
            "with no sibling to answer for them these are this file's news: {out}"
        );
        // A check of a file that agrees is the same silence, and a check that disagrees is still said.
        let (code, out, err) =
            run_args(&["repair", &done, "--patches", &small, "--verify", "--quiet"]);
        assert_eq!(code, 0, "{out} {err}");
        assert_eq!(out, "", "a clean check has nothing to report: {out}");
        let (code, out, err) =
            run_args(&["repair", &one, "--patches", &small, "--verify", "--quiet"]);
        assert_eq!(code, 1, "{out} {err}");
        assert!(out.contains("still disagrees"), "{out}");
        // A write of a folder is what a campaign is run for: the files it put right are named, the one it
        // left alone is not, and the file it left alone is the file it left alone.
        let camp = format!("{}/camp.jsonl", d.path().display());
        let (code, out, err) = run_args(&[
            "repair",
            &one,
            &two,
            &three,
            "--patches",
            &patch,
            "--in-place",
            "--quiet",
            "--ledger",
            &camp,
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out.matches(": repaired ").count(), 2, "{out}");
        assert_eq!(read("three.jsonl"), "{\"id\":4,\"q\":\"d\"}\n");
        // The undo of the round speaks the same way, because it is the same per-file report with the same
        // rule about what a file has to say for itself.
        let (code, out, err) = run_args(&[
            "repair",
            "--revert",
            &camp,
            "--all-files",
            "--in-place",
            "--quiet",
        ]);
        assert_eq!(code, 0, "{out} {err}");
        assert_eq!(out.matches(": restored ").count(), 2, "{out}");
        assert_eq!(
            read("one.jsonl"),
            "{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n"
        );
        assert_eq!(read("two.jsonl"), "{\"id\":3,\"q\":\"c\"}\n");
    }

    /// `--write-only` is the same protection read from the other side, which is the one that still
    /// holds when a corpus grows a column nobody thought to name: a patch of whole records says more
    /// than the round was asked to change.
    #[test]
    fn repair_writes_only_the_fields_a_campaign_named() {
        let d = tempfile::tempdir().unwrap();
        let was = concat!(
            "{\"id\":1,\"q\":\"old\",\"answer\":\"A\",\"note\":\"n1\"}\n",
            "{\"id\":2,\"q\":\"keep\",\"answer\":\"B\"}\n",
        );
        let rec = file(&d, "rec.jsonl", was.as_bytes());
        let patch = file(
            &d,
            "p.jsonl",
            concat!(
                "{\"id\":1,\"q\":\"new\",\"answer\":\"C\",\"note\":\"n2\"}\n",
                "{\"id\":2,\"q\":\"fixed\"}\n",
            )
            .as_bytes(),
        );
        // Two columns are asked for and a third is in the patch: only the named ones are changes, and
        // the list itself travels in the report, because a campaign reads the JSON weeks later.
        let v = json_of(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--write-only",
            "q, note",
            "--dry-run",
            "--json",
        ]);
        assert_eq!(v["write_only"], serde_json::json!(["q", "note"]), "{v}");
        assert_eq!(
            v["protected"],
            serde_json::json!([
                {"key": {"id": 1}, "field": "answer", "patch_line": 1, "patch": patch},
            ]),
            "a column outside the list is a refusal and never a change"
        );
        assert_eq!(
            v["changes"],
            serde_json::json!([
                {"line": 1, "key": {"id": 1}, "fields": [
                    {"field": "q", "before": "old", "after": "new", "added": false, "removed": false},
                    {"field": "note", "before": "n1", "after": "n2", "added": false, "removed": false},
                ]},
                {"line": 2, "key": {"id": 2}, "fields": [
                    {"field": "q", "before": "keep", "after": "fixed", "added": false, "removed": false},
                ]},
            ]),
            "{v}"
        );
        // A column named by both lists is held, since the stricter claim is about the file itself and
        // the looser one is only about which patches to honour.
        let v = json_of(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--write-only",
            "q,answer",
            "--protect",
            "answer",
            "--dry-run",
            "--json",
        ]);
        assert_eq!(
            v["protected"],
            serde_json::json!([
                {"key": {"id": 1}, "field": "answer", "patch_line": 1, "patch": patch},
                {"key": {"id": 1}, "field": "note", "patch_line": 1, "patch": patch},
            ]),
            "the answer is held by both rules and the note by neither list naming it"
        );
        assert_eq!(
            v["changes"],
            serde_json::json!([
                {"line": 1, "key": {"id": 1}, "fields": [
                    {"field": "q", "before": "old", "after": "new", "added": false, "removed": false},
                ]},
                {"line": 2, "key": {"id": 2}, "fields": [
                    {"field": "q", "before": "keep", "after": "fixed", "added": false, "removed": false},
                ]},
            ]),
            "{v}"
        );
        assert_eq!(
            std::fs::read_to_string(&rec).unwrap(),
            was,
            "a dry run writes nothing"
        );
        let led = format!("{}/l.jsonl", d.path().display());
        let (code, out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--write-only",
            "q",
            "--in-place",
            "--ledger",
            &led,
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(
            out.contains(", 2 fields protected, verified)"),
            "the summary counts what the list kept back: {out}"
        );
        let one = format!("kept: {{\"id\":1}} holds answer as it is (line 1 of {patch})");
        let two = format!("kept: {{\"id\":1}} holds note as it is (line 1 of {patch})");
        assert_eq!(err, format!("{one}\n{two}\n"));
        assert_eq!(
            std::fs::read_to_string(&rec).unwrap(),
            concat!(
                "{\"id\":1,\"q\":\"new\",\"answer\":\"A\",\"note\":\"n1\"}\n",
                "{\"id\":2,\"q\":\"fixed\",\"answer\":\"B\"}\n",
            ),
            "the question is repaired and the two columns outside the list are as they were"
        );
        // The ledger is what an undo reads, so a column the list kept back has no old value in it to
        // leak back into the file.
        let wrote = std::fs::read_to_string(d.path().join("l.jsonl")).unwrap();
        assert!(
            !wrote.contains("answer") && !wrote.contains("note"),
            "{wrote}"
        );
        // The proof of the write is asked under the same list, or it blames the file for the columns
        // the run was told to leave alone.
        let (code, out, _) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--verify",
            "--write-only",
            "q",
        ]);
        assert_eq!(code, 0, "{out}");
        let (code, out, _) = run_args(&["repair", &rec, "--patches", &patch, "--verify"]);
        assert_eq!(
            code, 1,
            "the list is the only reason the file agrees: {out}"
        );
        assert!(
            out.contains("still disagrees: {\"id\":1}")
                && !out.contains("still disagrees: {\"id\":2}"),
            "{out}"
        );
    }

    /// Requests that cannot be what the caller meant are refused before anything is written.
    #[test]
    fn repair_refuses_a_request_it_cannot_answer() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(&d, "rec.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let patch = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"b\"}\n");
        let two = file(&d, "two.jsonl", b"{\"id\":2,\"q\":\"c\"}\n");
        let out = format!("{}/out.jsonl", d.path().display());
        let led = file(
            &d,
            "led.jsonl",
            b"{\"at\":1,\"file\":\"rec.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"b\",\"added\":false}]}\n",
        );
        for args in [
            vec!["repair", &rec],
            vec!["repair", &rec, "--patches", &patch, "--dry-run", "-o", &out],
            vec!["repair", &rec, "--patches", &patch, "--ledger", &led],
            // Several files cannot be written by one output, nor printed as though they were one
            // stream, which is what each of these two asks of the run.
            vec!["repair", &rec, &two, "--patches", &patch],
            vec!["repair", &rec, &two, "--patches", &patch, "-o", &out],
            vec!["repair", &rec, "--patches", &patch, "--key", ","],
            vec!["repair", &rec, "--patches", &patch, "--revert", &led],
            vec!["repair", &rec, "--revert", &led, "--key", "id"],
            vec!["repair", &rec, "--patches", &patch, "--json"],
            vec!["repair", &rec, "--patches", &patch, "--protect", ","],
            vec!["repair", &rec, "--patches", &patch, "--write-only", ","],
        ] {
            let (code, _, err) = run_args(&args);
            assert_eq!(code, 2, "{args:?}: {err}");
        }
        assert_eq!(
            std::fs::read_to_string(d.path().join("rec.jsonl")).unwrap(),
            "{\"id\":1,\"q\":\"a\"}\n",
            "a refused run writes nothing"
        );
        assert!(!d.path().join("out.jsonl").exists());
        // The same file named twice is one file rather than a request the run cannot answer, the way a
        // patch file a pattern and its own name both match is read once.
        let (code, report, err) =
            run_args(&["repair", &rec, &rec, "--patches", &patch, "--dry-run"]);
        assert_eq!(code, 0, "{err}");
        assert!(report.starts_with("would repair 1 record of 1"), "{report}");
    }

    /// A campaign's ledgers are read back on their own, so its rounds are judged by what they
    /// recorded rather than by what the person running it remembers naming.
    #[test]
    fn ledger_audits_the_rounds_a_campaign_wrote() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(
            &d,
            "rec.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\",\"x\":9}\n",
        );
        let p1 = file(&d, "p1.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let p2 = file(
            &d,
            "p2.jsonl",
            b"{\"id\":1,\"q\":\"AA\",\"n\":1}\n{\"id\":2,\"x\":\"!\"}\n",
        );
        let l1 = file(&d, "l1.jsonl", b"");
        let l2 = file(&d, "l2.jsonl", b"");
        for (p, l) in [(&p1, &l1), (&p2, &l2)] {
            let (code, _, err) =
                run_args(&["repair", &rec, "--patches", p, "--ledger", l, "--in-place"]);
            assert_eq!(code, 0, "{err}");
        }
        let (code, out, err) = run_args(&["ledger", &l1, &l2]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            out.lines()
                .filter(|l| l.starts_with('“') && l.contains("record"))
                .count(),
            2,
            "{out}"
        );
        for want in [
            "key: id",
            "fields: q 1",
            "fields: n 1 (1 added), q 1, x 1",
            "(there,",
        ] {
            assert!(out.contains(want), "{out}");
        }
        let v = json_of(&["ledger", &l2, "--json"]);
        assert_eq!(
            (
                v["entries"].as_u64(),
                v["records"].as_u64(),
                v["changes"].as_u64()
            ),
            (Some(2), Some(2), Some(3)),
            "{v}"
        );
        assert_eq!(v["repeated"], 0);
        assert_eq!(v["key"], serde_json::json!(["id"]));
        assert!(
            v["file"].as_str().is_some_and(|f| f.ends_with("rec.jsonl")),
            "{v}"
        );
        assert_eq!(v["there"], true);
        assert_eq!(v["refused"], serde_json::json!([]));
        let fields = v["fields"].as_array().unwrap().clone();
        // A field whose value is the single character ! is a change of text, not a removal, which
        // is what the flag in the ledger says and the marker alone could not.
        assert_eq!(
            fields
                .iter()
                .map(|f| (
                    f["field"].as_str().unwrap(),
                    f["added"].as_u64(),
                    f["removed"].as_u64()
                ))
                .collect::<Vec<_>>(),
            vec![
                ("n", Some(1), Some(0)),
                ("q", Some(0), Some(0)),
                ("x", Some(0), Some(0))
            ]
        );
        // An undo that takes a field out marks it, so the round that follows can be checked.
        let l3 = format!("{}/l3.jsonl", d.path().display());
        let (code, _, err) = run_args(&[
            "repair",
            &rec,
            "--revert",
            &l2,
            "--ledger",
            &l3,
            "--in-place",
        ]);
        assert_eq!(code, 0, "{err}");
        let back = json_of(&["ledger", &l3, "--json"]);
        assert_eq!(back["fields"][0]["field"], "n");
        assert_eq!(back["fields"][0]["removed"], 1, "{out}");
        // A ledger with nothing in it says so and exits 1; a file that is not there exits 2.
        let empty = file(&d, "empty.jsonl", b"");
        let (code, out, _) = run_args(&["ledger", &empty]);
        assert_eq!(code, 1);
        assert!(out.contains("0 entries, 0 records, 0 changes"), "{out}");
        assert!(out.contains("the ledger does not say"), "{out}");
        let (code, _, err) = run_args(&["ledger", &format!("{}/nosuch.jsonl", d.path().display())]);
        assert_eq!((code, err.contains("nosuch.jsonl")), (2, true), "{err}");
        // The lines a repair refuses to apply are reported here, which is what a cleanup needs.
        let rough = file(
            &d,
            "rough.jsonl",
            b"{\"at\":5,\"file\":\"rec.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"A\",\"added\":false,\"gone\":false}]}\n\
              not a record\n",
        );
        let (code, out, _) = run_args(&["ledger", &rough]);
        assert_eq!(code, 0);
        assert!(
            out.contains("unreadable: line 2 is not a JSON object"),
            "{out}"
        );
        let (code, _, _) = run_args(&["repair", &rec, "--revert", &rough]);
        assert_eq!(code, 2, "the same line stops an undo");
    }

    /// The other half of a campaign's housekeeping: several rounds folded into one file that an undo
    /// reads in their place, which is what lets the round files be archived together.
    #[test]
    fn ledger_merges_a_campaign_into_one_round() {
        let d = tempfile::tempdir().unwrap();
        let first = b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\",\"x\":9}\n";
        let rec = file(&d, "rec.jsonl", first);
        let p1 = file(&d, "p1.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let p2 = file(
            &d,
            "p2.jsonl",
            b"{\"id\":1,\"q\":\"AA\",\"n\":1}\n{\"id\":2,\"x\":\"!\"}\n",
        );
        let l1 = file(&d, "l1.jsonl", b"");
        let l2 = file(&d, "l2.jsonl", b"");
        for (n, (p, l)) in [(&p1, &l1), (&p2, &l2)].into_iter().enumerate() {
            if n > 0 {
                // Keep the two rounds in different milliseconds so their order does not depend on
                // how fast the machine runs the first repair.
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let (code, _, err) =
                run_args(&["repair", &rec, "--patches", p, "--ledger", l, "--in-place"]);
            assert_eq!(code, 0, "{err}");
        }
        let all = format!("{}/all.jsonl", d.path().display());
        // An option that writes a file names it first.
        let (code, _, err) = run_args(&["ledger", &l1, &l2, "--merge"]);
        assert_eq!((code, err.contains("-o OUT")), (2, true), "{err}");
        let (code, out, err) = run_args(&["ledger", &l1, &l2, "--merge", "-o", &all]);
        assert_eq!(code, 0, "{err}");
        for want in [
            "merged 2 ledgers, 2 records, 3 changes",
            "from: ",
            "key: id",
            "folded: 1 record changed again",
        ] {
            assert!(out.contains(want), "{out}");
        }
        assert!(
            out.lines()
                .any(|l| l.starts_with("  undo with:") && l.ends_with("all.jsonl --in-place")),
            "{out}"
        );
        // One records file is not a folder, and a line naming "the rounds of" nothing reads as though a
        // member of the campaign had no name at all.
        assert!(
            !out.contains("also holds the rounds of"),
            "a merge of one file names no rest: {out}"
        );
        let v = json_of(&["ledger", &all, "--json"]);
        assert_eq!(
            (
                v["entries"].as_u64(),
                v["records"].as_u64(),
                v["changes"].as_u64()
            ),
            (Some(2), Some(2), Some(3)),
            "{v}"
        );
        // The rounds it folded, in the order they were written, and nothing guessed about them.
        let more = format!("{}/more.jsonl", d.path().display());
        let v = json_of(&["ledger", &l2, &l1, "--merge", "-o", &more, "--json"]);
        assert_eq!(v["folded"], 1, "{v}");
        assert_eq!(v["records"], 2, "{v}");
        let from = v["from"].as_array().unwrap().clone();
        assert!(
            from.len() == 2
                && from[0].as_str().is_some_and(|f| f.ends_with("l1.jsonl"))
                && from[1].as_str().is_some_and(|f| f.ends_with("l2.jsonl")),
            "{v}"
        );
        // One file puts the whole campaign back, byte for byte as the rounds together did.
        let (code, _, err) = run_args(&["repair", &rec, "--revert", &all, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            std::fs::read(&rec).unwrap(),
            first,
            "one undo ends the campaign"
        );
        // A merge does not eat a round it was given, and it does not quietly replace one.
        let (code, _, err) = run_args(&["ledger", &l1, "--merge", "-o", &l1]);
        assert_eq!(
            (code, err.contains("one of the ledgers")),
            (2, true),
            "{err}"
        );
        let (code, _, err) = run_args(&["ledger", &l1, &l2, "--merge", "-o", &all]);
        assert_eq!((code, err.contains("--force")), (2, true), "{err}");
        assert_eq!(
            std::fs::read(&rec).unwrap(),
            first,
            "a refused merge writes nothing"
        );
        // Rounds that repaired two different files fold into one ledger that still says where each
        // entry came from, so an undo writes one file and names the one it left standing. Two records
        // of one key in two files are two records: read as one they either write the other file's
        // value here or stop for being keyed alike.
        let other = file(&d, "other.jsonl", b"{\"id\":1,\"q\":\"solo\"}\n");
        let p3 = file(&d, "p3.jsonl", b"{\"id\":1,\"q\":\"OTHER\"}\n");
        let l3 = file(&d, "l3.jsonl", b"");
        let (code, _, err) = run_args(&[
            "repair",
            &other,
            "--patches",
            &p3,
            "--ledger",
            &l3,
            "--in-place",
        ]);
        assert_eq!(code, 0, "{err}");
        let m = format!("{}/m.jsonl", d.path().display());
        let v = json_of(&["ledger", &l1, &l3, "--merge", "-o", &m, "--json"]);
        assert_eq!(
            (
                v["records"].as_u64(),
                v["files"].as_array().map(Vec::len),
                v["folded"].as_u64()
            ),
            (Some(2), Some(2), Some(0)),
            "{v}"
        );
        let (code, _, err) = run_args(&["repair", &rec, "--patches", &p1, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        let (code, _, err) = run_args(&["repair", &rec, "--revert", &m, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert!(err.contains("other.jsonl"), "{err}");
        assert_eq!(
            std::fs::read(&rec).unwrap(),
            first,
            "the round of the other file is not folded in"
        );
        assert_eq!(
            std::fs::read(&other).unwrap(),
            b"{\"id\":1,\"q\":\"OTHER\"}\n",
            "one undo writes one file"
        );
    }

    /// The campaign-scale question an audit of a round cannot ask, because a round is judged by what it
    /// recorded: after every round ran, does each file still say what the last of them left there?
    #[test]
    fn ledger_files_asks_whether_each_file_still_says_that() {
        let d = tempfile::tempdir().unwrap();
        let a = file(
            &d,
            "a.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n",
        );
        let b = file(&d, "b.jsonl", b"{\"id\":1,\"q\":\"c\"}\n");
        let p1 = file(
            &d,
            "p1.jsonl",
            b"{\"id\":1,\"q\":\"A\"}\n{\"id\":2,\"q\":\"B\"}\n",
        );
        let l1 = file(&d, "l1.jsonl", b"");
        let (code, _, err) = run_args(&[
            "repair",
            &a,
            &b,
            "--patches",
            &p1,
            "--in-place",
            "--ledger",
            &l1,
        ]);
        assert_eq!(code, 0, "{err}");
        // A second round wrote the record the first one also wrote, so the file is asked the newer
        // value: the older one is what an undo returns to, not what a reconciliation expects.
        let p2 = file(&d, "p2.jsonl", b"{\"id\":1,\"q\":\"LAST\"}\n");
        let l2 = file(&d, "l2.jsonl", b"");
        let (code, _, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &p2,
            "--in-place",
            "--ledger",
            &l2,
        ]);
        assert_eq!(code, 0, "{err}");
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files"]);
        assert_eq!(code, 0, "{out}");
        for want in [
            "a.jsonl”: 2 rounds, 3 entries, 2 records, 3 changes — holds what its rounds left",
            "b.jsonl”: 1 round, 1 entry, 1 record, 1 change — holds what its rounds left",
            "2 records files: 2 hold what their rounds left",
        ] {
            assert!(out.contains(want), "{out}");
        }
        // A hand edit after the campaign is drift, and a file that went away is not a clean round.
        std::fs::write(
            &a,
            b"{\"id\":1,\"q\":\"LAST\"}\n{\"id\":2,\"q\":\"HACKED\"}\n",
        )
        .unwrap();
        std::fs::remove_file(&b).unwrap();
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files"]);
        assert_eq!(code, 1, "{out}");
        for want in [
            "a.jsonl”: 2 rounds, 3 entries, 2 records, 3 changes — 1 record says otherwise",
            // Named with the value on each side, because the key says a record moved and the two values
            // say who moved it: `HACKED` where the round left `B` is a hand edit, not an older copy.
            "  says otherwise: {\"id\":2} q: \"HACKED\", not \"B\"",
            "b.jsonl”: 1 round, 1 entry, 1 record, 1 change — the file is not there",
            "2 records files: 0 hold what their rounds left, 1 do not, 1 not there",
        ] {
            assert!(out.contains(want), "{out}");
        }
        // A record the rounds wrote is one the file may not be missing, even when what it holds now is
        // a record of its own.
        std::fs::write(&b, b"{\"id\":9,\"q\":\"c\"}\n").unwrap();
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files"]);
        assert_eq!(code, 1, "{out}");
        assert!(
            out.contains("b.jsonl”: 1 round, 1 entry, 1 record, 1 change — 1 not in the file"),
            "{out}"
        );
        assert!(out.contains("  not in the file: {\"id\":1}"), "{out}");
        let rows: Vec<serde_json::Value> = run_args(&["ledger", &l1, &l2, "--files", "--json"])
            .1
            .lines()
            .map(|l| serde_json::from_str(l).expect("one record per file"))
            .collect();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(
            (
                rows[0]["rounds"].as_u64(),
                rows[0]["entries"].as_u64(),
                rows[0]["records"].as_u64(),
                rows[0]["changes"].as_u64()
            ),
            (Some(2), Some(3), Some(2), Some(3)),
            "{rows:?}"
        );
        assert_eq!(rows[0]["says_otherwise"], serde_json::json!(["{\"id\":2}"]));
        // The same values the report prints are in the record, which is what lets a scheduled job say
        // what drifted rather than that something did.
        assert_eq!(
            rows[0]["drift"],
            serde_json::json!([{
                "key": { "id": 2 },
                "field": "q",
                "says": "\"HACKED\"",
                "meant": "\"B\"",
            }]),
            "{rows:?}"
        );
        assert_eq!(rows[0]["not_in_file"], serde_json::json!([]));
        assert_eq!(rows[1]["there"], serde_json::Value::Bool(true));
        assert_eq!(rows[1]["ok"], serde_json::Value::Bool(false));
        assert_eq!(rows[1]["says_otherwise"], serde_json::json!([]));
        assert_eq!(rows[1]["drift"], serde_json::json!([]));
        assert_eq!(rows[1]["not_in_file"], serde_json::json!(["{\"id\":1}"]));
        // A file that went away keeps its counts and gets no verdict, because there is no file to ask.
        std::fs::remove_file(&b).unwrap();
        let rows: Vec<serde_json::Value> = run_args(&["ledger", &l1, &l2, "--files", "--json"])
            .1
            .lines()
            .map(|l| serde_json::from_str(l).expect("one record per file"))
            .collect();
        assert_eq!(rows[1]["there"], serde_json::Value::Bool(false));
        assert!(rows[1].get("ok").is_none(), "{rows:?}");
        // One file is not a folder: the counts line belongs to a run with several to compare, and the
        // second round alone knows only the record it wrote, which the file still says.
        let (code, out, _) = run_args(&["ledger", &l2, "--files"]);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains("1 round, 1 entry, 1 record, 1 change"),
            "{out}"
        );
        assert!(!out.contains("records files:"), "{out}");
        // A file that says what the rounds found, rather than what the newest of them left, is a
        // campaign someone undid — a different finding from a value nobody wrote, because the answer is
        // to trust the ledger instead of rerunning the rounds.
        let (code, _, err) =
            run_args(&["repair", &a, "--revert", &l1, "--revert", &l2, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files"]);
        assert_eq!(code, 1, "{out}");
        assert!(
            out.contains(
                "a.jsonl”: 2 rounds, 3 entries, 2 records, 3 changes — \
                 2 records say otherwise; it says what the rounds found there"
            ),
            "{out}"
        );
        let rows: Vec<serde_json::Value> = run_args(&["ledger", &l1, &l2, "--files", "--json"])
            .1
            .lines()
            .map(|l| serde_json::from_str(l).expect("one record per file"))
            .collect();
        assert_eq!(rows[0]["undone"], serde_json::Value::Bool(true));
        // Restoring the drift keeps the finding a drift without that answer: the file now says a value
        // no round of the campaign ever wrote.
        std::fs::write(
            &a,
            b"{\"id\":1,\"q\":\"LAST\"}\n{\"id\":2,\"q\":\"HACKED\"}\n",
        )
        .unwrap();
        let (_, out, _) = run_args(&["ledger", &l1, &l2, "--files"]);
        assert!(
            !out.contains("it says what the rounds found there"),
            "{out}"
        );
        // A file that cannot be opened is a file this run cannot vouch for, which is a refusal rather
        // than a finding about what it says.
        std::fs::create_dir(&b).unwrap();
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files"]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains("it cannot be read"), "{out}");
        assert!(out.contains(", 1 refused"), "{out}");
        // A ledger whose entries name no file cannot be reconciled, which is what an undo of a whole
        // campaign says too, and the two modes of this command are one or the other.
        let rough = file(
            &d,
            "rough.jsonl",
            b"{\"at\":1,\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"z\"}]}\n",
        );
        let (code, _, err) = run_args(&["ledger", &rough, "--files"]);
        assert_eq!(
            (code, err.contains("name no records file")),
            (2, true),
            "{err}"
        );
        let (code, _, err) = run_args(&["ledger", &l1, "--files", "--merge", "-o", &l2]);
        assert_eq!((code, err.contains("choose which")), (2, true), "{err}");
        let (code, _, err) = run_args(&["ledger", &l1, "--files", "-o", &l2]);
        assert_eq!((code, err.contains("--merge")), (2, true), "{err}");
    }

    /// A records file kept packed is repaired where it stands, so the patch that answers its drift is
    /// named for the records inside it rather than for the container, and a plain patch reads back into
    /// the archive.
    #[test]
    fn ledger_patch_dir_names_a_packed_records_file_by_the_records_inside_it() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let before = b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n";
        let p = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"q\":\"A\"}\n{\"id\":2,\"q\":\"B\"}\n",
        );
        let packed = here("a.jsonl.gz");
        // The campaign's output is an archive, which is how a corpus is kept once it is big, and its
        // ledger names the records file by that path.
        let pack = |text: &[u8]| {
            let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            std::io::Write::write_all(&mut e, text).unwrap();
            std::fs::write(&packed, e.finish().unwrap()).unwrap();
        };
        pack(before);
        // The campaign runs on the archive itself, which is how a packed corpus is corrected without an
        // unpack step.
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) = run_args(&[
            "repair",
            &packed,
            "--patches",
            &p,
            "--in-place",
            "--ledger",
            &l,
        ]);
        assert_eq!(code, 0, "{err}");
        // An older copy of the archive went back in place afterwards, which is what the reconciliation
        // reads through the container and finds.
        pack(before);
        let cut = here("patches");
        let (code, out, _) = run_args(&["ledger", &l, "--files", "--patch-dir", &cut]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("  put 2 records back with:"), "{out}");
        // Named for the records, not the container: `a.patch.jsonl`, plain, because a patch whose name
        // promises a gzip holds no gzip.
        assert_eq!(
            std::fs::read_to_string(d.path().join("patches/a.patch.jsonl")).unwrap(),
            "{\"id\":1,\"q\":\"A\"}\n{\"id\":2,\"q\":\"B\"}\n"
        );
        // And it is read back by the run that writes into the archive, which leaves the campaign clean.
        let patch = here("patches/a.patch.jsonl");
        let (code, _, err) = run_args(&["repair", &packed, "--patches", &patch, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        let (code, out, _) = run_args(&["ledger", &l, "--files"]);
        assert_eq!(code, 0, "{out}");
    }

    /// The report of a folder that drifted whole is named twenty records deep and counted in full, but
    /// the patch is cut from what the rounds hold, not from what the report had room to say, and a
    /// composite key has to be carried whole because that is how --patch finds the record.
    #[test]
    fn ledger_patch_dir_carries_every_drifted_record_not_just_the_sample() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let mut before = String::new();
        let mut patch = String::new();
        for n in 1..=25 {
            before.push_str(&format!(
                "{{\"id\":{n},\"part\":{},\"q\":\"old{n}\"}}\n",
                n % 3
            ));
            patch.push_str(&format!(
                "{{\"id\":{n},\"part\":{},\"q\":\"new{n}\"}}\n",
                n % 3
            ));
        }
        let a = file(&d, "a.jsonl", before.as_bytes());
        let p = file(&d, "p.jsonl", patch.as_bytes());
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &p,
            "--key",
            "id,part",
            "--in-place",
            "--ledger",
            &l,
        ]);
        assert_eq!(code, 0, "{err}");
        // The corpus was replaced by the copy from before the round, every record of it.
        std::fs::write(&a, before.as_bytes()).unwrap();
        let cut = here("patches");
        let (code, out, _) = run_args(&["ledger", &l, "--files", "--patch-dir", &cut]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("25 records say otherwise"), "{out}");
        assert_eq!(out.matches("says otherwise:").count(), 20, "{out}");
        // The patch holds all twenty-five, each with both key fields, because a patch of the sample
        // would leave five records agreeing with nothing.
        let got = std::fs::read_to_string(d.path().join("patches/a.patch.jsonl")).unwrap();
        assert_eq!(got.lines().count(), 25, "{got}");
        assert!(
            got.starts_with("{\"id\":1,\"part\":1,\"q\":\"new1\"}\n"),
            "{got}"
        );
        let (code, _, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &here("patches/a.patch.jsonl"),
            "--key",
            "id,part",
            "--in-place",
        ]);
        assert_eq!(code, 0, "{err}");
        let (code, out, _) = run_args(&["ledger", &l, "--files"]);
        assert_eq!(code, 0, "{out}");
    }

    /// Twenty of a kind is what a report read from the top needs. A run told to name everything asks for
    /// the list rather than the count, and the finding it reports is the same finding, at the same code.
    #[test]
    fn repair_all_findings_names_every_change_the_round_wrote() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let mut recs = String::new();
        let mut patch = String::new();
        for n in 1..=25 {
            recs.push_str(&format!("{{\"id\":{n},\"q\":\"{n}\"}}\n"));
            patch.push_str(&format!("{{\"id\":{n},\"q\":\"x{n}\"}}\n"));
        }
        let a = file(&d, "a.jsonl", recs.as_bytes());
        let p = file(&d, "p.jsonl", patch.as_bytes());
        let (code, out, err) = run_args(&["repair", &a, "--patches", &p, "--dry-run"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out.matches(" -> ").count(), 20, "{out}");
        assert!(out.contains("  … and 5 more"), "{out}");
        let (code, out, err) =
            run_args(&["repair", &a, "--patches", &p, "--dry-run", "--all-findings"]);
        assert_eq!(code, 0, "{err}");
        // Named means read: the last record of the round is on the page, not only counted by it.
        assert_eq!(out.matches(" -> ").count(), 25, "{out}");
        assert!(!out.contains("more\n"), "{out}");
        assert!(out.contains("  25 q: \"25\" -> \"x25\""), "{out}");
        // Neither run touched the file, which is what --dry-run is for.
        assert_eq!(std::fs::read_to_string(here("a.jsonl")).unwrap(), recs);
    }

    /// The keys a patch named that the records never held are a list a campaign wants whole, because the
    /// stale round is one of the names rather than a count to go hunting for.
    #[test]
    fn repair_all_findings_names_every_key_the_run_could_not_find() {
        let d = tempfile::tempdir().unwrap();
        let a = file(
            &d,
            "a.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n",
        );
        let mut patch = String::new();
        for n in 1..=25 {
            patch.push_str(&format!("{{\"id\":{n},\"q\":\"x{n}\"}}\n"));
        }
        let p = file(&d, "p.jsonl", patch.as_bytes());
        let (code, _, err) = run_args(&["repair", &a, "--patches", &p, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(err.matches("not found: ").count(), 20, "{err}");
        assert!(err.contains("… and 3 more"), "{err}");
        let (code, _, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &p,
            "--in-place",
            "--all-findings",
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(err.matches("not found: ").count(), 23, "{err}");
        assert!(!err.contains("more\n"), "{err}");
        assert!(err.contains("{\"id\":25} (line 25 of "), "{err}");
    }

    /// A check of a corpus that never took the round disagrees on every record of it, which is the case
    /// where twenty names and a count say the least: the run asked to name everything says which records,
    /// in text and in the machine form alike, and stands at the same code.
    #[test]
    fn repair_all_findings_names_every_record_a_check_found_disagreeing() {
        let d = tempfile::tempdir().unwrap();
        let mut recs = String::new();
        let mut patch = String::new();
        for n in 1..=25 {
            recs.push_str(&format!("{{\"id\":{n},\"q\":\"old{n}\"}}\n"));
            patch.push_str(&format!("{{\"id\":{n},\"q\":\"new{n}\"}}\n"));
        }
        let a = file(&d, "a.jsonl", recs.as_bytes());
        let p = file(&d, "p.jsonl", patch.as_bytes());
        let (code, out, err) = run_args(&["repair", &a, "--patches", &p, "--verify"]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(out.matches("still disagrees: ").count(), 20, "{out}");
        assert!(out.contains("  … and 5 more"), "{out}");
        let (code, out, err) =
            run_args(&["repair", &a, "--patches", &p, "--verify", "--all-findings"]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(out.matches("still disagrees: ").count(), 25, "{out}");
        assert!(!out.contains("more\n"), "{out}");
        let counted = |args: &[&str]| -> usize {
            let (_, out, _) = run_args(args);
            serde_json::from_str::<serde_json::Value>(out.trim())
                .unwrap()
                .get("drift")
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or_default()
        };
        assert_eq!(
            counted(&["repair", &a, "--patches", &p, "--verify", "--json"]),
            20
        );
        assert_eq!(
            counted(&[
                "repair",
                &a,
                "--patches",
                &p,
                "--verify",
                "--json",
                "--all-findings",
            ]),
            25
        );
    }

    /// Two rounds that want different values for the same fields: the run names every one of them, which
    /// is the difference between fixing a campaign's rounds in one sitting and rerunning to be told about
    /// the next. With `--json` each field is a record of its own, with every side's file, line and value,
    /// and the error carries only the count the records already prove. The prose list is capped like every
    /// other list of the run and lifted by `--all-findings`, which is what a campaign of twenty-five
    /// records that all disagree needs in order to see that the whole folder is at fault.
    #[test]
    fn repair_names_every_disagreement_between_the_rounds() {
        let d = tempfile::tempdir().unwrap();
        let recs = file(
            &d,
            "a.jsonl",
            b"{\"id\":1,\"q\":\"A\",\"r\":\"x\"}\n{\"id\":2,\"q\":\"A\"}\n",
        );
        let one = file(
            &d,
            "p1.jsonl",
            b"{\"id\":1,\"q\":\"B\",\"r\":\"y\"}\n{\"id\":2,\"q\":\"B\"}\n",
        );
        let two = file(
            &d,
            "p2.jsonl",
            b"{\"id\":1,\"q\":\"C\",\"r\":\"z\"}\n{\"id\":2,\"q\":\"C\"}\n",
        );
        let asked = |extra: &[&str]| -> (i32, String, String) {
            let mut args = vec!["repair", &recs, "--patches", &one, "--patches", &two];
            args.extend_from_slice(extra);
            run_args(&args)
        };
        let (code, _, err) = asked(&[]);
        assert_eq!(code, 2, "{err}");
        assert!(
            err.contains("The patches disagree about 3 fields of 2 records"),
            "{err}"
        );
        assert_eq!(err.matches("of the record {").count(), 3, "{err}");
        assert!(err.contains("\"r\" of the record {\"id\":1}"), "{err}");
        // The prose names the value each side wanted, which is what a reader decides with.
        assert!(err.contains("line 1: \"B\""), "{err}");
        let (code, out, err) = asked(&["--json"]);
        assert_eq!(code, 2, "{err}");
        let read: Vec<serde_json::Value> = out
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        let apart: Vec<&serde_json::Value> =
            read.iter().filter_map(|v| v.get("disagree")).collect();
        assert_eq!(apart.len(), 3, "{out}");
        assert!(
            apart.iter().all(|x| {
                let said = x["said"].as_array().expect("one entry per side");
                said.len() == 2
                    && said[0]["patch"].as_str().unwrap().ends_with("p1.jsonl")
                    && said[1]["patch"].as_str().unwrap().ends_with("p2.jsonl")
            }),
            "{out}"
        );
        // Both values are in the record, so a script settles the field without opening either round.
        assert_eq!(apart[0]["said"][0]["value"], serde_json::json!("\"B\""));
        assert_eq!(apart[0]["said"][1]["value"], serde_json::json!("\"C\""));
        assert_eq!(apart[1]["said"][0]["value"], serde_json::json!("\"y\""));
        assert_eq!(
            apart
                .iter()
                .map(|x| format!("{} {}", x["key"], x["field"].as_str().unwrap()))
                .collect::<Vec<_>>()
                .join(" "),
            r#"{"id":1} q {"id":1} r {"id":2} q"#,
            "{out}"
        );
        assert_eq!(
            read.last().unwrap()["error"].as_str().unwrap(),
            "The patches disagree about 3 fields of 2 records: the run writes nothing"
        );

        // A campaign whose rounds disagree on every record of it: prose names twenty of them and counts
        // the rest, `--all-findings` names all of them, and the machine form is never capped, because the
        // script that reads it is the one that has to walk away from every one.
        let mut many = String::new();
        let mut first = String::new();
        let mut later = String::new();
        for n in 1..=25 {
            many.push_str(&format!("{{\"id\":{n},\"q\":\"A\"}}\n"));
            first.push_str(&format!("{{\"id\":{n},\"q\":\"B{n}\"}}\n"));
            later.push_str(&format!("{{\"id\":{n},\"q\":\"C{n}\"}}\n"));
        }
        let recs_wide = file(&d, "wide.jsonl", many.as_bytes());
        let rounds1 = file(&d, "w1.jsonl", first.as_bytes());
        let rounds2 = file(&d, "w2.jsonl", later.as_bytes());
        let wide = |extra: &[&str]| -> (i32, String, String) {
            let mut args = vec![
                "repair",
                &recs_wide,
                "--patches",
                &rounds1,
                "--patches",
                &rounds2,
            ];
            args.extend_from_slice(extra);
            run_args(&args)
        };
        let (code, _, err) = wide(&[]);
        assert_eq!(code, 2, "{err}");
        assert_eq!(err.matches("of the record {").count(), 20, "{err}");
        assert!(err.contains("  … and 5 more"), "{err}");
        let (code, _, err) = wide(&["--all-findings"]);
        assert_eq!(code, 2, "{err}");
        assert_eq!(err.matches("of the record {").count(), 25, "{err}");
        assert!(!err.contains("more\n"), "{err}");
        let (code, out, _) = wide(&["--json"]);
        assert_eq!(code, 2);
        assert_eq!(out.matches("\"disagree\"").count(), 25, "{out}");
    }

    /// A folder run hands the same patches to every file it names, so the refusal they all answer with is
    /// one fact about the patches rather than one per file: it is told once, and the files it stopped are
    /// left to the count the report closes with. Repeating a named list once per file is the wall of text
    /// that hides the answer the run exists to give.
    #[test]
    fn repair_tells_one_refusal_once_across_the_folder() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let b = file(&d, "b.jsonl", b"{\"id\":2,\"q\":\"A\"}\n");
        let one = file(
            &d,
            "p1.jsonl",
            b"{\"id\":1,\"q\":\"B\"}\n{\"id\":2,\"q\":\"B\"}\n",
        );
        let two = file(
            &d,
            "p2.jsonl",
            b"{\"id\":1,\"q\":\"C\"}\n{\"id\":2,\"q\":\"C\"}\n",
        );
        let (code, out, err) = run_args(&[
            "repair",
            &a,
            &b,
            "--patches",
            &one,
            "--patches",
            &two,
            "--in-place",
        ]);
        assert_eq!(code, 2, "{err}");
        assert_eq!(
            err.matches("The patches disagree about").count(),
            1,
            "{err}"
        );
        assert_eq!(err.matches("of the record {").count(), 2, "{err}");
        // The named sides go with the headline, once: two hundred files handed one patch set is one
        // refusal of that set, not two hundred copies of the same list.
        assert_eq!(err.matches("line 1: \"B\"").count(), 1, "{err}");
        assert!(out.contains("refused"), "{out}");
        // The machine form is told once too: a script reading the folder's records gets each disagreement
        // once, not once per file it never reached.
        let (code, out, err) = run_args(&[
            "repair",
            &a,
            &b,
            "--patches",
            &one,
            "--patches",
            &two,
            "--in-place",
            "--json",
        ]);
        assert_eq!(code, 2, "{err}");
        assert_eq!(out.matches("\"disagree\"").count(), 2, "{out}");
    }

    /// The walk counts a folder's drift in full and names twenty records of it. Told to name everything,
    /// the same walk says which records, with the value on both sides, and still exits on the finding
    /// rather than on the length of the list.
    #[test]
    fn ledger_all_findings_names_every_drift_of_the_walk() {
        let d = tempfile::tempdir().unwrap();
        let mut before = String::new();
        let mut after = String::new();
        for n in 1..=25 {
            before.push_str(&format!("{{\"id\":{n},\"q\":\"old{n}\"}}\n"));
            after.push_str(&format!("{{\"id\":{n},\"q\":\"new{n}\"}}\n"));
        }
        let a = file(&d, "a.jsonl", before.as_bytes());
        let p = file(&d, "p.jsonl", after.as_bytes());
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l]);
        assert_eq!(code, 0, "{err}");
        // The corpus was replaced by the copy from before the round, every record of it.
        std::fs::write(&a, before.as_bytes()).unwrap();
        let (code, out, _) = run_args(&["ledger", &l, "--files"]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(out.matches("says otherwise:").count(), 20, "{out}");
        assert!(out.contains("  … and 5 more"), "{out}");
        let (code, out, _) = run_args(&["ledger", &l, "--files", "--all-findings"]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(out.matches("says otherwise:").count(), 25, "{out}");
        assert!(!out.contains("more\n"), "{out}");
        // The values come with the names, which is what tells a hand edit from an older copy of the file.
        assert!(
            out.contains("says otherwise: {\"id\":25} q: \"old25\", not \"new25\""),
            "{out}"
        );
        // Quiet passes by the files with nothing to say; this one has too much to be passed by.
        let (code, out, _) = run_args(&["ledger", &l, "--files", "--quiet", "--all-findings"]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(out.matches("says otherwise:").count(), 25, "{out}");
        // In machine form the sample was the drift array, which is what a script triages from.
        let counted = |args: &[&str]| -> usize {
            let (_, out, _) = run_args(args);
            out.lines()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .filter_map(|r| r.get("drift").and_then(|v| v.as_array()).map(|a| a.len()))
                .sum()
        };
        assert_eq!(counted(&["ledger", &l, "--files", "--json"]), 20);
        assert_eq!(
            counted(&["ledger", &l, "--files", "--json", "--all-findings"]),
            25
        );
    }

    /// A ledger holding lines this run cannot read says which ones it gave up on. Twenty is a courtesy to
    /// the terminal; a run that has to read every line of the campaign asks for the list.
    #[test]
    fn ledger_all_findings_names_every_line_it_could_not_read() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let p = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l]);
        assert_eq!(code, 0, "{err}");
        let mut junk = std::fs::read_to_string(&l).unwrap();
        for n in 1..=25 {
            junk.push_str(&format!("not json {n}\n"));
        }
        std::fs::write(&l, junk).unwrap();
        let (code, out, _) = run_args(&["ledger", &l]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(out.matches("unreadable: ").count(), 20, "{out}");
        assert!(out.contains("  … and 5 more"), "{out}");
        let (code, out, _) = run_args(&["ledger", &l, "--all-findings"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(out.matches("unreadable: ").count(), 25, "{out}");
        assert!(!out.contains("more\n"), "{out}");
        // The machine form counts what it left out, and under this option nothing is left out.
        let (code, out, _) = run_args(&["ledger", &l, "--json"]);
        assert_eq!(code, 0, "{out}");
        let row: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(row["refused"].as_array().unwrap().len(), 20, "{row}");
        assert_eq!(row["refused_more"].as_u64().unwrap(), 5, "{row}");
        let (code, out, _) = run_args(&["ledger", &l, "--json", "--all-findings"]);
        assert_eq!(code, 0, "{out}");
        let row: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(row["refused"].as_array().unwrap().len(), 25, "{row}");
        assert_eq!(row["refused_more"].as_u64().unwrap(), 0, "{row}");
    }

    /// The reconciliation knows what each drifting record was left saying, so it can hand back the
    /// correction as well as the finding: a patch file in the shape --patch takes, spelled as the round
    /// spelled it, and holding nothing a patch has no way to say.
    #[test]
    fn ledger_patch_dir_hands_back_the_correction_the_file_lost() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let a = file(
            &d,
            "a.jsonl",
            b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":2}\n",
        );
        let p = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"q\":\"A\"}\n{\"id\":2,\"q\":2.0}\n",
        );
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l]);
        assert_eq!(code, 0, "{err}");
        // An older copy of the output was written back over it, which is the drift no audit of the
        // round itself can see, and the record whose value was written as `2.0` is back to saying `2`.
        std::fs::write(&a, b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":2}\n").unwrap();
        let pd = here("patches");
        let (code, out, _) = run_args(&["ledger", &l, "--files", "--patch-dir", &pd]);
        assert_eq!(code, 1, "{out}");
        let head = format!("  put 2 records back with: verilume-cli repair {a} --patches");
        let tail = format!(
            "{} --in-place",
            Path::new(&pd).join("a.patch.jsonl").display()
        );
        assert!(out.contains(&head) && out.contains(&tail), "{out}");
        // The folder is made by the patch that needs it, and the patch holds what the round left, byte
        // for byte: a patch rebuilt from parsed values would say `2` where the round said `2.0`, which
        // is the same finding the next audit makes again.
        assert_eq!(
            read("patches/a.patch.jsonl"),
            "{\"id\":1,\"q\":\"A\"}\n{\"id\":2,\"q\":2.0}\n"
        );
        let rows: Vec<serde_json::Value> = run_args(&[
            "ledger",
            &l,
            "--files",
            "--patch-dir",
            &here("more"),
            "--json",
        ])
        .1
        .lines()
        .map(|l| serde_json::from_str(l).expect("one record per file"))
        .collect();
        let patch = Path::new(&here("more")).join("a.patch.jsonl");
        assert_eq!(
            rows[0]["patch"],
            serde_json::json!(patch.display().to_string())
        );
        assert_eq!(rows[0]["patched"], serde_json::json!(2));
        assert_eq!(rows[0]["patch_holds_back"], serde_json::json!(0));
        assert!(rows[0].get("patch_refused").is_none(), "{rows:?}");
        // Applying it is an ordinary repair, and the campaign reads clean afterwards.
        let back = here("patches/a.patch.jsonl");
        let (code, _, err) = run_args(&["repair", &a, "--patches", &back, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        let (code, out, _) = run_args(&["ledger", &l, "--files"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("holds what its rounds left"), "{out}");
        // The file that agrees with its rounds has nothing to report, which is what --quiet is for. The
        // code is the walk's answer about the campaign, not about how many lines it chose to say.
        let (code, out, err) = run_args(&["ledger", &l, "--files", "--quiet"]);
        assert_eq!(code, 0, "{out} {err}");
        assert_eq!(out, "", "one file, and it agrees: {out}");
    }

    /// A campaign of a hundred records files is read as the handful that moved, so the walk can be told
    /// to pass by the files that agree with their rounds. What it says about the rest is untouched: the
    /// finding, the patch it wrote, the count the walk closes with, and the code.
    #[test]
    fn ledger_files_quiet_passes_by_the_file_that_agrees_with_its_rounds() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let b = file(&d, "b.jsonl", b"{\"id\":2,\"q\":\"b\"}\n");
        let (la, lb) = (file(&d, "la.jsonl", b""), file(&d, "lb.jsonl", b""));
        let rounds = [
            (&a, &la, file(&d, "pa.jsonl", b"{\"id\":1,\"q\":\"A\"}\n")),
            (&b, &lb, file(&d, "pb.jsonl", b"{\"id\":2,\"q\":\"B\"}\n")),
        ];
        for (rec, led, pl) in rounds {
            let (code, _, err) = run_args(&[
                "repair",
                rec,
                "--patches",
                &pl,
                "--in-place",
                "--ledger",
                led,
            ]);
            assert_eq!(code, 0, "{err}");
        }
        // One of the two outputs was replaced by an older copy after its round, and the other was left
        // alone: the walk of a campaign is read for the one that moved.
        std::fs::write(&b, b"{\"id\":2,\"q\":\"b\"}\n").unwrap();
        let said = run_args(&["ledger", &la, &lb, "--files"]);
        assert_eq!(said.0, 1, "{}", said.1);
        assert_eq!(
            said.1.matches("holds what its rounds left").count(),
            1,
            "{}",
            said.1
        );
        assert!(said.1.contains("says otherwise"), "{}", said.1);
        assert!(said.1.contains("2 records files:"), "{}", said.1);
        let quiet = run_args(&["ledger", &la, &lb, "--files", "--quiet"]);
        assert_eq!(quiet.0, 1, "{} {}", quiet.1, quiet.2);
        assert!(
            !quiet.1.contains("holds what its rounds left"),
            "{}",
            quiet.1
        );
        assert!(quiet.1.contains("says otherwise"), "{}", quiet.1);
        assert!(
            quiet.1.contains("2 records files: 1 hold"),
            "the count is still said: {}",
            quiet.1
        );
        // A machine record is not a report: every file of the walk is a row of it, agreed or not.
        let rows: Vec<serde_json::Value> =
            run_args(&["ledger", &la, &lb, "--files", "--quiet", "--json"])
                .1
                .lines()
                .map(|l| serde_json::from_str(l).expect("one record per file"))
                .collect();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert_eq!(rows[0]["ok"], serde_json::json!(true));
        // The refusal is the part of the promise a person can get wrong: no walk, nothing to pass by.
        let (code, _, err) = run_args(&["ledger", &la, "--quiet"]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("add --files"), "{err}");
    }

    /// The command a reconciliation prints is copied as it stands, so it has to carry the key the rounds
    /// were keyed by. A patch holds its keys as the round spelled them, and a run reading a composite key
    /// by `id` alone does not correct the record the round corrected: it finds two of them and writes
    /// neither.
    #[test]
    fn ledger_patch_dir_prints_the_command_with_the_key_the_rounds_used() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let old = b"{\"id\":1,\"src\":\"x\",\"q\":\"a\"}\n{\"id\":1,\"src\":\"y\",\"q\":\"b\"}\n";
        let a = file(&d, "a.jsonl", old);
        let p = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"src\":\"x\",\"q\":\"A\"}\n{\"id\":1,\"src\":\"y\",\"q\":\"B\"}\n",
        );
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &p,
            "--key",
            "id,src",
            "--in-place",
            "--ledger",
            &l,
        ]);
        assert_eq!(code, 0, "{err}");
        // An older copy of the output went back in place after the round, which is the drift the patch
        // is cut to answer.
        std::fs::write(&a, old).unwrap();
        let pd = here("patches");
        let (code, out, _) = run_args(&["ledger", &l, "--files", "--patch-dir", &pd]);
        assert_eq!(code, 1, "{out}");
        let patch = Path::new(&pd).join("a.patch.jsonl");
        assert!(
            out.contains(&format!(
                "--patches {} --key id,src --in-place",
                patch.display()
            )),
            "the copied command names the key: {out}"
        );
        // The machine form says it too, because a script builds the run from the row rather than from
        // the line a person reads.
        let rows: Vec<serde_json::Value> = run_args(&["ledger", &l, "--files", "--json"])
            .1
            .lines()
            .map(|l| serde_json::from_str(l).expect("one record per file"))
            .collect();
        assert_eq!(rows[0]["key"], serde_json::json!(["id", "src"]));
        // The key is not decoration: the same patch read by `id` alone finds two records that disagree
        // about `src` and refuses the patch, so the copied command has to say what it was keyed by.
        let (code, _, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &here("patches/a.patch.jsonl"),
            "--in-place",
        ]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("two different ways"), "{err}");
        assert_eq!(
            std::fs::read(d.path().join("a.jsonl")).unwrap(),
            old.as_slice(),
            "a refused patch writes nothing"
        );
        let (code, _, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &here("patches/a.patch.jsonl"),
            "--key",
            "id,src",
            "--in-place",
        ]);
        assert_eq!(code, 0, "{err}");
        let (code, out, _) = run_args(&["ledger", &l, "--files"]);
        assert_eq!(code, 0, "{out}");
    }

    /// Two findings are beyond any patch file, and both are said instead of written wrong: a field a
    /// round took out, which a patch has no way to say, and a record the file no longer holds, which a
    /// patch cannot make. A drift of nothing else gets no patch file at all.
    #[test]
    fn ledger_patch_dir_says_what_no_patch_can_carry() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let p = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"A\",\"tag\":\"T\"}\n");
        let l1 = file(&d, "l1.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l1]);
        assert_eq!(code, 0, "{err}");
        // The undo is written as a round of its own, so the campaign ends with the field taken out
        // again, and that is what the file is expected to say.
        let l2 = file(&d, "l2.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--revert", &l1, "--in-place", "--ledger", &l2]);
        assert_eq!(code, 0, "{err}");
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files"]);
        assert_eq!(code, 0, "{out}");
        std::fs::write(&a, b"{\"id\":1,\"q\":\"Z\",\"tag\":\"T\"}\n").unwrap();
        let pd = here("patches");
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files", "--patch-dir", &pd]);
        assert_eq!(code, 1, "{out}");
        let head = format!("  put 1 record back with: verilume-cli repair {a} --patches");
        let tail = format!(
            "{} --in-place",
            Path::new(&pd).join("a.patch.jsonl").display()
        );
        assert!(out.contains(&head) && out.contains(&tail), "{out}");
        assert!(
            out.contains("  1 field, which only an undo takes out again"),
            "{out}"
        );
        assert_eq!(read("patches/a.patch.jsonl"), "{\"id\":1,\"q\":\"a\"}\n");
        let rows: Vec<serde_json::Value> = run_args(&[
            "ledger",
            &l1,
            &l2,
            "--files",
            "--patch-dir",
            &here("more"),
            "--json",
        ])
        .1
        .lines()
        .map(|l| serde_json::from_str(l).expect("one record per file"))
        .collect();
        assert_eq!(rows[0]["patched"], serde_json::json!(1));
        assert_eq!(rows[0]["patch_holds_back"], serde_json::json!(1));
        // A drift of the taken-out field alone still gets the record's other fields, because a patch is
        // cut per record and says what each field should say; what it cannot carry is named back.
        std::fs::write(&a, b"{\"id\":1,\"q\":\"a\",\"tag\":\"T\"}\n").unwrap();
        let quiet = here("quiet");
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files", "--patch-dir", &quiet]);
        assert_eq!(code, 1, "{out}");
        assert!(
            out.contains("  1 field, which only an undo takes out again"),
            "{out}"
        );
        assert_eq!(read("quiet/a.patch.jsonl"), "{\"id\":1,\"q\":\"a\"}\n");
        // A record the file dropped is the other finding a patch cannot answer, since a patch corrects a
        // record the file still holds, and no folder is made for a patch that is not written.
        std::fs::write(&a, b"{\"id\":9,\"q\":\"other\"}\n").unwrap();
        let gone = here("gone");
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files", "--patch-dir", &gone]);
        assert_eq!(code, 1, "{out}");
        assert!(
            out.contains("  no patch to write: what the file disagrees about is a record gone"),
            "{out}"
        );
        assert!(!Path::new(&gone).exists(), "{gone}");
    }

    /// The other reading of the same bytes. A round that left a record holding less than it was asked to
    /// say has nothing for an ordinary patch to name, so the correction could only come from an undo
    /// reading the ledger; a merge patch names it with a null, and the ledger still records the value
    /// that was there, which is what lets the round be put back.
    #[test]
    fn repair_merge_patch_takes_the_field_out_and_an_undo_puts_it_back() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let a = file(
            &d,
            "a.jsonl",
            b"{\"id\":1,\"q\":\"a\",\"tag\":\"T\"}\n{\"id\":2,\"q\":\"b\"}\n",
        );
        let p = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"tag\":null}\n{\"id\":2,\"q\":null}\n",
        );
        let l = file(&d, "l.jsonl", b"");
        let (code, out, _) = run_args(&[
            "repair",
            &a,
            "--patches",
            &p,
            "--merge-patch",
            "--in-place",
            "--ledger",
            &l,
        ]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("-q in 1 record, -tag in 1 record"), "{out}");
        assert_eq!(
            read("a.jsonl"),
            "{\"id\":1,\"q\":\"a\"}\n{\"id\":2}\n",
            "a record keeps every field the patch did not name"
        );
        let round = read("l.jsonl");
        assert!(
            round.contains("\"before\":\"T\"")
                && round.contains("\"after\":\"!\"")
                && round.contains("\"gone\":true"),
            "the ledger holds what the null took away: {round}"
        );
        let (code, _, err) = run_args(&["repair", &a, "--revert", &l, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            read("a.jsonl"),
            "{\"id\":1,\"q\":\"a\",\"tag\":\"T\"}\n{\"id\":2,\"q\":\"b\"}\n",
            "the undo writes the field back rather than a null into it"
        );
        let (code, out, _) =
            run_args(&["repair", &a, "--patches", &p, "--merge-patch", "--verify"]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(out.matches("still disagrees").count(), 2, "{out}");
    }

    /// Why the reading is asked for rather than assumed: a records file can hold a column whose values
    /// are nulls, and a run that read those as removals would empty it unasked. The same bytes say two
    /// different things to the two runs, and only the one that was told takes the field out.
    #[test]
    fn repair_writes_a_null_as_a_value_until_it_is_told_otherwise() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"a\",\"tag\":\"T\"}\n");
        let p = file(&d, "p.jsonl", b"{\"id\":1,\"tag\":null}\n");
        let (code, out, _) = run_args(&["repair", &a, "--patches", &p, "--in-place"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(
            read("a.jsonl"),
            "{\"id\":1,\"q\":\"a\",\"tag\":null}\n",
            "the plain run writes the four bytes it was handed"
        );
        // A protected column is off limits whatever the patch says about it, null included, so the run
        // leaves the value standing and names the line that tried.
        let (code, out, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &p,
            "--merge-patch",
            "--protect",
            "tag",
            "--in-place",
        ]);
        assert_eq!(code, 1, "{out}");
        assert!(
            err.contains("kept: {\"id\":1} holds tag as it is"),
            "a null is held back the way a value is: {err}"
        );
        assert_eq!(
            read("a.jsonl"),
            "{\"id\":1,\"q\":\"a\",\"tag\":null}\n",
            "the field the rule kept is the field the earlier run wrote"
        );
        // Unprotected, the same patch takes it out — and a patch naming a field the record no longer has
        // is nothing to do, which is what lets a campaign apply its folder twice.
        let (code, out, _) = run_args(&[
            "repair",
            &a,
            "--patches",
            &p,
            "--merge-patch",
            "--no-add",
            "--in-place",
        ]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("0 already said so"), "{out}");
        assert_eq!(read("a.jsonl"), "{\"id\":1,\"q\":\"a\"}\n");
        // Applying the same merge patch again is the second run of a campaign's own command: the field is
        // already gone, which is the answer the patch wanted, not a record that took nothing.
        let (code, out, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &p,
            "--merge-patch",
            "--no-add",
            "--in-place",
        ]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("1 already said so"), "{out}");
        assert!(
            !err.contains("has no field"),
            "--no-add keeps a value from being grown, not a null from finding nothing: {err}"
        );
        assert_eq!(read("a.jsonl"), "{\"id\":1,\"q\":\"a\"}\n");
    }

    /// The reconciliation of a campaign whose rounds dropped a column: read the ordinary way the drift
    /// leaves a count of fields no patch can carry, and as a merge patch the nulls go into the patch, the
    /// command the walk prints says how to read them, and the folder answers the drift whole.
    #[test]
    fn ledger_merge_patch_carries_the_removals_it_was_asked_to_carry() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"a\",\"tag\":\"T\"}\n");
        let p = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"A\",\"tag\":null}\n");
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) = run_args(&[
            "repair",
            &a,
            "--patches",
            &p,
            "--merge-patch",
            "--in-place",
            "--ledger",
            &l,
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(read("a.jsonl"), "{\"id\":1,\"q\":\"A\"}\n");
        // An older copy of the output went back over the file after the round, which is the drift the
        // reconciliation is asked about.
        std::fs::write(&a, b"{\"id\":1,\"q\":\"a\",\"tag\":\"T\"}\n").unwrap();
        let pd = here("patches");
        let (code, out, _) =
            run_args(&["ledger", &l, "--files", "--patch-dir", &pd, "--merge-patch"]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(
            read("patches/a.patch.jsonl"),
            "{\"id\":1,\"q\":\"A\",\"tag\":null}\n",
            "the patch carries the value and the removal of one record"
        );
        let patch = Path::new(&pd).join("a.patch.jsonl");
        assert!(
            out.contains(&format!(
                "--patches {} --merge-patch --in-place",
                patch.display()
            )),
            "the command a null needs says so: {out}"
        );
        assert!(
            out.contains("  1 field, which the patch takes out with a null"),
            "{out}"
        );
        assert!(
            !out.contains("only an undo takes out again"),
            "the fields are carried rather than counted as a gap: {out}"
        );
        assert!(
            out.contains(&format!("--patch-dir {pd} --merge-patch --in-place")),
            "the folder is applied by the run that reads it: {out}"
        );
        let row: serde_json::Value = serde_json::from_str(
            run_args(&[
                "ledger",
                &l,
                "--files",
                "--patch-dir",
                &here("more"),
                "--merge-patch",
                "--json",
            ])
            .1
            .trim(),
        )
        .expect("one record per file");
        assert_eq!(row["patch_holds_back"], serde_json::json!(0));
        assert_eq!(row["patch_removals"], serde_json::json!(1));
        // The loop closes: the folder the reconciliation cut answers the drift it found, and the next
        // walk finds nothing left to say.
        let (code, out, err) = run_args(&[
            "repair",
            &a,
            "--patch-dir",
            &pd,
            "--merge-patch",
            "--in-place",
        ]);
        assert_eq!(code, 0, "{out}{err}");
        assert_eq!(read("a.jsonl"), "{\"id\":1,\"q\":\"A\"}\n");
        let (code, out, _) = run_args(&["ledger", &l, "--files"]);
        assert_eq!(code, 0, "{out}");
    }

    /// A run that reads no patch file has no nulls to read, and a walk that writes none has nothing for
    /// a null to say, so the option is refused rather than quietly doing nothing.
    #[test]
    fn merge_patch_is_refused_where_no_patch_file_is_read() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let p = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l]);
        assert_eq!(code, 0, "{err}");
        for led in ["--revert", "--replay"] {
            let (code, _, err) = run_args(&["repair", &a, led, &l, "--merge-patch", "--dry-run"]);
            assert_eq!(code, 2, "{led}: {err}");
            assert!(err.contains("drop --merge-patch"), "{led}: {err}");
        }
        for walk in [&["ledger", &l][..], &["ledger", &l, "--files"][..]] {
            let mut args = walk.to_vec();
            args.push("--merge-patch");
            let (code, _, err) = run_args(&args);
            assert_eq!(code, 2, "{err}");
            assert!(err.contains("add --patch-dir"), "{err}");
        }
    }

    /// One folder of patches stands for a whole campaign, so the name a patch gets says which records
    /// file it answers, two files of one name get separate patches, and a folder already holding one is
    /// a run someone meant, which only --force writes over.
    #[test]
    fn ledger_patch_dir_names_each_patch_and_writes_over_one_only_when_told() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let mut ledgers = Vec::new();
        for (folder, value) in [("one", "L"), ("two", "R")] {
            std::fs::create_dir(d.path().join(folder)).unwrap();
            let rec = here(&format!("{folder}/x.jsonl"));
            std::fs::write(&rec, b"{\"id\":1,\"q\":\"a\"}\n").unwrap();
            let pl = here(&format!("{folder}s.jsonl"));
            std::fs::write(&pl, format!("{{\"id\":1,\"q\":\"{value}\"}}\n")).unwrap();
            let led = here(&format!("{folder}.ledger.jsonl"));
            std::fs::write(&led, b"").unwrap();
            let (code, _, err) = run_args(&[
                "repair",
                &rec,
                "--patches",
                &pl,
                "--in-place",
                "--ledger",
                &led,
            ]);
            assert_eq!(code, 0, "{err}");
            // An older copy of both outputs went back in place after the rounds ran, which is what the
            // patches are cut to answer.
            std::fs::write(&rec, b"{\"id\":1,\"q\":\"a\"}\n").unwrap();
            ledgers.push(led);
        }
        let (l1, l2) = (&ledgers[0], &ledgers[1]);
        let pd = here("patches");
        let (code, out, _) = run_args(&["ledger", l1, l2, "--files", "--patch-dir", &pd]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("2 patches written"), "{out}");
        // The folder answers the campaign, so it is applied by one command rather than by copying a line
        // per file, with the files left for the run to name.
        assert!(
            out.contains(&format!(
                "put them all back with: verilume-cli repair TARGET... --patch-dir {pd} --in-place"
            )),
            "{out}"
        );
        assert_eq!(read("patches/x.patch.jsonl"), "{\"id\":1,\"q\":\"L\"}\n");
        assert_eq!(read("patches/x.patch-2.jsonl"), "{\"id\":1,\"q\":\"R\"}\n");
        // A machine run is told nothing: the rows are the answer, and a sentence among them is a parse
        // error — which is checked by reading every line of the output as one.
        let (code, out, _) = run_args(&[
            "ledger",
            l1,
            l2,
            "--files",
            "--patch-dir",
            &here("machine"),
            "--json",
        ]);
        assert_eq!(code, 1, "{out}");
        assert!(!out.contains("put them all back"), "{out}");
        for line in out.lines() {
            serde_json::from_str::<serde_json::Value>(line).expect("one record per file");
        }
        // Asking twice is not a reason to throw away the first answer: the patch that is there is
        // refused by name, and the run says so rather than exiting as if it had written it.
        let (code, out, _) = run_args(&["ledger", l1, l2, "--files", "--patch-dir", &pd]);
        assert_eq!(code, 2, "{out}");
        assert_eq!(out.matches("no patch written").count(), 2, "{out}");
        assert!(out.contains("2 patches refused"), "{out}");
        assert!(
            !out.contains("put them all back"),
            "no patch is there to apply: {out}"
        );
        assert!(
            out.contains("is already there, which --force writes over"),
            "{out}"
        );
        // Told, it writes over, and the drift reported is still the drift, not the refusal.
        std::fs::write(d.path().join("patches/x.patch.jsonl"), b"").unwrap();
        let (code, out, _) =
            run_args(&["ledger", l1, l2, "--files", "--patch-dir", &pd, "--force"]);
        assert_eq!(code, 1, "{out}");
        assert!(!out.contains("no patch written"), "{out}");
        assert_eq!(read("patches/x.patch.jsonl"), "{\"id\":1,\"q\":\"L\"}\n");
    }

    /// The patch folder is asked for alongside the reconciliation that finds the drift, so every other
    /// pairing is said rather than quietly ignored.
    #[test]
    fn ledger_patch_dir_is_only_asked_of_a_drift_reconciliation() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let p = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l]);
        assert_eq!(code, 0, "{err}");
        let pd = here("patches");
        let (code, _, err) = run_args(&["ledger", &l, "--patch-dir", &pd]);
        assert_eq!((code, err.contains("add --files")), (2, true), "{err}");
        let (code, _, err) = run_args(&["ledger", &l, "--files", "--patch-dir", ""]);
        assert_eq!((code, err.contains("needs a folder")), (2, true), "{err}");
        let (code, _, err) = run_args(&[
            "ledger",
            &l,
            "--files",
            "--patch-dir",
            &pd,
            "--merge",
            "-o",
            &here("merged.jsonl"),
        ]);
        assert_eq!((code, err.contains("choose which")), (2, true), "{err}");
        assert!(!Path::new(&pd).exists(), "{pd}");
    }

    /// The reconciliation cuts a folder of patches and names a command for each file; this is the run that
    /// takes the whole folder at once, which is how the three drifted files of a campaign are put back by
    /// one command while every file is still answered for on its own.
    #[test]
    fn repair_patch_dir_applies_the_folder_a_reconciliation_wrote() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let mut recs = Vec::new();
        let mut ledgers = Vec::new();
        for (name, id) in [("a", 1), ("b", 2), ("c", 3)] {
            let rec = file(
                &d,
                &format!("{name}.jsonl"),
                format!("{{\"id\":{id},\"q\":\"{name}\"}}\n").as_bytes(),
            );
            let pl = file(
                &d,
                &format!("{name}p.jsonl"),
                format!("{{\"id\":{id},\"q\":\"{}\"}}\n", name.to_uppercase()).as_bytes(),
            );
            let led = file(&d, &format!("{name}.ledger.jsonl"), b"");
            let (code, _, err) = run_args(&[
                "repair",
                &rec,
                "--patches",
                &pl,
                "--in-place",
                "--ledger",
                &led,
            ]);
            assert_eq!(code, 0, "{err}");
            recs.push(rec);
            ledgers.push(led);
        }
        let (a, b, c) = (&recs[0], &recs[1], &recs[2]);
        // An older copy of one file went back over the campaign, and that is the drift the folder answers.
        std::fs::write(b, b"{\"id\":2,\"q\":\"b\"}\n").unwrap();
        let pd = here("patches");
        let (code, out, _) = run_args(&[
            "ledger",
            &ledgers[0],
            &ledgers[1],
            &ledgers[2],
            "--files",
            "--patch-dir",
            &pd,
        ]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(read("patches/b.patch.jsonl"), "{\"id\":2,\"q\":\"B\"}\n");
        // A file that agrees with its rounds is no drift, so no patch is cut for it, and the run over the
        // folder asks it no question either — which is the count that says so.
        assert!(!Path::new(&here("patches/a.patch.jsonl")).exists(), "{out}");
        std::fs::write(
            d.path().join("patches/notes.md"),
            b"what the campaign was for\n",
        )
        .unwrap();
        let (code, out, err) = run_args(&["repair", a, b, c, "--patch-dir", &pd, "--verify"]);
        assert_eq!(code, 1, "{out} {err}");
        assert!(out.contains("still disagrees"), "{out}");
        assert!(
            out.contains(
                "3 records files: 0 say what their corrections say, 1 do not, 2 had no patch here"
            ),
            "{out}"
        );
        let (code, out, err) = run_args(&["repair", a, b, c, "--patch-dir", &pd, "--dry-run"]);
        assert_eq!(code, 0, "{err}");
        assert!(
            out.contains(&format!("{b}: would repair 1 record")),
            "{out}"
        );
        assert!(!out.contains(&format!("{a}:")), "{out}");
        let back = file(&d, "back.jsonl", b"");
        let (code, out, err) = run_args(&[
            "repair",
            a,
            b,
            c,
            "--patch-dir",
            &pd,
            "--in-place",
            "--ledger",
            &back,
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains(&format!("{b}: repaired 1 record")), "{out}");
        assert_eq!(read("b.jsonl"), "{\"id\":2,\"q\":\"B\"}\n");
        assert_eq!(read("a.jsonl"), "{\"id\":1,\"q\":\"A\"}\n");
        // The notes a campaign keeps beside its patches are nobody's correction, so they are neither
        // paired nor complained about.
        assert!(!err.contains("notes.md"), "{err}");
        // Putting the folder back is a round of the campaign like any other, which is what lets it be
        // undone by name afterwards.
        let round = read("back.jsonl");
        assert!(
            round.contains("b.jsonl") && round.contains("\"after\":\"B\""),
            "the apply of a folder is a round like any other: {round}"
        );
        // Asking again writes nothing, and a file that already says what its patch says is what --quiet
        // passes over — while the count the run closes with stays, because it is the answer.
        let (code, out, _) = run_args(&[
            "repair",
            a,
            b,
            c,
            "--patch-dir",
            &pd,
            "--in-place",
            "--quiet",
        ]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(
            out, "3 records files: 1 took a change or already had it, 2 had no patch here\n",
            "{out}"
        );
        // The audit the patches came out of is clean now, which is the point of cutting them.
        let (code, out, err) = run_args(&[
            "ledger",
            &ledgers[0],
            &ledgers[1],
            &ledgers[2],
            "--files",
            "--quiet",
        ]);
        assert_eq!(
            (code, out.as_str()),
            (0, "3 records files: 3 hold what their rounds left\n"),
            "{out} {err}"
        );
    }

    /// A campaign kept as archives is answered by the same folder, because a patch is named for the records
    /// inside the container rather than for the container, and pairing reads it the same way back.
    #[test]
    fn repair_patch_dir_pairs_a_packed_records_file_by_the_records_inside_it() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let before = b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n";
        let packed = here("a.jsonl.gz");
        let pack = |text: &[u8]| {
            let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            std::io::Write::write_all(&mut e, text).unwrap();
            std::fs::write(&packed, e.finish().unwrap()).unwrap();
        };
        pack(before);
        let p = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"q\":\"A\"}\n{\"id\":2,\"q\":\"B\"}\n",
        );
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) = run_args(&[
            "repair",
            &packed,
            "--patches",
            &p,
            "--in-place",
            "--ledger",
            &l,
        ]);
        assert_eq!(code, 0, "{err}");
        pack(before);
        let cut = here("patches");
        let (code, out, _) = run_args(&["ledger", &l, "--files", "--patch-dir", &cut]);
        assert_eq!(code, 1, "{out}");
        // The patch is cut under the name of the records inside the container, and that name is the whole
        // pairing: no list says which patch belongs to which file.
        assert!(
            Path::new(&here("patches/a.patch.jsonl")).exists(),
            "named for the records inside: {out}"
        );
        // The apply asks the archive by its own name and finds the patch by the records' name, which is the
        // pairing no manifest or list of matches was written down for.
        let (code, out, err) = run_args(&["repair", &packed, "--patch-dir", &cut, "--in-place"]);
        assert_eq!(code, 0, "{out} {err}");
        assert!(out.contains("a.jsonl.gz: repaired 2 records"), "{out}");
        let (code, out, _) = run_args(&["ledger", &l, "--files", "--quiet"]);
        assert_eq!(
            (code, out.as_str()),
            (0, ""),
            "clean after the folder: {out}"
        );
    }

    /// A folder of patches stands in for a whole campaign, so the one thing it may not do is guess which
    /// patch belongs to which file. Both ways of not knowing are refused, with the names of both sides and
    /// without a byte written, and a patch no file of the run answers is named rather than dropped.
    #[test]
    fn repair_patch_dir_refuses_a_pairing_the_folder_cannot_make() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let was = "{\"id\":1,\"q\":\"x\"}\n";
        let m = file(&d, "m.jsonl", was.as_bytes());
        let pd = here("twop");
        std::fs::create_dir(&pd).unwrap();
        std::fs::write(here("twop/m.patch.jsonl"), b"{\"id\":1,\"q\":\"L\"}\n").unwrap();
        std::fs::write(here("twop/m.patch-2.jsonl"), b"{\"id\":1,\"q\":\"R\"}\n").unwrap();
        let (code, _, err) = run_args(&["repair", &m, "--patch-dir", &pd, "--in-place"]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("2 patches answer that name"), "{err}");
        assert_eq!(read("m.jsonl"), was, "a guess is not a repair");
        assert!(
            !err.contains("no file of this run answers"),
            "a patch the run refused is not one nobody wanted: {err}"
        );
        // The other half: one patch, and two files of the run that answer to its name.
        let one = here("one/x.jsonl");
        let two = here("two/x.jsonl");
        for (name, value) in [("one", "x"), ("two", "y")] {
            std::fs::create_dir(d.path().join(name)).unwrap();
            std::fs::write(
                d.path().join(name).join("x.jsonl"),
                format!("{{\"id\":1,\"q\":\"{value}\"}}\n"),
            )
            .unwrap();
        }
        let pd2 = here("shared");
        std::fs::create_dir(&pd2).unwrap();
        std::fs::write(here("shared/x.patch.jsonl"), b"{\"id\":1,\"q\":\"Z\"}\n").unwrap();
        let (code, out, err) = run_args(&["repair", &one, &two, "--patch-dir", &pd2, "--in-place"]);
        assert_eq!(code, 2, "{err}");
        assert_eq!(
            err.matches("2 files of this run share that name").count(),
            2,
            "{err}"
        );
        assert!(out.contains("2 refused"), "{out}");
        assert_eq!(read("one/x.jsonl"), "{\"id\":1,\"q\":\"x\"}\n");
        assert_eq!(read("two/x.jsonl"), "{\"id\":1,\"q\":\"y\"}\n");
        // A patch of a file this run leaves out is the answer someone still has to write, so it is named;
        // a folder that answers none of them is the run that asked for nothing.
        let lone = here("lone");
        std::fs::create_dir(&lone).unwrap();
        std::fs::write(here("lone/other.patch.jsonl"), b"{\"id\":9,\"q\":\"Z\"}\n").unwrap();
        let (code, _, err) = run_args(&["repair", &m, "--patch-dir", &lone, "--dry-run"]);
        assert_eq!(code, 1, "{err}");
        assert!(
            err.contains("holds no patch of a file this run names"),
            "{err}"
        );
        std::fs::write(here("twop/other.patch.jsonl"), b"{\"id\":1,\"q\":\"O\"}\n").unwrap();
        let (code, out, err) = run_args(&["repair", &m, "--patch-dir", &pd, "--dry-run"]);
        assert_eq!(code, 2, "{out} {err}");
        assert!(
            err.replace('\\', "/").contains(&format!(
                "no file of this run answers: {}",
                here("twop/other.patch.jsonl").replace('\\', "/")
            )),
            "{err}"
        );
        // A patch whose name answers the file but for its case is no pairing: the file system under a
        // campaign may hold two such names for two different corpora, and the wrong patch puts a real value
        // into the wrong record. The run asks for the name it was given and says what it left unused.
        let cased = here("cased");
        std::fs::create_dir(&cased).unwrap();
        std::fs::write(here("cased/M.patch.jsonl"), b"{\"id\":1,\"q\":\"Q\"}\n").unwrap();
        let (code, out, err) = run_args(&["repair", &m, "--patch-dir", &cased, "--in-place"]);
        assert_eq!(code, 1, "{out} {err}");
        assert!(
            err.replace('\\', "/").contains(&format!(
                "no file of this run answers: {}",
                here("cased/M.patch.jsonl").replace('\\', "/")
            )),
            "{err}"
        );
        assert_eq!(read("m.jsonl"), was, "a case-only name is not a pairing");
        // One file of the run can still be asked on its own, which is what the refusal tells the person
        // to do: name the patch, not the folder.
        let (code, out, err) = run_args(&[
            "repair",
            &m,
            "--patches",
            &here("twop/m.patch.jsonl"),
            "--in-place",
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("repaired 1 record"), "{out}");
        assert_eq!(read("m.jsonl"), "{\"id\":1,\"q\":\"L\"}\n");
    }

    /// The folder replaces the per-file pairing of a run, so a command that asks for both, or that asks for
    /// a folder where the run meant an undo, is refused before a file is opened.
    #[test]
    fn repair_patch_dir_is_refused_alongside_the_options_it_replaces() {
        let d = tempfile::tempdir().unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let b = file(&d, "b.jsonl", b"{\"id\":2,\"q\":\"b\"}\n");
        let p = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l]);
        assert_eq!(code, 0, "{err}");
        let pd = here("patches");
        std::fs::create_dir(&pd).unwrap();
        std::fs::write(here("patches/a.patch.jsonl"), b"{\"id\":1,\"q\":\"A\"}\n").unwrap();
        let refused = |args: &[&str], says: &str| {
            let (code, _, err) = run_args(args);
            assert_eq!(code, 2, "{args:?} said {err}");
            assert!(err.contains(says), "{args:?} said {err}");
        };
        refused(
            &[
                "repair",
                &a,
                &b,
                "--patch-dir",
                &pd,
                "--patches",
                &p,
                "--in-place",
            ],
            "choose which",
        );
        refused(
            &["repair", "--patch-dir", &pd, "--in-place"],
            "give it TARGET",
        );
        refused(
            &["repair", &a, &b, "--patch-dir", &pd],
            "writes several files at once",
        );
        refused(
            &[
                "repair",
                &a,
                &b,
                "--patch-dir",
                &pd,
                "-o",
                &here("out.jsonl"),
            ],
            "drop -o",
        );
        refused(
            &[
                "repair",
                &a,
                &b,
                "--patch-dir",
                &here("nosuch"),
                "--in-place",
            ],
            "is no folder of patches",
        );
        refused(
            &[
                "repair",
                &a,
                &here("gone.jsonl"),
                "--patch-dir",
                &pd,
                "--in-place",
            ],
            "no records file to repair",
        );
        refused(
            &[
                "repair",
                &a,
                "--revert",
                &l,
                "--patch-dir",
                &pd,
                "--in-place",
            ],
            "drop --patches or --patch-dir",
        );
        refused(
            &[
                "repair",
                "--all-files",
                "--revert",
                &l,
                "--patch-dir",
                &pd,
                "--in-place",
            ],
            "drop --patches or --patch-dir",
        );
        refused(
            &[
                "repair",
                &a,
                &b,
                "--patch-dir",
                &pd,
                "--in-place",
                "--dry-run",
            ],
            "--dry-run writes nothing",
        );
        refused(
            &["repair", &a, "--patch-dir", "", "--in-place"],
            "needs a folder",
        );
        // A single file does not need a folder's pairing at all, so the modes that answer for one file
        // stand: the run writes where the plain single-file run would.
        let (code, out, _) = run_args(&["repair", &a, "--patch-dir", &pd, "--in-place"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.jsonl")).unwrap(),
            "{\"id\":1,\"q\":\"A\"}\n"
        );
    }

    /// A file an older copy went back over still has its correction in the ledger, so the run that puts it
    /// back asks the ledger the forward question — and a replay that has nothing left to change says so
    /// without writing, the way an undo does.
    #[test]
    fn a_replay_puts_a_file_back_to_what_its_rounds_left() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let before = "{\"id\":1,\"q\":\"old\",\"n\":7}\n{\"id\":2,\"q\":\"old\"}\n";
        let a = file(&d, "a.jsonl", before.as_bytes());
        let p = file(
            &d,
            "p.jsonl",
            b"{\"id\":1,\"q\":\"new\"}\n{\"id\":2,\"q\":\"new2\",\"tag\":\"x\"}\n",
        );
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l]);
        assert_eq!(code, 0, "{err}");
        // What the round left in the file is what the replay is measured against, so it is read here
        // rather than typed out again.
        let after = read("a.jsonl");
        // An older copy of the file came back over the repaired one, which is what the round is there to
        // answer without anyone keeping the patch that wrote it.
        std::fs::write(&a, before).unwrap();
        let (code, out, _) = run_args(&["repair", &a, "--replay", &l, "--verify"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("still disagrees"), "{out}");
        let (code, out, _) = run_args(&["repair", &a, "--replay", &l, "--dry-run"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("would replay 2 records of 2"), "{out}");
        assert_eq!(read("a.jsonl"), before, "a dry run writes nothing");
        let (code, out, _) = run_args(&["repair", &a, "--replay", &l, "--in-place"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("replayed 2 records of 2"), "{out}");
        assert!(out.contains("verified"), "{out}");
        assert_eq!(read("a.jsonl"), after);
        // The second replay finds nothing to change, and asking again costs the file nothing.
        let (code, out, _) = run_args(&["repair", &a, "--replay", &l, "--in-place"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("replayed 0 records of 2"), "{out}");
        assert_eq!(read("a.jsonl"), after);
        // The campaign reads clean, which is the same question the reconciliation had been asking by
        // patch file.
        let (code, out, _) = run_args(&["ledger", &l, "--files"]);
        assert_eq!(code, 0, "{out}");
        // A run named with no TARGET takes the file the ledger spoke of first, the way an undo does.
        std::fs::write(&a, before).unwrap();
        let (code, out, _) = run_args(&["repair", "--replay", &l, "--in-place"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(read("a.jsonl"), after);
    }

    /// The drift a patch cannot carry — a field a round took out of the file — is the drift a replay does
    /// carry, and the reconciliation names the command that closes it.
    #[test]
    fn a_replay_carries_the_drift_no_patch_can_say() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let p = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"A\",\"tag\":\"t\"}\n");
        let l1 = file(&d, "l1.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l1]);
        assert_eq!(code, 0, "{err}");
        // An undo round, written as its own ledger: it is the round that took `tag` out of the file.
        let l2 = file(&d, "l2.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--revert", &l1, "--in-place", "--ledger", &l2]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(read("a.jsonl"), "{\"id\":1,\"q\":\"a\"}\n");
        // Somebody put the field back by hand, which is a drift a patch has no way to answer.
        std::fs::write(&a, "{\"id\":1,\"q\":\"a\",\"tag\":\"t\"}\n").unwrap();
        let pd = here("patches");
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files", "--patch-dir", &pd]);
        assert_eq!(code, 1, "{out}");
        // The patch holds what it can say and the report names the field it has to leave standing, with
        // the run that carries it.
        assert!(
            out.contains("  1 field, which only an undo takes out again"),
            "{out}"
        );
        assert!(
            out.contains(&format!(
                "put back everything the rounds left with: verilume-cli repair {a} --replay {l1} \
                 --replay {l2} --in-place"
            )),
            "{out}"
        );
        assert_eq!(read("patches/a.patch.jsonl"), "{\"id\":1,\"q\":\"a\"}\n");
        // The patch the report wrote is worth applying and still does not settle the file: a patch line
        // can say what a field is to be told, never that it is to go.
        let (code, out, _) = run_args(&[
            "repair",
            &a,
            "--patches",
            &format!("{pd}/a.patch.jsonl"),
            "--in-place",
        ]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(read("a.jsonl"), "{\"id\":1,\"q\":\"a\",\"tag\":\"t\"}\n");
        // And the command the report printed closes the drift the patch had to leave standing.
        let (code, out, _) =
            run_args(&["repair", &a, "--replay", &l1, "--replay", &l2, "--in-place"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("replayed 1 record of 1"), "{out}");
        assert_eq!(read("a.jsonl"), "{\"id\":1,\"q\":\"a\"}\n");
        let (code, out, _) = run_args(&["ledger", &l1, &l2, "--files"]);
        assert_eq!(code, 0, "{out}");
        // One ledger of the campaign is enough, because the forward read stops at the newest round that
        // spoke of each field: the round that took the field out is the one that has the last word.
        std::fs::write(&a, "{\"id\":1,\"q\":\"a\",\"tag\":\"t\"}\n").unwrap();
        let (code, out, _) = run_args(&["repair", &a, "--replay", &l2, "--in-place"]);
        assert_eq!(code, 0, "{out}");
        assert_eq!(read("a.jsonl"), "{\"id\":1,\"q\":\"a\"}\n");
        let (code, out, _) = run_args(&["ledger", &l2, "--files"]);
        assert_eq!(code, 0, "{out}");
    }

    /// A run reads a ledger one way per command, and a replay takes its corrections and its key from it,
    /// so the options that would give a second answer are refused rather than outvoted.
    #[test]
    fn a_replay_reads_one_ledger_one_way_per_run() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let a = file(&d, "a.jsonl", b"{\"id\":1,\"q\":\"old\"}\n");
        let p = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"new\"}\n");
        let l = file(&d, "l.jsonl", b"");
        let (code, _, err) =
            run_args(&["repair", &a, "--patches", &p, "--in-place", "--ledger", &l]);
        assert_eq!(code, 0, "{err}");
        std::fs::write(&a, "{\"id\":1,\"q\":\"old\"}\n").unwrap();
        for (extra, said) in [
            (vec!["--patches", p.as_str()], "drop --patches"),
            (vec!["--key", "id"], "drop --key"),
            (
                vec!["--revert", l.as_str()],
                "choose which one the run writes",
            ),
        ] {
            let mut args = vec!["repair", a.as_str(), "--replay", l.as_str()];
            args.extend(extra);
            args.push("--dry-run");
            let (code, _, err) = run_args(&args);
            assert_eq!((code, err.contains(said)), (2, true), "{err}");
        }
        // A file no round of the campaign repaired is refused rather than written from the rounds of
        // another, because a campaign of several files cannot guess which one the name stood for.
        let b = file(&d, "b.jsonl", b"{\"id\":1,\"q\":\"elsewhere\"}\n");
        let c = file(&d, "c.jsonl", b"{\"id\":1,\"q\":\"carol\"}\n");
        let pc = file(&d, "pc.jsonl", b"{\"id\":1,\"q\":\"kept\"}\n");
        let camp = here("camp.jsonl");
        for (rec, pat) in [(&a, &p), (&c, &pc)] {
            let (code, _, err) = run_args(&[
                "repair",
                rec,
                "--patches",
                pat,
                "--in-place",
                "--ledger",
                &camp,
            ]);
            assert_eq!(code, 0, "{err}");
        }
        let (code, _, err) = run_args(&["repair", &b, "--replay", &camp, "--in-place"]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("nothing here writes this file"), "{err}");
        assert_eq!(read("b.jsonl"), "{\"id\":1,\"q\":\"elsewhere\"}\n");
        // The record of a --json run names the ledgers under the direction it read them, which is how a
        // script tells a replay from a revert without keeping the command line beside the output.
        let v = json_of(&["repair", &c, "--replay", &camp, "--dry-run", "--json"]);
        assert_eq!(v["replay"], serde_json::json!([camp]), "{v}");
        assert_eq!(v["revert"], serde_json::json!([]), "{v}");
        let v = json_of(&["repair", &c, "--revert", &camp, "--dry-run", "--json"]);
        assert_eq!(v["revert"], serde_json::json!([camp]), "{v}");
        assert_eq!(v["replay"], serde_json::json!([]), "{v}");
    }

    /// A campaign of several records files is put forward as a whole, one write each, and the run that
    /// walks them closes with the count of files it wrote — which is the half a per-file command cannot
    /// say.
    #[test]
    fn a_replay_walks_every_file_of_a_campaign() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let camp = here("camp.jsonl");
        let old = |who: &str| format!("{{\"id\":1,\"q\":\"old{who}\"}}\n");
        for who in ["a", "b", "c"] {
            let rec = file(&d, &format!("{who}.jsonl"), old(who).as_bytes());
            let pat = file(
                &d,
                &format!("p{who}.jsonl"),
                format!("{{\"id\":1,\"q\":\"fix{who}\"}}\n").as_bytes(),
            );
            let (code, _, err) = run_args(&[
                "repair",
                &rec,
                "--patches",
                &pat,
                "--in-place",
                "--ledger",
                &camp,
            ]);
            assert_eq!(code, 0, "{err}");
        }
        // The campaign undone in full, then asked the forward question with its files standing open.
        let (code, out, _) = run_args(&["repair", "--revert", &camp, "--all-files", "--in-place"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("3 records files: 3 took a change"), "{out}");
        assert_eq!(read("a.jsonl"), old("a"));
        let (code, out, _) = run_args(&["repair", "--replay", &camp, "--all-files", "--verify"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("3 records files: 0 say what"), "{out}");
        let (code, out, _) = run_args(&["repair", "--replay", &camp, "--all-files", "--in-place"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("3 records files: 3 took a change"), "{out}");
        for who in ["a", "b", "c"] {
            assert_eq!(
                read(&format!("{who}.jsonl")),
                format!("{{\"id\":1,\"q\":\"fix{who}\"}}\n"),
                "{who} came back forward"
            );
        }
        // The merged ledger of the campaign answers for all of its files too, which is what the report
        // of a merge prints a redo line for.
        let all = here("all.jsonl");
        let (code, out, _) = run_args(&["ledger", &camp, "--merge", "-o", &all]);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains("  redo all with: verilume-cli repair --replay ")
                && out.contains(&format!("{all} --all-files --in-place")),
            "{out}"
        );
        let each: Vec<&str> = out
            .lines()
            .filter(|l| l.starts_with("  undo with:"))
            .collect();
        assert_eq!(each.len(), 3, "{out}");
        let writes = format!("--revert {all} --in-place");
        for line in &each {
            assert!(line.ends_with(&writes), "{line}");
        }
        // A ledger that speaks for a folder says so: the audit names the first file as the one it read
        // and the rest of them beside it, rather than leaving a reader to guess the campaign was one file.
        let (code, out, _) = run_args(&["ledger", &camp]);
        assert_eq!(code, 0, "{out}");
        let rest = out
            .lines()
            .find(|l| l.starts_with("  also holds the rounds of:"))
            .unwrap_or_default();
        assert!(
            rest.contains("b.jsonl, ") && rest.ends_with("c.jsonl"),
            "the audit names the rest of the campaign: {out}"
        );
    }

    /// A shared ledger answers for the files its entries name and refuses the ones it never
    /// repaired, because a revert that finds no record of them reports restoring nothing as a
    /// round it verified.
    #[test]
    fn repair_refuses_to_revert_a_file_no_ledger_in_the_campaign_repaired() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let e = file(&d, "e.jsonl", b"{\"id\":1,\"q\":\"first\"}\n");
        let f = file(&d, "f.jsonl", b"{\"id\":1,\"q\":\"second\"}\n");
        let g = file(&d, "g.jsonl", b"{\"id\":1,\"q\":\"third\"}\n");
        let pe = file(&d, "pe.jsonl", b"{\"id\":1,\"q\":\"E\"}\n");
        let pf = file(&d, "pf.jsonl", b"{\"id\":1,\"q\":\"F\"}\n");
        let camp = here("camp.jsonl");
        for (rec, patch) in [(&e, &pe), (&f, &pf)] {
            let (code, _, err) = run_args(&[
                "repair",
                rec,
                "--patches",
                patch,
                "--ledger",
                &camp,
                "--in-place",
            ]);
            assert_eq!(code, 0, "{err}");
        }
        assert_eq!(
            (read("e.jsonl"), read("f.jsonl")),
            (
                "{\"id\":1,\"q\":\"E\"}\n".to_string(),
                "{\"id\":1,\"q\":\"F\"}\n".to_string()
            ),
            "both rounds share one ledger"
        );
        // The file the campaign never touched is refused, and the refusal says what the ledger does
        // hold, which is the information a person needs to point the run at the right round.
        let (code, _, err) = run_args(&["repair", &g, "--revert", &camp, "--in-place"]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("g.jsonl"), "{err}");
        assert!(err.contains("e.jsonl") && err.contains("f.jsonl"), "{err}");
        assert_eq!(read("g.jsonl"), "{\"id\":1,\"q\":\"third\"}\n");
        assert_eq!(read("f.jsonl"), "{\"id\":1,\"q\":\"F\"}\n");
        // A file the campaign did repair is restored on its own, with the sibling named as left
        // standing rather than folded into the write.
        let (code, out, err) = run_args(&["repair", &f, "--revert", &camp, "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("verified"), "{out}");
        assert!(err.contains("e.jsonl"), "{err}");
        assert_eq!(read("f.jsonl"), "{\"id\":1,\"q\":\"second\"}\n");
        assert_eq!(
            read("e.jsonl"),
            "{\"id\":1,\"q\":\"E\"}\n",
            "the sibling keeps its own round"
        );
    }

    /// A campaign that finished is undone as a whole. The ledgers know which files they hold rounds
    /// of, so one command writes every one of them back rather than leaving a person to name them
    /// one at a time, or to undo the first and believe the campaign was restored.
    #[test]
    fn repair_all_files_undoes_every_file_a_campaign_ledger_names() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let e = file(
            &d,
            "e.jsonl",
            b"{\"id\":1,\"q\":\"first\"}\n{\"id\":2,\"q\":\"two\"}\n",
        );
        let f = file(&d, "f.jsonl", b"{\"id\":1,\"q\":\"second\"}\n");
        let pe = file(&d, "pe.jsonl", b"{\"id\":1,\"q\":\"E\"}\n");
        let pf = file(&d, "pf.jsonl", b"{\"id\":1,\"q\":\"F\"}\n");
        let camp = here("camp.jsonl");
        for (rec, patch) in [(&e, &pe), (&f, &pf)] {
            let (code, _, err) = run_args(&[
                "repair",
                rec,
                "--patches",
                patch,
                "--ledger",
                &camp,
                "--in-place",
            ]);
            assert_eq!(code, 0, "{err}");
        }
        // A run over several files cannot be pointed at one output or asked about one target, and it
        // has to be told which of the three things that write files does it means.
        let (code, _, err) = run_args(&["repair", "--all-files"]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("--revert or --replay LEDGER"), "{err}");
        let (code, _, err) = run_args(&["repair", "--revert", &camp, "--all-files"]);
        assert_eq!(
            code, 2,
            "a campaign undo that writes nothing is refused: {err}"
        );
        assert!(err.contains("--in-place"), "{err}");
        let (code, _, err) =
            run_args(&["repair", &e, "--revert", &camp, "--all-files", "--in-place"]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("no TARGET"), "{err}");
        let (code, _, err) = run_args(&[
            "repair",
            "--revert",
            &camp,
            "--all-files",
            "-o",
            &here("out.jsonl"),
        ]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("drop -o"), "{err}");
        // A dry run names both files and writes neither, and says nothing about a file it is itself
        // about to put back.
        let (code, out, err) = run_args(&["repair", "--revert", &camp, "--all-files", "--dry-run"]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("e.jsonl: would restore 1 record"), "{out}");
        assert!(out.contains("f.jsonl: would restore 1 record"), "{out}");
        assert!(
            out.contains("2 records files: 2 took a change or already had it"),
            "{out}"
        );
        assert!(!out.contains("left alone"), "{out}");
        assert!(!err.contains("left alone"), "{err}");
        assert_eq!(
            read("e.jsonl"),
            "{\"id\":1,\"q\":\"E\"}\n{\"id\":2,\"q\":\"two\"}\n",
            "--dry-run writes nothing"
        );
        // The real undo: every file back where the campaign found it, counted on a line of its own.
        let (code, out, err) =
            run_args(&["repair", "--revert", &camp, "--all-files", "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("e.jsonl: restored 1 record"), "{out}");
        assert!(out.contains("f.jsonl: restored 1 record"), "{out}");
        assert!(!err.contains("left alone"), "{err}");
        assert_eq!(
            read("e.jsonl"),
            "{\"id\":1,\"q\":\"first\"}\n{\"id\":2,\"q\":\"two\"}\n"
        );
        assert_eq!(read("f.jsonl"), "{\"id\":1,\"q\":\"second\"}\n");
        // Asked again the campaign has nothing left to give back, which is what a single file says
        // too: the values are already the ones the ledger found there.
        let (code, out, err) =
            run_args(&["repair", "--revert", &camp, "--all-files", "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert!(
            out.matches("already said so").count() == 2,
            "both files report the round is already back: {out}"
        );
        // A file the campaign repaired that has since been deleted is named as skipped, and the rest
        // still goes back; the campaign is not wholly undone, so the run says so with its code.
        for (rec, patch) in [(&e, &pe), (&f, &pf)] {
            let (code, _, err) = run_args(&[
                "repair",
                rec,
                "--patches",
                patch,
                "--ledger",
                &camp,
                "--in-place",
            ]);
            assert_eq!(code, 0, "{err}");
        }
        std::fs::remove_file(d.path().join("f.jsonl")).unwrap();
        // A campaign checked as a whole counts the file it cannot find separately from the one whose
        // values have not gone back, because only the second is a correction worth arguing about.
        let (code, out, err) = run_args(&["repair", "--revert", &camp, "--all-files", "--verify"]);
        assert_eq!(code, 1, "{err}");
        assert!(
            out.contains(
                "2 records files: 0 say what their corrections say, 1 do not, 1 not there"
            ),
            "{out}"
        );
        let (code, out, err) = run_args(&[
            "repair",
            "--revert",
            &camp,
            "--all-files",
            "--in-place",
            "--json",
        ]);
        assert_eq!(code, 1, "{err}");
        assert!(!out.contains("records files"), "{out}");
        assert!(err.contains("skipped:") && err.contains("f.jsonl"), "{err}");
        assert_eq!(out.matches("\"file\":").count(), 1, "{out}");
        let expected = format!("\"file\":{}", serde_json::to_string(&e).unwrap());
        assert!(
            out.contains(&expected),
            "the record says which file it counts: {out}"
        );
        assert_eq!(
            read("e.jsonl"),
            "{\"id\":1,\"q\":\"first\"}\n{\"id\":2,\"q\":\"two\"}\n"
        );
        // The merged ledger is the file a campaign keeps, so it is the one that has to say how the
        // whole of it goes back, and the command it prints is the one that does.
        file(&d, "f.jsonl", b"{\"id\":1,\"q\":\"F\"}\n");
        let all = here("all.jsonl");
        let (code, out, err) = run_args(&["ledger", &camp, "--merge", "-o", &all]);
        assert_eq!(code, 0, "{err}");
        assert!(
            out.lines()
                .any(|l| l.starts_with("  undo all with:") && l.contains("--all-files --in-place")),
            "{out}"
        );
        assert_eq!(
            out.lines()
                .filter(|l| l.starts_with("  undo with:"))
                .count(),
            2,
            "one command per file, besides the campaign's own: {out}"
        );
        let (code, out, err) = run_args(&["repair", "--revert", &all, "--all-files", "--in-place"]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("f.jsonl: restored 1 record"), "{out}");
        assert_eq!(read("f.jsonl"), "{\"id\":1,\"q\":\"second\"}\n");
    }

    /// A file of the campaign that cannot be read at all is a refusal rather than a finding: the walk
    /// writes the files it can reach, names the one it could not, and comes back with 2 — the code that
    /// says the run was handed something it would not do, which is a different thing from a campaign with
    /// work left, and the counts line has to say both.
    #[test]
    fn a_campaign_walk_refuses_a_file_it_cannot_read() {
        let d = tempfile::tempdir().unwrap();
        let read = |name: &str| std::fs::read_to_string(d.path().join(name)).unwrap();
        let here = |name: &str| format!("{}/{}", d.path().display(), name);
        let e = file(&d, "e.jsonl", b"{\"id\":1,\"q\":\"first\"}\n");
        let f = file(&d, "f.jsonl", b"{\"id\":1,\"q\":\"second\"}\n");
        let pe = file(&d, "pe.jsonl", b"{\"id\":1,\"q\":\"E\"}\n");
        let pf = file(&d, "pf.jsonl", b"{\"id\":1,\"q\":\"F\"}\n");
        let camp = here("camp.jsonl");
        for (rec, patch) in [(&e, &pe), (&f, &pf)] {
            let (code, _, err) = run_args(&[
                "repair",
                rec,
                "--patches",
                patch,
                "--ledger",
                &camp,
                "--in-place",
            ]);
            assert_eq!(code, 0, "{err}");
        }
        // One output was replaced by a folder of its own name, which is what an archive unpacked over a
        // campaign leaves behind. The ledger still names the file, so the walk still tries it.
        std::fs::remove_file(&e).unwrap();
        std::fs::create_dir(d.path().join("e.jsonl")).unwrap();
        let (code, out, err) =
            run_args(&["repair", "--revert", &camp, "--all-files", "--in-place"]);
        assert_eq!(code, 2, "{out} {err}");
        assert!(out.contains("f.jsonl: restored 1 record"), "{out}");
        assert!(
            out.contains("2 records files: 1 took a change or already had it, 1 refused"),
            "{out}"
        );
        assert!(err.contains("verilume repair:"), "{err}");
        // The file it could reach went back all the same, which is the half a refusal must not undo.
        assert_eq!(read("f.jsonl"), "{\"id\":1,\"q\":\"second\"}\n");
    }

    /// A campaign is a folder full of files, which is how they get named: a pattern or `-r DIR
    /// --names` finds the rounds, a file two names match is read once, and one option undoes them
    /// all.
    #[test]
    fn ledger_names_a_campaign_by_pattern() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().display().to_string();
        let first = b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n";
        let rec = file(&d, "rec.jsonl", first);
        file(&d, "p1.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
        file(&d, "p2.jsonl", b"{\"id\":2,\"q\":\"BB\"}\n");
        let rounds = d.path().join("rounds");
        std::fs::create_dir(&rounds).unwrap();
        // One option, every file: patches and the undo both read a campaign by its name, which the
        // count of records it would repair says before it writes anything.
        let (code, out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &format!("{root}/p*.jsonl"),
            "--dry-run",
        ]);
        assert_eq!(code, 0, "{err}");
        let report = out + &err;
        assert!(report.contains("2 records of 2"), "{report}");
        // A glob over the whole folder reads the records file among the patches, which is the one
        // file that cannot correct itself; the message names it rather than a patch clash.
        let (code, _, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &format!("{root}/*.jsonl"),
            "--dry-run",
        ]);
        assert_eq!(
            (code, err.contains("cannot correct itself")),
            (2, true),
            "{err}"
        );
        let said = |text: &str| text.lines().filter(|l| l.starts_with('“')).count();
        for n in 1..=2 {
            let patch = format!("{root}/p{n}.jsonl");
            let ledger = format!("{}/l{n}.jsonl", rounds.display());
            let (code, _, err) = run_args(&[
                "repair",
                &rec,
                "--patches",
                &patch,
                "--ledger",
                &ledger,
                "--in-place",
            ]);
            assert_eq!(code, 0, "{err}");
        }

        let folder = rounds.display().to_string();
        let any = format!("{folder}/*.jsonl");
        let (code, out, err) = run_args(&["ledger", &any]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(said(&out), 2, "{out}");
        // The same file by a name and by a pattern is still one round, not two.
        let one = format!("{folder}/l1.jsonl");
        let (code, out, err) = run_args(&["ledger", &one, &any]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(said(&out), 2, "{out}");
        let (code, out, err) = run_args(&["ledger", "-r", &folder, "--names", "l*.jsonl"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(said(&out), 2, "{out}");
        // A pattern that matches nothing says so rather than reporting an empty campaign.
        let (code, _, err) = run_args(&["ledger", &format!("{root}/nosuch-*.jsonl")]);
        assert_eq!((code, err.contains("no files match")), (2, true), "{err}");
        let (code, _, err) = run_args(&["repair", &rec, "--revert", &any, "--in-place", "--force"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            std::fs::read(&rec).unwrap(),
            first,
            "one pattern reverts the whole campaign"
        );
        // A revert does not consume its rounds: the same pattern still folds the campaign, and the
        // file it writes says what the two rounds said.
        let (code, out, err) = run_args(&[
            "ledger",
            &any,
            "--merge",
            "-o",
            &format!("{folder}/all.jsonl"),
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("merged 2 ledgers, 2 records"), "{out}");
    }

    /// A campaign is a tree rather than a folder: rounds arrive a wave to a folder, corpora sit under
    /// their own folders, and a name that only reached the last component could not ask for any of it.
    /// `*` now matches inside a folder name too and `**` stands for any depth, hidden folders excepted
    /// unless the pattern names one outright.
    #[test]
    fn inputs_reach_into_folders_by_pattern() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().display().to_string();
        for folder in ["data/sub", "data/.private", "rounds/w1", "rounds/w2"] {
            std::fs::create_dir_all(d.path().join(folder)).unwrap();
        }
        let rec = file(&d, "data/rec.jsonl", b"{\"id\":1,\"a\":\"A\"}\n");
        file(&d, "data/sub/rec.jsonl", b"{\"id\":2,\"a\":\"B\"}\n");
        file(&d, "data/.private/rec.jsonl", b"{\"id\":9,\"a\":\"H\"}\n");
        file(&d, "rounds/w1/p.jsonl", b"{\"id\":1,\"a\":\"W1\"}\n");
        file(&d, "rounds/w2/p.jsonl", b"{\"id\":2,\"a\":\"W2\"}\n");
        file(&d, "rounds/w2/q.jsonl", b"{\"id\":9,\"a\":\"FIX9\"}\n");
        // Both halves of a campaign at once: the corpora wherever they sit, and the rounds of every
        // wave merged into one set of corrections.
        let (code, report, err) = run_args(&[
            "repair",
            &format!("{root}/data/**/rec.jsonl"),
            "--patches",
            &format!("{root}/rounds/**/p.jsonl"),
            "--dry-run",
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(report.matches(": would repair").count(), 2, "{report}");
        let report_posix = report.replace('\\', "/");
        assert!(report_posix.contains("data/rec.jsonl"), "{report}");
        assert!(report_posix.contains("data/sub/rec.jsonl"), "{report}");
        // The hidden folder is not part of `**`, which is the rule a folder listing already keeps, and
        // naming it outright is how a person reaches it anyway.
        assert!(!report.contains(".private"), "{report}");
        let (code, report, err) = run_args(&[
            "repair",
            &format!("{root}/data/.private/*.jsonl"),
            "--patches",
            &format!("{root}/rounds/**/q.jsonl"),
            "--dry-run",
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(report.contains("a: \"H\" -> \"FIX9\""), "{report}");
        // `*` in a folder component matches one folder, the way a shell's does, so one file is named
        // and its report carries no name in front of it.
        let (code, report, err) = run_args(&[
            "repair",
            &format!("{root}/data/*/rec.jsonl"),
            "--patches",
            &format!("{root}/rounds/w2/p.jsonl"),
            "--dry-run",
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(report.starts_with("would repair 1 record"), "{report}");
        // The same file reached by a pattern and by its own name is repaired once, so a run over a
        // tree the person also named part of says 2 rather than 3.
        let (code, report, err) = run_args(&[
            "repair",
            &format!("{root}/data/**/rec.jsonl"),
            &rec,
            "--patches",
            &format!("{root}/rounds/w1/p.jsonl"),
            "--dry-run",
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(report.matches(": would repair").count(), 2, "{report}");
        assert!(
            report.contains("2 records files: 1 took a change or already had it, 1 took nothing"),
            "{report}"
        );
        // A name whose folder is missing is said by the operating system, and a name whose folder is
        // there but holds no match is said by the pattern, which is the difference a mistyped path
        // needs to be told apart by.
        let (code, _, err) = run_args(&[
            "repair",
            &format!("{root}/nope/*.jsonl"),
            "--patches",
            &format!("{root}/rounds/w1/p.jsonl"),
            "--dry-run",
        ]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("nope/*.jsonl"), "{err}");
        let (code, _, err) = run_args(&[
            "repair",
            &format!("{root}/data/no*.jsonl"),
            "--patches",
            &format!("{root}/rounds/w1/p.jsonl"),
            "--dry-run",
        ]);
        assert_eq!((code, err.contains("no files match")), (2, true), "{err}");
    }

    /// The folder a command runs in is what a name with no folder in front of it stands in, which is
    /// the shape a person reaches for over the campaigns lying beside them: `p*.jsonl` and
    /// `**/round*.jsonl` both have to expand there, and come back as typed rather than with the `./`
    /// the folder listing had to start from.
    #[test]
    fn a_bare_pattern_names_the_files_beside_the_command() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("waves")).unwrap();
        let first = b"{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n";
        let after = b"{\"id\":1,\"q\":\"A\"}\n{\"id\":2,\"q\":\"BB\"}\n";
        std::fs::write(d.path().join("rec.jsonl"), first).unwrap();
        std::fs::write(d.path().join("p1.jsonl"), b"{\"id\":1,\"q\":\"A\"}\n").unwrap();
        std::fs::write(d.path().join("p2.jsonl"), b"{\"id\":2,\"q\":\"BB\"}\n").unwrap();
        let named = |p: &str| {
            let cancel = CancelToken::new();
            let found =
                expand_pattern(Path::new(p), &cancel, crate::find_files::MAX_FILES).unwrap();
            found
                .into_iter()
                .map(|f| f.to_string_lossy().into_owned())
                .collect::<Vec<String>>()
        };
        in_dir(d.path(), || {
            // Both a bare TARGET and a bare pattern of patches reach the files: the command was typed
            // in their folder, so that folder is the one asked about.
            let (code, report, err) = run_args(&[
                "repair",
                "rec.jsonl",
                "--patches",
                "p*.jsonl",
                "--ledger",
                "round1.jsonl",
                "--in-place",
            ]);
            assert_eq!(code, 0, "{err}");
            let said = report + &err;
            assert!(said.contains("repaired 2 records of 2"), "{said}");
            assert!(!said.contains("./"), "a name stays as typed: {said}");
            std::fs::copy("round1.jsonl", "waves/round2.jsonl").unwrap();
            assert_eq!(named("p*.jsonl"), ["p1.jsonl", "p2.jsonl"]);
            assert_eq!(
                named("*.jsonl"),
                ["p1.jsonl", "p2.jsonl", "rec.jsonl", "round1.jsonl"]
            );
            assert_eq!(
                named("./*.jsonl"),
                named("*.jsonl"),
                "one file by two spellings is one file"
            );
            let nested = format!("waves{}round2.jsonl", std::path::MAIN_SEPARATOR);
            assert_eq!(
                named("**/round*.jsonl"),
                ["round1.jsonl", nested.as_str()],
                "nested names carry the platform's separator"
            );
            // The reconciliation a drift reports names the rounds the way the command asked for them,
            // and the run it prints for someone to paste is one that works as printed.
            std::fs::write("rec.jsonl", first).unwrap();
            let (code, out, err) =
                run_args(&["ledger", "round*.jsonl", "--patch-dir", "pd", "--files"]);
            let said = out + &err;
            assert_eq!(code, 1, "the drift is still a drift: {said}");
            assert!(said.contains("--replay round1.jsonl"), "{said}");
            assert!(
                !said.contains("./"),
                "nothing to fix before pasting: {said}"
            );
            let (code, out, err) = run_args(&[
                "repair",
                "rec.jsonl",
                "--replay",
                "round*.jsonl",
                "--in-place",
            ]);
            assert_eq!(code, 0, "{err}");
            assert!(out.contains("replayed 2 records of 2"), "{out}");
            assert_eq!(std::fs::read("rec.jsonl").unwrap(), after);
            // Nothing beside the command matching is still the pattern's own answer, not the
            // operating system's, because the folder it looked in was there.
            let (code, _, err) = run_args(&["ledger", "nosuch-*.jsonl"]);
            assert_eq!((code, err.contains("no files match")), (2, true), "{err}");
        });
    }

    /// The mark a rename would step over: `--in-place` asks the file itself, and `--force` is the
    /// answer a script gives.
    #[test]
    fn in_place_leaves_a_read_only_file_alone() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(&d, "rec.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let patch = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"b\"}\n");
        let mut p = std::fs::metadata(&rec).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&rec, p).unwrap();
        for args in [
            vec!["repair", &rec, "--patches", &patch, "--in-place"],
            vec!["replace", "a", "b", &rec, "--in-place"],
        ] {
            let (code, _, err) = run_args(&args);
            let wants = code == 2 && err.contains("read-only");
            assert!(wants, "{args:?}: {code} {err}");
        }
        assert_eq!(
            std::fs::read_to_string(d.path().join("rec.jsonl")).unwrap(),
            "{\"id\":1,\"q\":\"a\"}\n",
            "a refused write leaves the file alone"
        );
        // Reading the file is not writing it: without --in-place the mark is nobody's business, and
        // the report keeps out of the records on stdout.
        let (code, out, _) = run_args(&["repair", &rec, "--patches", &patch]);
        assert_eq!(
            (code, out.as_str()),
            (0, "{\"id\":1,\"q\":\"b\"}\n"),
            "the repaired record, and nothing else, on stdout"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("rec.jsonl")).unwrap(),
            "{\"id\":1,\"q\":\"a\"}\n",
            "stdout does not write the file"
        );
        assert_eq!(
            run_args(&["repair", &rec, "--patches", &patch, "--in-place", "--force"]).0,
            0
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("rec.jsonl")).unwrap(),
            "{\"id\":1,\"q\":\"b\"}\n",
            "--force is the answer a script gives"
        );
    }

    /// The record goes in before the file it describes is swapped, so a ledger that cannot be
    /// written stops the repair instead of leaving it unrecorded and there is no way back.
    #[test]
    fn a_ledger_that_cannot_be_written_stops_the_repair() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(&d, "rec.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
        let patch = file(&d, "p.jsonl", b"{\"id\":1,\"q\":\"b\"}\n");
        let led = d.path().join("led.jsonl");
        // A directory cannot be appended to even by root, which is how CI's container runs.
        std::fs::create_dir(&led).unwrap();
        let led = led.to_str().unwrap();
        let (code, _, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--in-place",
            "--ledger",
            led,
        ]);
        assert!(code == 2 && err.contains("led.jsonl"), "{code} {err}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("rec.jsonl")).unwrap(),
            "{\"id\":1,\"q\":\"a\"}\n",
            "a repair with nowhere to record itself does not happen"
        );
        assert_eq!(
            std::fs::read_dir(d.path())
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
                .count(),
            0,
            "the temp file goes with the attempt"
        );
        // With -o the target was never at risk, so the records are written and only the undo record
        // is missing — which is what the message says.
        let out = d.path().join("out.jsonl");
        let (code, _, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "-o",
            &out.display().to_string(),
            "--ledger",
            led,
        ]);
        assert!(
            code == 2 && err.contains("holds the corrections"),
            "{code} {err}"
        );
        assert_eq!(
            std::fs::read_to_string(&out).unwrap(),
            "{\"id\":1,\"q\":\"b\"}\n",
            "the output file is what was asked for"
        );
    }

    #[test]
    fn extract_matches() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "a.log", b"GET /a 200\nGET /b 404\nPOST /a 200\n");
        assert_eq!(
            run_args(&["extract", "-E", "[0-9]{3}", &log]).1,
            "200\n404\n200\n"
        );
        assert_eq!(
            run_args(&["extract", "-E", "--count", "-g", "1", r"(GET|POST) /", &log]).1,
            "2\tGET\n1\tPOST\n"
        );
        assert_eq!(run_args(&["extract", "-E", "-g", "2", "(x)", &log]).0, 2);
        assert_eq!(run_args(&["extract", "nope", &log]).0, 1);
    }

    #[test]
    fn compare_logs() {
        let d = tempfile::tempdir().unwrap();
        let log = file(
            &d,
            "app.log",
            b"10:00:00 INFO req 1 ok\n10:00:01 INFO req 2 ok\n10:30:00 INFO req 3 ok\n10:30:01 ERROR disk full\n",
        );
        // One log, before and after 10:30.
        let (code, out, err) =
            run_args(&["compare-logs", &log, "--a-to", "10:30", "--b-from", "10:30"]);
        assert_eq!(code, 0, "{err}");
        assert!(out.starts_with("# Log comparison\n"), "{out}");
        assert!(out.contains("| Lines | 2 | 2 | +0.0 % |"), "{out}");
        assert!(
            out.contains("| 1 | 50.00 % | ERROR | `ERROR disk full` |"),
            "{out}"
        );
        assert!(
            out.contains("| 2 | 1 | 100.00 % | 50.00 % | −50.00 pp | INFO |"),
            "{out}"
        );
        // Two logs; the same file twice has no changes.
        let (code, out, _) = run_args(&["compare-logs", &log, &log, "--top", "1"]);
        assert_eq!(code, 0);
        assert!(
            out.contains("## New patterns (only in B)\n\nNone."),
            "{out}"
        );
        assert_eq!(run_args(&["compare-logs"]).0, 2);
        assert_eq!(run_args(&["compare-logs", &log, "--a-to", "soon"]).0, 2);
    }

    #[test]
    #[cfg(feature = "parquet")]
    fn parquet_and_arrow_files() {
        use arrow_array::{ArrayRef, Int64Array, RecordBatch, StringArray};
        use std::sync::Arc;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.parquet");
        let b = RecordBatch::try_from_iter(vec![
            ("id", Arc::new(Int64Array::from(vec![1, 2, 3])) as ArrayRef),
            (
                "msg",
                Arc::new(StringArray::from(vec![Some("a,b"), None, Some("c")])) as ArrayRef,
            ),
        ])
        .unwrap();
        let mut w = parquet::arrow::ArrowWriter::try_new(
            std::fs::File::create(&p).unwrap(),
            b.schema(),
            None,
        )
        .unwrap();
        w.write(&b).unwrap();
        w.close().unwrap();
        let file = p.to_string_lossy().into_owned();
        let (code, out, _) = run_args(&["parquet", &file]);
        assert_eq!(code, 0);
        assert!(
            out.starts_with("t.parquet: Parquet, 3 rows, 1 row group, "),
            "{out}"
        );
        assert!(
            out.contains("  msg   Utf8            1      a,b  c"),
            "{out}"
        );
        let (code, out, _) = run_args(&["parquet", &file, "--json"]);
        assert_eq!(code, 0);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["rows"], 3);
        assert_eq!(v["fields"][1]["nulls"], 1);
        let (code, out, _) = run_args(&["parquet", &file, "--rows"]);
        assert_eq!((code, out.as_str()), (0, "id,msg\n1,\"a,b\"\n2,\n3,c\n"));
        let (code, out, _) = run_args(&[
            "parquet",
            &file,
            "--jsonl",
            "--columns",
            "msg",
            "--head",
            "1",
        ]);
        assert_eq!((code, out.as_str()), (0, "{\"msg\":\"a,b\"}\n"));
        let csv = dir.path().join("out.csv").to_string_lossy().into_owned();
        assert_eq!(run_args(&["parquet", &file, "--rows", "-o", &csv]).0, 0);
        assert_eq!(
            std::fs::read_to_string(&csv).unwrap(),
            "id,msg\n1,\"a,b\"\n2,\n3,c\n"
        );
        let (code, _, err) = run_args(&["parquet", &file, "--columns", "nope"]);
        assert_eq!(code, 2);
        assert!(
            err.contains("There is no column nope. The columns: id, msg."),
            "{err}"
        );
        let text = dir.path().join("t.txt");
        std::fs::write(&text, "PAR1 is not enough\n").unwrap();
        assert_eq!(run_args(&["parquet", &text.to_string_lossy()]).0, 2);
        // Cut in half (its end mark kept): damaged, said so, exit code 2.
        let bytes = std::fs::read(&p).unwrap();
        std::fs::write(&p, [&bytes[..bytes.len() / 2], b"PAR1"].concat()).unwrap();
        let (code, _, err) = run_args(&["parquet", &file, "--rows"]);
        assert_eq!(code, 2);
        assert!(
            err.contains("The Parquet file is damaged or not supported"),
            "{err}"
        );
    }

    #[test]
    fn distributed_traces() {
        let d = tempfile::tempdir().unwrap();
        let log = file(
            &d,
            "spans.jsonl",
            concat!(
                r#"{"trace_id":"t1","span_id":"a","name":"GET /cart","service":"web","start":1765166400000,"duration_ms":900}"#,
                "\n",
                r#"{"trace_id":"t1","span_id":"b","parent_span_id":"a","name":"pay","service":"api","start":1765166400100,"duration_ms":500,"level":"ERROR"}"#,
                "\n",
                r#"{"trace_id":"t2","span_id":"c","name":"GET /","service":"web","start":1765166401000,"duration_ms":5}"#,
                "\n"
            )
            .as_bytes(),
        );
        let (code, out, err) = run_args(&["traces", &log]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            out,
            "trace_id,start_utc,duration_ms,spans,errors,orphans,services,root\n\
             t1,2025-12-08 04:00:00.000,900.000,2,1,0,2,web: GET /cart\n\
             t2,2025-12-08 04:00:01.000,5.000,1,0,0,1,web: GET /\n"
        );
        let (code, out, _) = run_args(&["traces", &log, "--sort", "start", "--top", "1"]);
        assert_eq!(code, 0);
        assert_eq!(out.lines().count(), 2);
        let (code, out, _) = run_args(&["traces", &log, "--grep", "API"]);
        assert_eq!(code, 0);
        assert!(
            out.ends_with("\nt1,2025-12-08 04:00:00.000,900.000,2,1,0,2,web: GET /cart\n"),
            "{out}"
        );
        let (code, out, _) = run_args(&["traces", &log, "T1"]);
        assert_eq!(code, 0);
        assert_eq!(
            out,
            "trace t1  2 spans, 2 services, 900.0 ms, 1 errors, starts 2025-12-08 04:00:00.000\n\
             \x20      +0 ns     900.0 ms  web: GET /cart\n\
             \x20  +100.0 ms     500.0 ms    api: pay  ERROR\n"
        );
        // No such trace, no spans, a wrong option.
        assert_eq!(run_args(&["traces", &log, "t9"]).0, 1);
        let plain = file(
            &d,
            "plain.log",
            b"10:00:00 INFO trace_id=t1 span_id=a hello\n",
        );
        assert_eq!(run_args(&["traces", &plain]).0, 1);
        assert_eq!(run_args(&["traces", &log, "--sort", "size"]).0, 2);
        assert_eq!(run_args(&["traces", &log, "--top", "0"]).0, 2);
    }

    #[test]
    fn investigation_cases() {
        let d = tempfile::tempdir().unwrap();
        let log = file(
            &d,
            "app.log",
            b"10:00:00 INFO start\n10:00:01 ERROR pay timeout\n10:00:02 WARN retry\n",
        );
        let case = d
            .path()
            .join("c.verilume-case")
            .to_string_lossy()
            .into_owned();
        let at = |n: u32| format!("{log}:{n}");
        let (code, out, err) = run_args(&["case", &case, "add", &at(2), "--note", "first"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, format!("evidence 1 app.log:2 in {case}\n"));
        // Two lines from line 2.
        let (code, out, _) = run_args(&["case", &case, "add", &at(2), "--lines", "2"]);
        assert_eq!(code, 0);
        assert!(out.starts_with("evidence 2 app.log:2"), "{out}");
        let (code, out, _) = run_args(&["case", &case]);
        assert_eq!(code, 0);
        assert!(
            out.starts_with("c (1 source, 2 pieces of evidence)\n"),
            "{out}"
        );
        assert!(
            out.contains("  1  app.log:2  10:00:01  first\n     10:00:01 ERROR pay timeout\n"),
            "{out}"
        );
        let (code, out, _) = run_args(&["case", &case, "check"]);
        assert_eq!(code, 0, "{out}");
        assert!(out.ends_with("2 of 2 in place, 0 changed, 0 past the end, 0 not checked\n"));
        // A line above them: both moved; --relocate finds and saves them.
        std::fs::write(
            d.path().join("app.log"),
            b"09:59:59 INFO boot\n10:00:00 INFO start\n10:00:01 ERROR pay timeout\n10:00:02 WARN retry\n",
        )
        .unwrap();
        let (code, out, _) = run_args(&["case", &case, "check"]);
        assert_eq!(code, 1);
        assert!(out.contains("replaced (another file)"), "{out}");
        let (code, out, _) = run_args(&["case", &case, "check", "--relocate"]);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains("evidence 1 app.log:3: in place (moved here, saved)"),
            "{out}"
        );
        assert_eq!(run_args(&["case", &case, "check"]).0, 0);
        let (code, out, _) = run_args(&["case", &case, "report"]);
        assert_eq!(code, 0);
        assert!(out.starts_with("# c\n\n## Sources\n"), "{out}");
        assert!(
            out.contains("### 1. app.log, Line 3 · 10:00:01\n\nfirst\n"),
            "{out}"
        );
        // The pair the window saves, named by either half.
        let pair_md = d.path().join("incident.md");
        let (code, out, err) = run_args(&[
            "case",
            &case,
            "report",
            "--report",
            pair_md.to_str().unwrap(),
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(out.is_empty(), "{out}");
        let md = std::fs::read_to_string(&pair_md).unwrap();
        assert!(md.starts_with("# c\n\n## Sources\n"), "{md}");
        assert!(
            md.contains("### 1. app.log, Line 3 · 10:00:01\n\nfirst\n"),
            "{md}"
        );
        let json_path = d.path().join("incident.json");
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&json_path).unwrap()).unwrap();
        assert_eq!(v["kind"], crate::case::REPORT_KIND);
        assert_eq!(v["version"], crate::case::REPORT_VERSION);
        assert_eq!(v["checked"], false);
        assert_eq!(v["sources"][0]["rel"], "app.log");
        assert_eq!(v["evidence"][0]["source"], 1);
        assert_eq!(v["evidence"][0]["path"], v["sources"][0]["path"]);
        assert_eq!(v["evidence"][0]["rel"], "app.log");
        assert_eq!(
            run_args(&[
                "case",
                &case,
                "report",
                "-o",
                pair_md.to_str().unwrap(),
                "--report",
                pair_md.to_str().unwrap(),
            ])
            .0,
            2
        );
        // Two files, only the first moved: the second keeps its own identity, and the span of
        // several lines reads 3–4.
        let db = file(&d, "db.log", b"10:00:01 db slow\n");
        assert_eq!(run_args(&["case", &case, "add", &format!("{db}:1")]).0, 0);
        std::fs::write(
            d.path().join("app.log"),
            b"09:59:58 INFO cron\n09:59:59 INFO boot\n10:00:00 INFO start\n10:00:01 ERROR pay timeout\n10:00:02 WARN retry\n",
        )
        .unwrap();
        let before = crate::case::Case::load(Path::new(&case)).unwrap();
        let (code, out, _) = run_args(&["case", &case, "check", "--relocate"]);
        assert_eq!(code, 0, "{out}");
        assert!(
            out.contains("evidence 2 app.log:4–5: in place (moved here, saved)"),
            "{out}"
        );
        assert!(out.contains("evidence 3 db.log:1: in place\n"), "{out}");
        let after = crate::case::Case::load(Path::new(&case)).unwrap();
        assert_ne!(after.sources[0], before.sources[0]);
        assert_eq!(after.sources[1], before.sources[1]);
        // Wrong lines and actions.
        assert_eq!(run_args(&["case", &case, "add", &at(9)]).0, 2);
        assert_eq!(run_args(&["case", &case, "add", &log]).0, 2);
        assert_eq!(run_args(&["case", &case, "frob"]).0, 2);
        let other = file(&d, "x.json", b"{}");
        assert_eq!(run_args(&["case", &other]).0, 2);
    }

    #[test]
    fn message_patterns() {
        let d = tempfile::tempdir().unwrap();
        let log = file(
            &d,
            "a.log",
            b"10:00:00 INFO req 1 ok\n10:00:01 INFO req 2 ok\n10:00:02 ERROR disk full\n",
        );
        let (code, out, _) = run_args(&["patterns", &log]);
        assert_eq!(code, 0);
        assert_eq!(out.lines().nth(1), Some("2,INFO,INFO req <n> ok,0,23"));
        assert_eq!(
            run_args(&["patterns", "--rare", "--top", "1", &log])
                .1
                .lines()
                .nth(1),
            Some("1,ERROR,ERROR disk full,46,46")
        );
    }

    #[test]
    fn between_times() {
        let d = tempfile::tempdir().unwrap();
        let log = file(&d, "a.log", b"2024-05-01 10:00:00 ERROR a\n2024-05-01 10:00:30 ERROR b\n2024-05-01 10:01:00 INFO c\n2024-05-01 10:01:30 ERROR d\n");
        assert_eq!(
            run_args(&["filter", "ERROR", "--from", "10:00:30", "--to", "10:01:00", &log]).1,
            "2024-05-01 10:00:30 ERROR b\n"
        );
        assert_eq!(
            run_args(&["levels", "error", "--from", "2024-05-01 10:00:15", &log]).1,
            "2024-05-01 10:00:30 ERROR b\n2024-05-01 10:01:30 ERROR d\n"
        );
        assert_eq!(
            run_args(&["count", "ERROR", "--to", "10:00:30", &log]).1,
            "2\n"
        );
        assert_eq!(run_args(&["filter", "ERROR", "--from", "noon", &log]).0, 2);
        // A time without seconds, as the help shows it.
        assert_eq!(
            run_args(&["filter", "ERROR", "--from", "10:01", &log]).1,
            "2024-05-01 10:01:30 ERROR d\n"
        );
        assert_eq!(
            run_args(&["count", "ERROR", "--to", "2024-05-01 10:00", &log]).1,
            "1\n"
        );
        assert_eq!(
            run_args(&["slice", &log, "--from", "10:01"]).1,
            "2024-05-01 10:01:00 INFO c\n2024-05-01 10:01:30 ERROR d\n"
        );
    }

    #[test]
    fn sqldump_rows() {
        let d = tempfile::tempdir().unwrap();
        let f = file(
            &d,
            "shop.sql",
            b"CREATE TABLE `orders` (`id` int, `note` text);\nINSERT INTO `orders` VALUES (1,'a, b'),(2,NULL),(3,'c');\nCREATE TABLE `empty` (`x` int);\n",
        );
        assert_eq!(
            run_args(&["sqldump", &f, "rows", "orders"]),
            (
                0,
                "id,note\n1,\"a, b\"\n2,\n3,c\n".to_string(),
                String::new()
            )
        );
        assert_eq!(
            run_args(&["sqldump", &f, "rows", "orders", "--format", "jsonl", "--limit", "2"]).1,
            "{\"id\":1,\"note\":\"a, b\"}\n{\"id\":2,\"note\":null}\n"
        );
        // No rows: the header, and exit code 1.
        assert_eq!(
            run_args(&["sqldump", &f, "rows", "empty"]),
            (1, "x\n".to_string(), String::new())
        );
        assert_eq!(run_args(&["sqldump", &f, "rows", "nope"]).0, 2);
        assert_eq!(
            run_args(&["sqldump", &f, "rows", "orders", "--format", "xml"]).0,
            2
        );
    }

    #[test]
    fn sqlite_browse() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("sales.sqlite");
        std::fs::write(&f, include_bytes!("../tests/sqlite/sales.sqlite")).unwrap();
        let f = f.to_string_lossy().into_owned();
        // The default action is the summary of the file, which a person reads first.
        let (code, info, err) = run_args(&["sqlite", &f]);
        assert_eq!((code, err.as_str()), (0, ""), "{err}");
        assert_eq!(run_args(&["sqlite", &f, "info"]).1, info);
        assert!(info.contains("sales.sqlite: SQLite database\n"), "{info}");
        assert!(
            info.contains("64 pages of 512 bytes, 12 reserved, UTF-8"),
            "{info}"
        );
        assert!(
            info.contains("table    sales  5 columns, root page 2"),
            "{info}"
        );
        assert!(
            info.contains("table    kv  without a rowid, root page 63"),
            "{info}"
        );
        assert!(
            info.contains("view     big_sales  stores nothing"),
            "{info}"
        );

        let (code, tables, _) = run_args(&["sqlite", &f, "tables"]);
        assert_eq!(code, 0);
        let rows: Vec<&str> = tables.lines().collect();
        assert_eq!(rows[0], "type,name,parent,root,columns,rowid,sql");
        assert_eq!(rows.len(), 8, "{rows:?}");
        assert!(
            rows[1].starts_with("table,sales,sales,2,city;qty;price;note;tag,yes,\"CREATE TABLE"),
            "{rows:?}"
        );
        assert!(
            tables.contains("\nindex,sales_city,sales,47,,yes,CREATE INDEX"),
            "{tables}"
        );
        assert!(tables.contains("table,kv,kv,63,k;v,no,"), "{tables}");

        let (code, out, err) = run_args(&["sqlite", &f, "rows", "sales", "--limit", "3"]);
        assert_eq!((code, err.as_str()), (0, ""), "{err}");
        assert_eq!(
            out,
            "city,qty,price,note,tag\n\
             撒马尔罕,1,0.25,X'000102',plain\n\
             \"Bukhara,Five\",2,0.5,X'000102',plain\n\
             Khiva,3,0.75,X'000102',plain\n"
        );
        // Names come from the CREATE TABLE, a NULL is JSON null, and a blob is a hex string.
        assert_eq!(
            run_args(&["sqlite", &f, "rows", "SALES", "--format", "jsonl", "--limit", "2"]).1,
            "{\"city\":\"撒马尔罕\",\"qty\":1,\"price\":0.25,\"note\":\"X'000102'\",\"tag\"\
             :\"plain\"}\n\
             {\"city\":\"Bukhara,Five\",\"qty\":2,\"price\":0.5,\"note\":\"X'000102'\",\"tag\"\
             :\"plain\"}\n"
        );
        let out = run_args(&[
            "sqlite", &f, "rows", "sales", "--format", "jsonl", "--limit", "7",
        ])
        .1;
        assert!(
            out.lines()
                .last()
                .is_some_and(|l| l.contains("\"qty\":null")),
            "{out}"
        );
        // A value longer than a page comes back whole, from its overflow pages.
        let all = run_args(&["sqlite", &f, "rows", "sales"]).1;
        // A note value can hold a line break, which CSV quotes, so lines are not rows.
        let mut quoted = false;
        let mut lines = 0;
        for b in all.bytes() {
            match b {
                b'"' => quoted = !quoted,
                b'\n' if !quoted => lines += 1,
                _ => {}
            }
        }
        assert_eq!(lines, 403, "a header and every row");
        assert!(
            all.contains("id est laborum."),
            "the overflow value is missing"
        );

        // Nothing to write: the header alone, and exit code 1.
        assert_eq!(
            run_args(&["sqlite", &f, "rows", "sales", "--limit", "0"]),
            (1, "city,qty,price,note,tag\n".to_string(), String::new())
        );
        // A table whose rows are keyed in an index b-tree, a view, and a name that is not there.
        for name in ["kv", "big_sales", "nope"] {
            let (code, out, err) = run_args(&["sqlite", &f, "rows", name]);
            assert_eq!((code, out.as_str()), (2, ""), "{name}: {err}");
        }
        assert_eq!(
            run_args(&["sqlite", &f, "rows", "sales", "--format", "xml"]).0,
            2
        );
        assert_eq!(run_args(&["sqlite", &f, "nope"]).0, 2);
        assert_eq!(
            run_args(&["sqlite", &f, "rows", "sales", "--limit", "x"]).0,
            2
        );

        // To a file, which is what the editor opens afterwards.
        let o = d.path().join("sales.csv").to_string_lossy().into_owned();
        let (code, out, err) = run_args(&["sqlite", &f, "rows", "sales", "-o", &o, "--limit", "2"]);
        assert_eq!((code, out.as_str()), (0, ""), "{err}");
        assert!(
            std::fs::read_to_string(&o)
                .unwrap()
                .starts_with("city,qty,price,note,tag\n撒"),
            "{o}"
        );
        // The text encoding of the file is followed, and a log that is not one is named with the
        // reason it was left alone rather than taken for an empty database.
        let u = d.path().join("utf16.sqlite");
        std::fs::write(&u, include_bytes!("../tests/sqlite/utf16.sqlite")).unwrap();
        let u = u.to_string_lossy().into_owned();
        let out = run_args(&["sqlite", &u, "rows", "greet"]).1;
        assert_eq!(out, "who,n\nNaomie,3\nBonjour à tous,4\n你好，世界,5\n");
        std::fs::write(d.path().join("utf16.sqlite-wal"), [7u8; 64]).unwrap();
        let info = run_args(&["sqlite", &u, "info"]).1;
        assert!(
            info.contains("-wal file beside it was not read") && info.contains("magic"),
            "a log that is not one is not named: {info}"
        );

        // And a log that is one holds the rows the file has not, and the schema too, which the
        // file's own page 1 never learned.
        let w = d.path().join("wal.sqlite");
        std::fs::write(&w, WAL).unwrap();
        std::fs::write(w.with_extension("sqlite-wal"), WAL_LOG).unwrap();
        let w = w.to_string_lossy().into_owned();
        assert_eq!(
            run_args(&["sqlite", &w, "rows", "readings"]).1,
            "station,deg,taken\nbishkek,25,2026-06-01\ntallas,28,2026-06-01\n\
             naryn,18.25,2026-06-01\n",
        );
        let info = run_args(&["sqlite", &w, "info"]).1;
        assert!(
            info.contains("-wal file beside it was read"),
            "a write-ahead log is not read: {info}"
        );
    }

    #[test]
    fn combined_patterns() {
        let d = tempfile::tempdir().unwrap();
        let log = file(
            &d,
            "a.log",
            b"ERROR timeout user=1\nERROR timeout healthcheck\nWARN timeout user=1\nERROR disk\n",
        );
        assert_eq!(
            run_args(&[
                "filter",
                "ERROR",
                "-e",
                "timeout",
                "--not",
                "healthcheck",
                &log
            ])
            .1,
            "ERROR timeout user=1\n"
        );
        assert_eq!(
            run_args(&["count", "-e", "disk", "-e", "WARN", "--any", &log]).1,
            "2\n"
        );
        assert_eq!(
            run_args(&["count", "-e", "ERROR", "-e", "user=1", &log]).1,
            "1\n"
        );
        assert_eq!(
            run_args(&["filter", "-E", "--any", "-e", "^WARN", "-e", "disk$", &log]).1,
            "WARN timeout user=1\nERROR disk\n"
        );
        assert_eq!(run_args(&["filter", &log]).0, 2);
    }

    #[test]
    fn values_of_a_field() {
        let d = tempfile::tempdir().unwrap();
        let jl = file(
            &d,
            "e.jsonl",
            b"\n{\"level\":\"info\"}\n{\"level\":\"error\"}\n{\"level\":\"info\"}\n",
        );
        assert_eq!(
            run_args(&["values", "level", &jl]),
            (
                0,
                "level,lines,percent,first,last\ninfo,2,66.67,,\nerror,1,33.33,,\n".into(),
                String::new()
            )
        );
        let lf = file(
            &d,
            "a.log",
            b"ts=2024-05-01T10:00:00Z status=200\nts=2024-05-01T10:00:09Z status=200\n",
        );
        // The times as the file writes them.
        assert_eq!(
            run_args(&["values", "status", &lf]).1.lines().nth(1),
            Some("200,2,100.00,2024-05-01T10:00:00Z,2024-05-01T10:00:09Z")
        );
        // A time with a comma is quoted.
        let comma = file(
            &d,
            "c.log",
            b"2024-05-01 10:00:00,250 status=500\n2024-05-01 10:00:01,500 status=500\n",
        );
        assert_eq!(
            run_args(&["values", "status", &comma]).1.lines().nth(1),
            Some("500,2,100.00,\"2024-05-01 10:00:00,250\",\"2024-05-01 10:00:01,500\"")
        );
        assert_eq!(run_args(&["values", "nope", &lf]).0, 1);
    }

    #[test]
    fn gaps_with_line_numbers() {
        let d = tempfile::tempdir().unwrap();
        let log = file(
            &d,
            "a.log",
            b"2024-05-01 10:00:00 a\n2024-05-01 10:00:05 b\n  trace\n2024-05-01 10:02:05 c\n",
        );
        assert_eq!(
            run_args(&["gaps", &log]),
            (
                0,
                "2-4: +2 m 00.000 s (2024-05-01 10:00:05 -> 2024-05-01 10:02:05)\n".into(),
                String::new()
            )
        );
        assert_eq!(run_args(&["gaps", "--min", "5m", &log]).0, 1);
        assert_eq!(run_args(&["gaps", "--min", "soon", &log]).0, 2);
        // M could be a month: minutes are m or min.
        assert_eq!(run_args(&["gaps", "--min", "1M", &log]).0, 2);
        assert_eq!(run_args(&["gaps", "--min", "1min", &log]).0, 0);
        // A list the operator cut short still says what it left out, since the count left
        // out is the size of the trouble.
        let many = file(
            &d,
            "many.log",
            b"2024-05-01 10:00:00 a\n2024-05-01 10:01:00 b\n2024-05-01 10:02:00 c\n",
        );
        let (code, shown, note) = run_args(&["gaps", &many, "--top", "1"]);
        assert_eq!(code, 0, "{note}");
        assert_eq!(shown.lines().count(), 1, "{shown}");
        assert_eq!(note, "verilume gaps: … and 1 more of 2 gaps\n", "{note}");
        assert_eq!(run_args(&["gaps", &many, "--top", "x"]).0, 2);
        // The times as the file writes them.
        let iso = file(
            &d,
            "iso.log",
            b"2024-05-01T10:00:00.120Z a\n2024-05-01T10:01:00.120Z b\n",
        );
        assert_eq!(
            run_args(&["gaps", &iso]).1,
            "1-2: +1 m 00.000 s (2024-05-01T10:00:00.120Z -> 2024-05-01T10:01:00.120Z)\n"
        );
    }

    /// `--bursts` prints the other half of the same scan: the storms of ten stamps in a second,
    /// which the scan had already found and nothing showed.
    #[test]
    fn gaps_bursts_are_the_storms_of_the_same_scan() {
        let d = tempfile::tempdir().unwrap();
        let storm: String = (0..10)
            .map(|i| format!("2024-05-01 10:00:00.{i}00 e{i}\n"))
            .collect();
        let log = file(
            &d,
            "storm.log",
            format!("# boot\n{storm}2024-05-01 10:02:00.000 after\n").as_bytes(),
        );
        // The silence, and the storm that made it: the same file, two questions.
        assert_eq!(
            run_args(&["gaps", &log]).1,
            "11-12: +1 m 59.100 s (2024-05-01 10:00:00.900 -> 2024-05-01 10:02:00.000)\n"
        );
        let (code, out, err) = run_args(&["gaps", "--bursts", &log]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            out, "2-11: 10 lines in 900 ms at 2024-05-01 10:00:00.000\n",
            "{out}"
        );
        assert_eq!(err, String::new(), "{err}");
        // --min decides what counts as a gap and has no part in a burst.
        assert_eq!(run_args(&["gaps", "--bursts", "--min", "5m", &log]).0, 0);
        // A storm short of ten lines is a service working, not a burst, so a file without one
        // exits 1 the way a file without gaps does.
        let calm = file(
            &d,
            "calm.log",
            b"2024-05-01 10:00:00.000 a\n2024-05-01 10:02:00.000 b\n",
        );
        assert_eq!(run_args(&["gaps", "--bursts", &calm]).0, 1);
        // The list cut short says what it left out, in bursts.
        let (code, out, err) = run_args(&["gaps", "--bursts", &log, "--top", "0"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, String::new(), "{out}");
        assert_eq!(err, "verilume gaps: … and 1 more of 1 bursts\n", "{err}");
    }

    /// `--time` cuts a log on its own clock, and the CSV flags the documentation promised are read.
    #[test]
    fn split_by_time_and_the_csv_flags() {
        let d = tempfile::tempdir().unwrap();
        let log = file(
            &d,
            "a.log",
            b"2024-05-01 10:00:00 one\n2024-05-01 10:00:02 two\n2024-05-01 11:00:00 three\n",
        );
        let (code, out, err) = run_args(&["split", "--time", "1h", &log]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out.lines().count(), 2, "{out}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.part001.log")).unwrap(),
            "2024-05-01 10:00:00 one\n2024-05-01 10:00:02 two\n"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.part002.log")).unwrap(),
            "2024-05-01 11:00:00 three\n"
        );
        // A document with no times cannot be cut by one, and it leaves no part behind.
        let prose = file(&d, "p.txt", b"alpha\nbeta\n");
        let (code, _, err) = run_args(&["split", "--time", "1h", &prose]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("timestamp"), "{err}");
        assert!(!d.path().join("p.part001.txt").exists());
        // `--csv` and `--repeat-header` used to be refused as unknown options: a part ends between
        // records and opens with the header.
        let csv = file(&d, "t.csv", b"id,t\n1,a\n2,b\n3,c\n");
        let (code, out, err) =
            run_args(&["split", "--lines", "2", "--csv", "--repeat-header", &csv]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out.lines().count(), 2, "{out}");
        assert_eq!(
            std::fs::read_to_string(d.path().join("t.part002.csv")).unwrap(),
            "id,t\n3,c\n"
        );
        // The time split will not take a CSV: one record may span the lines it would cut on.
        let (code, _, err) = run_args(&["split", "--time", "1h", &csv]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("--time cuts lines"), "{err}");
    }

    #[test]
    fn split_stats_merge_convert() {
        let d = tempfile::tempdir().unwrap();
        let log = file(
            &d,
            "a.log",
            b"2024-05-01 10:00:00 one\n2024-05-01 10:00:02 two\n2024-05-01 11:00:00 three\n",
        );
        let (code, out, _) = run_args(&["split", "--lines", "2", &log]);
        assert_eq!(code, 0);
        assert_eq!(out.lines().count(), 2);
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.part002.log")).unwrap(),
            "2024-05-01 11:00:00 three\n"
        );
        let packed = d.path().join("packed");
        std::fs::create_dir(&packed).unwrap();
        let (_, out, _) = run_args(&[
            "split",
            "--lines",
            "2",
            "--gz",
            "--out-dir",
            &packed.to_string_lossy(),
            &log,
        ]);
        assert!(out.lines().all(|l| l.ends_with(".log.gz")), "{out}");
        // An empty file has no parts: exit code 1, like the other commands that find nothing.
        let empty = file(&d, "empty.log", b"");
        assert_eq!(
            run_args(&["split", "--lines", "2", &empty]),
            (1, String::new(), String::new())
        );
        // -o with a compressed name compresses.
        let gz = d.path().join("two.log.gz").to_string_lossy().into_owned();
        assert_eq!(run_args(&["filter", "two", &log, "-o", &gz]).0, 0);
        let mut text = Vec::new();
        crate::decompress::unpack_to(
            Path::new(&gz),
            crate::decompress::Kind::Gzip,
            &mut text,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        assert_eq!(text, b"2024-05-01 10:00:02 two\n");
        let (_, s, _) = run_args(&["stats", &log]);
        assert!(
            s.contains("line endings: LF (LF 3, CRLF 0, CR 0)\n")
                && s.contains("final line break: yes\n")
                && s.contains("longest line: 25 bytes (line 3)\n"),
            "{s}"
        );
        assert!(
            s.contains("lines: 3\n")
                && s.contains("encoding: UTF-8")
                && s.contains("first time: 2024-05-01 10:00:00")
                && s.contains("last time: 2024-05-01 11:00:00")
                && s.contains("span: 1 h 00 m 00 s"),
            "{s}"
        );
        let b = file(&d, "b.log", b"2024-05-01 10:00:01 b1\n");
        assert_eq!(
            run_args(&["merge", &log, &b]).1.lines().nth(1),
            Some("b.log │ 2024-05-01 10:00:01 b1")
        );
        let csv_path = file(&d, "t.csv", b"k,v\nx,1\n");
        assert_eq!(
            run_args(&["convert", &csv_path, "--to", "jsonl"]).1,
            "{\"k\":\"x\",\"v\":\"1\"}\n"
        );
        assert_eq!(run_args(&["convert", &csv_path, "--to", "xlsx"]).0, 2);
        let jl = file(&d, "e.jsonl", b"{\"a\": 1}\n");
        assert_eq!(run_args(&["convert", &jl, "--to", "csv"]).1, "a\n1\n");
        assert_eq!(parse_size("100MB"), Some(100 << 20));
        assert_eq!(parse_size("1.5g"), Some(3 << 29));
        assert_eq!(parse_size("x"), None);
    }

    /// The app's export says when a workbook lost rows or columns to Excel's own limits. The
    /// command line wrote the smaller file and printed nothing, so a script that piped
    /// `convert --to xlsx` into the next step could not tell a whole sheet from a cut one.
    #[test]
    fn an_xlsx_export_cut_by_excel_says_so() {
        let d = tempfile::tempdir().unwrap();
        let head = (0..=crate::table_export::XLSX_MAX_COLS)
            .map(|i| format!("c{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let wide = file(&d, "wide.csv", format!("{head}\n1\n").as_bytes());
        let o = d.path().join("wide.xlsx").to_string_lossy().into_owned();
        let (code, _, err) = run_args(&["convert", &wide, "--to", "xlsx", "-o", &o]);
        assert_eq!(code, 0, "{err}");
        assert!(err.contains("Excel"), "{err}");
        let ok = file(&d, "t.csv", b"k,v\nx,1\n");
        let o2 = d.path().join("t.xlsx").to_string_lossy().into_owned();
        let (code, _, err) = run_args(&["convert", &ok, "--to", "xlsx", "-o", &o2]);
        assert_eq!(code, 0, "{err}");
        assert!(!err.contains("Excel"), "{err}");
    }

    /// Found by an audit of the command line before 1.0.
    #[test]
    fn options_json_and_several_files() {
        let d = tempfile::tempdir().unwrap();
        let a = file(
            &d,
            "a.log",
            b"ERROR one
-foo two
INFO three
",
        );
        let sub = d.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let b = sub.join("a.log");
        std::fs::write(
            &b,
            b"ERROR four
",
        )
        .unwrap();
        let b = b.to_string_lossy().into_owned();
        // `--` ends the options: a pattern may start with a dash.
        let (code, out, err) = run_args(&["filter", "--", "-foo", &a]);
        assert_eq!(
            (code, out.as_str()),
            (
                0,
                "-foo two
"
            ),
            "{err}"
        );
        // An unknown option is reported once.
        let (code, _, err) = run_args(&["filter", "-iv", "error", &a]);
        assert_eq!(
            (code, err.matches("unknown option").count()),
            (2, 1),
            "{err}"
        );
        // A negative number is a value.
        let t = file(
            &d,
            "t.csv",
            b"k,qty
x,-9
y,3
",
        );
        let (code, out, err) = run_args(&["csv", &t, "where", "qty", "lt", "-5"]);
        assert_eq!(
            (code, out.as_str()),
            (
                0,
                "k,qty
x,-9
"
            ),
            "{err}"
        );
        // validate keeps its own --json (strict JSON); it is not the output mode.
        let nj = file(
            &d,
            "n.txt",
            b"not json
",
        );
        assert_eq!(run_args(&["validate", &nj, "--json"]).0, 1);
        // Several files: JSON records name their file and are not prefixed.
        let (code, out, _) = run_args(&["filter", "ERROR", &a, &b, "--json"]);
        assert_eq!(code, 0);
        let recs: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(recs.len(), 2, "{out}");
        let (_, out, _) = run_args(&["count", "ERROR", &a, &b, "--json"]);
        assert!(
            out.ends_with(
                "{\"total\":2}
"
            ),
            "{out}"
        );
        // -o with several files would keep only the last one's lines.
        let o = d.path().join("o.txt").to_string_lossy().into_owned();
        let (code, _, err) = run_args(&["filter", "ERROR", &a, &b, "-o", &o]);
        assert_eq!(code, 2, "{err}");
        assert!(err.contains("--out-dir"), "{err}");
        // --out-dir is created, and two inputs of one name get two outputs.
        let od = d.path().join("new").join("out");
        let ods = od.to_string_lossy().into_owned();
        assert_eq!(
            run_args(&["filter", "ERROR", &a, &b, "--out-dir", &ods]).0,
            0
        );
        let mut names: Vec<String> = std::fs::read_dir(&od)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["a.filtered-2.log", "a.filtered.log"]);
        // count writes no file: -o is an error, not ignored.
        assert_eq!(run_args(&["count", "ERROR", &a, "-o", &o]).0, 2);
        // replace --json to the console would mix the text and the record.
        assert_eq!(run_args(&["replace", "ERROR", "E", &a, "--json"]).0, 2);
        // --fields of logfmt lines are their keys, not JSON keys.
        let lf = file(
            &d,
            "lf.log",
            b"level=error user=ann ms=5\nlevel=info user=bob ms=1\n",
        );
        let (code, out, err) =
            run_args(&["jsonl", &lf, "-q", ".level = error", "--fields", "user,ms"]);
        assert_eq!(
            (code, out.as_str()),
            (0, "{\"user\":\"ann\",\"ms\":\"5\"}\n"),
            "{err}"
        );
        let (_, out, _) = run_args(&[
            "jsonl",
            &lf,
            "-q",
            ".level = error",
            "--fields",
            "user,ms",
            "--to",
            "csv",
        ]);
        assert_eq!(out, "user,ms\nann,5\n");
    }

    #[test]
    fn command_help_prints_that_commands_part() {
        let (code, out, err) = run_args(&["filter", "--help"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.starts_with("  filter [-v]"), "{out}");
        assert!(out.contains("More patterns: -e PAT"), "{out}");
        // The notes that name filter, the ones that name no command, the closing paragraphs.
        for part in [
            "CONTEXT of filter",
            "--json on",
            "-- ends the options",
            "several FILES",
        ] {
            assert!(out.contains(part), "{part}: {out}");
        }
        assert!(out.contains("-o OUT ending in .gz") && out.contains("Exit codes:"));
        // Nothing about other commands, and not the title.
        for other in [
            "  split",
            "  levels",
            "  grep",
            "verilume-cli:",
            "COMMAND --help",
        ] {
            assert!(!out.contains(other), "{other}: {out}");
        }

        // A note naming other commands is left out; one naming none is kept.
        let (code, out, _) = run_args(&["split", "-h"]);
        assert_eq!(code, 0);
        assert!(out.starts_with("  split (--size"), "{out}");
        assert!(out.contains("[--gz|--zst|--xz|--bz2]") && out.contains("Parts name"));
        assert!(!out.contains("CONTEXT of") && !out.contains("--json on"));
        assert!(out.contains("-- ends the options"));

        // An entry without a description comes with the one that shares it.
        for cmd in ["head", "tail"] {
            let out = run_args(&[cmd, "--help"]).1;
            assert!(out.contains("  head [-n N]") && out.contains("  tail [-n N]"));
            assert!(out.contains("The first or last N lines"), "{out}");
            assert!(!out.contains("  slice"), "{out}");
        }
        let out = run_args(&["query", "--help"]).1;
        assert!(out.starts_with("  jsonl FILE") && out.contains("Lines that meet"));

        // Every command has a part, the windowed program's --count form too, and --json does
        // not turn the help into a record.
        for cmd in COMMANDS {
            let (code, out, err) = run_args(&[cmd, "--help"]);
            assert_eq!((code, err.as_str()), (0, ""), "{cmd}");
            assert!(out.lines().any(|l| l.starts_with(&format!("  {cmd} "))));
            assert_eq!(run_args(&[&format!("--{cmd}"), "-h"]).1, out, "{cmd}");
        }
        assert!(run_args(&["count", "--json", "--help"])
            .1
            .starts_with("  count "));
    }

    #[test]
    fn workspace_indexes_searches_and_counts_a_folder() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("corpus");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("a.jsonl"), b"{\"msg\":\"needle one\"}\n").unwrap();
        std::fs::write(root.join("sub/b.md"), b"Needle two\nnothing\n").unwrap();
        std::fs::write(root.join("sub/c.md"), b"other\n").unwrap();
        let index = d.path().join("corpus.jsonl");
        let (root_s, index_s) = (root.to_str().unwrap(), index.to_str().unwrap());
        let (code, out, err) =
            run_args(&["workspace", "index", root_s, "--out", index_s, "--json"]);
        assert_eq!(code, 0, "{err}");
        let rec: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(rec["files"], 3);
        assert_eq!(rec["excluded"], 0);
        assert_eq!(rec["capped"], false);
        assert!(index.is_file());

        let (code, out, err) = run_args(&["workspace", "search", index_s, "needle", "--json"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(err, "");
        let hits: Vec<serde_json::Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["file"], "a.jsonl");
        assert_eq!(hits[0]["line"], 1);
        assert_eq!(hits[0]["text"], "{\"msg\":\"needle one\"}");

        let (code, out, err) = run_args(&[
            "workspace",
            "search",
            index_s,
            "needle",
            "-i",
            "--jobs",
            "2",
        ]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            out,
            "a.jsonl:1:{\"msg\":\"needle one\"}\nsub/b.md:1:Needle two\n"
        );

        let (code, out, err) = run_args(&["workspace", "stats", index_s, "--json"]);
        assert_eq!(code, 0, "{err}");
        let st: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(st["files"], 3);
        assert_eq!(st["bytes"], 46);
        assert!(st["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["extension"] == "md" && e["files"] == 2));

        // A file removed after the index is reported, and a search with nothing left is exit 1.
        std::fs::remove_file(root.join("sub/c.md")).unwrap();
        let (code, out, err) = run_args(&["workspace", "search", index_s, "other"]);
        assert_eq!(code, 1);
        assert_eq!(out, "");
        assert!(err.contains("1 missing"), "{err}");

        // A cap is partial and says so; an unused --except names itself.
        let (code, _, err) =
            run_args(&["workspace", "index", root_s, "--out", index_s, "--max", "1"]);
        assert_eq!(code, 0, "{err}");
        assert!(err.contains("partial"), "{err}");
        let (code, _, err) = run_args(&[
            "workspace",
            "index",
            root_s,
            "--out",
            index_s,
            "--except",
            "nope*",
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(err.contains("took nothing away"), "{err}");
        let (code, _, err) =
            run_args(&["workspace", "index", root_s, "--out", index_s, "--max", "0"]);
        assert_eq!(code, 2);
        assert!(err.contains("not a count"), "{err}");
        let (code, _, err) = run_args(&["workspace", "search", index_s, "x", "--jobs", "999"]);
        assert_eq!(code, 2);
        assert!(err.contains("not a count of 1 to"), "{err}");
    }

    #[test]
    fn workspace_refresh_updates_an_index_and_diff_only_reads() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("corpus");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("a.txt"), b"one\n").unwrap();
        std::fs::write(root.join("keep.txt"), b"keep\n").unwrap();
        std::fs::write(root.join("sub/b.txt"), b"two\n").unwrap();
        let index = d.path().join("corpus.jsonl");
        let (root_s, index_s) = (root.to_str().unwrap(), index.to_str().unwrap());
        // The manifest stores the canonical folder, which is what the comparison prints.
        let root_c = std::fs::canonicalize(&root).unwrap();
        let root_c = root_c.to_str().unwrap();
        let (code, _, err) = run_args(&["workspace", "index", root_s, "--out", index_s]);
        assert_eq!(code, 0, "{err}");
        let before = std::fs::read(&index).unwrap();

        std::fs::write(root.join("a.txt"), b"a longer line\n").unwrap();
        std::fs::remove_file(root.join("sub/b.txt")).unwrap();
        std::fs::write(root.join("new.txt"), b"three\n").unwrap();

        // diff reads: it names what the folder no longer agrees with, and writes nothing.
        // A number in a record, which is what the counts are.
        let num = |v: &serde_json::Value| v.as_u64().unwrap();
        let (code, out, err) = run_args(&["workspace", "diff", index_s, "--json"]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(err, "");
        let rec: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(rec["command"], "diff");
        assert_eq!(
            (
                num(&rec["added"]),
                num(&rec["removed"]),
                num(&rec["changed"])
            ),
            (0, 0, 1)
        );
        assert_eq!((num(&rec["missing"]), num(&rec["same"])), (1, 1));
        assert_eq!(num(&rec["findings"]), 2);
        let rows = rec["rows"].as_array().unwrap();
        assert_eq!(
            rows.iter()
                .map(|r| (r["path"].as_str().unwrap(), r["status"].as_str().unwrap()))
                .collect::<Vec<_>>(),
            vec![("a.txt", "changed"), ("sub/b.txt", "missing")]
        );
        assert_eq!(
            (num(&rows[0]["from"]["size"]), num(&rows[0]["to"]["size"])),
            (4, 14)
        );
        assert_eq!(std::fs::read(&index).unwrap(), before);

        let (code, out, _) = run_args(&["workspace", "diff", index_s]);
        assert_eq!(code, 1);
        assert_eq!(
            out,
            format!(
                "diff {index_s} with {root_c}: 1 changed, 1 missing, 1 same\n\
                 changed    a.txt  4 B -> 14 B\n\
                 missing    sub/b.txt  4 B\n"
            )
        );

        // refresh answers the same questions and then makes the index agree with the folder.
        let snapshot = d.path().join("before.jsonl");
        std::fs::copy(&index, &snapshot).unwrap();
        let (code, out, err) = run_args(&["workspace", "refresh", index_s, "--json"]);
        assert_eq!(code, 1, "{err}");
        assert_eq!(err, "");
        let rec: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(rec["command"], "refresh");
        assert_eq!(rec["index"], index.to_str().unwrap());
        assert_eq!(
            (
                num(&rec["added"]),
                num(&rec["removed"]),
                num(&rec["changed"])
            ),
            (1, 1, 1)
        );
        assert_eq!((num(&rec["same"]), num(&rec["files"])), (1, 3));
        assert_eq!(num(&rec["findings"]), 3);
        assert_eq!(
            rec["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| (r["path"].as_str().unwrap(), r["status"].as_str().unwrap()))
                .collect::<Vec<_>>(),
            vec![
                ("a.txt", "changed"),
                ("new.txt", "added"),
                ("sub/b.txt", "removed"),
            ]
        );
        assert_eq!(rec["rows"][1]["from"], serde_json::Value::Null);
        assert_eq!(rec["rows"][2]["to"], serde_json::Value::Null);

        // The old index against the refreshed one is the same story from the other side.
        let (code, out, err) = run_args(&[
            "workspace",
            "diff",
            snapshot.to_str().unwrap(),
            index_s,
            "--json",
        ]);
        assert_eq!(code, 1, "{err}");
        let rec: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(
            (
                num(&rec["added"]),
                num(&rec["removed"]),
                num(&rec["changed"])
            ),
            (1, 1, 1)
        );
        assert_eq!(num(&rec["missing"]), 0);
        assert_eq!(rec["root"], root_c);

        let (code, out, _) = run_args(&["workspace", "refresh", index_s]);
        assert_eq!(code, 0);
        assert!(out.contains("no changes"), "{out}");
        let (code, out, _) = run_args(&["workspace", "diff", index_s]);
        assert_eq!(code, 0);
        assert!(out.contains("no changes"), "{out}");
        // The folder is what the index now names, so the search follows it.
        let (code, out, _) = run_args(&["workspace", "search", index_s, "three"]);
        assert_eq!(code, 0);
        assert_eq!(out, "new.txt:1:three\n");

        // A folder that moved is an error until it is named: guessing would rebase wrongly.
        let moved = d.path().join("elsewhere");
        std::fs::rename(&root, &moved).unwrap();
        let (code, _, err) = run_args(&["workspace", "refresh", index_s]);
        assert_eq!(code, 2);
        assert!(err.contains("--root"), "{err}");
        assert_eq!(err.matches("corpus.jsonl").count(), 1, "{err}");
        let (code, out, err) = run_args(&[
            "workspace",
            "refresh",
            index_s,
            "--root",
            moved.to_str().unwrap(),
        ]);
        assert_eq!(code, 0, "{err}");
        assert!(out.contains("no changes"), "{out}");
        let (code, out, _) = run_args(&["workspace", "stats", index_s, "--json"]);
        assert_eq!(code, 0);
        let st: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        let moved_c = std::fs::canonicalize(&moved).unwrap();
        assert_eq!(st["root"], moved_c.to_str().unwrap());
        assert_eq!(st["files"], 3);

        // Usage and argument errors are exit 2, and the help names both commands.
        let (code, _, err) = run_args(&["workspace"]);
        assert_eq!(code, 2);
        assert!(err.contains("refresh") && err.contains("diff"), "{err}");
        let (code, _, err) = run_args(&["workspace", "refresh"]);
        assert_eq!(code, 2);
        assert!(err.contains("needs INDEX"), "{err}");
        let (code, _, err) = run_args(&["workspace", "diff", index_s, "a", "b"]);
        assert!(err.contains("needs A B"), "{err}");
        assert_eq!(code, 2);
        let (code, _, err) = run_args(&["workspace", "refresh", index_s, "--limit", "0"]);
        assert_eq!(code, 2);
        assert!(err.contains("not a positive"), "{err}");
        let (code, _, err) = run_args(&["workspace", "refresh", index_s, "--nope"]);
        assert_eq!(code, 2);
        assert!(err.contains("unknown option"), "{err}");
        let (_, help, _) = run_args(&["--help"]);
        assert!(help.contains("workspace refresh INDEX"), "{help}");
        assert!(help.contains("workspace diff A B"), "{help}");
    }

    /// The audit's whole reason for existing: it says which files in a folder cannot be trusted, and
    /// it says so with a non-zero exit so a script can stop on the news. The rows keep the paths the
    /// index wrote, not the ones the folder has now, so a caller can follow the answer back.
    #[test]
    fn workspace_audit_reports_findings_and_exits_one() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("corpus");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("good.csv"), b"a,b\n1,2\n").unwrap();
        std::fs::write(root.join("bad.csv"), b"a,b\n1,\"2\"x\n").unwrap();
        std::fs::write(root.join("sub/ok.jsonl"), b"{\"a\":1}\n").unwrap();
        std::fs::write(root.join("gone.csv"), b"a,b\n1,2\n").unwrap();
        let index = d.path().join("corpus.jsonl");
        let (root_s, index_s) = (root.to_str().unwrap(), index.to_str().unwrap());
        let (code, _, err) = run_args(&["workspace", "index", root_s, "--out", index_s]);
        assert_eq!(code, 0, "{err}");
        // The folder is only trusted as far as the index goes, so removing it now shows as missing.
        std::fs::remove_file(root.join("gone.csv")).unwrap();

        // The clean row and the two worth-attending-to rows each say what they are, and the counts
        // line leaves out the zeroes: a run with nothing to report is a run that stays quiet.
        let (code, out, _) = run_args(&["workspace", "audit", index_s]);
        assert_eq!(code, 1, "{out}");
        assert!(out.starts_with("workspace audit "), "{out}");
        assert!(out.contains("1 with findings"), "{out}");
        assert!(out.contains("1 missing"), "{out}");
        assert!(out.contains("2 ok"), "{out}");
        // Each reported line is the status word, then the path; padding is not part of the contract.
        let reports = |text: &str| -> Vec<(String, String)> {
            text.lines()
                .skip(1)
                .map(|l| {
                    let mut it = l.split_whitespace();
                    (
                        it.next().unwrap_or("").to_string(),
                        it.next().unwrap_or("").to_string(),
                    )
                })
                .collect()
        };
        let rep = reports(&out);
        assert!(
            rep.contains(&("findings".into(), "bad.csv".into())),
            "{out}"
        );
        assert!(
            rep.contains(&("missing".into(), "gone.csv".into())),
            "{out}"
        );
        // An ok row is not printed. It is what the caller wants to not read.
        assert!(!out.contains("good.csv"), "{out}");
        assert!(!out.contains("ok.jsonl"), "{out}");

        // --quiet keeps the summary line and drops the rows, which is the "did it pass?" form.
        let (code, out, _) = run_args(&["workspace", "audit", index_s, "--quiet"]);
        assert_eq!(code, 1);
        assert_eq!(out.lines().count(), 1, "{out}");
        assert!(!out.contains("bad.csv"), "{out}");

        // --limit caps the rows shown, and the note on stderr counts the ones it dropped.
        let (code, out, err) = run_args(&["workspace", "audit", index_s, "--limit", "1"]);
        assert_eq!(code, 1);
        assert_eq!(reports(&out).len(), 1, "{out}");
        assert!(err.contains("more to report"), "{err}");
    }

    /// `--chat` turns JSON Lines auditing into a conversation check while leaving JSON documents
    /// to the document checker: the flag is carried in JSON, announced in text, and changes exit
    /// status for a syntactically valid file that holds no dialogue.
    #[test]
    fn workspace_audit_chat_reads_json_lines_as_conversations() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("corpus");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("good.jsonl"), b"{\"a\":1}\n").unwrap();
        std::fs::write(root.join("doc.json"), b"{\"a\":1}\n").unwrap();
        let index = d.path().join("corpus.jsonl");
        let (root_s, index_s) = (root.to_str().unwrap(), index.to_str().unwrap());
        assert_eq!(
            run_args(&["workspace", "index", root_s, "--out", index_s]).0,
            0
        );
        // Without the flag a well-formed JSON object line is clean.
        let (code, out, _) = run_args(&["workspace", "audit", index_s]);
        assert_eq!(code, 0, "{out}");
        let rec = json_of(&["workspace", "audit", index_s, "--json"]);
        assert_eq!(rec["chat"], false);
        // With it the same line is a finding, the document is untouched, and the JSON says why.
        let (code, out, _) = run_args(&["workspace", "audit", index_s, "--chat"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("JSON Lines checked as chat records"), "{out}");
        assert!(out.contains("good.jsonl"), "{out}");
        assert!(!out.contains("doc.json"), "{out}");
        let rec = json_of(&["workspace", "audit", index_s, "--chat", "--json"]);
        assert_eq!(rec["chat"], true);
        let rows = rec["rows"].as_array().unwrap();
        let get = |name: &str| {
            rows.iter()
                .find(|r| r["path"] == name)
                .unwrap_or_else(|| panic!("no row for {name}: {rec}"))
        };
        assert_eq!(get("good.jsonl")["status"], "findings");
        assert_eq!(get("doc.json")["status"], "ok");
        let details = get("good.jsonl")["details"].to_string();
        assert!(details.contains("no messages"), "{details}");
    }

    /// The JSON shape is a contract: a script counts statuses out of it, so the top-level keys are
    /// all named, and the per-status optionals are proven present when they should be and absent
    /// when the file never opened. Fields may grow; the ones that carry meaning may not disappear.
    #[test]
    fn workspace_audit_json_rows_have_the_documented_keys() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("corpus");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("good.csv"), b"a,b\n1,2\n").unwrap();
        std::fs::write(root.join("bad.csv"), b"a,b\n1,\"2\"x\n").unwrap();
        std::fs::write(root.join("gone.csv"), b"a,b\n1,2\n").unwrap();
        let index = d.path().join("corpus.jsonl");
        let (root_s, index_s) = (root.to_str().unwrap(), index.to_str().unwrap());
        run_args(&["workspace", "index", root_s, "--out", index_s]);
        std::fs::remove_file(root.join("gone.csv")).unwrap();
        let rec = json_of(&["workspace", "audit", index_s, "--json"]);
        for key in [
            "command",
            "root",
            "ok",
            "findings",
            "changed",
            "missing",
            "unreadable",
            "skipped",
            "skipped_binary",
            "over_limit",
            "truncated",
            "cancelled",
            "rows",
        ] {
            assert!(rec.get(key).is_some(), "no {key} in {rec}");
        }
        assert_eq!(rec["command"], "workspace audit");
        let rows = rec["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        let mut by_path = std::collections::BTreeMap::new();
        for r in rows {
            for key in ["path", "status", "findings", "details"] {
                assert!(r.get(key).is_some(), "no {key} in {r}");
            }
            by_path.insert(r["path"].as_str().unwrap().to_string(), r.clone());
        }
        let num = |v: &serde_json::Value| v.as_u64().unwrap();
        // A file that opened carries the stamp the index will compare against on the next run.
        let good = &by_path["good.csv"];
        assert_eq!(good["status"], "ok");
        assert_eq!(num(&good["findings"]), 0);
        assert!(good["details"].as_array().unwrap().is_empty());
        assert!(good.get("size").is_some() && good.get("mtime_ns").is_some());
        assert!(good.get("error").is_none());
        let bad = &by_path["bad.csv"];
        assert_eq!(bad["status"], "findings");
        assert!(num(&bad["findings"]) > 0);
        assert!(!bad["details"].as_array().unwrap().is_empty());
        assert!(bad.get("size").is_some() && bad.get("mtime_ns").is_some());
        assert!(bad.get("error").is_none());
        // A missing file is a fact about the folder, not a message it returned, so it has no error.
        let gone = &by_path["gone.csv"];
        assert_eq!(gone["status"], "missing");
        assert!(gone.get("size").is_none() && gone.get("mtime_ns").is_none());
        assert!(gone.get("error").is_none());
    }

    /// A name with no index behind it is an error, not a run over zero files: the difference is
    /// whether a caller learns it pointed at the wrong place. Bad arguments join it at exit 2.
    #[test]
    fn workspace_audit_bad_index_exits_two() {
        let d = tempfile::tempdir().unwrap();
        let missing = d.path().join("not-here.jsonl");
        let (code, out, err) = run_args(&["workspace", "audit", missing.to_str().unwrap()]);
        assert_eq!(code, 2, "{out}");
        assert!(err.contains("workspace audit"), "{err}");
        assert_eq!(out, "");
        // The machine form is the error, not an empty success: an audit that did not run is not zero.
        let (code, out, _) = run_args(&["workspace", "audit", missing.to_str().unwrap(), "--json"]);
        assert_eq!(code, 2);
        let rec: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert!(rec["error"].as_str().unwrap().contains("workspace audit"));
        // A folder is needed before a run, and the bounds on jobs and the caps stay enforced.
        let (code, _, err) = run_args(&["workspace", "audit"]);
        assert_eq!(code, 2);
        assert!(err.contains("needs INDEX"), "{err}");
        let m = missing.to_str().unwrap();
        let (code, _, err) = run_args(&["workspace", "audit", m, "--jobs", "0"]);
        assert_eq!(code, 2);
        assert!(err.contains("not a count"), "{err}");
        assert_eq!(run_args(&["workspace", "audit", m, "--jobs", "9999"]).0, 2);
        let (code, _, err) = run_args(&["workspace", "audit", m, "--limit", "0"]);
        assert_eq!(code, 2);
        assert!(err.contains("not a positive row count"), "{err}");
    }

    /// The command line saves the same report pair the window exports: Markdown for a person and
    /// the shared JSON model for a script, with an unopened file never counted as done.
    #[test]
    fn workspace_audit_report_writes_markdown_and_json() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("corpus");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("good.csv"), b"a,b\n1,2\n").unwrap();
        std::fs::write(root.join("bad.csv"), b"a,b\n1,\"2\"x\n").unwrap();
        std::fs::write(root.join("gone.csv"), b"a,b\n1,2\n").unwrap();
        let index = d.path().join("corpus.jsonl");
        let index_s = index.to_str().unwrap();
        assert_eq!(
            run_args(&[
                "workspace",
                "index",
                root.to_str().unwrap(),
                "--out",
                index_s
            ])
            .0,
            0
        );
        std::fs::remove_file(root.join("gone.csv")).unwrap();
        let report = d.path().join("audit.md");
        let (code, out, err) = run_args(&[
            "workspace",
            "audit",
            index_s,
            "--report",
            report.to_str().unwrap(),
        ]);
        assert_eq!(code, 1, "{out} {err}");
        assert!(out.starts_with("workspace audit "), "{out}");
        let md = std::fs::read_to_string(&report).unwrap();
        assert!(md.contains("# Verilume report"), "{md}");
        assert!(md.contains("| refused |"), "{md}");
        let json_path = d.path().join("audit.json");
        let rec: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&json_path).unwrap()).unwrap();
        assert_eq!(rec["kind"], "verilume.report");
        assert_eq!(rec["version"], 1);
        assert_eq!(rec["tool"], "verilume");
        assert_eq!(rec["tool_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(rec["summary"]["ok"], 1);
        assert_eq!(rec["summary"]["findings"], 1);
        assert_eq!(rec["summary"]["refused"], 1);
        assert_eq!(rec["summary"]["cancelled"], 0);
        let rows = rec["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        let root_real = std::fs::canonicalize(&root).unwrap();
        let row = |name: &str| {
            let path = display_path(&root_real.join(name));
            rows.iter()
                .find(|r| r["path"] == path)
                .unwrap_or_else(|| panic!("no row for {name}: {rec}"))
        };
        assert_eq!(row("good.csv")["status"], "ok");
        assert_eq!(row("bad.csv")["status"], "findings");
        assert_eq!(row("gone.csv")["status"], "refused");
        let notices = rec["notices"].to_string();
        assert!(notices.contains("scope: workspace"), "{notices}");
    }

    /// A repair report says what was written only when it was written: a preview stays a finding
    /// with nothing changed, while an applied run, a check and a refusal each carry their own
    /// status.
    #[test]
    fn repair_report_keeps_a_preview_out_of_done() {
        let d = tempfile::tempdir().unwrap();
        let rec = file(&d, "rec.jsonl", b"{\"id\": 1, \"q\": \"old\"}\n");
        let patch = file(&d, "p.jsonl", b"{\"id\": 1, \"q\": \"new\"}\n");
        let dry = d.path().join("dry.md");
        let (code, out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--dry-run",
            "--report",
            dry.to_str().unwrap(),
        ]);
        assert_eq!(code, 0, "{out} {err}");
        let dry_report: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(d.path().join("dry.json")).unwrap())
                .unwrap();
        assert_eq!(dry_report["summary"]["ok"], 0);
        assert_eq!(dry_report["summary"]["findings"], 1);
        let row = &dry_report["rows"][0];
        assert_eq!(row["status"], "findings");
        assert_eq!(row["changed"], 0);
        assert_eq!(row["not_taken"], 1);
        assert!(row.get("verified").is_none(), "{row}");
        assert!(
            row["reason"].as_str().unwrap().contains("preview only"),
            "{row}"
        );
        assert!(dry_report["notices"].to_string().contains("run: preview"));
        let dry_md = std::fs::read_to_string(&dry).unwrap();
        assert!(dry_md.contains("preview only"), "{dry_md}");
        assert_eq!(
            std::fs::read_to_string(&rec).unwrap(),
            "{\"id\": 1, \"q\": \"old\"}\n"
        );

        let applied = d.path().join("applied.md");
        let (code, out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--in-place",
            "--report",
            applied.to_str().unwrap(),
        ]);
        assert_eq!(code, 0, "{out} {err}");
        let done: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(d.path().join("applied.json")).unwrap())
                .unwrap();
        assert_eq!(done["summary"]["ok"], 1);
        let row = &done["rows"][0];
        assert_eq!(row["path"], display_path(Path::new(&rec)));
        assert_eq!(row["status"], "ok");
        assert_eq!(row["changed"], 1);
        assert_eq!(row["already"], 0);
        assert_eq!(row["not_taken"], 0);
        assert_eq!(row["verified"], true);
        let inputs = row["inputs"].as_array().unwrap();
        assert_eq!(inputs.len(), 1);
        assert_eq!(inputs[0], display_path(Path::new(&patch)));
        assert!(done["notices"].to_string().contains("run: repair"));

        let checked = d.path().join("checked.md");
        let (code, out, err) = run_args(&[
            "repair",
            &rec,
            "--patches",
            &patch,
            "--verify",
            "--report",
            checked.to_str().unwrap(),
        ]);
        assert_eq!(code, 0, "{out} {err}");
        let check: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(d.path().join("checked.json")).unwrap())
                .unwrap();
        assert_eq!(check["summary"]["ok"], 1);
        assert_eq!(check["rows"][0]["verified"], true);
        assert!(check["notices"].to_string().contains("run: check"));

        let named_md = file(&d, "plain.md", b"{\"id\": 1, \"q\": \"old\"}\n");
        let clash = run_args(&[
            "repair",
            &named_md,
            "--patches",
            &patch,
            "--dry-run",
            "--report",
            &named_md,
        ]);
        assert_eq!(clash.0, 2, "{}", clash.2);
        assert!(clash.2.contains("would write over"), "{}", clash.2);
    }

    #[test]
    fn help_as_a_pattern_is_still_searched() {
        let d = tempfile::tempdir().unwrap();
        let a = file(&d, "a.txt", b"run with --help\nother\n");
        // After `--`, and as an option's value, --help is text to find.
        for args in [
            vec!["filter", "--", "--help", &a],
            vec!["filter", "-e", "--help", &a],
        ] {
            let (code, out, err) = run_args(&args);
            assert_eq!((code, out.as_str()), (0, "run with --help\n"), "{err}");
        }
        // The whole usage is unchanged, and an unknown command is still an error.
        assert_eq!(run_args(&["help"]).1, USAGE);
        assert_eq!(run_args(&["nosuch", "--help"]).0, 2);
    }
}
