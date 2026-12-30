//! Repairing the usual syntax dirt in JSON Lines, line by line: comments (`//`, `#`, `--` and
//! full-width `＃` to the end of the line and `/* ... */`, unless attached to a word value,
//! `#`/`＃` starts a value after a colon or in an array or tuple, or a double-slash path such as
//! `//server/share` or `//cdn.example.com/app.js` appears in the value),
//! trailing commas before a closing bracket or after a line's JSON value, repeated commas outside
//! strings, runs of trailing semicolons after a line's
//! JSON value, semicolons inside objects and arrays written as commas or dropped before a
//! closing bracket, leading commas or semicolons at the start of an object or array dropped,
//! missing commas between object
//! members or array elements, missing colons after object keys and `=` or `=>` written as `:`
//! between a key and its value, missing closing braces, brackets or parentheses at the end of a
//! line when the rest reads as JSON, bare word values
//! (identifiers, including letters from other scripts, hyphens, apostrophes between letters,
//! dots, `@` and `+`, unquoted shell commands with flags, paths, quoted arguments
//! (single-quoted shell tokens kept single-quoted, including options after a colon such as
//! `git log --pretty=format:'%h %s'` or with a space `cmd --opt: 'a b'`, and options or
//! assignments whose own colon precedes another token such as `awk -F: -v x=1 '{print $1}'`
//! or `awk -F, -v OFS=: '{print $1}'`,
//! letter-prefixed options such as
//! `awk -F',' '{print $1}' file` and `grep -F'foo bar' file`, escaped apostrophes
//! such as `echo 'it'\''s'`, ANSI-C quoted words such as `echo $'it\'s'`
//! (also inside expansions: `echo $(printf $'it\'s')`, `echo ${A:-$'it\'s'}`,
//! and after a colon: `cmd --opt:$'a b'` or with a space `cmd --opt: $'a b'`),
//! and attached quotes such as
//! `echo foo"bar"` and
//! `echo foo'bar'`), double-quoted shell arguments with
//! command substitutions or parameter expansions (`cd "$(dirname "$0")"`,
//! `echo "${HOME:-"fallback"}"`), shell globs (`ls *.log`,
//! `cat file?.txt`, `ls [ab]*.log`), shell conditionals and test brackets
//! (`if [ -f a ]; then echo yes; fi`, `while [ -f a ]; do rm a; done`,
//! `[ -f a ] && echo yes`, `[[ $x == a* ]]`,
//! `[[ $path =~ ^/usr/(bin|sbin) ]]`), negated shell commands (`! grep -q foo file`,
//! `! [ -f a ]`, `! pwd`, `! true`), shell `case` statements
//! (`case "$x" in a) echo a;; b) echo b;; esac`), brace placeholders
//! (`find . -exec rm {} \;`), brace groups and function bodies
//! (`function foo { echo hi; }`, `foo () { echo hi; }`,
//! `foo() ( echo hi )`, `{ echo a; echo b; }`), array assignments
//! (`array=(a b c)`, `arr+=(more)`), brace expansions
//! (`echo {a,b,c}`, `mkdir -p /data/{raw,processed}`, `echo {1..5}`), semicolons after
//! brace and parameter expansions (`for i in {1..5}; do echo $i; done`, `echo ${HOME}; echo x`),
//! comma-bearing shell words and assignments (`echo a,b`, `cp a,b c`,
//! `IFS=, read -ra parts <<< "$line"`, `export IFS=,`,
//! `cut -d, -f1 file`, `cut -d: -f1 file`), semicolon chains into test commands
//! (`echo a; [ -f b ]`), chained literal commands (`true && echo ok`),
//! pipes, redirects (`echo hi > out.txt`, `cat < in.txt`),
//! `;` / `&&` / `||` command chains, `--` separators (trailing `ls --`,
//! `git log --`, one-command forms such as `ls -- "file"`, `ls -- /tmp`,
//! `tar -- directory`, `./deploy.sh -- prod`, and `ls --, "ok": true`; a
//! single plain word such as `hello -- comment` still starts a comment),
//! compact shell operators without spaces (`a&&b`, `foo||bar`, `echo a&&echo b`,
//! `true||false`), parenthesized subshell commands (`(cd /tmp && ls)`, including after
//! `&&`, `||`, `;` and `|`), arithmetic commands (`((i++))`, `((count++)) && echo ok`), C-style
//! for loops (`for ((i=0; i<10; i++)); do echo $i; done`, including empty
//! headers such as `for ((;;)); do break; done`), dot and colon
//! builtins (`. env.sh`, `while :; do sleep 1; done`, `: > out.txt`), command
//! substitutions (`$(date)`), backtick command substitutions
//! (``echo `date` ``), shell assignments (`x=$(date)`, `PATH=$(pwd)/bin:$PATH`,
//! `FOO='a b'`), quoted shell assignment chains (`FOO="a b"; echo "$FOO"`,
//! `x="a b"; y="c d"; echo "$y"`), backslash-escaped shell tokens (`echo a\;b`,
//! `echo C:\\temp\\file`), parameter expansions
//! (`${HOME}/bin`) and process substitutions (`<(sort a)`), with examples
//! (`kill -9 1234`, `echo a; echo b`, `find . -name '*.log'`, `git status --short`,
//! `git checkout -- file.txt`, `curl -s https://example.com`, `ping -c 1 ::1`,
//! `ssh ::1`, `echo 2001:db8::1`, `echo foo:bar`, `docker pull nginx:latest`,
//! `git show HEAD:file.txt`, `cp //server/share/file /tmp/`, `echo key: value`,
//! `echo note: check logs`, `ls --`, `tar -- directory`, `FOO=bar npm test`), and
//! unquoted dates and times, including a date and time split by a space (`2024-01-01 12:30`,
//! `01/02/2024 12:30`), slash- or dot-separated dates (`02.01.2024`, `2024.01.02`),
//! month-name dates (`2 Jan 2024`, `Jan 2, 2024`, `2 Jan 2024 12:30`), times with a
//! spaced AM/PM marker (`12:30 PM`,
//! `9:00 a.m.`, `12:30 PM EST`) and a spaced upper-case zone (`12:30 UTC`), UUIDs, URLs
//! (including protocol-relative `//cdn.example.com/app.js`),
//! local file
//! paths (absolute, relative, home `~/`, double-slash `//server/share` and Windows drive
//! paths, with backslashes escaped), percentages such as `50%`, `50 %`, `-3.5%`, `20% off`
//! and `10% per year`, `host:port`
//! endpoints such as `localhost:8080` and `api.example.com:443`, scheme-less endpoints
//! with a path such as `api.example.com/v1/users` and `localhost:8080/health`, durations
//! (`12ms`, `1.5s`, `350µs`), spaced durations (`5 minutes`, `2 days ago`), numeric-led prose
//! phrases (`10 out of 10`, `2 slices of bread`, `3 retries remaining`, `1 in 10`, `3 times
//! faster`, `5 more items`), byte sizes
//! (`10KB`, `1.5MB`, `2GiB`), spaced units (`30 °C`, `60 mph`, `10 KB`, `50 Mbps`,
//! `60 km/h`, `5 m/s`, `10 MB/s`), measurement units
//! such as degrees (`30°C`, `-5°C`, `98.6°F`, `90°`, `30℃`), mass and length (`10kg`, `5cm`,
//! `10km`), speed (`60mph`), power and voltage (`100W`, `5V`), frequency (`60Hz`),
//! pressure (`101kPa`) and data rates (`50Mbps`), dimensions such as `1920x1080` and
//! `3840×2160`, currency amounts such as `€20`, `$19.99`, `-$5`, `$1,299.99`, `100USD`,
//! `USD 100`, `99¢` and `25gbp`, phone numbers such as `+1-555-123-4567`, `(555) 123-4567`
//! and `555-123-4567`, and HTTP status
//! phrases such as `200 OK` and `404 Not Found`, bracketed IPv6 endpoints such as
//! `[::1]:8080` (also with a path), query-like values containing `=` such as `a=b&c=d` and
//! `page=2`, colon messages such as `ERROR: failed` and `note: check logs` (when a colon is
//! followed by a space and a word), spaced colon phrases in a shell command such as
//! `echo key: value` staying whole unless the key is quoted or the value after the colon is a
//! `true`/`false`/`null` literal, marker-bearing values such as `C#`, `F#`, `foo#bar` and
//! `foo//bar` (a `#`, `＃` or `//` attached to a word stays in the value; an attached `/*`
//! leaves the line unreported), slash-bearing values such as `1/2`, `text/plain`,
//! `Mozilla/5.0` and `foo/bar` (a token with a slash, not ending in it and without a
//! colon, and full `Mozilla/5.0 (...)` user-agent strings with balanced parentheses and
//! semicolons kept), hash values such as `#urgent`, `#123`, `#ff00aa` and `＃tag` (a `#` or `＃`
//! directly before a word or digit after a colon, or after `[`, `(` or a comma inside an
//! array or tuple, stays in the value; other `#` and `＃` markers start comments),
//! words ending in `!` or `?` (`done!`, `retry?`), and
//! IPv4, MAC or IPv6 network addresses) inside
//! objects and arrays, including runs of words separated by spaces or tabs in an object value
//! written as one quoted string with tabs escaped, when the rest of the line
//! is plain JSON, Python's `True` / `False` / `None` and tuple literals (`()` and `(1, 2)`
//! written as arrays, `(1,)` as a one-element array, `(1)` unwrapped), JavaScript's `undefined`,
//! SQL's uppercase `TRUE` / `FALSE` / `NULL`, Ruby's `nil` (written as `null`) and Ruby
//! symbols (`:ok` or `:"in progress"`, written as strings),
//! non-finite
//! numbers (`NaN`, `+NaN`, `-NaN`, `Infinity`, `-Infinity`, `+Infinity`, lowercase `nan`,
//! `inf`, `-inf`, `+inf`, also with spaces after a leading sign and full-width `＋` or `－`
//! signs),
//! loose numbers (`+1`, `.5`, `1.` and `1.e2`, also with spaces after a leading sign,
//! normalized to plain JSON), integer parts with leading zeros (`007`,
//! written as `7`), radix integers (`0x1F`, `0b101` and `0o17`,
//! written as decimal when they fit in 128 bits), digit separators (`1_000`, `0xFF_FF`, written
//! without underscores), numeric type suffixes (single letters such as `1.5f`, `3L`, `10u`,
//! Rust widths such as `2u32` and `2.0f64`, and C forms such as `10UL` and `3LL`, written
//! without the suffix), single-quoted, Python string prefixes (`b`, `u`, `f`, `r`, `rb`/`br`
//! and `fr`/`rf` dropped; raw strings keep backslashes literal), backtick-quoted template
//! strings (written as JSON strings, escapes resolved, `${...}` kept as text), smart-quoted,
//! full-width commas, colons, semicolons, equals signs, braces, brackets, parentheses and
//! quotation marks outside strings (`，`, `：`, `；`, `＝`, `｛`, `｝`, `［`, `］`, `（`, `）`,
//! `＂`, `＇` written as
//! ASCII; the quotation marks delimit JSON strings), full-width digits,
//! plus, minus and decimal point (`０`–`９`, `＋`, `－`, `．` written as ASCII), horizontal
//! Unicode spaces (`U+00A0`, `U+1680`, `U+2000`–`U+200A`, `U+202F`, `U+205F`, `U+3000`
//! written as ASCII spaces),
//! unescaped double quotes
//! inside double-quoted strings, unescaped apostrophes between letters inside single-quoted
//! strings, and objects whose bare keys are identifiers, numbers or signed
//! numbers (letters from other scripts, hyphens, dots, `@` and `+` allowed) or runs of words
//! separated by spaces or tabs before a colon, raw control
//! characters inside strings, `\'`, `\xHH`, `\UXXXXXXXX` and `\u{...}` escapes, unknown or
//! incomplete escapes that keep their backslash as a literal, and a byte order mark at the start
//! of a line or after leading spaces or tabs. A line that is
//! already valid, and every blank line, is copied unchanged; a line that cannot be made valid is
//! kept as it was and reported, and a line that held only a comment is removed.

use std::io;
use std::path::Path;

use crate::fix_journal::Edit;
use crate::limits::Skips;
use crate::lines::LineReader;
use crate::readback::{
    check_touched, ExpectedRange, NotConfirmed, ProofCheck, TargetLabel, TouchedRange,
};
use crate::text::TextBuf;
use verilume_repair::progress::{Cancel, Progress};

/// Most unrepaired lines listed.
pub const PROBLEMS_MAX: usize = 10_000;

/// Most non-confirmed write targets listed.
pub const NOT_CONFIRMED_MAX: usize = 10_000;

/// Choices that change what a repair run rewrites.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FixOptions {
    /// Turn a valid JSON string whose content is a single-line object or array back into that
    /// JSON value.
    pub unwrap: bool,
}

/// What was fixed, by kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FixCounts {
    pub trailing_comma: u64,
    pub duplicate_comma: u64,
    pub trailing_semicolon: u64,
    pub semicolon_separator: u64,
    pub leading_separator: u64,
    pub missing_comma: u64,
    pub missing_colon: u64,
    pub missing_bracket: u64,
    pub equals_separator: u64,
    pub python_literal: u64,
    pub js_literal: u64,
    pub sql_literal: u64,
    pub ruby_literal: u64,
    pub ruby_symbol: u64,
    pub non_finite: u64,
    pub number_syntax: u64,
    pub single_quote: u64,
    pub template_string: u64,
    pub string_prefix: u64,
    pub smart_quote: u64,
    pub full_width: u64,
    pub full_width_number: u64,
    pub unicode_space: u64,
    pub unescaped_quote: u64,
    pub comment: u64,
    pub unwrapped: u64,
    pub unquoted_key: u64,
    pub unquoted_value: u64,
    pub control_char: u64,
    pub bad_escape: u64,
    pub bom: u64,
}

impl FixCounts {
    pub fn total(&self) -> u64 {
        self.trailing_comma
            + self.duplicate_comma
            + self.trailing_semicolon
            + self.semicolon_separator
            + self.leading_separator
            + self.missing_comma
            + self.missing_colon
            + self.missing_bracket
            + self.equals_separator
            + self.python_literal
            + self.js_literal
            + self.sql_literal
            + self.ruby_literal
            + self.ruby_symbol
            + self.non_finite
            + self.number_syntax
            + self.single_quote
            + self.template_string
            + self.string_prefix
            + self.smart_quote
            + self.full_width
            + self.full_width_number
            + self.unicode_space
            + self.unescaped_quote
            + self.comment
            + self.unwrapped
            + self.unquoted_key
            + self.unquoted_value
            + self.control_char
            + self.bad_escape
            + self.bom
    }

    /// The kinds with at least one fix, in the order the docs name them.
    pub fn detail(&self) -> String {
        let kinds = [
            ("trailing comma", self.trailing_comma),
            ("duplicate comma", self.duplicate_comma),
            ("trailing semicolon", self.trailing_semicolon),
            ("semicolon separator", self.semicolon_separator),
            ("leading separator", self.leading_separator),
            ("missing comma", self.missing_comma),
            ("missing colon", self.missing_colon),
            ("missing bracket", self.missing_bracket),
            ("equals separator", self.equals_separator),
            ("python literal", self.python_literal),
            ("JS literal", self.js_literal),
            ("SQL literal", self.sql_literal),
            ("ruby literal", self.ruby_literal),
            ("ruby symbol", self.ruby_symbol),
            ("non-finite", self.non_finite),
            ("number syntax", self.number_syntax),
            ("single-quoted string", self.single_quote),
            ("template string", self.template_string),
            ("string prefix", self.string_prefix),
            ("smart-quoted string", self.smart_quote),
            ("full-width punctuation", self.full_width),
            ("full-width number", self.full_width_number),
            ("Unicode space", self.unicode_space),
            ("unescaped quote", self.unescaped_quote),
            ("comment", self.comment),
            ("unwrapped string", self.unwrapped),
            ("unquoted key", self.unquoted_key),
            ("unquoted value", self.unquoted_value),
            ("control character", self.control_char),
            ("bad escape", self.bad_escape),
            ("BOM", self.bom),
        ];
        kinds
            .iter()
            .filter(|(_, n)| *n > 0)
            .map(|(name, n)| format!("{name} {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Adds another run's counts into this one.
    pub fn add(&mut self, from: &FixCounts) {
        self.trailing_comma += from.trailing_comma;
        self.duplicate_comma += from.duplicate_comma;
        self.trailing_semicolon += from.trailing_semicolon;
        self.semicolon_separator += from.semicolon_separator;
        self.leading_separator += from.leading_separator;
        self.missing_comma += from.missing_comma;
        self.missing_colon += from.missing_colon;
        self.missing_bracket += from.missing_bracket;
        self.equals_separator += from.equals_separator;
        self.python_literal += from.python_literal;
        self.js_literal += from.js_literal;
        self.sql_literal += from.sql_literal;
        self.ruby_literal += from.ruby_literal;
        self.ruby_symbol += from.ruby_symbol;
        self.non_finite += from.non_finite;
        self.number_syntax += from.number_syntax;
        self.single_quote += from.single_quote;
        self.template_string += from.template_string;
        self.string_prefix += from.string_prefix;
        self.smart_quote += from.smart_quote;
        self.full_width += from.full_width;
        self.full_width_number += from.full_width_number;
        self.unicode_space += from.unicode_space;
        self.unescaped_quote += from.unescaped_quote;
        self.comment += from.comment;
        self.unwrapped += from.unwrapped;
        self.unquoted_key += from.unquoted_key;
        self.unquoted_value += from.unquoted_value;
        self.control_char += from.control_char;
        self.bad_escape += from.bad_escape;
        self.bom += from.bom;
    }
}

/// A line that is still not valid JSON after the repairs it allowed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixProblem {
    /// 1-based line in the file, as `validate` names it.
    pub line: u64,
    /// Byte offset of the line's start in the file.
    pub at: u64,
    pub message: String,
}

/// What a repair run did.
#[derive(Clone, Debug, Default)]
pub struct FixReport {
    /// Non-empty lines read.
    pub lines: u64,
    /// Lines that were already valid.
    pub valid: u64,
    /// Lines rewritten and valid afterwards, less any whose write was not confirmed.
    pub repaired: u64,
    /// Lines still invalid (written as they were).
    pub unrepaired: u64,
    /// Repaired lines whose write read back from disk as intended.
    pub confirmed: u64,
    /// Repaired lines whose write did not land as intended.
    pub unconfirmed: u64,
    /// Lines whose target changed before the write landed.
    pub drifted: u64,
    /// Non-confirmed write targets, up to [`NOT_CONFIRMED_MAX`].
    pub not_confirmed: Vec<NotConfirmed>,
    pub not_confirmed_capped: bool,
    /// Non-confirmed targets beyond [`NOT_CONFIRMED_MAX`] that were not listed.
    pub skipped_not_confirmed: u64,
    pub fixes: FixCounts,
    /// Unrepaired lines, up to [`PROBLEMS_MAX`].
    pub problems: Vec<FixProblem>,
    pub capped: bool,
    /// Unrepaired lines beyond [`PROBLEMS_MAX`] that were not listed.
    pub skipped_problems: u64,
    #[doc(hidden)]
    pub touched: Vec<TouchedRange>,
    #[doc(hidden)]
    pub expected_bytes: u64,
}

impl PartialEq for FixReport {
    fn eq(&self, other: &Self) -> bool {
        self.lines == other.lines
            && self.valid == other.valid
            && self.repaired == other.repaired
            && self.unrepaired == other.unrepaired
            && self.confirmed == other.confirmed
            && self.unconfirmed == other.unconfirmed
            && self.drifted == other.drifted
            && self.not_confirmed == other.not_confirmed
            && self.not_confirmed_capped == other.not_confirmed_capped
            && self.skipped_not_confirmed == other.skipped_not_confirmed
            && self.fixes == other.fixes
            && self.problems == other.problems
            && self.capped == other.capped
            && self.skipped_problems == other.skipped_problems
    }
}

impl Eq for FixReport {}

impl FixReport {
    /// Unrepaired lines left unlisted under the problem limit, named with that limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "json_fix.problems",
            self.skipped_problems,
            "lines",
            "PROBLEMS_MAX",
            PROBLEMS_MAX as u64,
            "problems",
        );
        s.record(
            "json_fix.not_confirmed",
            self.skipped_not_confirmed,
            "targets",
            "NOT_CONFIRMED_MAX",
            NOT_CONFIRMED_MAX as u64,
            "targets",
        );
        s
    }

    /// Reads the touched ranges back from `path` opened afresh and compares them with what was
    /// written. Does not change the report; use [`FixReport::apply_proof`] to record the verdict.
    pub fn proof_on_disk(&self, path: &Path) -> ProofCheck {
        check_touched(path, &self.touched, Some(self.expected_bytes))
    }

    /// Confirms the report against `path`, moving repaired lines whose bytes did not read back
    /// into `unconfirmed` and naming them up to [`NOT_CONFIRMED_MAX`]. A lost write is never
    /// counted as repaired.
    pub fn apply_proof(&mut self, path: &Path) -> ProofCheck {
        let check = self.proof_on_disk(path);
        self.record_proof(&check);
        check
    }

    /// Records a proof result already read from disk.
    pub fn record_proof(&mut self, check: &ProofCheck) {
        self.confirmed += check.agreed_weight;
        self.unconfirmed += check.failed_weight;
        self.repaired = self.repaired.saturating_sub(check.failed_weight);
        for failure in &check.failures {
            if self.not_confirmed.len() < NOT_CONFIRMED_MAX {
                self.not_confirmed.push(failure.clone());
            } else {
                self.not_confirmed_capped = true;
                self.skipped_not_confirmed += 1;
            }
        }
    }

    /// The one-line summary the console prints.
    pub fn summary(&self) -> String {
        let base = format!(
            "lines: {} (already valid {}, repaired {}, unrepaired {})",
            self.lines, self.valid, self.repaired, self.unrepaired
        );
        let proof =
            crate::readback::summary_suffix(self.unconfirmed, self.drifted, &self.not_confirmed);
        let base = format!("{base}{proof}");
        match self.skips().notice() {
            Some(notice) => format!("{base}; {notice}"),
            None => base,
        }
    }

    /// Adds another file's numbers to these totals; the unrepaired lines themselves stay with the
    /// file they came from.
    pub fn add(&mut self, other: &FixReport) {
        self.lines += other.lines;
        self.valid += other.valid;
        self.repaired += other.repaired;
        self.unrepaired += other.unrepaired;
        self.skipped_problems += other.skipped_problems;
        self.confirmed += other.confirmed;
        self.unconfirmed += other.unconfirmed;
        self.drifted += other.drifted;
        if self.not_confirmed.len() < NOT_CONFIRMED_MAX {
            let room = NOT_CONFIRMED_MAX - self.not_confirmed.len();
            self.not_confirmed
                .extend(other.not_confirmed.iter().take(room).cloned());
            if other.not_confirmed.len() > room {
                self.skipped_not_confirmed += (other.not_confirmed.len() - room) as u64;
                self.not_confirmed_capped = true;
            }
        } else if !other.not_confirmed.is_empty() {
            self.skipped_not_confirmed += other.not_confirmed.len() as u64;
            self.not_confirmed_capped = true;
        }
        self.not_confirmed_capped |= other.not_confirmed_capped;
        self.skipped_not_confirmed += other.skipped_not_confirmed;
        self.capped |= other.capped;
        self.fixes.add(&other.fixes);
    }
}

/// Repairs `buf` line by line into `out`, writing every line that stays invalid to `quarantine`
/// as a JSON Lines record instead of copying it to `out`. Each record names the source `line`
/// (1-based), its starting byte `at`, the repair `message` and the line's `text` without its
/// break, decoded as UTF-8 with invalid bytes replaced. Returns `None` when cancelled.
pub fn fix_lines_with_quarantine(
    buf: &TextBuf,
    out: &mut dyn io::Write,
    quarantine: &mut dyn io::Write,
    options: FixOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> io::Result<Option<FixReport>> {
    let mut ignore = |_: Edit| {};
    fix_lines_into(
        buf,
        out,
        Some(quarantine),
        options,
        cancel,
        progress,
        &mut ignore,
    )
}

/// Repairs `buf` line by line into `out` and reports each changed line to `observer` as a
/// journal edit spanning the line and its terminator. Returns `None` when cancelled.
pub fn fix_lines_observed(
    buf: &TextBuf,
    out: &mut dyn io::Write,
    options: FixOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
    observer: &mut dyn FnMut(Edit),
) -> io::Result<Option<FixReport>> {
    fix_lines_into(buf, out, None, options, cancel, progress, observer)
}

/// Repairs `buf` line by line into `out`. Returns `None` when cancelled.
pub fn fix_lines(
    buf: &TextBuf,
    out: &mut dyn io::Write,
    options: FixOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> io::Result<Option<FixReport>> {
    let mut ignore = |_: Edit| {};
    fix_lines_into(buf, out, None, options, cancel, progress, &mut ignore)
}

/// [`fix_lines_with_quarantine`] with an observer for every changed or removed line.
pub fn fix_lines_with_quarantine_observed(
    buf: &TextBuf,
    out: &mut dyn io::Write,
    quarantine: &mut dyn io::Write,
    options: FixOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
    observer: &mut dyn FnMut(Edit),
) -> io::Result<Option<FixReport>> {
    fix_lines_into(
        buf,
        out,
        Some(quarantine),
        options,
        cancel,
        progress,
        observer,
    )
}

fn fix_lines_into(
    buf: &TextBuf,
    out: &mut dyn io::Write,
    mut quarantine: Option<&mut dyn io::Write>,
    options: FixOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
    observer: &mut dyn FnMut(Edit),
) -> io::Result<Option<FixReport>> {
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let mut report = FixReport::default();
    let bom_len = buf.codec.bom_len as u64;
    let mut out_pos = 0u64;
    if bom_len > 0 {
        let bom = buf
            .read(0..bom_len)
            .ok_or_else(|| io::Error::other("could not read the file"))?;
        out.write_all(&bom)?;
        out_pos += bom.len() as u64;
    }
    let mut r = LineReader::new(buf);
    let mut fixed = Vec::new();
    let mut comma_fixed = Vec::new();
    let mut pending: Option<(u64, Pending)> = None;
    let mut n = 0u32;
    loop {
        n += 1;
        if n.is_multiple_of(4096) {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            if let Some(p) = progress {
                p.set_done(r.taken());
            }
        }
        let Some((off, line)) = r.next()? else { break };
        flush_pending(
            buf,
            out,
            pending.take(),
            off,
            observer,
            &mut out_pos,
            &mut report.touched,
        )?;
        let end = off + line.len() as u64;
        let copy = (
            end,
            Pending::Copy {
                start: off,
                len: line.len(),
            },
        );
        if line.trim_ascii().is_empty() {
            pending = Some(copy);
            continue;
        }
        report.lines += 1;
        let outcome = match crate::json_check::check_line_bytes(line) {
            Ok(()) => {
                if options.unwrap {
                    if let Some(inner) = unwrap_double_encoded(line) {
                        let counts = FixCounts {
                            unwrapped: 1,
                            ..FixCounts::default()
                        };
                        Outcome::Repaired(counts, inner)
                    } else {
                        Outcome::Valid
                    }
                } else {
                    Outcome::Valid
                }
            }
            Err(original) => {
                let mut counts = repair_line(line, &mut fixed);
                if counts.comment > 0 && fixed.is_empty() {
                    Outcome::Dropped(counts)
                } else {
                    let fixed_result = if fixed.as_slice() == line {
                        None
                    } else {
                        Some(crate::json_check::check_line_bytes(&fixed))
                    };
                    match fixed_result {
                        Some(Ok(())) => {
                            if options.unwrap {
                                if let Some(inner) = unwrap_double_encoded(&fixed) {
                                    counts.unwrapped += 1;
                                    Outcome::Repaired(counts, inner)
                                } else {
                                    Outcome::Repaired(counts, fixed.clone())
                                }
                            } else {
                                Outcome::Repaired(counts, fixed.clone())
                            }
                        }
                        Some(Err(after)) => {
                            if let Some(repairs) = plain_repair(&fixed, &mut comma_fixed) {
                                counts.trailing_comma += repairs.trailing_commas;
                                counts.trailing_semicolon += repairs.trailing_semicolons;
                                counts.missing_comma += repairs.missing_commas;
                                counts.missing_colon += repairs.missing_colons;
                                counts.equals_separator += repairs.equals_separators;
                                counts.unquoted_key += repairs.unquoted_keys;
                                counts.unquoted_value += repairs.unquoted_values;
                                counts.python_literal += repairs.python_literals;
                                counts.number_syntax += repairs.number_syntax;
                                Outcome::Repaired(counts, comma_fixed.clone())
                            } else if let Some(repairs) = plain_repair(line, &mut comma_fixed) {
                                Outcome::Repaired(
                                    FixCounts {
                                        trailing_comma: repairs.trailing_commas,
                                        trailing_semicolon: repairs.trailing_semicolons,
                                        missing_comma: repairs.missing_commas,
                                        missing_colon: repairs.missing_colons,
                                        equals_separator: repairs.equals_separators,
                                        unquoted_key: repairs.unquoted_keys,
                                        unquoted_value: repairs.unquoted_values,
                                        python_literal: repairs.python_literals,
                                        number_syntax: repairs.number_syntax,
                                        ..FixCounts::default()
                                    },
                                    comma_fixed.clone(),
                                )
                            } else {
                                Outcome::Unrepaired(format!("still invalid after fixes: {after}"))
                            }
                        }
                        None => {
                            if let Some(repairs) = plain_repair(line, &mut comma_fixed) {
                                Outcome::Repaired(
                                    FixCounts {
                                        trailing_comma: repairs.trailing_commas,
                                        trailing_semicolon: repairs.trailing_semicolons,
                                        missing_comma: repairs.missing_commas,
                                        missing_colon: repairs.missing_colons,
                                        equals_separator: repairs.equals_separators,
                                        unquoted_key: repairs.unquoted_keys,
                                        unquoted_value: repairs.unquoted_values,
                                        python_literal: repairs.python_literals,
                                        number_syntax: repairs.number_syntax,
                                        ..FixCounts::default()
                                    },
                                    comma_fixed.clone(),
                                )
                            } else {
                                Outcome::Unrepaired(original)
                            }
                        }
                    }
                }
            }
        };
        match outcome {
            Outcome::Valid => {
                report.valid += 1;
                pending = Some(copy);
            }
            Outcome::Repaired(counts, bytes) => {
                report.repaired += 1;
                report.fixes.add(&counts);
                pending = Some((
                    end,
                    Pending::Bytes {
                        start: off,
                        bytes,
                        weight: 1,
                    },
                ));
            }
            Outcome::Dropped(counts) => {
                report.repaired += 1;
                report.fixes.add(&counts);
                pending = Some((
                    end,
                    Pending::Removed {
                        start: off,
                        weight: 1,
                    },
                ));
            }
            Outcome::Unrepaired(message) => {
                report.unrepaired += 1;
                let line_no = buf.line_of(off).0 + 1;
                if let Some(q) = quarantine.as_deref_mut() {
                    let text = String::from_utf8_lossy(line);
                    let rec = serde_json::json!({
                        "line": line_no,
                        "at": off,
                        "message": message,
                        "text": text.as_ref(),
                    });
                    q.write_all(
                        serde_json::to_string(&rec)
                            .map_err(io::Error::other)?
                            .as_bytes(),
                    )?;
                    q.write_all(b"\n")?;
                }
                if report.problems.len() < PROBLEMS_MAX {
                    report.problems.push(FixProblem {
                        line: line_no,
                        at: off,
                        message,
                    });
                } else {
                    report.capped = true;
                }
                if quarantine.is_none() {
                    pending = Some(copy);
                } else {
                    pending = Some((
                        end,
                        Pending::Removed {
                            start: off,
                            weight: 0,
                        },
                    ));
                }
            }
        }
    }
    flush_pending(
        buf,
        out,
        pending.take(),
        buf.len(),
        observer,
        &mut out_pos,
        &mut report.touched,
    )?;
    report.expected_bytes = out_pos;
    if let Some(p) = progress {
        p.set_done(buf.len());
    }
    Ok(Some(report))
}

enum Pending {
    Copy {
        start: u64,
        len: usize,
    },
    Bytes {
        start: u64,
        bytes: Vec<u8>,
        weight: u64,
    },
    Removed {
        start: u64,
        weight: u64,
    },
}

enum Outcome {
    Valid,
    Repaired(FixCounts, Vec<u8>),
    Dropped(FixCounts),
    Unrepaired(String),
}

#[allow(clippy::too_many_arguments)]
fn flush_pending(
    buf: &TextBuf,
    out: &mut dyn io::Write,
    pending: Option<(u64, Pending)>,
    end: u64,
    observer: &mut dyn FnMut(Edit),
    out_pos: &mut u64,
    touched: &mut Vec<TouchedRange>,
) -> io::Result<()> {
    let Some((content_end, kind)) = pending else {
        return Ok(());
    };
    match kind {
        Pending::Copy { start, len } => {
            if len > 0 {
                let bytes = buf
                    .read(start..start + len as u64)
                    .ok_or_else(|| io::Error::other("could not read the file"))?;
                out.write_all(&bytes)?;
                *out_pos += bytes.len() as u64;
            }
            if content_end < end {
                let gap = buf
                    .read(content_end..end)
                    .ok_or_else(|| io::Error::other("could not read the file"))?;
                out.write_all(&gap)?;
                *out_pos += gap.len() as u64;
            }
        }
        Pending::Bytes {
            start,
            mut bytes,
            weight,
        } => {
            let out_start = *out_pos;
            out.write_all(&bytes)?;
            *out_pos += bytes.len() as u64;
            let gap = if content_end < end {
                buf.read(content_end..end)
                    .ok_or_else(|| io::Error::other("could not read the file"))?
                    .to_vec()
            } else {
                Vec::new()
            };
            out.write_all(&gap)?;
            *out_pos += gap.len() as u64;
            let mut before = buf
                .read(start..content_end)
                .ok_or_else(|| io::Error::other("could not read the file"))?
                .to_vec();
            before.extend_from_slice(&gap);
            bytes.extend_from_slice(&gap);
            if weight > 0 {
                touched.push(TouchedRange {
                    target: TargetLabel::Line(buf.line_of(start).0 + 1),
                    range: ExpectedRange::of(out_start, &bytes),
                    weight,
                });
            }
            observer(Edit {
                at: start,
                line: buf.line_of(start).0 + 1,
                before,
                after: bytes,
            });
        }
        Pending::Removed { start, weight } => {
            if weight > 0 {
                touched.push(TouchedRange {
                    target: TargetLabel::Line(buf.line_of(start).0 + 1),
                    range: ExpectedRange::empty(*out_pos),
                    weight,
                });
            }
            if start < end {
                let before = buf
                    .read(start..end)
                    .ok_or_else(|| io::Error::other("could not read the file"))?
                    .to_vec();
                observer(Edit {
                    at: start,
                    line: buf.line_of(start).0 + 1,
                    before,
                    after: Vec::new(),
                });
            }
        }
    }
    Ok(())
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'.'
}

/// A valid JSON string whose decoded content is itself one single-line JSON object or array,
/// returned as those bytes with surrounding JSON whitespace removed.
fn unwrap_double_encoded(line: &[u8]) -> Option<Vec<u8>> {
    let decoded: String = serde_json::from_slice(line).ok()?;
    let inner = decoded.as_bytes().trim_ascii();
    if !matches!(inner.first(), Some(b'{' | b'['))
        || inner.iter().any(|b| matches!(b, b'\n' | b'\r'))
    {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(inner).ok()?;
    if matches!(
        value,
        serde_json::Value::Object(_) | serde_json::Value::Array(_)
    ) {
        Some(inner.to_vec())
    } else {
        None
    }
}

fn boundary_before(line: &[u8], at: usize) -> bool {
    at == 0 || !is_word(line[at - 1])
}

fn boundary_after(line: &[u8], end: usize) -> bool {
    end >= line.len() || !is_word(line[end])
}

fn non_finite_end_after(line: &[u8], mut k: usize) -> Option<usize> {
    while line.get(k).is_some_and(|b| matches!(b, b' ' | b'\t')) {
        k += 1;
    }
    for word in [b"Infinity".as_slice(), b"NaN", b"inf", b"nan"] {
        let end = k + word.len();
        if line[k..].starts_with(word) && boundary_after(line, end) {
            return Some(end);
        }
    }
    None
}

fn signed_non_finite_end(line: &[u8], i: usize) -> Option<usize> {
    if !matches!(line.get(i), Some(b'+' | b'-')) || !boundary_before(line, i) {
        return None;
    }
    non_finite_end_after(line, i + 1)
}

fn full_width_signed_non_finite_end(line: &[u8], i: usize) -> Option<usize> {
    let sign = if line[i..].starts_with("＋".as_bytes()) || line[i..].starts_with("－".as_bytes())
    {
        3
    } else {
        return None;
    };
    if !boundary_before(line, i) {
        return None;
    }
    non_finite_end_after(line, i + sign)
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn push_control(out: &mut Vec<u8>, b: u8) {
    match b {
        b'\n' => out.extend_from_slice(b"\\n"),
        b'\r' => out.extend_from_slice(b"\\r"),
        b'\t' => out.extend_from_slice(b"\\t"),
        0x08 => out.extend_from_slice(b"\\b"),
        0x0c => out.extend_from_slice(b"\\f"),
        other => out.extend_from_slice(format!("\\u{other:04x}").as_bytes()),
    }
}

/// Keeps a backslash as a literal one; the caller re-reads the byte after it as content.
fn keep_backslash(out: &mut Vec<u8>, counts: &mut FixCounts) {
    out.extend_from_slice(b"\\\\");
    counts.bad_escape += 1;
}

fn push_hex_escape(out: &mut Vec<u8>, v: u8) {
    match v {
        b'"' => out.extend_from_slice(b"\\\""),
        b'\\' => out.extend_from_slice(b"\\\\"),
        b'\n' | b'\r' | b'\t' | 0x08 | 0x0c => push_control(out, v),
        0x20..=0x7e => out.push(v),
        other => out.extend_from_slice(format!("\\u{other:04x}").as_bytes()),
    }
}

fn hex_digits_value(digits: &[u8]) -> Option<u32> {
    let mut value = 0u32;
    for &b in digits {
        let digit = hex_val(b)?;
        value = value.checked_mul(16)?.checked_add(u32::from(digit))?;
    }
    Some(value)
}

fn push_unicode_scalar(out: &mut Vec<u8>, c: char) {
    match c {
        '"' => out.extend_from_slice(b"\\\""),
        '\\' => out.extend_from_slice(b"\\\\"),
        '\n' | '\r' | '\t' | '\u{08}' | '\u{0c}' => push_control(out, c as u8),
        c if (c as u32) < 0x20 => {
            out.extend_from_slice(format!("\\u{:04x}", c as u32).as_bytes());
        }
        c => {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
    }
}

fn unicode_escape_end(line: &[u8], i: usize) -> Option<(char, usize)> {
    if line.get(i + 1) == Some(&b'U') {
        let digits = line.get(i + 2..i + 10)?;
        if !digits.iter().all(|x| x.is_ascii_hexdigit()) {
            return None;
        }
        let c = hex_digits_value(digits).and_then(char::from_u32)?;
        return Some((c, 10));
    }
    if line.get(i + 1) == Some(&b'u') && line.get(i + 2) == Some(&b'{') {
        let mut k = i + 3;
        while k < line.len() && k - (i + 3) < 6 && line[k].is_ascii_hexdigit() {
            k += 1;
        }
        if k > i + 3 && line.get(k) == Some(&b'}') {
            let c = hex_digits_value(&line[i + 3..k]).and_then(char::from_u32)?;
            return Some((c, k + 1 - i));
        }
    }
    None
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

fn is_bare_word_char(b: u8) -> bool {
    is_ident_char(b) || matches!(b, b'-' | b'.' | b'@' | b'+')
}

fn utf8_char(input: &[u8], i: usize) -> Option<char> {
    let lead = *input.get(i)?;
    let len = match lead {
        0x00..=0x7f => 1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return None,
    };
    std::str::from_utf8(input.get(i..i + len)?)
        .ok()?
        .chars()
        .next()
}

fn is_unicode_word_start(input: &[u8], i: usize) -> bool {
    input.get(i).is_some_and(|&b| b >= 0x80)
        && utf8_char(input, i).is_some_and(char::is_alphanumeric)
}

fn is_bare_key_start(input: &[u8], i: usize) -> bool {
    match input.get(i) {
        Some(&b) if is_ident_start(b) || b.is_ascii_digit() || b == b'@' => true,
        Some(b'-') => input.get(i + 1).is_some_and(|b| b.is_ascii_digit()),
        Some(_) => is_unicode_word_start(input, i),
        None => false,
    }
}

fn bare_word_end(input: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < input.len() {
        let b = input[end];
        if b < 0x80 {
            let inner_apostrophe = b == b'\''
                && end > start
                && input[end - 1].is_ascii_alphabetic()
                && input.get(end + 1).is_some_and(u8::is_ascii_alphabetic);
            if is_bare_word_char(b) || inner_apostrophe {
                end += 1;
            } else {
                break;
            }
        } else if let Some(c) = utf8_char(input, end).filter(|c| c.is_alphanumeric()) {
            end += c.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn is_plain_json_number(s: &[u8]) -> bool {
    let mut i = 0;
    if s.get(i) == Some(&b'-') {
        i += 1;
    }
    match s.get(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => {
            i += 1;
            while s.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
        }
        _ => return false,
    }
    if s.get(i) == Some(&b'.') {
        i += 1;
        if !s.get(i).is_some_and(u8::is_ascii_digit) {
            return false;
        }
        while s.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(s.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if !s.get(i).is_some_and(u8::is_ascii_digit) {
            return false;
        }
        while s.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
    }
    i == s.len()
}

fn date_like_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    let mut marked = false;
    while let Some(&b) = input.get(end) {
        if b.is_ascii_alphanumeric() {
            end += 1;
        } else if matches!(b, b'-' | b':' | b'+' | b'.') {
            marked |= matches!(b, b'-' | b':');
            end += 1;
        } else {
            break;
        }
    }
    marked.then_some(end)
}

fn slash_date_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    let mut parts = [0usize; 3];
    for (index, part) in parts.iter_mut().enumerate() {
        if index > 0 {
            if input.get(end) != Some(&b'/') {
                return None;
            }
            end += 1;
        }
        let begin = end;
        while input.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        *part = end - begin;
        if *part == 0 || *part > 4 {
            return None;
        }
    }
    (parts[0] == 4 || parts[2] == 4).then_some(end)
}

fn dot_date_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    let mut parts = [0usize; 3];
    for (index, part) in parts.iter_mut().enumerate() {
        if index > 0 {
            if input.get(end) != Some(&b'.') {
                return None;
            }
            end += 1;
        }
        let begin = end;
        while input.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        *part = end - begin;
        if *part == 0 || *part > 4 {
            return None;
        }
    }
    let (year, other) = if parts[0] == 4 {
        (parts[1], parts[2])
    } else if parts[2] == 4 {
        (parts[1], parts[0])
    } else {
        return None;
    };
    if year > 2 || other > 2 {
        return None;
    }
    if input
        .get(end)
        .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'.')
    {
        return None;
    }
    Some(end)
}

fn numeric_date_end(input: &[u8], start: usize) -> Option<usize> {
    slash_date_end(input, start).or_else(|| dot_date_end(input, start))
}

fn count_digits(input: &[u8], i: &mut usize) -> usize {
    let begin = *i;
    while input.get(*i).is_some_and(u8::is_ascii_digit) {
        *i += 1;
    }
    *i - begin
}

fn time_like(input: &[u8]) -> bool {
    let mut i = 0;
    let hours = count_digits(input, &mut i);
    if hours == 0 || hours > 2 || input.get(i) != Some(&b':') {
        return false;
    }
    i += 1;
    if count_digits(input, &mut i) != 2 {
        return false;
    }
    if input.get(i) == Some(&b':') {
        i += 1;
        if count_digits(input, &mut i) != 2 {
            return false;
        }
    }
    if input.get(i) == Some(&b'.') {
        i += 1;
        if count_digits(input, &mut i) == 0 {
            return false;
        }
    }
    match input.get(i) {
        Some(b'Z' | b'z') => i += 1,
        Some(b'+' | b'-') => {
            i += 1;
            let offset = count_digits(input, &mut i);
            if offset != 2 && offset != 4 {
                return false;
            }
            if input.get(i) == Some(&b':') {
                i += 1;
                if count_digits(input, &mut i) != 2 {
                    return false;
                }
            }
        }
        _ => {}
    }
    i == input.len()
}

fn time_value_boundary(input: &[u8], after: usize) -> bool {
    let mut next = after;
    while input.get(next).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
        next += 1;
    }
    match input.get(next) {
        None => true,
        Some(&b',' | b'}' | b']' | b')' | b';' | b'\r' | b'\n' | b'"' | b'\'') => true,
        Some(_) => false,
    }
}

fn spaced_zone_end(input: &[u8], after: usize) -> Option<usize> {
    let mut zone = after;
    while input.get(zone) == Some(&b' ') {
        zone += 1;
    }
    if zone == after {
        return None;
    }
    let mut letters = zone;
    while input.get(letters).is_some_and(u8::is_ascii_uppercase) {
        letters += 1;
    }
    let count = letters - zone;
    ((2..=5).contains(&count) && time_value_boundary(input, letters)).then_some(letters)
}

fn time_suffix_end(input: &[u8], end: usize) -> Option<usize> {
    let mut k = end;
    while input.get(k) == Some(&b' ') {
        k += 1;
    }
    let marker = if k == end {
        None
    } else if matches!(input.get(k), Some(b'a' | b'A' | b'p' | b'P'))
        && matches!(input.get(k + 1), Some(b'm' | b'M'))
    {
        Some(k + 2)
    } else if matches!(input.get(k), Some(b'a' | b'A' | b'p' | b'P'))
        && input.get(k + 1) == Some(&b'.')
        && matches!(input.get(k + 2), Some(b'm' | b'M'))
        && input.get(k + 3) == Some(&b'.')
    {
        Some(k + 4)
    } else {
        None
    };
    let accepted = match marker {
        Some(after) => spaced_zone_end(input, after).unwrap_or(after),
        None => spaced_zone_end(input, end)?,
    };
    time_value_boundary(input, accepted).then_some(accepted)
}

fn date_value_end(input: &[u8], start: usize) -> Option<usize> {
    let (end, has_date) = match date_like_end(input, start) {
        Some(end) => (end, input[start..end].contains(&b'-')),
        None => (numeric_date_end(input, start)?, true),
    };
    if !has_date {
        if time_like(&input[start..end]) {
            return Some(time_suffix_end(input, end).unwrap_or(end));
        }
        return Some(end);
    }
    let mut spaced = end;
    while input.get(spaced) == Some(&b' ') {
        spaced += 1;
    }
    if spaced == end {
        return Some(end);
    }
    let Some(time_end) = date_like_end(input, spaced) else {
        return Some(end);
    };
    if time_like(&input[spaced..time_end]) {
        Some(time_suffix_end(input, time_end).unwrap_or(time_end))
    } else {
        Some(end)
    }
}

fn date_time_value_end(input: &[u8], start: usize) -> Option<usize> {
    let (end, has_date) = match date_like_end(input, start) {
        Some(end) => (end, input[start..end].contains(&b'-')),
        None => (numeric_date_end(input, start)?, true),
    };
    if !has_date {
        if time_like(&input[start..end]) {
            return time_suffix_end(input, end);
        }
        return None;
    }
    let mut spaced = end;
    while input.get(spaced) == Some(&b' ') {
        spaced += 1;
    }
    if spaced == end {
        return None;
    }
    let time_end = date_like_end(input, spaced)?;
    if !time_like(&input[spaced..time_end]) {
        return None;
    }
    Some(time_suffix_end(input, time_end).unwrap_or(time_end))
}

const MONTH_NAMES: &[&[u8]] = &[
    b"january",
    b"jan",
    b"february",
    b"feb",
    b"march",
    b"mar",
    b"april",
    b"apr",
    b"may",
    b"june",
    b"jun",
    b"july",
    b"jul",
    b"august",
    b"aug",
    b"september",
    b"sept",
    b"sep",
    b"october",
    b"oct",
    b"november",
    b"nov",
    b"december",
    b"dec",
];

fn month_name_end(input: &[u8], start: usize) -> Option<usize> {
    let rest = input.get(start..)?;
    for name in MONTH_NAMES {
        let end = start + name.len();
        if rest.len() >= name.len()
            && rest[..name.len()].eq_ignore_ascii_case(name)
            && !input.get(end).is_some_and(u8::is_ascii_alphanumeric)
        {
            return Some(end);
        }
    }
    None
}

fn day_number_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    let mut day = 0u32;
    while let Some(&b) = input.get(end) {
        if !b.is_ascii_digit() || end - start >= 2 {
            break;
        }
        day = day * 10 + u32::from(b - b'0');
        end += 1;
    }
    if end == start || input.get(end).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    (1..=31).contains(&day).then_some(end)
}

fn date_space_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    while input.get(end) == Some(&b' ') {
        end += 1;
    }
    (end > start).then_some(end)
}

fn four_digit_year_end(input: &[u8], start: usize) -> Option<usize> {
    let end = start + 4;
    if input.len() < end || !input[start..end].iter().all(u8::is_ascii_digit) {
        return None;
    }
    if input.get(end).is_some_and(u8::is_ascii_digit) {
        return None;
    }
    Some(end)
}

fn named_month_date_body(input: &[u8], start: usize) -> Option<usize> {
    if let Some(month_end) = month_name_end(input, start) {
        let day_start = date_space_end(input, month_end)?;
        let day_end = day_number_end(input, day_start)?;
        let mut year_start = day_end;
        if input.get(year_start) == Some(&b',') {
            year_start += 1;
            while input.get(year_start) == Some(&b' ') {
                year_start += 1;
            }
        } else {
            year_start = date_space_end(input, year_start)?;
        }
        return four_digit_year_end(input, year_start);
    }
    let day_end = day_number_end(input, start)?;
    let month_start = date_space_end(input, day_end)?;
    let month_end = month_name_end(input, month_start)?;
    let year_start = date_space_end(input, month_end)?;
    four_digit_year_end(input, year_start)
}

fn named_month_date_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = named_month_date_body(input, start)?;
    if let Some(time_start) = date_space_end(input, end) {
        if let Some(time_end) = date_like_end(input, time_start) {
            if time_like(&input[time_start..time_end]) {
                end = time_suffix_end(input, time_end).unwrap_or(time_end);
            }
        }
    }
    time_value_boundary(input, end).then_some(end)
}

fn ipv4_like_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    for part in 0..4 {
        if part > 0 {
            if input.get(end) != Some(&b'.') {
                return None;
            }
            end += 1;
        }
        let begin = end;
        while input.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        let len = end - begin;
        if len == 0 || len > 3 {
            return None;
        }
        let val = input[begin..end]
            .iter()
            .fold(0u16, |acc, &d| acc * 10 + u16::from(d - b'0'));
        if val > 255 {
            return None;
        }
    }
    if input
        .get(end)
        .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b':'))
    {
        return None;
    }
    Some(end)
}

fn colon_address_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    let mut hex = 0usize;
    let mut colons = 0usize;
    while let Some(&b) = input.get(end) {
        if b.is_ascii_hexdigit() {
            hex += 1;
            end += 1;
        } else if b == b':' {
            colons += 1;
            end += 1;
        } else if b == b'.' {
            end += 1;
        } else {
            break;
        }
    }
    let compressed = input[start..end].windows(2).any(|w| w == b"::");
    (hex > 0 && (compressed || colons >= 5)).then_some(end)
}

fn url_value_start(line: &[u8], i: usize) -> bool {
    let mut j = i;
    while j > 0 && matches!(line[j - 1], b' ' | b'\t') {
        j -= 1;
    }
    j == 0 || matches!(line[j - 1], b':' | b',' | b'[' | b'{')
}

fn url_like_end(input: &[u8], start: usize) -> Option<usize> {
    if !boundary_before(input, start) || !input.get(start).is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    let mut j = start + 1;
    while input
        .get(j)
        .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        j += 1;
    }
    if !input.get(j..).is_some_and(|rest| rest.starts_with(b"://")) {
        return None;
    }
    j += 3;
    let body = j;
    while let Some(&c) = input.get(j) {
        if c.is_ascii_graphic()
            && !matches!(c, b'"' | b'\\' | b',' | b';' | b'}' | b']' | b'{' | b'[')
        {
            j += 1;
        } else {
            break;
        }
    }
    (j > body).then_some(j)
}

fn value_boundary_after(input: &[u8], end: usize) -> bool {
    matches!(
        input.get(end),
        None | Some(b' ' | b'\t' | b',' | b';' | b'}' | b']' | b')' | b'\r' | b'\n')
    )
}

fn terminal_punctuation_len(input: &[u8], end: usize) -> usize {
    usize::from(matches!(input.get(end), Some(b'!' | b'?')) && value_boundary_after(input, end + 1))
}

fn host_end(input: &[u8], start: usize) -> Option<usize> {
    if !input.get(start).is_some_and(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let mut i = start;
    while input
        .get(i)
        .is_some_and(|&b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        i += 1;
    }
    if matches!(input.get(i - 1), Some(b'.' | b'-' | b'_')) {
        return None;
    }
    Some(i)
}

fn port_end(input: &[u8], colon: usize) -> Option<usize> {
    if input.get(colon) != Some(&b':') {
        return None;
    }
    let mut i = colon + 1;
    let port_start = i;
    while input.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let port_len = i - port_start;
    if port_len == 0 || port_len > 5 {
        return None;
    }
    let port = input[port_start..i]
        .iter()
        .fold(0u32, |acc, &d| acc * 10 + u32::from(d - b'0'));
    if port == 0 || port > 65535 {
        return None;
    }
    Some(i)
}

fn host_port_end(input: &[u8], start: usize) -> Option<usize> {
    let host_end = host_end(input, start)?;
    let end = port_end(input, host_end)?;
    value_boundary_after(input, end).then_some(end)
}

fn number_prefix_end(input: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    if matches!(input.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let int_start = i;
    while input.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let has_int = i > int_start;
    let mut has_frac = false;
    if input.get(i) == Some(&b'.') {
        i += 1;
        let frac_start = i;
        while input.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        has_frac = i > frac_start;
        if !has_frac {
            return None;
        }
    }
    (has_int || has_frac).then_some(i)
}

fn percent_value_end(input: &[u8], start: usize) -> Option<usize> {
    let skip_spaces = |mut i: usize| {
        while input.get(i).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            i += 1;
        }
        i
    };
    let number_end = number_prefix_end(input, start)?;
    let pct = skip_spaces(number_end);
    if input.get(pct) != Some(&b'%') {
        return None;
    }
    let mut end = pct + 1;
    let mut i = end;
    loop {
        let word = skip_spaces(i);
        if word == i {
            break;
        }
        let mut word_end = word;
        while input.get(word_end).is_some_and(|b| b.is_ascii_alphabetic()) {
            word_end += 1;
        }
        if word_end == word {
            break;
        }
        let after = skip_spaces(word_end);
        if matches!(input.get(after), Some(b':' | b'=')) {
            break;
        }
        end = word_end;
        i = word_end;
    }
    value_boundary_after(input, end).then_some(end)
}

fn degree_unit_end(input: &[u8], start: usize) -> Option<usize> {
    match utf8_char(input, start)? {
        ch @ ('℃' | '℉') => {
            let end = start + ch.len_utf8();
            value_boundary_after(input, end).then_some(end)
        }
        '°' => {
            let mut end = start + '°'.len_utf8();
            if matches!(input.get(end), Some(b'C' | b'F')) {
                end += 1;
            }
            value_boundary_after(input, end).then_some(end)
        }
        _ => None,
    }
}

fn measurement_unit_end(input: &[u8], start: usize) -> Option<usize> {
    if let Some(end) = degree_unit_end(input, start) {
        return Some(end);
    }
    const UNITS: &[&[u8]] = &[
        b"mm", b"cm", b"km", b"ft", b"yd", b"mi", b"in", b"mg", b"kg", b"g", b"lb", b"lbs", b"oz",
        b"mph", b"kph", b"mW", b"kW", b"MW", b"GW", b"W", b"Wh", b"kWh", b"MWh", b"mV", b"kV",
        b"V", b"mA", b"kA", b"Ah", b"mAh", b"A", b"Hz", b"kHz", b"MHz", b"GHz", b"THz", b"Pa",
        b"kPa", b"MPa", b"bar", b"psi", b"atm", b"deg", b"rad", b"rpm", b"dB", b"px", b"pt", b"em",
        b"rem", b"fps", b"dpi", b"ppi", b"bps", b"kbps", b"Mbps", b"Gbps", b"Bps", b"KBps",
        b"MBps", b"km/h", b"km/hr", b"km/s", b"m/s", b"cm/s", b"mm/s", b"mi/h", b"mi/s", b"ft/s",
        b"ft/min", b"in/s", b"kB/s", b"KB/s", b"MB/s", b"GB/s", b"TB/s", b"KiB/s", b"MiB/s",
        b"GiB/s", b"kcal/h", b"J", b"kJ", b"cal", b"kcal", b"min", b"sec", b"hr", b"mol", b"cd",
    ];
    let rest = input.get(start..)?;
    UNITS
        .iter()
        .filter(|unit| rest.starts_with(unit))
        .map(|unit| start + unit.len())
        .filter(|&end| value_boundary_after(input, end))
        .max()
}

fn dimension_value_end(input: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    while input.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let width = i - start;
    if !(1..=5).contains(&width) || input.get(start) == Some(&b'0') {
        return None;
    }
    if input.get(i).is_some_and(|b| matches!(b, b'x' | b'X')) {
        i += 1;
    } else if input
        .get(i..)
        .is_some_and(|rest| rest.starts_with("×".as_bytes()))
    {
        i += "×".len();
    } else {
        return None;
    }
    let height_start = i;
    while input.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let height = i - height_start;
    ((1..=5).contains(&height) && value_boundary_after(input, i)).then_some(i)
}

fn currency_symbol_len(input: &[u8], i: usize) -> Option<usize> {
    let c = utf8_char(input, i)?;
    matches!(
        c,
        '$' | '€' | '£' | '¥' | '￥' | '＄' | '￡' | '₹' | '₩' | '₽' | '₺' | '₿' | '¢'
    )
    .then_some(c.len_utf8())
}

fn currency_code_len(input: &[u8], i: usize) -> Option<usize> {
    const CODES: &[&[u8]] = &[
        b"USD", b"EUR", b"GBP", b"JPY", b"CNY", b"AUD", b"CAD", b"CHF", b"HKD", b"SGD", b"NZD",
        b"SEK", b"NOK", b"DKK", b"PLN", b"CZK", b"HUF", b"RUB", b"INR", b"BRL", b"MXN", b"KRW",
        b"TRY", b"ZAR", b"AED", b"SAR", b"THB", b"MYR", b"IDR", b"PHP", b"VND", b"TWD", b"ILS",
        b"CLP", b"COP", b"ARS", b"BTC", b"ETH",
    ];
    CODES
        .iter()
        .any(|code| {
            input
                .get(i..i + 3)
                .is_some_and(|s| s.eq_ignore_ascii_case(code))
        })
        .then_some(3)
}

fn currency_amount_end(input: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    if matches!(input.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let int_start = i;
    while input.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let has_digits = i > int_start;
    let mut first_group = true;
    while input.get(i) == Some(&b',') && has_digits {
        if first_group && !(1..=3).contains(&(i - int_start)) {
            break;
        }
        let group_start = i + 1;
        let group_end = group_start + 3;
        let Some(group) = input.get(group_start..group_end) else {
            break;
        };
        if !group.iter().all(u8::is_ascii_digit)
            || input.get(group_end).is_some_and(u8::is_ascii_digit)
        {
            break;
        }
        i = group_end;
        first_group = false;
    }
    let mut has_frac = false;
    if input.get(i) == Some(&b'.') {
        let frac_start = i + 1;
        let mut j = frac_start;
        while input.get(j).is_some_and(u8::is_ascii_digit) {
            j += 1;
        }
        if j == frac_start {
            return None;
        }
        has_frac = true;
        i = j;
    }
    (has_digits || has_frac).then_some(i)
}

fn currency_value_end(input: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    if matches!(input.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let prefix_end = currency_symbol_len(input, i)
        .map(|len| i + len)
        .or_else(|| currency_code_len(input, i).map(|len| i + len));
    if let Some(prefix_end) = prefix_end {
        let mut amount_start = prefix_end;
        while input
            .get(amount_start)
            .is_some_and(|b| matches!(b, b' ' | b'\t'))
        {
            amount_start += 1;
        }
        let end = currency_amount_end(input, amount_start)?;
        return value_boundary_after(input, end).then_some(end);
    }
    let amount_end = currency_amount_end(input, start)?;
    let mut suffix_start = amount_end;
    while input
        .get(suffix_start)
        .is_some_and(|b| matches!(b, b' ' | b'\t'))
    {
        suffix_start += 1;
    }
    let suffix_len = currency_symbol_len(input, suffix_start)
        .or_else(|| currency_code_len(input, suffix_start))?;
    let end = suffix_start + suffix_len;
    value_boundary_after(input, end).then_some(end)
}

fn phone_digits(input: &[u8], start: usize, min: usize, max: usize) -> Option<(usize, usize)> {
    let mut i = start;
    while input.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let len = i - start;
    (min..=max).contains(&len).then_some((i, len))
}

fn phone_local_end(input: &[u8], start: usize) -> Option<usize> {
    if input.get(start) == Some(&b'(') {
        let (area_end, _) = phone_digits(input, start + 1, 3, 3)?;
        if input.get(area_end) != Some(&b')') {
            return None;
        }
        let mut i = area_end + 1;
        if input
            .get(i)
            .is_some_and(|&b| matches!(b, b' ' | b'\t' | b'-' | b'.'))
        {
            i += 1;
        }
        let (mid_end, _) = phone_digits(input, i, 3, 3)?;
        let sep = *input.get(mid_end)?;
        if !matches!(sep, b' ' | b'\t' | b'-' | b'.') {
            return None;
        }
        let (last_end, _) = phone_digits(input, mid_end + 1, 4, 4)?;
        return value_boundary_after(input, last_end).then_some(last_end);
    }
    let (area_end, _) = phone_digits(input, start, 3, 3)?;
    let sep = *input.get(area_end)?;
    if !matches!(sep, b'-' | b'.') {
        return None;
    }
    let (mid_end, _) = phone_digits(input, area_end + 1, 3, 3)?;
    if input.get(mid_end) != Some(&sep) {
        return None;
    }
    let (last_end, _) = phone_digits(input, mid_end + 1, 4, 4)?;
    value_boundary_after(input, last_end).then_some(last_end)
}

fn phone_value_end(input: &[u8], start: usize) -> Option<usize> {
    if input.get(start) != Some(&b'+') {
        return phone_local_end(input, start);
    }
    let country_start = start + 1;
    if !input
        .get(country_start)
        .is_some_and(|b| b.is_ascii_digit() && *b != b'0')
    {
        return None;
    }
    let (country_end, _) = phone_digits(input, country_start, 1, 3)?;
    let sep = *input.get(country_end)?;
    if !matches!(sep, b' ' | b'\t' | b'-' | b'.' | b'(') {
        return None;
    }
    if sep == b'(' {
        return phone_local_end(input, country_end);
    }
    let mut i = country_end + 1;
    if input.get(i) == Some(&b'(') {
        return phone_local_end(input, i);
    }
    let mut groups = 0usize;
    let mut digits = 0usize;
    loop {
        let (end, len) = phone_digits(input, i, 1, 4)?;
        groups += 1;
        digits += len;
        i = end;
        let next = match input.get(i) {
            Some(&b) => b,
            None => break,
        };
        if matches!(next, b' ' | b'\t') {
            if input.get(i + 1).is_some_and(u8::is_ascii_digit) {
                i += 1;
                continue;
            }
            break;
        }
        if matches!(next, b'-' | b'.') {
            if !input.get(i + 1).is_some_and(u8::is_ascii_digit) {
                return None;
            }
            i += 1;
            continue;
        }
        break;
    }
    if groups < 2 || !(7..=12).contains(&digits) {
        return None;
    }
    value_boundary_after(input, i).then_some(i)
}

fn user_agent_end(input: &[u8], start: usize) -> Option<usize> {
    const PREFIX: &[u8] = b"Mozilla/5.0";
    if !input.get(start..)?.starts_with(PREFIX) {
        return None;
    }
    let mut i = start + PREFIX.len();
    if !matches!(
        input.get(i),
        Some(b' ' | b'\t' | b'(' | b',' | b'}' | b']' | b')' | b'\r' | b'\n')
    ) {
        return None;
    }
    let mut depth = 0usize;
    let mut end = i;
    while let Some(&b) = input.get(i) {
        match b {
            b' ' | b'\t' => i += 1,
            b'(' => {
                depth += 1;
                i += 1;
                end = i;
            }
            b')' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                i += 1;
                end = i;
            }
            b',' | b'}' | b']' | b'"' | b'\r' | b'\n' if depth == 0 => break,
            b';' if depth == 0 => break,
            0x21..=0x7e => {
                i += 1;
                end = i;
            }
            _ => return None,
        }
    }
    (depth == 0 && end > start + PREFIX.len() && value_boundary_after(input, end)).then_some(end)
}

fn unit_suffix_end(input: &[u8], start: usize) -> Option<usize> {
    let rest = input.get(start..)?;
    if rest.starts_with(b"ns") || rest.starts_with(b"us") || rest.starts_with(b"ms") {
        return Some(start + 2);
    }
    if rest.starts_with(b"s") || rest.starts_with(b"h") {
        return Some(start + 1);
    }
    let micro = utf8_char(input, start).filter(|c| matches!(c, '\u{00b5}' | '\u{03bc}'));
    if let Some(c) = micro {
        let after = start + c.len_utf8();
        if input.get(after) == Some(&b's') {
            return Some(after + 1);
        }
    }
    if let Some(end) = measurement_unit_end(input, start) {
        return Some(end);
    }
    let mut len = 0;
    while len < 3 && input.get(start + len).is_some_and(u8::is_ascii_alphabetic) {
        len += 1;
    }
    if len == 0 {
        return None;
    }
    let unit = &input[start..start + len];
    let is_size = unit == b"B"
        || unit.eq_ignore_ascii_case(b"kb")
        || unit.eq_ignore_ascii_case(b"mb")
        || unit.eq_ignore_ascii_case(b"gb")
        || unit.eq_ignore_ascii_case(b"tb")
        || unit.eq_ignore_ascii_case(b"kib")
        || unit.eq_ignore_ascii_case(b"mib")
        || unit.eq_ignore_ascii_case(b"gib")
        || unit.eq_ignore_ascii_case(b"tib");
    is_size.then_some(start + len)
}

fn unit_value_end(input: &[u8], start: usize) -> Option<usize> {
    let num_end = number_prefix_end(input, start)?;
    let unit_end = unit_suffix_end(input, num_end)?;
    value_boundary_after(input, unit_end).then_some(unit_end)
}

fn spaced_unit_value_end(input: &[u8], start: usize) -> Option<usize> {
    let number_end = number_prefix_end(input, start)?;
    let mut unit_start = number_end;
    while input
        .get(unit_start)
        .is_some_and(|b| matches!(b, b' ' | b'\t'))
    {
        unit_start += 1;
    }
    if unit_start == number_end {
        return None;
    }
    let unit_end = unit_suffix_end(input, unit_start)?;
    if !value_boundary_after(input, unit_end) {
        return None;
    }
    let mut after = unit_end;
    while input.get(after).is_some_and(|b| matches!(b, b' ' | b'\t')) {
        after += 1;
    }
    if matches!(input.get(after), Some(b':' | b'=')) {
        return None;
    }
    Some(unit_end)
}

fn numeric_phrase_word(token: &[u8]) -> bool {
    const WORDS: &[&[u8]] = &[
        b"of",
        b"out",
        b"in",
        b"to",
        b"per",
        b"at",
        b"by",
        b"on",
        b"for",
        b"from",
        b"with",
        b"without",
        b"plus",
        b"minus",
        b"times",
        b"over",
        b"under",
        b"above",
        b"below",
        b"more",
        b"less",
        b"fewer",
        b"left",
        b"remaining",
        b"remains",
        b"remain",
        b"ago",
        b"later",
        b"before",
        b"after",
        b"faster",
        b"slower",
        b"earlier",
        b"longer",
        b"shorter",
        b"and",
        b"or",
        b"each",
        b"every",
        b"items",
        b"item",
        b"slices",
        b"slice",
        b"retries",
        b"retry",
        b"attempts",
        b"attempt",
        b"steps",
        b"step",
        b"users",
        b"user",
        b"days",
        b"day",
        b"hours",
        b"hour",
        b"minutes",
        b"minute",
        b"seconds",
        b"second",
        b"weeks",
        b"week",
        b"months",
        b"month",
        b"years",
        b"year",
        b"new",
        b"old",
        b"big",
        b"small",
        b"large",
        b"short",
        b"long",
        b"high",
        b"low",
        b"good",
        b"bad",
        b"free",
        b"total",
        b"done",
        b"ready",
        b"open",
        b"closed",
        b"active",
        b"failed",
        b"passed",
        b"running",
        b"pending",
        b"online",
        b"offline",
    ];
    WORDS.iter().any(|word| token.eq_ignore_ascii_case(word))
}

fn numeric_phrase_value_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = number_prefix_end(input, start)?;
    let mut words = 0usize;
    loop {
        let mut k = end;
        while input.get(k).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
            k += 1;
        }
        if k == end {
            break;
        }
        let Some(&b) = input.get(k) else {
            break;
        };
        if matches!(
            b,
            b',' | b';'
                | b'}'
                | b']'
                | b')'
                | b'\r'
                | b'\n'
                | b':'
                | b'='
                | b'/'
                | b'"'
                | b'\''
                | b'\\'
        ) {
            break;
        }
        let token_end = bare_word_end(input, k);
        if token_end == k {
            break;
        }
        let token = &input[k..token_end];
        if matches!(token, b"true" | b"false" | b"null") {
            break;
        }
        let all_number = token.iter().any(u8::is_ascii_digit)
            && token
                .iter()
                .all(|&c| c.is_ascii_digit() || matches!(c, b'.' | b'+' | b'-'));
        let ascii_alpha = token.iter().all(|&c| c.is_ascii_alphabetic());
        let known_word = ascii_alpha && numeric_phrase_word(token);
        let wide_word = token.iter().all(|&c| c >= 0x80);
        let extra_word = ascii_alpha && words > 0 && token.len() > 1;
        let has_letter = known_word || wide_word || extra_word;
        if !all_number && !has_letter {
            break;
        }
        let mut after = token_end;
        while input.get(after).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
            after += 1;
        }
        if matches!(input.get(after), Some(b':' | b'=')) {
            break;
        }
        if known_word || wide_word {
            words += 1;
        }
        end = token_end;
    }
    (words > 0 && value_boundary_after(input, end)).then_some(end)
}

fn duration_phrase_end(input: &[u8], start: usize) -> Option<usize> {
    const WORDS: &[&[u8]] = &[
        b"ns",
        b"nsec",
        b"nsecs",
        b"nanosecond",
        b"nanoseconds",
        b"us",
        b"usec",
        b"usecs",
        b"microsecond",
        b"microseconds",
        b"ms",
        b"msec",
        b"msecs",
        b"millisecond",
        b"milliseconds",
        b"millis",
        b"s",
        b"sec",
        b"secs",
        b"second",
        b"seconds",
        b"min",
        b"mins",
        b"minute",
        b"minutes",
        b"h",
        b"hr",
        b"hrs",
        b"hour",
        b"hours",
        b"d",
        b"day",
        b"days",
        b"w",
        b"wk",
        b"wks",
        b"week",
        b"weeks",
        b"mo",
        b"mos",
        b"month",
        b"months",
        b"y",
        b"yr",
        b"yrs",
        b"year",
        b"years",
    ];
    let skip_spaces = |mut i: usize| {
        while input.get(i).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            i += 1;
        }
        i
    };
    let number_end = number_prefix_end(input, start)?;
    let word_start = skip_spaces(number_end);
    if word_start == number_end {
        return None;
    }
    let mut word_end = word_start;
    while input.get(word_end).is_some_and(u8::is_ascii_alphabetic) {
        word_end += 1;
    }
    if word_end == word_start
        || !WORDS
            .iter()
            .any(|w| input[word_start..word_end].eq_ignore_ascii_case(w))
    {
        return None;
    }
    let after = skip_spaces(word_end);
    if matches!(input.get(after), Some(b':' | b'=')) {
        return None;
    }
    let mut ago_end = after;
    while input.get(ago_end).is_some_and(u8::is_ascii_alphabetic) {
        ago_end += 1;
    }
    let mut end = word_end;
    if ago_end > after && input[after..ago_end].eq_ignore_ascii_case(b"ago") {
        let after_ago = skip_spaces(ago_end);
        if matches!(input.get(after_ago), Some(b':' | b'=')) {
            return None;
        }
        end = ago_end;
    }
    value_boundary_after(input, end).then_some(end)
}

fn http_status_end(input: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    let mut code = 0u16;
    for _ in 0..3 {
        let &b = input.get(i)?;
        if !b.is_ascii_digit() {
            return None;
        }
        code = code * 10 + u16::from(b - b'0');
        i += 1;
    }
    if !(100..=599).contains(&code) {
        return None;
    }
    let space_start = i;
    while input.get(i).is_some_and(|b| matches!(b, b' ' | b'\t')) {
        i += 1;
    }
    if i == space_start || !input.get(i).is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    let mut end = bare_word_end(input, i);
    loop {
        let mut k = end;
        while input.get(k).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            k += 1;
        }
        if k == end || !input.get(k).is_some_and(u8::is_ascii_alphabetic) {
            break;
        }
        let token_end = bare_word_end(input, k);
        if token_end == k {
            break;
        }
        end = token_end;
    }
    value_boundary_after(input, end).then_some(end)
}

fn path_char_len(input: &[u8], i: usize) -> Option<usize> {
    let &b = input.get(i)?;
    if b < 0x80 {
        (b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'_'
                    | b'.'
                    | b'~'
                    | b'/'
                    | b'\\'
                    | b'@'
                    | b'+'
                    | b'%'
                    | b'='
                    | b'#'
                    | b'&'
                    | b'!'
                    | b'$'
                    | b':'
            ))
        .then_some(1)
    } else {
        let c = utf8_char(input, i)?;
        (!c.is_whitespace() && !c.is_control()).then_some(c.len_utf8())
    }
}

fn double_slash_path_start(input: &[u8], i: usize) -> bool {
    if i == 0 || !input[i..].starts_with(b"//") {
        return false;
    }
    let mut prev = i;
    while prev > 0 && matches!(input[prev - 1], b' ' | b'\t') {
        prev -= 1;
    }
    if prev > 0 && matches!(input[prev - 1], b'}' | b']') {
        return false;
    }
    let body = i + 2;
    let mut end = body;
    let mut inner_slash = false;
    while let Some(len) = path_char_len(input, end) {
        if input[end] == b'/' {
            inner_slash = true;
        }
        end += len;
    }
    end > body && inner_slash
}

fn path_value_end(input: &[u8], start: usize) -> Option<usize> {
    let rest = input.get(start..)?;
    let prefix = if rest.starts_with(b"../") || rest.starts_with(b"..\\") {
        3
    } else if rest.starts_with(b"./")
        || rest.starts_with(b".\\")
        || rest.starts_with(b"~/")
        || rest.starts_with(b"~\\")
        || (rest.starts_with(b"//") && double_slash_path_start(input, start))
    {
        2
    } else if rest.starts_with(b"/") && !rest.starts_with(b"//") {
        1
    } else if rest.len() >= 3
        && rest[0].is_ascii_alphabetic()
        && rest[1] == b':'
        && matches!(rest[2], b'\\' | b'/')
    {
        3
    } else {
        return None;
    };
    let body = start + prefix;
    let mut end = body;
    while let Some(len) = path_char_len(input, end) {
        end += len;
    }
    (end > body).then_some(end)
}

fn endpoint_char_len(input: &[u8], i: usize) -> Option<usize> {
    if input.get(i) == Some(&b'?') {
        return Some(1);
    }
    path_char_len(input, i)
}

fn endpoint_value_end(input: &[u8], start: usize) -> Option<usize> {
    let host_end = host_end(input, start)?;
    let has_port = input.get(host_end) == Some(&b':');
    let after = if has_port {
        port_end(input, host_end)?
    } else {
        host_end
    };
    if !has_port && !input[start..host_end].contains(&b'.') {
        return None;
    }
    if input.get(after) != Some(&b'/') {
        return None;
    }
    let body = after + 1;
    let mut end = body;
    while let Some(len) = endpoint_char_len(input, end) {
        end += len;
    }
    (end > body).then_some(end)
}

fn equals_value_end(input: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    let mut seen_equals = false;
    while let Some(len) = path_char_len(input, end) {
        if !seen_equals && input[end] == b'=' {
            if end == start {
                return None;
            }
            seen_equals = true;
        }
        end += len;
    }
    (seen_equals && value_boundary_after(input, end)).then_some(end)
}

fn hash_marker_len(input: &[u8], i: usize) -> Option<usize> {
    if input.get(i) == Some(&b'#') {
        Some(1)
    } else if input
        .get(i..)
        .is_some_and(|rest| rest.starts_with("＃".as_bytes()))
    {
        Some("＃".len())
    } else {
        None
    }
}

fn hash_value_token_start(input: &[u8], i: usize) -> Option<usize> {
    let body = i + hash_marker_len(input, i)?;
    let first = input.get(body).copied()?;
    (first.is_ascii_alphanumeric() || is_ident_start(first) || is_unicode_word_start(input, body))
        .then_some(body)
}

fn hash_value_start(line: &[u8], i: usize, stack: &[u8]) -> bool {
    if hash_value_token_start(line, i).is_none() {
        return false;
    }
    let mut j = i;
    while j > 0 && matches!(line[j - 1], b' ' | b'\t') {
        j -= 1;
    }
    if j == 0 {
        return false;
    }
    match line[j - 1] {
        b':' => true,
        b'[' | b'(' | b',' => matches!(stack.last(), Some(b'[' | b'(')),
        _ => false,
    }
}

fn hash_value_end(input: &[u8], start: usize) -> Option<usize> {
    let body = hash_value_token_start(input, start)?;
    let mut end = body;
    while let Some(len) = path_char_len(input, end) {
        end += len;
    }
    (end > body && value_boundary_after(input, end)).then_some(end)
}

fn attached_marker_value_end(input: &[u8], start: usize) -> Option<usize> {
    let first = input.get(start).copied()?;
    if !(is_ident_start(first) || first == b'@' || is_unicode_word_start(input, start)) {
        return None;
    }
    let mut end = start;
    while let Some(len) = path_char_len(input, end) {
        end += len;
    }
    let token = &input[start..end];
    let marked = token.contains(&b'#')
        || (token.windows(2).any(|w| w == b"//") && !token.ends_with(b"//"))
        || token.windows(3).any(|w| w == "＃".as_bytes());
    (marked && value_boundary_after(input, end)).then_some(end)
}

fn slash_value_end(input: &[u8], start: usize) -> Option<usize> {
    let first = input.get(start).copied()?;
    if !(first.is_ascii_alphanumeric()
        || matches!(first, b'+' | b'-' | b'.' | b'_' | b'@')
        || is_unicode_word_start(input, start))
    {
        return None;
    }
    let mut end = start;
    let mut has_slash = false;
    while let Some(len) = endpoint_char_len(input, end) {
        if input[end] == b'/' {
            has_slash = true;
        }
        end += len;
    }
    let token = &input[start..end];
    (has_slash
        && !token.ends_with(b"/")
        && !token.contains(&b':')
        && value_boundary_after(input, end))
    .then_some(end)
}

fn colon_message_end(input: &[u8], start: usize) -> Option<usize> {
    let first = input.get(start).copied()?;
    if !(is_ident_start(first) || first == b'@' || is_unicode_word_start(input, start)) {
        return None;
    }
    let word_end = bare_word_end(input, start);
    if input.get(word_end) != Some(&b':') {
        return None;
    }
    let word = &input[start..word_end];
    if word == b"true" || word == b"false" || word == b"null" {
        return None;
    }
    let colon = word_end + 1;
    if !matches!(input.get(colon), Some(b' ' | b'\t')) {
        return None;
    }
    let mut end = colon;
    let mut k = colon;
    loop {
        let before = k;
        while input.get(k).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            k += 1;
        }
        if k == before || path_char_len(input, k).is_none() {
            break;
        }
        let mut token_end = k;
        while let Some(len) = path_char_len(input, token_end) {
            token_end += len;
        }
        let punctuation = terminal_punctuation_len(input, token_end);
        if punctuation > 0 {
            end = token_end + punctuation;
            break;
        }
        end = token_end;
        if !matches!(input.get(token_end), Some(b' ' | b'\t')) {
            break;
        }
        k = token_end;
    }
    (end > colon && value_boundary_after(input, end)).then_some(end)
}

fn bracketed_ipv6_end(input: &[u8], start: usize) -> Option<usize> {
    if input.get(start) != Some(&b'[') {
        return None;
    }
    let inner_end = colon_address_end(input, start + 1)?;
    if input.get(inner_end) != Some(&b']') {
        return None;
    }
    let mut end = inner_end + 1;
    if input.get(end) == Some(&b':') {
        end = port_end(input, end)?;
    }
    if input.get(end) == Some(&b'/') {
        let body = end + 1;
        let mut path_end = body;
        while let Some(len) = endpoint_char_len(input, path_end) {
            path_end += len;
        }
        if path_end == body {
            return None;
        }
        end = path_end;
    }
    value_boundary_after(input, end).then_some(end)
}

fn unicode_space_len(input: &[u8], i: usize) -> Option<usize> {
    let c = utf8_char(input, i)?;
    match c {
        '\u{00a0}' | '\u{1680}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => Some(c.len_utf8()),
        '\u{2000}'..='\u{200a}' => Some(c.len_utf8()),
        _ => None,
    }
}

fn full_width_numeric(input: &[u8], i: usize) -> Option<(u8, usize)> {
    let c = utf8_char(input, i)?;
    let ascii = match c {
        '\u{ff10}'..='\u{ff19}' => b'0' + (c as u32 - '\u{ff10}' as u32) as u8,
        '\u{ff0b}' => b'+',
        '\u{ff0d}' => b'-',
        '\u{ff0e}' => b'.',
        _ => return None,
    };
    Some((ascii, c.len_utf8()))
}

fn sql_comment_start(line: &[u8], i: usize) -> bool {
    line[i..].starts_with(b"--")
        && (i == 0
            || matches!(
                line[i - 1],
                b' ' | b'\t' | b'\r' | b'\n' | b'{' | b'}' | b'[' | b']' | b',' | b';'
            ))
        && !shell_dash_option(line, i)
}

fn comment_attached_to_value(input: &[u8], i: usize) -> bool {
    if i == 0 {
        return false;
    }
    let mut start = i - 1;
    while start > 0 && (input[start] & 0xc0) == 0x80 {
        start -= 1;
    }
    path_char_len(input, start).is_some_and(|len| start + len == i)
}

fn line_comment_start(line: &[u8], i: usize) -> bool {
    let Some(&b) = line.get(i) else {
        return false;
    };
    let attached = comment_attached_to_value(line, i);
    (!attached && line[i..].starts_with(b"//"))
        || (!attached && b == b'#')
        || (!attached && line[i..].starts_with("＃".as_bytes()))
        || sql_comment_start(line, i)
}

fn skip_ws_and_comments(line: &[u8], mut j: usize) -> usize {
    loop {
        while j < line.len() {
            if matches!(line[j], b' ' | b'\t' | b'\r' | b'\n') {
                j += 1;
            } else if let Some(len) = unicode_space_len(line, j) {
                j += len;
            } else {
                break;
            }
        }
        if line_comment_start(line, j) {
            return line.len();
        }
        if line[j..].starts_with(b"/*") {
            if let Some(rel) = line[j + 2..].windows(2).position(|w| w == b"*/") {
                j += 2 + rel + 2;
                continue;
            }
        }
        return j;
    }
}

fn ends_with_comma(out: &[u8]) -> bool {
    out.iter()
        .rev()
        .find(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .is_some_and(|b| *b == b',')
}

fn drop_output_comma(out: &mut Vec<u8>) -> bool {
    let mut k = out.len();
    while k > 0 && matches!(out[k - 1], b' ' | b'\t' | b'\r' | b'\n') {
        k -= 1;
    }
    if k > 0 && out[k - 1] == b',' {
        out.truncate(k - 1);
        true
    } else {
        false
    }
}

fn at_container_start(out: &[u8], stack: &[u8]) -> bool {
    !stack.is_empty()
        && out
            .iter()
            .rev()
            .find(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
            .is_some_and(|b| matches!(b, b'{' | b'[' | b'('))
}

fn push_comma(
    line: &[u8],
    after: usize,
    out: &mut Vec<u8>,
    counts: &mut FixCounts,
    stack: &[u8],
    expect_key: &mut bool,
) {
    let j = skip_ws_and_comments(line, after);
    if j < line.len()
        && (matches!(line[j], b'}' | b']')
            || line[j..].starts_with("｝".as_bytes())
            || line[j..].starts_with("］".as_bytes()))
    {
        if drop_output_comma(out) {
            counts.duplicate_comma += 1;
        }
        counts.trailing_comma += 1;
    } else if ends_with_comma(out) {
        counts.duplicate_comma += 1;
    } else if at_container_start(out, stack) {
        counts.leading_separator += 1;
    } else {
        out.push(b',');
    }
    *expect_key = stack.last() == Some(&b'{');
}

fn push_semicolon(
    line: &[u8],
    after: usize,
    out: &mut Vec<u8>,
    counts: &mut FixCounts,
    stack: &[u8],
    expect_key: &mut bool,
) {
    let j = skip_ws_and_comments(line, after);
    if j < line.len()
        && (matches!(line[j], b'}' | b']')
            || line[j..].starts_with("｝".as_bytes())
            || line[j..].starts_with("］".as_bytes()))
    {
        counts.trailing_semicolon += 1;
    } else if ends_with_comma(out) {
        counts.duplicate_comma += 1;
    } else if at_container_start(out, stack) {
        counts.leading_separator += 1;
    } else {
        out.push(b',');
        counts.semicolon_separator += 1;
    }
    *expect_key = stack.last() == Some(&b'{');
}

fn string_prefix(line: &[u8], i: usize) -> Option<(usize, bool)> {
    if !boundary_before(line, i) {
        return None;
    }
    let quote = |at: usize| matches!(line.get(at), Some(b'"' | b'\''));
    match line[i] {
        b'r' | b'R' => {
            if quote(i + 1) {
                Some((1, true))
            } else if matches!(line.get(i + 1), Some(b'b' | b'B' | b'f' | b'F')) && quote(i + 2) {
                Some((2, true))
            } else {
                None
            }
        }
        b'b' | b'B' | b'u' | b'U' => {
            if quote(i + 1) {
                Some((1, false))
            } else if matches!(line.get(i + 1), Some(b'r' | b'R')) && quote(i + 2) {
                Some((2, true))
            } else {
                None
            }
        }
        b'f' | b'F' => {
            if quote(i + 1) {
                Some((1, false))
            } else if matches!(line.get(i + 1), Some(b'r' | b'R')) && quote(i + 2) {
                Some((2, true))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn push_raw_escape(out: &mut Vec<u8>, b: u8, counts: &mut FixCounts) {
    out.extend_from_slice(b"\\\\");
    match b {
        b'"' => out.extend_from_slice(b"\\\""),
        b'\\' => out.extend_from_slice(b"\\\\"),
        b if b < 0x20 => {
            push_control(out, b);
            counts.control_char += 1;
        }
        _ => out.push(b),
    }
}

fn apostrophe_is_content(line: &[u8], i: usize) -> bool {
    let Some(&next) = line.get(i + 1) else {
        return false;
    };
    let Some(&prev) = i.checked_sub(1).and_then(|at| line.get(at)) else {
        return false;
    };
    prev.is_ascii_alphabetic() && next.is_ascii_alphabetic()
}

fn quote_ends_string(line: &[u8], i: usize, stack: &[u8], expect_key: bool) -> bool {
    let j = skip_ws_and_comments(line, i + 1);
    if j >= line.len() {
        return true;
    }
    if expect_key && stack.last() == Some(&b'{') {
        return line[j] == b':'
            || line[j] == b'='
            || line[j..].starts_with("：".as_bytes())
            || line[j..].starts_with("＝".as_bytes());
    }
    if stack.is_empty() {
        return false;
    }
    matches!(line[j], b',' | b'}' | b']' | b')')
        || line[j..].starts_with("，".as_bytes())
        || line[j..].starts_with("；".as_bytes())
        || line[j..].starts_with("｝".as_bytes())
        || line[j..].starts_with("］".as_bytes())
        || line[j..].starts_with("）".as_bytes())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Primitive,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PlainRepairs {
    trailing_commas: u64,
    trailing_semicolons: u64,
    missing_commas: u64,
    missing_colons: u64,
    equals_separators: u64,
    unquoted_keys: u64,
    unquoted_values: u64,
    python_literals: u64,
    number_syntax: u64,
}

impl PlainRepairs {
    fn touched(self) -> u64 {
        self.trailing_commas
            + self.trailing_semicolons
            + self.missing_commas
            + self.missing_colons
            + self.equals_separators
            + self.unquoted_keys
            + self.unquoted_values
            + self.python_literals
            + self.number_syntax
    }
}

fn skip_json_ws(input: &[u8], i: &mut usize) {
    while *i < input.len() && matches!(input[*i], b' ' | b'\t' | b'\r' | b'\n') {
        *i += 1;
    }
}

fn starts_json_value(input: &[u8], i: usize) -> bool {
    match input.get(i) {
        Some(&b)
            if matches!(
                b,
                b'"' | b'{' | b'[' | b'(' | b'-' | b'+' | b'.' | b'0'..=b'9' | b'@'
            ) || is_ident_start(b) =>
        {
            true
        }
        Some(&b) if b >= 0x80 => is_unicode_word_start(input, i),
        _ => false,
    }
}

fn parse_json_string(input: &[u8], i: &mut usize, out: &mut Vec<u8>) -> Option<()> {
    if input.get(*i) != Some(&b'"') {
        return None;
    }
    let start = *i;
    *i += 1;
    while *i < input.len() {
        match input[*i] {
            b'\\' => {
                *i += 1;
                if *i >= input.len() {
                    return None;
                }
                *i += 1;
            }
            b'"' => {
                *i += 1;
                out.extend_from_slice(&input[start..*i]);
                return Some(());
            }
            b if b < 0x20 => return None,
            _ => *i += 1,
        }
    }
    None
}

fn digit_value(b: u8, radix: u32) -> Option<u8> {
    let digit = match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => return None,
    };
    if u32::from(digit) < radix {
        Some(digit)
    } else {
        None
    }
}

fn scan_number_digits(input: &[u8], i: &mut usize, radix: u32) -> (Vec<u8>, bool) {
    let mut digits = Vec::new();
    let mut underscored = false;
    let mut last_was_digit = false;
    while let Some(&b) = input.get(*i) {
        if let Some(digit) = digit_value(b, radix) {
            digits.push(digit);
            last_was_digit = true;
            *i += 1;
        } else if b == b'_'
            && last_was_digit
            && input
                .get(*i + 1)
                .is_some_and(|&next| digit_value(next, radix).is_some())
        {
            underscored = true;
            *i += 1;
        } else {
            break;
        }
    }
    (digits, underscored)
}

fn number_type_suffix_len(input: &[u8], i: usize) -> Option<usize> {
    let mut end = i;
    while input.get(end).is_some_and(u8::is_ascii_alphanumeric) {
        end += 1;
    }
    if end == i || (end < input.len() && is_word(input[end])) {
        return None;
    }
    let lowered = input[i..end].to_ascii_lowercase();
    matches!(
        lowered.as_slice(),
        b"f" | b"d"
            | b"m"
            | b"l"
            | b"u"
            | b"n"
            | b"ll"
            | b"ul"
            | b"lu"
            | b"ull"
            | b"llu"
            | b"i8"
            | b"i16"
            | b"i32"
            | b"i64"
            | b"i128"
            | b"isize"
            | b"u8"
            | b"u16"
            | b"u32"
            | b"u64"
            | b"u128"
            | b"usize"
            | b"f32"
            | b"f64"
    )
    .then_some(end - i)
}

fn parse_json_number(
    input: &[u8],
    i: &mut usize,
    out: &mut Vec<u8>,
    repairs: &mut PlainRepairs,
) -> Option<()> {
    let start = *i;
    let mut spaced_sign = false;
    let negative = match input.get(*i)? {
        b'+' | b'-' => {
            let negative = input[*i] == b'-';
            *i += 1;
            let sign_end = *i;
            while input.get(*i).is_some_and(|b| matches!(b, b' ' | b'\t')) {
                *i += 1;
            }
            spaced_sign = *i > sign_end;
            negative
        }
        _ => false,
    };
    let radix = match (input.get(*i).copied(), input.get(*i + 1).copied()) {
        (Some(b'0'), Some(b'x' | b'X')) => Some(16u32),
        (Some(b'0'), Some(b'o' | b'O')) => Some(8u32),
        (Some(b'0'), Some(b'b' | b'B')) => Some(2u32),
        _ => None,
    };
    if let Some(radix) = radix {
        *i += 2;
        let (digits, _) = scan_number_digits(input, i, radix);
        if digits.is_empty() {
            return None;
        }
        if let Some(len) = number_type_suffix_len(input, *i) {
            *i += len;
        }
        let mut value: u128 = 0;
        for digit in digits {
            value = value
                .checked_mul(u128::from(radix))?
                .checked_add(u128::from(digit))?;
        }
        repairs.number_syntax += 1;
        if negative {
            out.push(b'-');
        }
        out.extend_from_slice(value.to_string().as_bytes());
        return Some(());
    }
    let (int_digits, int_underscored) = scan_number_digits(input, i, 10);
    let mut has_dot = false;
    let mut frac_digits = Vec::new();
    let mut frac_underscored = false;
    if input.get(*i) == Some(&b'.') {
        has_dot = true;
        *i += 1;
        (frac_digits, frac_underscored) = scan_number_digits(input, i, 10);
    }
    if int_digits.is_empty() && (!has_dot || frac_digits.is_empty()) {
        return None;
    }
    let mut exp_marker = None;
    let mut exp_sign = None;
    let mut exp_digits = Vec::new();
    let mut exp_underscored = false;
    if matches!(input.get(*i), Some(b'e' | b'E')) {
        exp_marker = Some(input[*i]);
        *i += 1;
        if matches!(input.get(*i), Some(b'+' | b'-')) {
            exp_sign = Some(input[*i]);
            *i += 1;
        }
        (exp_digits, exp_underscored) = scan_number_digits(input, i, 10);
        if exp_digits.is_empty() {
            return None;
        }
    }
    let suffix_len = number_type_suffix_len(input, *i);
    if let Some(len) = suffix_len {
        *i += len;
    }
    let leading_zero = int_digits.len() > 1 && int_digits[0] == 0;
    let changed = spaced_sign
        || input[start] == b'+'
        || int_digits.is_empty()
        || leading_zero
        || (has_dot && frac_digits.is_empty())
        || int_underscored
        || frac_underscored
        || exp_underscored
        || suffix_len.is_some();
    if changed {
        repairs.number_syntax += 1;
    }
    if negative {
        out.push(b'-');
    }
    if int_digits.is_empty() {
        out.push(b'0');
    } else {
        let mut digits = &int_digits[..];
        while digits.len() > 1 && digits[0] == 0 {
            digits = &digits[1..];
        }
        for &digit in digits {
            out.push(b'0' + digit);
        }
    }
    if has_dot {
        out.push(b'.');
        if frac_digits.is_empty() {
            out.push(b'0');
        } else {
            for digit in frac_digits {
                out.push(b'0' + digit);
            }
        }
    }
    if let Some(marker) = exp_marker {
        out.push(marker);
        if let Some(sign) = exp_sign {
            out.push(sign);
        }
        for digit in exp_digits {
            out.push(b'0' + digit);
        }
    }
    Some(())
}

fn starts_with_json_literal(word: &[u8]) -> bool {
    word.starts_with(b"true") || word.starts_with(b"false") || word.starts_with(b"null")
}

fn push_quoted_span(out: &mut Vec<u8>, bytes: &[u8]) {
    for &b in bytes {
        match b {
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'"' => out.extend_from_slice(b"\\\""),
            b'\t' => out.extend_from_slice(b"\\t"),
            _ => out.push(b),
        }
    }
}

fn is_shell_word_char(b: u8) -> bool {
    is_bare_word_char(b) || matches!(b, b'/' | b'~' | b'=' | b'%' | b'\\')
}

fn shell_quote_open_before(line: &[u8], k: usize) -> Option<usize> {
    if k < 2 {
        return None;
    }
    let quote = line[k - 1];
    if !matches!(quote, b'"' | b'\'') {
        return None;
    }
    if quote == b'\'' {
        let mut j = k;
        while j > 0 {
            j -= 1;
            if line[j] == b'$'
                && line.get(j + 1) == Some(&b'\'')
                && shell_ansi_c_quote_end(line, j) == Some(k)
            {
                return Some(j);
            }
        }
    }
    let mut j = k - 2;
    loop {
        if line[j] == quote {
            let mut backslashes = 0;
            let mut b = j;
            while b > 0 && line[b - 1] == b'\\' {
                backslashes += 1;
                b -= 1;
            }
            if quote == b'\'' || backslashes % 2 == 0 {
                return Some(j);
            }
        }
        if j == 0 {
            return None;
        }
        j -= 1;
    }
}

fn shell_context_before(line: &[u8], i: usize) -> bool {
    let mut k = i;
    loop {
        while k > 0 && matches!(line[k - 1], b' ' | b'\t') {
            k -= 1;
        }
        if k == 0 {
            return false;
        }
        let prev = line[k - 1];
        if matches!(prev, b'"' | b'\'') {
            let Some(open) = shell_quote_open_before(line, k) else {
                return false;
            };
            k = open;
            continue;
        }
        return is_shell_word_char(prev);
    }
}

fn shell_tokens_before(line: &[u8], i: usize) -> usize {
    let mut k = i;
    let mut count = 0;
    loop {
        while k > 0 && matches!(line[k - 1], b' ' | b'\t') {
            k -= 1;
        }
        if k == 0 {
            break;
        }
        let prev = line[k - 1];
        if matches!(prev, b'"' | b'\'') {
            let Some(open) = shell_quote_open_before(line, k) else {
                break;
            };
            count += 1;
            k = open;
            continue;
        }
        if matches!(
            prev,
            b':' | b',' | b'{' | b'[' | b'}' | b']' | b';' | b'\r' | b'\n'
        ) {
            break;
        }
        let mut j = k;
        while j > 0 && is_shell_word_char(line[j - 1]) {
            j -= 1;
        }
        if j == k {
            break;
        }
        count += 1;
        k = j;
    }
    count
}

const SHELL_COMMANDS: &[&[u8]] = &[
    b"apt",
    b"apt-get",
    b"awk",
    b"bash",
    b"brew",
    b"cargo",
    b"cat",
    b"cd",
    b"chmod",
    b"chown",
    b"cmake",
    b"cp",
    b"curl",
    b"cut",
    b"date",
    b"dd",
    b"df",
    b"diff",
    b"dig",
    b"docker",
    b"du",
    b"echo",
    b"env",
    b"ffmpeg",
    b"find",
    b"git",
    b"grep",
    b"gzip",
    b"head",
    b"helm",
    b"htop",
    b"java",
    b"javac",
    b"jq",
    b"kill",
    b"kubectl",
    b"less",
    b"ln",
    b"ls",
    b"make",
    b"man",
    b"mkdir",
    b"mount",
    b"mv",
    b"nc",
    b"nmap",
    b"node",
    b"npm",
    b"npx",
    b"openssl",
    b"patch",
    b"perl",
    b"ping",
    b"pip",
    b"pip3",
    b"pkill",
    b"ps",
    b"psql",
    b"python",
    b"python3",
    b"rm",
    b"rsync",
    b"scp",
    b"sed",
    b"sha256sum",
    b"sh",
    b"sleep",
    b"sort",
    b"ssh",
    b"stat",
    b"sudo",
    b"systemctl",
    b"tail",
    b"tar",
    b"tee",
    b"terraform",
    b"timeout",
    b"tmux",
    b"touch",
    b"tr",
    b"tree",
    b"uname",
    b"unzip",
    b"vim",
    b"watch",
    b"wc",
    b"wget",
    b"which",
    b"xargs",
    b"xz",
    b"yq",
    b"zip",
    b"zsh",
];

fn shell_single_command(line: &[u8], i: usize) -> bool {
    let mut k = i;
    while k > 0 && matches!(line[k - 1], b' ' | b'\t') {
        k -= 1;
    }
    let mut start = k;
    while start > 0 && is_shell_word_char(line[start - 1]) {
        start -= 1;
    }
    let word = &line[start..k];
    word.starts_with(b"./")
        || word.starts_with(b"../")
        || word.starts_with(b"~/")
        || word.starts_with(b"/bin/")
        || word.starts_with(b"/sbin/")
        || word.starts_with(b"/usr/bin/")
        || word.starts_with(b"/usr/local/bin/")
        || word.starts_with(b"/usr/sbin/")
        || SHELL_COMMANDS.contains(&word)
}

fn shell_dash_option(line: &[u8], i: usize) -> bool {
    let after = i + 2;
    let attached = line
        .get(after)
        .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_');
    let boundary = after >= line.len()
        || matches!(
            line[after],
            b' ' | b'\t' | b'\r' | b'\n' | b',' | b'}' | b']' | b')' | b';'
        );
    let mut next = after;
    while line.get(next).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
        next += 1;
    }
    let before_flag = next > after && line.get(next) == Some(&b'-');
    if !(attached || before_flag || boundary) || !shell_context_before(line, i) {
        return false;
    }
    if attached || before_flag {
        return true;
    }
    shell_tokens_before(line, i) >= 2 || shell_single_command(line, i)
}

fn shell_word_start(input: &[u8], start: usize) -> bool {
    match input.get(start) {
        Some(&b) if is_ident_start(b) || matches!(b, b'/' | b'~' | b'.' | b':') => true,
        Some(&b) if b >= 0x80 => is_unicode_word_start(input, start),
        _ => false,
    }
}

fn shell_ansi_c_quote_end(input: &[u8], start: usize) -> Option<usize> {
    if input.get(start) != Some(&b'$') || input.get(start + 1) != Some(&b'\'') {
        return None;
    }
    let mut k = start + 2;
    while k < input.len() {
        match input[k] {
            b'\\' => k += 2,
            b'\'' => return Some(k + 1),
            _ => k += 1,
        }
    }
    None
}

fn shell_single_quote_end(input: &[u8], open: usize) -> Option<usize> {
    let mut k = open + 1;
    while k < input.len() {
        if input[k] == b'\'' {
            return Some(k + 1);
        }
        k += 1;
    }
    None
}

fn shell_double_quote_end(input: &[u8], open: usize) -> Option<usize> {
    let mut k = open + 1;
    while k < input.len() {
        match input[k] {
            b'\\' => k += 2,
            b'$' if input.get(k + 1) == Some(&b'(') => k = shell_paren_end(input, k + 1)?,
            b'$' if input.get(k + 1) == Some(&b'{') => k = shell_brace_end(input, k + 1)?,
            b'`' => k = shell_backtick_end(input, k)?,
            b'"' => return Some(k + 1),
            _ => k += 1,
        }
    }
    None
}

fn shell_paren_end(input: &[u8], open: usize) -> Option<usize> {
    let mut k = open + 1;
    let mut depth = 1usize;
    while k < input.len() {
        match input[k] {
            b'\\' => k += 2,
            b'$' if input.get(k + 1) == Some(&b'\'') => {
                k = shell_ansi_c_quote_end(input, k)?;
            }
            b'\'' => k = shell_single_quote_end(input, k)?,
            b'"' => k = shell_double_quote_end(input, k)?,
            b'(' => {
                depth += 1;
                k += 1;
            }
            b')' => {
                depth -= 1;
                k += 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => k += 1,
        }
    }
    None
}

fn shell_brace_end(input: &[u8], open: usize) -> Option<usize> {
    let mut k = open + 1;
    let mut depth = 1usize;
    while k < input.len() {
        match input[k] {
            b'\\' => k += 2,
            b'$' if input.get(k + 1) == Some(&b'\'') => {
                k = shell_ansi_c_quote_end(input, k)?;
            }
            b'\'' => k = shell_single_quote_end(input, k)?,
            b'"' => k = shell_double_quote_end(input, k)?,
            b'{' => {
                depth += 1;
                k += 1;
            }
            b'}' => {
                depth -= 1;
                k += 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => k += 1,
        }
    }
    None
}

fn shell_brace_expansion_end(input: &[u8], start: usize) -> Option<usize> {
    if input.get(start) != Some(&b'{') {
        return None;
    }
    let end = shell_brace_end(input, start)?;
    let inner = &input[start + 1..end - 1];
    let mut comma = false;
    let mut range = false;
    let mut colon = false;
    let mut equals = false;
    let mut k = 0;
    while k < inner.len() {
        match inner[k] {
            b'\\' => k += 2,
            b'$' if inner.get(k + 1) == Some(&b'\'') => {
                k = shell_ansi_c_quote_end(inner, k)?;
            }
            b'\'' => k = shell_single_quote_end(inner, k)?,
            b'"' => k = shell_double_quote_end(inner, k)?,
            b',' => {
                comma = true;
                k += 1;
            }
            b':' => {
                colon = true;
                k += 1;
            }
            b'=' => {
                equals = true;
                k += 1;
            }
            b'.' if inner.get(k + 1) == Some(&b'.') => {
                range = true;
                k += 2;
            }
            _ => k += 1,
        }
    }
    let full_width = inner
        .windows(3)
        .any(|w| w == "：".as_bytes() || w == "＝".as_bytes());
    let has_item = inner.iter().any(|&b| !matches!(b, b',' | b' ' | b'\t'));
    ((comma || range) && !colon && !equals && !full_width && has_item).then_some(end)
}

fn shell_backtick_end(input: &[u8], open: usize) -> Option<usize> {
    let mut k = open + 1;
    while k < input.len() {
        match input[k] {
            b'\\' => k += 2,
            b'`' => return Some(k + 1),
            _ => k += 1,
        }
    }
    None
}

fn shell_expansion_end(input: &[u8], start: usize) -> Option<usize> {
    match input.get(start)? {
        b'$' if input.get(start + 1) == Some(&b'(') => shell_paren_end(input, start + 1),
        b'$' if input.get(start + 1) == Some(&b'{') => shell_brace_end(input, start + 1),
        b'<' | b'>' if input.get(start + 1) == Some(&b'(') => shell_paren_end(input, start + 1),
        _ => None,
    }
}

fn shell_token_end(input: &[u8], start: usize) -> Option<usize> {
    input.get(start)?;
    let mut k = start;
    let mut bracket = 0usize;
    while let Some(&b) = input.get(k) {
        if b == b'\\' && k + 1 < input.len() {
            k += 2;
            continue;
        }
        if b == b'$' && input.get(k + 1) == Some(&b'(') {
            k = shell_paren_end(input, k + 1)?;
            continue;
        }
        if b == b'$' && input.get(k + 1) == Some(&b'\'') {
            k = shell_ansi_c_quote_end(input, k)?;
            continue;
        }
        if matches!(b, b'<' | b'>') && input.get(k + 1) == Some(&b'(') {
            k = shell_paren_end(input, k + 1)?;
            continue;
        }
        if b == b'$' && input.get(k + 1) == Some(&b'{') {
            k = shell_brace_end(input, k + 1)?;
            continue;
        }
        if b == b'(' && k > start && input.get(k + 1) == Some(&b')') {
            k += 2;
            continue;
        }
        if b == b'(' && k > start && input.get(k - 1) == Some(&b'=') {
            k = shell_paren_end(input, k)?;
            continue;
        }
        if b == b'(' && k > start {
            k = shell_paren_end(input, k)?;
            continue;
        }
        if b == b'{' && input.get(k + 1) == Some(&b'}') {
            k += 2;
            continue;
        }
        if b == b'{' {
            if let Some(end) = shell_brace_expansion_end(input, k) {
                k = end;
                continue;
            }
        }
        if b == b'`' {
            k = shell_backtick_end(input, k)?;
            continue;
        }
        if b == b'"' {
            k = shell_double_quote_end(input, k)?;
            continue;
        }
        if b == b'\'' {
            k = shell_single_quote_end(input, k)?;
            continue;
        }
        if b == b'[' {
            bracket += 1;
            k += 1;
            continue;
        }
        if b == b']' && bracket > 0 {
            bracket -= 1;
            k += 1;
            continue;
        }
        if b == b',' {
            let assignment_comma = input.get(k.wrapping_sub(1)) == Some(&b'=')
                && shell_assignment_word(&input[start..k]);
            let option_comma = input.get(start) == Some(&b'-')
                && input.get(start..k) != Some(&b"--"[..])
                && input.get(k + 1).is_none_or(|&c| {
                    matches!(
                        c,
                        b' ' | b'\t' | b'\r' | b'\n' | b',' | b';' | b'}' | b']' | b')'
                    )
                });
            let next_word = input.get(k + 1).is_some_and(|&c| {
                !matches!(
                    c,
                    b' ' | b'\t'
                        | b'\r'
                        | b'\n'
                        | b','
                        | b';'
                        | b'}'
                        | b']'
                        | b')'
                        | b'"'
                        | b'\''
                        | b'{'
                        | b'['
                        | b':'
                        | b'\\'
                )
            });
            if assignment_comma || option_comma || next_word {
                k += 1;
                continue;
            }
            break;
        }
        if matches!(
            b,
            b' ' | b'\t' | b'\r' | b'\n' | b';' | b'&' | b'|' | b'}' | b']' | b')'
        ) {
            break;
        }
        k += 1;
    }
    (k > start).then_some(k)
}

fn shell_token_is_glob(token: &[u8]) -> bool {
    if token.len() < 2 {
        return false;
    }
    let question = token
        .iter()
        .enumerate()
        .any(|(i, &b)| b == b'?' && i + 1 < token.len());
    if question {
        return true;
    }
    let bracket = token.iter().enumerate().any(|(i, &b)| {
        b == b'['
            && token[i + 1..]
                .iter()
                .position(|&c| c == b']')
                .is_some_and(|close| close > 0)
    });
    if bracket {
        return true;
    }
    token.contains(&b'*')
        && (matches!(token.first(), Some(b'*'))
            || matches!(token.last(), Some(b'*'))
            || token
                .iter()
                .any(|&b| matches!(b, b'.' | b'/' | b'-' | b'_')))
}

fn shell_assignment_word(token: &[u8]) -> bool {
    let Some(eq) = token.iter().position(|&b| b == b'=') else {
        return false;
    };
    let name = token[..eq].strip_suffix(b"+").unwrap_or(&token[..eq]);
    name.first()
        .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'_')
        && name[1..]
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

fn shell_token_is_marker(token: &[u8]) -> bool {
    let Some(&first) = token.first() else {
        return false;
    };
    if shell_token_is_glob(token) {
        return true;
    }
    if token.len() > 1
        && matches!(
            first,
            b'-' | b'+' | b'/' | b'~' | b'"' | b'\'' | b'$' | b'`'
        )
    {
        return true;
    }
    if token
        .iter()
        .position(|&b| b == b'{')
        .is_some_and(|open| shell_brace_expansion_end(token, open).is_some())
    {
        return true;
    }
    if token.len() > 1 && token.contains(&b':') {
        return true;
    }
    (token.len() > 1
        && token.iter().any(|&b| {
            matches!(
                b,
                b'/' | b'=' | b'|' | b'<' | b'>' | b'$' | b'`' | b'\\' | b'"' | b'\''
            )
        }))
        || matches!(
            token,
            b"|" | b"||" | b"&" | b"&&" | b"{}" | b">" | b"<" | b"."
        )
}

fn shell_colon_prose_after(input: &[u8], colon: usize) -> bool {
    if !matches!(input.get(colon + 1), Some(b' ' | b'\t')) {
        return false;
    }
    let Some(k) = shell_next_non_ws(input, colon + 1) else {
        return false;
    };
    if !(is_ident_start(input[k]) || input[k] == b'@' || is_unicode_word_start(input, k)) {
        return false;
    }
    let word = &input[k..bare_word_end(input, k)];
    !matches!(word, b"true" | b"false" | b"null")
}

fn shell_key_ahead(input: &[u8], start: usize) -> bool {
    if input.get(start) == Some(&b'-') {
        return false;
    }
    let quoted = matches!(input.get(start), Some(b'"' | b'\''));
    let mut end = match input.get(start) {
        Some(b'"') => match shell_double_quote_end(input, start) {
            Some(end) => end,
            None => return false,
        },
        Some(b'\'') => match shell_single_quote_end(input, start) {
            Some(end) => end,
            None => return false,
        },
        Some(_) => {
            let mut end = start;
            while let Some(&b) = input.get(end) {
                if b == b':'
                    || matches!(
                        b,
                        b' ' | b'\t'
                            | b'\r'
                            | b'\n'
                            | b','
                            | b';'
                            | b'}'
                            | b']'
                            | b')'
                            | b'"'
                            | b'\''
                    )
                {
                    break;
                }
                end += 1;
            }
            if end == start || input[start..end].contains(&b'=') {
                return false;
            }
            end
        }
        None => return false,
    };
    while input.get(end).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
        end += 1;
    }
    if input.get(end) != Some(&b':') {
        return false;
    }
    if !quoted && shell_colon_prose_after(input, end) {
        return false;
    }
    matches!(
        input.get(end + 1),
        None | Some(b' ' | b'\t' | b'\r' | b'\n' | b',' | b'}' | b']')
    )
}

fn shell_next_non_ws(line: &[u8], mut k: usize) -> Option<usize> {
    while k < line.len() && matches!(line[k], b' ' | b'\t') {
        k += 1;
    }
    (k < line.len()).then_some(k)
}

fn shell_standalone_colon(input: &[u8], i: usize) -> bool {
    input.get(i) == Some(&b':')
        && input.get(i + 1).is_none_or(|&b| {
            matches!(
                b,
                b' ' | b'\t'
                    | b'\r'
                    | b'\n'
                    | b';'
                    | b'&'
                    | b'|'
                    | b'}'
                    | b']'
                    | b')'
                    | b','
                    | b'>'
                    | b'<'
            )
        })
}

fn shell_colon_builtin(line: &[u8], i: usize) -> bool {
    shell_standalone_colon(line, i)
        && (i == 0
            || matches!(
                line[i - 1],
                b' ' | b'\t' | b';' | b'&' | b'|' | b'(' | b'{' | b'\r' | b'\n'
            ))
}

fn shell_key_colon(line: &[u8], j: usize) -> bool {
    if line.get(j + 1) == Some(&b'/') && line.get(j + 2) == Some(&b'/') {
        return false;
    }
    let prev = j.checked_sub(1).and_then(|p| line.get(p)).copied();
    let next = line.get(j + 1).copied();
    if matches!(prev, Some(b'"' | b'\'')) {
        return true;
    }
    if matches!(next, Some(b'"' | b'\'')) || (next == Some(b'$') && line.get(j + 2) == Some(&b'\''))
    {
        return false;
    }
    let mut word = j;
    while word > 0 && is_shell_word_char(line[word - 1]) {
        word -= 1;
    }
    if word < j {
        let option = line[word] == b'-'
            && line
                .get(word + 1)
                .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'-');
        if option || shell_assignment_word(&line[word..j]) {
            return false;
        }
    }
    !(next.is_some_and(|b| b.is_ascii_digit()) && prev.is_some_and(|b| b.is_ascii_alphanumeric()))
}

fn shell_option_comma_before(line: &[u8], comma: usize) -> bool {
    let mut start = comma;
    while start > 0 && is_shell_word_char(line[start - 1]) {
        start -= 1;
    }
    start < comma && (line[start] == b'-' || shell_assignment_word(&line[start..comma]))
}

fn shell_paren_open_before(line: &[u8], end: usize) -> Option<usize> {
    if line.get(end.checked_sub(1)?) != Some(&b')') {
        return None;
    }
    let mut depth = 0usize;
    let mut k = end;
    while k > 0 {
        k -= 1;
        match line[k] {
            b')' => depth += 1,
            b'(' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

fn shell_brace_open_before(line: &[u8], end: usize) -> Option<usize> {
    if line.get(end.checked_sub(1)?) != Some(&b'}') {
        return None;
    }
    let mut open = end - 1;
    while open > 0 {
        open -= 1;
        if line[open] != b'{' || shell_brace_end(line, open) != Some(end) {
            continue;
        }
        if (open > 0 && line[open - 1] == b'$') || shell_brace_expansion_end(line, open).is_some() {
            return Some(open);
        }
    }
    None
}

fn shell_value_start_before(line: &[u8], i: usize) -> Option<usize> {
    let mut k = i;
    loop {
        while k > 0 && matches!(line[k - 1], b' ' | b'\t') {
            k -= 1;
        }
        if k == 0 {
            return None;
        }
        let prev = line[k - 1];
        if prev == b')' {
            if let Some(open) = shell_paren_open_before(line, k) {
                if shell_arithmetic_end(line, open) == Some(k) {
                    k = open;
                    continue;
                }
            }
        }
        if matches!(prev, b'"' | b'\'') {
            k = shell_quote_open_before(line, k)?;
            continue;
        }
        if prev == b'[' {
            let test_open = line
                .get(k)
                .is_some_and(|&b| matches!(b, b' ' | b'\t' | b'['));
            let mut before = k - 1;
            while before > 0 && matches!(line[before - 1], b' ' | b'\t') {
                before -= 1;
            }
            if !(test_open
                && before > 0
                && (is_shell_word_char(line[before - 1])
                    || matches!(line[before - 1], b'[' | b'&' | b'|')))
            {
                return if test_open {
                    Some(k - 1)
                } else {
                    shell_next_non_ws(line, k)
                };
            }
            k -= 1;
            continue;
        }
        if prev == b',' && shell_option_comma_before(line, k - 1) {
            k -= 1;
            continue;
        }
        if prev == b'}' {
            if let Some(open) = shell_brace_open_before(line, k) {
                k = open;
                continue;
            }
        }
        if matches!(prev, b',' | b'{' | b'}' | b'\r' | b'\n' | b';') {
            return shell_next_non_ws(line, k);
        }
        if prev == b':' && shell_key_colon(line, k - 1) && !shell_colon_builtin(line, k - 1) {
            return shell_next_non_ws(line, k);
        }
        let mut j = k;
        while j > 0 && is_shell_word_char(line[j - 1]) {
            j -= 1;
        }
        if j == k {
            k -= 1;
            continue;
        }
        k = j;
    }
}

fn shell_punctuation_in_command(line: &[u8], i: usize) -> bool {
    let Some(start) = shell_value_start_before(line, i) else {
        return false;
    };
    if start >= i {
        return false;
    }
    shell_command_end(line, start).is_some_and(|end| end > i)
}

fn shell_arithmetic_end(input: &[u8], start: usize) -> Option<usize> {
    if input.get(start) != Some(&b'(') || input.get(start + 1) != Some(&b'(') {
        return None;
    }
    let close = shell_paren_end(input, start)?;
    let inner = input.get(start + 2..close.checked_sub(2)?)?;
    let mut operator = false;
    let mut semicolons = 0usize;
    for &b in inner {
        match b {
            b' '
            | b'\t'
            | b'0'..=b'9'
            | b'a'..=b'z'
            | b'A'..=b'Z'
            | b'_'
            | b'$'
            | b'['
            | b']'
            | b'('
            | b')'
            | b'.' => {}
            b';' => semicolons += 1,
            b'+' | b'-' | b'*' | b'/' | b'%' | b'=' | b'<' | b'>' | b'!' | b'&' | b'|' | b'^'
            | b'~' | b'?' | b':' => operator = true,
            _ => return None,
        }
    }
    (operator || semicolons >= 2).then_some(close)
}

fn shell_subshell_end(input: &[u8], start: usize) -> Option<usize> {
    if input.get(start) != Some(&b'(') {
        return None;
    }
    let close = shell_paren_end(input, start)?;
    let inner_close = close - 1;
    let inner_start = shell_next_non_ws(input, start + 1)?;
    if inner_start >= inner_close {
        return None;
    }
    let inner_end = shell_command_end_mode(input, inner_start, true)?;
    (inner_end <= inner_close
        && input[inner_end..inner_close]
            .iter()
            .all(|&b| matches!(b, b' ' | b'\t')))
    .then_some(close)
}

fn shell_command_end(input: &[u8], start: usize) -> Option<usize> {
    shell_command_end_mode(input, start, false)
}

fn shell_command_end_mode(input: &[u8], start: usize, allow_plain: bool) -> Option<usize> {
    if input.get(start) == Some(&b'!')
        && input
            .get(start + 1)
            .is_some_and(|&b| matches!(b, b' ' | b'\t'))
    {
        let inner = shell_next_non_ws(input, start + 1)?;
        return shell_command_end_mode(input, inner, true);
    }
    let group = input.get(start) == Some(&b'(');
    let bracket_start = input.get(start) == Some(&b'[');
    let brace_start = input.get(start) == Some(&b'{')
        && input
            .get(start + 1)
            .is_some_and(|&b| matches!(b, b' ' | b'\t'));
    if !group && !brace_start && !bracket_start && !shell_word_start(input, start) {
        return None;
    }
    let first_end = if group {
        match shell_arithmetic_end(input, start) {
            Some(end) => end,
            None => shell_subshell_end(input, start)?,
        }
    } else {
        shell_token_end(input, start)?
    };
    let first = &input[start..first_end];
    let literal_command = starts_with_json_literal(first)
        && shell_next_non_ws(input, first_end)
            .is_some_and(|next| matches!(input[next], b';' | b'&' | b'|' | b'<' | b'>'));
    if first.is_empty() || (starts_with_json_literal(first) && !literal_command && !allow_plain) {
        return None;
    }
    let mut end = first_end;
    let mut tokens = if group { 2usize } else { 1usize };
    let first_case = first == b"case";
    let mut case_depth = usize::from(first_case);
    let mut case_pattern = false;
    let mut brace_depth = usize::from(brace_start);
    let mut command_position = false;
    let mut marker = group || brace_start || first_case || shell_token_is_marker(first);
    let mut test_group = first == b"[" || first == b"[[";
    let double_test = first == b"[[";
    let mut test_flag = false;
    let mut i = first_end;
    let mut joined = false;
    loop {
        let ws_start = i;
        while input.get(i).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
            i += 1;
        }
        let Some(&b) = input.get(i) else {
            break;
        };
        if b == b';' && case_depth > 0 && matches!(input.get(i + 1), Some(b';' | b'&')) {
            let skip = if input.get(i + 1) == Some(&b';') && input.get(i + 2) == Some(&b'&') {
                i + 3
            } else {
                i + 2
            };
            tokens += 1;
            end = skip;
            i = skip;
            case_pattern = true;
            command_position = false;
            joined = false;
            continue;
        }
        if b == b';' {
            let after = i + 1;
            let mut next = after;
            while input.get(next).is_some_and(|&b| matches!(b, b' ' | b'\t')) {
                next += 1;
            }
            let closes_group = input.get(next) == Some(&b'}') && brace_depth > 0;
            let next_ok = (closes_group
                || (next < input.len()
                    && !matches!(
                        input[next],
                        b',' | b';' | b'}' | b']' | b')' | b'\r' | b'\n' | b':'
                    )
                    && (shell_word_start(input, next)
                        || matches!(input[next], b'"' | b'\'')
                        || (input[next] == b'(' && shell_subshell_end(input, next).is_some())
                        || (input[next] == b'[' && shell_command_end(input, next).is_some()))))
                && !shell_key_ahead(input, next);
            if !next_ok {
                break;
            }
            marker = true;
            end = after;
            i = after;
            case_pattern = false;
            command_position = true;
            joined = true;
            continue;
        }
        if matches!(b, b'&' | b'|') {
            let after = if input.get(i + 1) == Some(&b) {
                i + 2
            } else {
                i + 1
            };
            tokens += 1;
            marker = true;
            end = after;
            i = after;
            command_position = true;
            joined = true;
            continue;
        }
        if b == b']' && test_group {
            let double_close = input.get(i + 1) == Some(&b']');
            let close = if double_close { i + 2 } else { i + 1 };
            let boundary = input.get(close).is_none_or(|&next| {
                matches!(
                    next,
                    b' ' | b'\t'
                        | b'\r'
                        | b'\n'
                        | b';'
                        | b','
                        | b'}'
                        | b']'
                        | b')'
                        | b'&'
                        | b'|'
                        | b'>'
                        | b'<'
                )
            });
            if boundary {
                tokens += 1;
                end = close;
                i = close;
                if double_test && double_close {
                    test_flag = true;
                }
                test_group = false;
                joined = false;
                continue;
            }
        }
        if b == b')' && case_depth > 0 {
            tokens += 1;
            end = i + 1;
            i += 1;
            case_pattern = false;
            command_position = true;
            joined = false;
            continue;
        }
        if b == b'}' && brace_depth > 0 {
            tokens += 1;
            end = i + 1;
            i += 1;
            brace_depth -= 1;
            command_position = false;
            joined = false;
            continue;
        }
        if matches!(b, b',' | b'}' | b']' | b')' | b'\r' | b'\n')
            || (b == b':'
                && !shell_standalone_colon(input, i)
                && colon_address_end(input, i).is_none())
        {
            break;
        }
        if i == ws_start && !joined {
            return None;
        }
        if shell_key_ahead(input, i) {
            break;
        }
        if b == b'(' && case_depth > 0 && case_pattern {
            tokens += 1;
            end = i + 1;
            i += 1;
            case_pattern = false;
            joined = true;
            continue;
        }
        let empty_parens = input.get(i) == Some(&b'(') && input.get(i + 1) == Some(&b')');
        let arithmetic_end = shell_arithmetic_end(input, i);
        let group_token = input.get(i) == Some(&b'(') && !empty_parens;
        let token_end = if empty_parens {
            i + 2
        } else if let Some(end) = arithmetic_end {
            end
        } else if group_token {
            shell_subshell_end(input, i)?
        } else {
            shell_token_end(input, i)?
        };
        let token = &input[i..token_end];
        if group_token || shell_token_is_marker(token) || token == b"{" || token.contains(&b',') {
            marker = true;
        }
        if token == b"{" {
            brace_depth += 1;
        }
        if token == b"case" && command_position {
            case_depth += 1;
            marker = true;
        }
        if token == b"esac" && case_depth > 0 {
            case_depth -= 1;
        }
        case_pattern = token == b"in" && case_depth > 0;
        command_position = matches!(token, b";" | b"&&" | b"||" | b"|" | b"&");
        if token == b"[" || token == b"[[" {
            test_group = true;
        } else if test_group
            && token.len() >= 2
            && token[0] == b'-'
            && token[1].is_ascii_alphabetic()
        {
            test_flag = true;
        }
        tokens += 1;
        end = token_end;
        i = token_end;
        joined = false;
    }
    ((marker || allow_plain)
        && brace_depth == 0
        && (!bracket_start || test_flag)
        && (tokens >= 2 || (tokens == 1 && (shell_assignment_word(first) || allow_plain))))
        .then_some(end)
}

fn shell_command_span_end(line: &[u8], i: usize, end: usize) -> Option<usize> {
    let start = shell_value_start_before(line, i)?;
    (start < i && shell_command_end(line, start).is_some_and(|command_end| command_end >= end))
        .then_some(end)
}

fn shell_command_backtick_end(line: &[u8], i: usize) -> Option<usize> {
    shell_command_span_end(line, i, shell_backtick_end(line, i)?)
}

fn shell_command_double_quote_end(line: &[u8], i: usize) -> Option<usize> {
    shell_command_span_end(line, i, shell_double_quote_end(line, i)?)
}

fn shell_command_single_quote_end(line: &[u8], i: usize) -> Option<usize> {
    shell_command_span_end(line, i, shell_single_quote_end(line, i)?)
}

fn shell_command_ansi_c_quote_end(line: &[u8], i: usize) -> Option<usize> {
    shell_command_span_end(line, i, shell_ansi_c_quote_end(line, i)?)
}

fn multiword_bare_key_end(input: &[u8], start: usize) -> Option<usize> {
    let first_end = bare_word_end(input, start);
    if first_end == start {
        return None;
    }
    let mut span_end = first_end;
    let mut end = first_end;
    let mut more = false;
    loop {
        let mut k = end;
        while input.get(k).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            k += 1;
        }
        if k == end {
            return None;
        }
        if input.get(k) == Some(&b':') {
            return more.then_some(span_end);
        }
        if !is_bare_key_start(input, k) {
            return None;
        }
        let token_end = bare_word_end(input, k);
        if token_end == k {
            return None;
        }
        match input.get(token_end) {
            Some(b' ') | Some(b'\t') => {}
            Some(b':') => return Some(token_end),
            _ => return None,
        }
        more = true;
        span_end = token_end;
        end = token_end;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BareWords {
    None,
    Separate,
    Joined,
}

impl BareWords {
    fn allowed(self) -> bool {
        self != Self::None
    }
}

fn parse_bare_word(
    input: &[u8],
    i: &mut usize,
    out: &mut Vec<u8>,
    repairs: &mut PlainRepairs,
    bare: BareWords,
) -> Option<TokenKind> {
    let start = *i;
    let word_end = bare_word_end(input, start);
    let word = &input[start..word_end];
    if word == b"true" || word == b"false" || word == b"null" {
        out.extend_from_slice(word);
        *i = word_end;
        return Some(TokenKind::Primitive);
    }
    if bare.allowed() && !starts_with_json_literal(word) {
        let mut end = colon_address_end(input, start)
            .filter(|&end| end > word_end)
            .unwrap_or(word_end);
        if bare == BareWords::Joined {
            loop {
                let mut k = end;
                while input.get(k).is_some_and(|b| matches!(b, b' ' | b'\t')) {
                    k += 1;
                }
                if k == end {
                    break;
                }
                let Some(&next) = input.get(k) else { break };
                if !(next.is_ascii_alphanumeric()
                    || matches!(next, b'_' | b'$' | b'@')
                    || is_unicode_word_start(input, k))
                {
                    break;
                }
                let token_end = bare_word_end(input, k);
                if token_end == k {
                    break;
                }
                let punctuation = terminal_punctuation_len(input, token_end);
                if punctuation > 0 {
                    end = token_end + punctuation;
                    break;
                }
                if input
                    .get(token_end)
                    .is_some_and(|&b| !matches!(b, b' ' | b'\t' | b',' | b'}' | b']' | b')' | b';'))
                {
                    break;
                }
                end = token_end;
            }
        }
        end += terminal_punctuation_len(input, end);
        out.push(b'"');
        push_quoted_span(out, &input[start..end]);
        out.push(b'"');
        repairs.unquoted_values += 1;
        *i = end;
        return Some(TokenKind::Other);
    }
    None
}

fn parse_python_parens(
    input: &[u8],
    i: &mut usize,
    out: &mut Vec<u8>,
    repairs: &mut PlainRepairs,
    bare: BareWords,
) -> Option<()> {
    *i += 1;
    let ws_start = *i;
    skip_json_ws(input, i);
    let leading = &input[ws_start..*i];
    if input.get(*i) == Some(&b')') {
        *i += 1;
        repairs.python_literals += 1;
        out.extend_from_slice(b"[]");
        return Some(());
    }
    let mut body = leading.to_vec();
    let mut elements = 0u64;
    let mut trailing_comma = false;
    let element_bare = if bare.allowed() {
        BareWords::Separate
    } else {
        BareWords::None
    };
    loop {
        parse_json_value(input, i, &mut body, repairs, element_bare)?;
        elements += 1;
        let ws_start = *i;
        skip_json_ws(input, i);
        match input.get(*i) {
            Some(b',') => {
                let comma = *i;
                *i += 1;
                let after = *i;
                skip_json_ws(input, i);
                if input.get(*i) == Some(&b')') {
                    trailing_comma = true;
                    break;
                }
                body.extend_from_slice(&input[ws_start..comma]);
                body.push(b',');
                body.extend_from_slice(&input[after..*i]);
            }
            Some(b')') => {
                body.extend_from_slice(&input[ws_start..*i]);
                break;
            }
            _ => return None,
        }
    }
    *i += 1;
    repairs.python_literals += 1;
    if elements == 1 && !trailing_comma {
        out.extend_from_slice(&body);
    } else {
        out.push(b'[');
        out.extend_from_slice(&body);
        out.push(b']');
    }
    Some(())
}

fn parse_json_value(
    input: &[u8],
    i: &mut usize,
    out: &mut Vec<u8>,
    repairs: &mut PlainRepairs,
    bare: BareWords,
) -> Option<TokenKind> {
    if let Some(end) = named_month_date_end(input, *i) {
        out.push(b'"');
        out.extend_from_slice(&input[*i..end]);
        out.push(b'"');
        repairs.unquoted_values += 1;
        *i = end;
        return Some(TokenKind::Other);
    }
    if bare.allowed() {
        if let Some(end) = date_time_value_end(input, *i) {
            out.push(b'"');
            out.extend_from_slice(&input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = user_agent_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = shell_command_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = path_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = phone_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = percent_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = host_port_end(input, *i) {
            out.push(b'"');
            out.extend_from_slice(&input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = endpoint_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = duration_phrase_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = numeric_phrase_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = spaced_unit_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = unit_value_end(input, *i) {
            out.push(b'"');
            out.extend_from_slice(&input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = dimension_value_end(input, *i) {
            out.push(b'"');
            out.extend_from_slice(&input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = currency_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = http_status_end(input, *i) {
            out.push(b'"');
            out.extend_from_slice(&input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = bracketed_ipv6_end(input, *i) {
            out.push(b'"');
            out.extend_from_slice(&input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = equals_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = colon_message_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = attached_marker_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = hash_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
        if let Some(end) = slash_value_end(input, *i) {
            out.push(b'"');
            push_quoted_span(out, &input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            return Some(TokenKind::Other);
        }
    }
    match input.get(*i)? {
        b'{' => parse_json_object(input, i, out, repairs).map(|()| TokenKind::Other),
        b'[' => parse_json_array(input, i, out, repairs).map(|()| TokenKind::Other),
        b'(' => parse_python_parens(input, i, out, repairs, bare).map(|()| TokenKind::Other),
        b'"' => parse_json_string(input, i, out).map(|()| TokenKind::Other),
        b'-' | b'+' | b'.' => {
            parse_json_number(input, i, out, repairs).map(|()| TokenKind::Primitive)
        }
        b'0'..=b'9' => {
            if let Some(end) = date_value_end(input, *i) {
                if !is_plain_json_number(&input[*i..end]) {
                    out.push(b'"');
                    out.extend_from_slice(&input[*i..end]);
                    out.push(b'"');
                    repairs.unquoted_values += 1;
                    *i = end;
                    return Some(TokenKind::Other);
                }
            }
            if let Some(end) = ipv4_like_end(input, *i) {
                out.push(b'"');
                out.extend_from_slice(&input[*i..end]);
                out.push(b'"');
                repairs.unquoted_values += 1;
                *i = end;
                return Some(TokenKind::Other);
            }
            parse_json_number(input, i, out, repairs).map(|()| TokenKind::Primitive)
        }
        b':' => {
            let end = colon_address_end(input, *i)?;
            out.push(b'"');
            out.extend_from_slice(&input[*i..end]);
            out.push(b'"');
            repairs.unquoted_values += 1;
            *i = end;
            Some(TokenKind::Other)
        }
        &b if is_ident_start(b) || b == b'@' => parse_bare_word(input, i, out, repairs, bare),
        _ if is_unicode_word_start(input, *i) => parse_bare_word(input, i, out, repairs, bare),
        _ => None,
    }
}

fn parse_json_object(
    input: &[u8],
    i: &mut usize,
    out: &mut Vec<u8>,
    repairs: &mut PlainRepairs,
) -> Option<()> {
    out.push(b'{');
    *i += 1;
    let ws_start = *i;
    skip_json_ws(input, i);
    if input.get(*i) == Some(&b'}') {
        out.extend_from_slice(&input[ws_start..*i]);
        out.push(b'}');
        *i += 1;
        return Some(());
    }
    out.extend_from_slice(&input[ws_start..*i]);
    loop {
        match input.get(*i) {
            Some(b'"') => parse_json_string(input, i, out)?,
            _ if is_bare_key_start(input, *i) => {
                let start = *i;
                let key_end = multiword_bare_key_end(input, start)
                    .unwrap_or_else(|| bare_word_end(input, start));
                *i = key_end;
                repairs.unquoted_keys += 1;
                out.push(b'"');
                push_quoted_span(out, &input[start..key_end]);
                out.push(b'"');
            }
            _ => return None,
        }
        let ws_start = *i;
        skip_json_ws(input, i);
        if input.get(*i) == Some(&b':') {
            out.extend_from_slice(&input[ws_start..*i]);
            out.push(b':');
            *i += 1;
        } else if input.get(*i) == Some(&b'=') {
            out.extend_from_slice(&input[ws_start..*i]);
            out.push(b':');
            *i += 1;
            if input.get(*i) == Some(&b'>') {
                *i += 1;
            }
            repairs.equals_separators += 1;
        } else if starts_json_value(input, *i) {
            repairs.missing_colons += 1;
            out.push(b':');
            out.extend_from_slice(&input[ws_start..*i]);
        } else {
            return None;
        }
        let ws_start = *i;
        skip_json_ws(input, i);
        out.extend_from_slice(&input[ws_start..*i]);
        parse_json_value(input, i, out, repairs, BareWords::Joined)?;
        let ws_start = *i;
        skip_json_ws(input, i);
        match input.get(*i) {
            Some(b',') => {
                out.extend_from_slice(&input[ws_start..*i]);
                out.push(b',');
                *i += 1;
                let ws_start = *i;
                skip_json_ws(input, i);
                if input.get(*i) == Some(&b'}') {
                    return None;
                }
                out.extend_from_slice(&input[ws_start..*i]);
            }
            Some(b'}') => {
                out.extend_from_slice(&input[ws_start..*i]);
                out.push(b'}');
                *i += 1;
                return Some(());
            }
            Some(b'"') => {
                repairs.missing_commas += 1;
                out.push(b',');
                out.extend_from_slice(&input[ws_start..*i]);
            }
            _ if is_bare_key_start(input, *i) => {
                repairs.missing_commas += 1;
                out.push(b',');
                out.extend_from_slice(&input[ws_start..*i]);
            }
            _ => return None,
        }
    }
}

fn parse_json_array(
    input: &[u8],
    i: &mut usize,
    out: &mut Vec<u8>,
    repairs: &mut PlainRepairs,
) -> Option<()> {
    out.push(b'[');
    *i += 1;
    let ws_start = *i;
    skip_json_ws(input, i);
    if input.get(*i) == Some(&b']') {
        out.extend_from_slice(&input[ws_start..*i]);
        out.push(b']');
        *i += 1;
        return Some(());
    }
    out.extend_from_slice(&input[ws_start..*i]);
    loop {
        let kind = parse_json_value(input, i, out, repairs, BareWords::Separate)?;
        let ws_start = *i;
        skip_json_ws(input, i);
        match input.get(*i) {
            Some(b',') => {
                out.extend_from_slice(&input[ws_start..*i]);
                out.push(b',');
                *i += 1;
                let ws_start = *i;
                skip_json_ws(input, i);
                if input.get(*i) == Some(&b']') {
                    return None;
                }
                out.extend_from_slice(&input[ws_start..*i]);
            }
            Some(b']') => {
                out.extend_from_slice(&input[ws_start..*i]);
                out.push(b']');
                *i += 1;
                return Some(());
            }
            Some(_) if starts_json_value(input, *i) => {
                let b = input[*i];
                let no_gap = *i == ws_start;
                if kind == TokenKind::Primitive && no_gap && !matches!(b, b'"' | b'{' | b'[') {
                    return None;
                }
                repairs.missing_commas += 1;
                out.push(b',');
                out.extend_from_slice(&input[ws_start..*i]);
            }
            _ => return None,
        }
    }
}

/// Repairs a line that is otherwise plain JSON: inserts missing commas and quotes bare identifier
/// values inside objects and arrays. Returns `None` when the line is not otherwise plain JSON.
fn repair_plain_json(input: &[u8], out: &mut Vec<u8>) -> Option<PlainRepairs> {
    out.clear();
    let mut i = 0;
    let mut repairs = PlainRepairs::default();
    let ws_start = i;
    skip_json_ws(input, &mut i);
    out.extend_from_slice(&input[ws_start..i]);
    parse_json_value(input, &mut i, out, &mut repairs, BareWords::None)?;
    let ws_start = i;
    skip_json_ws(input, &mut i);
    out.extend_from_slice(&input[ws_start..i]);
    while let Some(&b) = input.get(i) {
        if b == b';' {
            repairs.trailing_semicolons += 1;
        } else if b == b',' {
            repairs.trailing_commas += 1;
        } else {
            break;
        }
        i += 1;
        let ws_start = i;
        skip_json_ws(input, &mut i);
        out.extend_from_slice(&input[ws_start..i]);
    }
    if i != input.len() {
        return None;
    }
    Some(repairs)
}

fn plain_repair(input: &[u8], out: &mut Vec<u8>) -> Option<PlainRepairs> {
    repair_plain_json(input, out)
        .filter(|r| r.touched() > 0)
        .filter(|_| crate::json_check::check_line_bytes(out).is_ok())
}

/// Repairs one line's bytes into `out` and says what was done.
fn repair_line(line: &[u8], out: &mut Vec<u8>) -> FixCounts {
    out.clear();
    let mut counts = FixCounts::default();
    let mut i = 0;
    let n = line.len();
    if line.starts_with(&[0xEF, 0xBB, 0xBF]) {
        i = 3;
        counts.bom += 1;
    } else {
        let ws = line
            .iter()
            .take_while(|&&b| matches!(b, b' ' | b'\t'))
            .count();
        if ws > 0 && line[ws..].starts_with(&[0xEF, 0xBB, 0xBF]) {
            out.extend_from_slice(&line[..ws]);
            i = ws + 3;
            counts.bom += 1;
        }
    }
    let mut quote: Option<u8> = None;
    let mut raw = false;
    // 1 when the open string was started by “ or ”, 2 by ‘ or ’; it closes on the matching curly
    // quote and writes ASCII double-quoted JSON.
    let mut smart: u8 = 0;
    let mut stack: Vec<u8> = Vec::new();
    let mut expect_key = false;
    while i < n {
        let b = line[i];
        if let Some(q) = quote {
            let smart_close: Option<&[u8]> = match smart {
                1 => Some("”".as_bytes()),
                2 => Some("’".as_bytes()),
                3 => Some("＂".as_bytes()),
                4 => Some("＇".as_bytes()),
                _ => None,
            };
            if let Some(end) = smart_close {
                if line[i..].starts_with(end) {
                    out.push(b'"');
                    quote = None;
                    smart = 0;
                    expect_key = false;
                    i += end.len();
                    continue;
                }
            }
            if (smart == 1 || smart == 3) && b == b'"' {
                out.extend_from_slice(b"\\\"");
                i += 1;
                continue;
            }
            if (smart == 2 || smart == 4) && b == b'\'' {
                out.push(b'\'');
                i += 1;
                continue;
            }
            if b == b'\\' {
                let Some(&e) = line.get(i + 1) else {
                    if raw {
                        out.extend_from_slice(b"\\\\");
                    } else {
                        out.push(b);
                    }
                    i += 1;
                    continue;
                };
                if raw {
                    push_raw_escape(out, e, &mut counts);
                    i += 2;
                    continue;
                }
                match e {
                    b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {
                        out.push(b);
                        out.push(e);
                        i += 2;
                    }
                    b'u' => {
                        if line.get(i + 2) == Some(&b'{') {
                            if let Some((c, len)) = unicode_escape_end(line, i) {
                                push_unicode_scalar(out, c);
                                counts.bad_escape += 1;
                                i += len;
                            } else {
                                keep_backslash(out, &mut counts);
                                i += 1;
                            }
                        } else if i + 6 <= n
                            && line[i + 2..i + 6].iter().all(|x| x.is_ascii_hexdigit())
                        {
                            out.extend_from_slice(&line[i..i + 6]);
                            i += 6;
                        } else {
                            keep_backslash(out, &mut counts);
                            i += 1;
                        }
                    }
                    b'U' => {
                        if let Some((c, len)) = unicode_escape_end(line, i) {
                            push_unicode_scalar(out, c);
                            counts.bad_escape += 1;
                            i += len;
                        } else {
                            keep_backslash(out, &mut counts);
                            i += 1;
                        }
                    }
                    b'\'' if q == b'\'' || q == b'`' => {
                        out.push(b'\'');
                        i += 2;
                    }
                    b'`' if q == b'`' => {
                        out.push(b'`');
                        i += 2;
                    }
                    b'\'' => {
                        out.push(b'\'');
                        counts.bad_escape += 1;
                        i += 2;
                    }
                    b'x' => {
                        let hi = line.get(i + 2).copied().and_then(hex_val);
                        let lo = line.get(i + 3).copied().and_then(hex_val);
                        if let (Some(hi), Some(lo)) = (hi, lo) {
                            push_hex_escape(out, (hi << 4) | lo);
                            counts.bad_escape += 1;
                            i += 4;
                        } else {
                            keep_backslash(out, &mut counts);
                            i += 1;
                        }
                    }
                    _ => {
                        keep_backslash(out, &mut counts);
                        i += 1;
                    }
                }
            } else if b == q && q == b'\'' && smart == 0 && apostrophe_is_content(line, i) {
                out.push(b'\'');
                counts.unescaped_quote += 1;
                i += 1;
            } else if b == q {
                if q == b'"' && smart == 0 {
                    let j = skip_ws_and_comments(line, i + 1);
                    let next_quote = line.get(j) == Some(&b'"');
                    let next_quote_closes = next_quote
                        && matches!(
                            line.get(skip_ws_and_comments(line, j + 1)),
                            None | Some(b',' | b'}' | b']' | b')' | b':')
                        );
                    let followed_by_string = next_quote && !next_quote_closes;
                    if !followed_by_string && !quote_ends_string(line, i, &stack, expect_key) {
                        out.extend_from_slice(b"\\\"");
                        counts.unescaped_quote += 1;
                        i += 1;
                        continue;
                    }
                }
                out.push(b'"');
                quote = None;
                raw = false;
                expect_key = false;
                i += 1;
            } else if (q == b'\'' || q == b'`') && b == b'"' {
                out.extend_from_slice(b"\\\"");
                i += 1;
            } else if b < 0x20 {
                push_control(out, b);
                counts.control_char += 1;
                i += 1;
            } else {
                out.push(b);
                i += 1;
            }
            continue;
        }
        if let Some(end) = shell_expansion_end(line, i) {
            out.extend_from_slice(&line[i..end]);
            i = end;
            continue;
        }
        if b == b'$' && line.get(i + 1) == Some(&b'\'') {
            if let Some(end) = shell_command_ansi_c_quote_end(line, i) {
                out.extend_from_slice(&line[i..end]);
                i = end;
                continue;
            }
        }
        if b == b'`' {
            if let Some(end) = shell_command_backtick_end(line, i) {
                out.extend_from_slice(&line[i..end]);
                i = end;
                continue;
            }
        }
        if b == b'\'' {
            if let Some(end) = shell_command_single_quote_end(line, i) {
                out.extend_from_slice(&line[i..end]);
                i = end;
                continue;
            }
        }
        if let Some((len, is_raw)) = string_prefix(line, i) {
            let quote_at = i + len;
            let shell_quote = match line[quote_at] {
                b'\'' => shell_command_single_quote_end(line, quote_at).is_some(),
                b'"' => shell_command_double_quote_end(line, quote_at).is_some(),
                _ => false,
            };
            if !shell_quote {
                let q = line[quote_at];
                out.push(b'"');
                quote = Some(q);
                raw = is_raw;
                if q == b'\'' {
                    counts.single_quote += 1;
                }
                counts.string_prefix += 1;
                i += len + 1;
                continue;
            }
        }
        if let Some(len) = unicode_space_len(line, i) {
            out.push(b' ');
            counts.unicode_space += 1;
            i += len;
            continue;
        }
        if let Some(end) = full_width_signed_non_finite_end(line, i) {
            out.extend_from_slice(b"null");
            counts.non_finite += 1;
            counts.full_width_number += 1;
            i = end;
            continue;
        }
        if let Some((ascii, len)) = full_width_numeric(line, i) {
            out.push(ascii);
            counts.full_width_number += 1;
            i += len;
            continue;
        }
        if b.is_ascii_alphabetic() && url_value_start(line, i) {
            if let Some(end) = url_like_end(line, i) {
                out.push(b'"');
                out.extend_from_slice(&line[i..end]);
                out.push(b'"');
                counts.unquoted_value += 1;
                expect_key = false;
                i = end;
                continue;
            }
        }
        match b {
            b'"' => {
                if let Some(end) = shell_command_double_quote_end(line, i) {
                    out.extend_from_slice(&line[i..end]);
                    i = end;
                    continue;
                }
                out.push(b);
                quote = Some(b'"');
                raw = false;
                i += 1;
            }
            b'\'' => {
                out.push(b'"');
                quote = Some(b'\'');
                raw = false;
                counts.single_quote += 1;
                i += 1;
            }
            b'`' => {
                out.push(b'"');
                quote = Some(b'`');
                raw = false;
                counts.template_string += 1;
                i += 1;
            }
            b'{' => {
                if let Some(end) = shell_brace_expansion_end(line, i) {
                    out.extend_from_slice(&line[i..end]);
                    i = end;
                    continue;
                }
                if let Some(end) = shell_command_end(line, i) {
                    out.extend_from_slice(&line[i..end]);
                    i = end;
                    continue;
                }
                out.push(b);
                stack.push(b'{');
                expect_key = true;
                i += 1;
            }
            b'[' => {
                if let Some(end) = shell_command_end(line, i) {
                    out.extend_from_slice(&line[i..end]);
                    i = end;
                    continue;
                }
                out.push(b);
                stack.push(b'[');
                expect_key = false;
                i += 1;
            }
            b'(' => {
                out.push(b);
                stack.push(b'(');
                expect_key = false;
                i += 1;
            }
            b')' => {
                out.push(b);
                stack.pop();
                expect_key = false;
                i += 1;
            }
            b'}' | b']' => {
                out.push(b);
                stack.pop();
                expect_key = false;
                i += 1;
            }
            b':' if (i == 0
                || matches!(
                    line[i - 1],
                    b' ' | b'\t' | b'\r' | b'\n' | b'[' | b'{' | b','
                ))
                && line.get(i + 1).is_some_and(|&c| {
                    matches!(c, b'"' | b'\'') || c.is_ascii_alphabetic() || c == b'_'
                }) =>
            {
                if matches!(line[i + 1], b'"' | b'\'') {
                    counts.ruby_symbol += 1;
                    i += 1;
                    continue;
                }
                let mut end = i + 1;
                while end < n && is_ident_char(line[end]) {
                    end += 1;
                }
                if matches!(line.get(end), Some(b'?' | b'!')) {
                    end += 1;
                }
                if line.get(end).is_none_or(|&c| !is_bare_word_char(c)) {
                    out.push(b'"');
                    out.extend_from_slice(&line[i + 1..end]);
                    out.push(b'"');
                    counts.ruby_symbol += 1;
                    i = end;
                    continue;
                }
                out.push(b);
                expect_key = false;
                i += 1;
            }
            b':' => {
                out.push(b);
                expect_key = false;
                i += 1;
            }
            b',' => {
                if shell_punctuation_in_command(line, i) {
                    out.push(b',');
                    expect_key = false;
                } else {
                    push_comma(line, i + 1, out, &mut counts, &stack, &mut expect_key);
                }
                i += 1;
            }
            b';' if matches!(stack.last(), Some(b'{' | b'[')) => {
                if shell_punctuation_in_command(line, i) {
                    out.push(b';');
                } else {
                    push_semicolon(line, i + 1, out, &mut counts, &stack, &mut expect_key);
                }
                i += 1;
            }
            b if expect_key
                && stack.last() == Some(&b'{')
                && (is_ident_start(b)
                    || b.is_ascii_digit()
                    || b == b'@'
                    || (b == b'-' && line.get(i + 1).is_some_and(|c| c.is_ascii_digit()))) =>
            {
                let mut end = i + 1;
                while end < n && is_bare_word_char(line[end]) {
                    end += 1;
                }
                let mut k = end;
                while k < n && matches!(line[k], b' ' | b'\t' | b'\r' | b'\n') {
                    k += 1;
                }
                if k < n && line[k] == b':' {
                    out.push(b'"');
                    out.extend_from_slice(&line[i..end]);
                    out.push(b'"');
                    counts.unquoted_key += 1;
                    expect_key = false;
                    i = end;
                } else {
                    out.push(b);
                    i += 1;
                }
            }
            _ if sql_comment_start(line, i) => {
                while out.last().is_some_and(|b| matches!(b, b' ' | b'\t')) {
                    out.pop();
                }
                counts.comment += 1;
                i = n;
            }
            b'-' | b'+' => {
                if let Some(end) = signed_non_finite_end(line, i) {
                    out.extend_from_slice(b"null");
                    counts.non_finite += 1;
                    i = end;
                } else {
                    out.push(b);
                    i += 1;
                }
            }
            _ if line[i..].starts_with(b"Infinity")
                && boundary_before(line, i)
                && boundary_after(line, i + 8) =>
            {
                out.extend_from_slice(b"null");
                counts.non_finite += 1;
                i += 8;
            }
            _ if line[i..].starts_with(b"NaN")
                && boundary_before(line, i)
                && boundary_after(line, i + 3) =>
            {
                out.extend_from_slice(b"null");
                counts.non_finite += 1;
                i += 3;
            }
            _ if line[i..].starts_with(b"inf")
                && boundary_before(line, i)
                && boundary_after(line, i + 3) =>
            {
                out.extend_from_slice(b"null");
                counts.non_finite += 1;
                i += 3;
            }
            _ if line[i..].starts_with(b"nan")
                && boundary_before(line, i)
                && boundary_after(line, i + 3) =>
            {
                out.extend_from_slice(b"null");
                counts.non_finite += 1;
                i += 3;
            }
            b'T' if line[i..].starts_with(b"TRUE")
                && boundary_before(line, i)
                && boundary_after(line, i + 4) =>
            {
                out.extend_from_slice(b"true");
                counts.sql_literal += 1;
                i += 4;
            }
            b'F' if line[i..].starts_with(b"FALSE")
                && boundary_before(line, i)
                && boundary_after(line, i + 5) =>
            {
                out.extend_from_slice(b"false");
                counts.sql_literal += 1;
                i += 5;
            }
            b'N' if line[i..].starts_with(b"NULL")
                && boundary_before(line, i)
                && boundary_after(line, i + 4) =>
            {
                out.extend_from_slice(b"null");
                counts.sql_literal += 1;
                i += 4;
            }
            b'T' if line[i..].starts_with(b"True")
                && boundary_before(line, i)
                && boundary_after(line, i + 4) =>
            {
                out.extend_from_slice(b"true");
                counts.python_literal += 1;
                i += 4;
            }
            b'F' if line[i..].starts_with(b"False")
                && boundary_before(line, i)
                && boundary_after(line, i + 5) =>
            {
                out.extend_from_slice(b"false");
                counts.python_literal += 1;
                i += 5;
            }
            b'N' if line[i..].starts_with(b"None")
                && boundary_before(line, i)
                && boundary_after(line, i + 4) =>
            {
                out.extend_from_slice(b"null");
                counts.python_literal += 1;
                i += 4;
            }
            b'n' if line[i..].starts_with(b"nil")
                && (i == 0 || !is_bare_word_char(line[i - 1]))
                && line.get(i + 3).is_none_or(|b| !is_bare_word_char(*b)) =>
            {
                out.extend_from_slice(b"null");
                counts.ruby_literal += 1;
                i += 3;
            }
            b'u' if line[i..].starts_with(b"undefined")
                && boundary_before(line, i)
                && boundary_after(line, i + 9) =>
            {
                out.extend_from_slice(b"null");
                counts.js_literal += 1;
                i += 9;
            }
            _ if !comment_attached_to_value(line, i)
                && !double_slash_path_start(line, i)
                && line[i..].starts_with(b"//") =>
            {
                while out.last().is_some_and(|b| matches!(b, b' ' | b'\t')) {
                    out.pop();
                }
                counts.comment += 1;
                i = n;
            }
            _ if !comment_attached_to_value(line, i)
                && !hash_value_start(line, i, &stack)
                && line[i] == b'#' =>
            {
                while out.last().is_some_and(|b| matches!(b, b' ' | b'\t')) {
                    out.pop();
                }
                counts.comment += 1;
                i = n;
            }
            _ if !comment_attached_to_value(line, i)
                && !hash_value_start(line, i, &stack)
                && line[i..].starts_with("＃".as_bytes()) =>
            {
                while out.last().is_some_and(|b| matches!(b, b' ' | b'\t')) {
                    out.pop();
                }
                counts.comment += 1;
                counts.full_width += 1;
                i = n;
            }
            _ if !comment_attached_to_value(line, i) && line[i..].starts_with(b"/*") => {
                if let Some(rel) = line[i + 2..].windows(2).position(|w| w == b"*/") {
                    counts.comment += 1;
                    i += 2 + rel + 2;
                } else {
                    out.extend_from_slice(b"/*");
                    i += 2;
                }
            }
            _ if line[i..].starts_with("：".as_bytes()) => {
                out.push(b':');
                counts.full_width += 1;
                expect_key = false;
                i += 3;
            }
            _ if line[i..].starts_with("＝".as_bytes()) => {
                out.push(b'=');
                counts.full_width += 1;
                i += 3;
            }
            _ if line[i..].starts_with("，".as_bytes()) => {
                counts.full_width += 1;
                push_comma(line, i + 3, out, &mut counts, &stack, &mut expect_key);
                i += 3;
            }
            _ if line[i..].starts_with("；".as_bytes()) => {
                if matches!(stack.last(), Some(b'{' | b'[')) {
                    push_semicolon(line, i + 3, out, &mut counts, &stack, &mut expect_key);
                } else {
                    out.push(b';');
                }
                counts.full_width += 1;
                i += 3;
            }
            _ if line[i..].starts_with("｛".as_bytes()) => {
                out.push(b'{');
                stack.push(b'{');
                expect_key = true;
                counts.full_width += 1;
                i += 3;
            }
            _ if line[i..].starts_with("｝".as_bytes()) => {
                out.push(b'}');
                stack.pop();
                expect_key = false;
                counts.full_width += 1;
                i += 3;
            }
            _ if line[i..].starts_with("［".as_bytes()) => {
                out.push(b'[');
                stack.push(b'[');
                expect_key = false;
                counts.full_width += 1;
                i += 3;
            }
            _ if line[i..].starts_with("］".as_bytes()) => {
                out.push(b']');
                stack.pop();
                expect_key = false;
                counts.full_width += 1;
                i += 3;
            }
            _ if line[i..].starts_with("（".as_bytes()) => {
                out.push(b'(');
                stack.push(b'(');
                expect_key = false;
                counts.full_width += 1;
                i += 3;
            }
            _ if line[i..].starts_with("）".as_bytes()) => {
                out.push(b')');
                stack.pop();
                expect_key = false;
                counts.full_width += 1;
                i += 3;
            }
            _ if line[i..].starts_with("“".as_bytes()) || line[i..].starts_with("”".as_bytes()) =>
            {
                out.push(b'"');
                quote = Some(b'"');
                smart = 1;
                counts.smart_quote += 1;
                i += 3;
            }
            _ if line[i..].starts_with("‘".as_bytes()) || line[i..].starts_with("’".as_bytes()) =>
            {
                out.push(b'"');
                quote = Some(b'\'');
                smart = 2;
                counts.smart_quote += 1;
                i += 3;
            }
            _ if line[i..].starts_with("＂".as_bytes()) => {
                out.push(b'"');
                quote = Some(b'"');
                smart = 3;
                counts.full_width += 1;
                i += 3;
            }
            _ if line[i..].starts_with("＇".as_bytes()) => {
                out.push(b'"');
                quote = Some(b'\'');
                smart = 4;
                counts.full_width += 1;
                i += 3;
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    if counts.comment > 0 {
        while out.last().is_some_and(|b| matches!(b, b' ' | b'\t')) {
            out.pop();
        }
    }
    if quote.is_none() {
        if matches!(stack.last(), Some(b'{' | b'[')) {
            if let Some(pos) = out.iter().rposition(|b| !matches!(b, b' ' | b'\t')) {
                if out[pos] == b',' {
                    out.remove(pos);
                    counts.trailing_comma += 1;
                }
            }
        }
        while let Some(&open) = stack.last() {
            let close = match open {
                b'{' => b'}',
                b'[' => b']',
                b'(' => b')',
                _ => break,
            };
            out.push(close);
            stack.pop();
            counts.missing_bracket += 1;
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding;
    use crate::file::{OpenMode, Source};
    use crate::index;
    use crate::text::TextBuf;
    use std::io::Write;
    use std::sync::Arc;
    use verilume_repair::progress::{CancelFlag, Counter, NoopProgress, Progress};

    fn buf(data: &[u8]) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let det = encoding::detect(&src.read(0..src.len()).unwrap(), true);
        let idx = index::build_blocking(&src, det.codec);
        let mut t = TextBuf::new(src, idx, det.codec);
        t.blocking = true;
        (f, t)
    }

    fn run(data: &[u8]) -> (Vec<u8>, FixReport) {
        run_opts(data, FixOptions::default())
    }

    fn run_opts(data: &[u8], options: FixOptions) -> (Vec<u8>, FixReport) {
        let (_f, t) = buf(data);
        let mut out = Vec::new();
        let r = fix_lines(&t, &mut out, options, &CancelFlag::new(), None)
            .unwrap()
            .unwrap();
        (out, r)
    }

    struct RecordingMeter {
        inner: Counter,
        totals: std::sync::Mutex<Vec<u64>>,
        done: std::sync::Mutex<Vec<u64>>,
    }

    impl RecordingMeter {
        fn new() -> Self {
            Self {
                inner: Counter::default(),
                totals: std::sync::Mutex::new(Vec::new()),
                done: std::sync::Mutex::new(Vec::new()),
            }
        }
    }

    impl Progress for RecordingMeter {
        fn set_total(&self, total: u64) {
            self.totals.lock().unwrap().push(total);
            self.inner.set_total(total);
        }
        fn set_done(&self, done: u64) {
            self.done.lock().unwrap().push(done);
            self.inner.set_done(done);
        }
        fn add(&self, n: u64) {
            self.inner.add(n);
        }
        fn done(&self) -> u64 {
            self.inner.done()
        }
        fn total(&self) -> u64 {
            self.inner.total()
        }
    }

    struct CancelOnProgress {
        inner: Counter,
        cancel: CancelFlag,
    }

    impl Progress for CancelOnProgress {
        fn set_total(&self, total: u64) {
            self.inner.set_total(total);
        }
        fn set_done(&self, done: u64) {
            self.inner.set_done(done);
            self.cancel.cancel();
        }
        fn add(&self, n: u64) {
            self.inner.add(n);
        }
        fn done(&self) -> u64 {
            self.inner.done()
        }
        fn total(&self) -> u64 {
            self.inner.total()
        }
    }

    #[test]
    fn progress_reports_bytes_and_does_not_change_the_result() {
        let input = b"{\"a\":1,}\n{\"b\": True}\n";
        let (_f, t) = buf(input);
        let mut silent_out = Vec::new();
        let silent = fix_lines(
            &t,
            &mut silent_out,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
        )
        .unwrap()
        .unwrap();
        let mut noop_out = Vec::new();
        let noop = fix_lines(
            &t,
            &mut noop_out,
            FixOptions::default(),
            &CancelFlag::new(),
            Some(&NoopProgress),
        )
        .unwrap()
        .unwrap();
        let recording = RecordingMeter::new();
        let mut reported_out = Vec::new();
        let reported = fix_lines(
            &t,
            &mut reported_out,
            FixOptions::default(),
            &CancelFlag::new(),
            Some(&recording),
        )
        .unwrap()
        .unwrap();
        assert_eq!(silent_out, noop_out);
        assert_eq!(silent_out, reported_out);
        assert_eq!(silent_out, b"{\"a\":1}\n{\"b\": true}\n");
        assert_eq!(format!("{silent:?}"), format!("{noop:?}"));
        assert_eq!(format!("{silent:?}"), format!("{reported:?}"));
        assert_eq!(*recording.totals.lock().unwrap(), vec![input.len() as u64]);
        let done = recording.done.lock().unwrap();
        assert_eq!(done.last().copied(), Some(input.len() as u64));
        assert_eq!(recording.total(), input.len() as u64);
        assert_eq!(recording.done(), input.len() as u64);
    }

    #[test]
    fn cancellation_between_records_stops_the_fix_without_a_report() {
        let input = b"{\"ok\":1}\n".repeat(8200);
        let (_f, t) = buf(&input);
        let cancel = CancelFlag::new();
        let progress = CancelOnProgress {
            inner: Counter::default(),
            cancel: cancel.clone(),
        };
        let mut out = Vec::new();
        let fixed = fix_lines(
            &t,
            &mut out,
            FixOptions::default(),
            &cancel,
            Some(&progress),
        )
        .unwrap();
        assert!(fixed.is_none(), "a cancelled run returns no report");
        assert!(cancel.is_cancelled());
        assert!(!out.is_empty(), "lines before the stop were emitted");
        assert!(out.len() < input.len());
    }

    #[test]
    fn quarantines_bad_lines_and_keeps_the_repaired_copy_clean() {
        let input = b"{\"a\":1,}\n{\"bad\": }\n{\"b\": True}\nnot json\n";
        let (_f, t) = buf(input);
        let (mut out, mut bad) = (Vec::new(), Vec::new());
        let r = fix_lines_with_quarantine(
            &t,
            &mut out,
            &mut bad,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"{\"a\":1}\n{\"b\": true}\n");
        let records: Vec<serde_json::Value> = std::str::from_utf8(&bad)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(records.len(), 2, "{}", String::from_utf8_lossy(&bad));
        assert_eq!(records[0]["line"], 2);
        assert_eq!(records[0]["at"], 9);
        assert_eq!(records[0]["text"], "{\"bad\": }");
        assert!(
            records[0]["message"]
                .as_str()
                .unwrap()
                .contains("a value is missing after the key"),
            "{}",
            records[0]["message"]
        );
        assert_eq!(records[1]["line"], 4);
        assert_eq!(records[1]["at"], 31);
        assert_eq!(records[1]["text"], "not json");
        assert!(!records[1]["message"].as_str().unwrap().is_empty());
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 0, 2, 2));
        assert_eq!(r.problems.len(), 2);
        // A file whose only line is bad becomes empty and still leaves that line in quarantine.
        let (_f, t) = buf(b"{\"bad\": }\n");
        let (mut out, mut bad) = (Vec::new(), Vec::new());
        let r = fix_lines_with_quarantine(
            &t,
            &mut out,
            &mut bad,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"");
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (1, 0, 0, 1));
        assert_eq!(bad.iter().filter(|b| **b == b'\n').count(), 1);
    }

    #[test]
    fn fixes_common_dirt_and_reports_counts() {
        let input = concat!(
            "{\"a\":1,}\n",
            "[1, 2,]\n",
            "{\"a\": True, \"b\": False, \"c\": None, \"d\": NaN, \"e\": Infinity, \
             \"f\": -Infinity}\n",
            "{\"s\": \"raw\ttab \\x41 and \\'q\\'\"}\n",
            "{\"ok\": \"already fine\"}\n",
            "\n",
            "\u{feff}{\"k\":1}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "{\"a\":1}\n",
                "[1, 2]\n",
                "{\"a\": true, \"b\": false, \"c\": null, \"d\": null, \"e\": null, \
                 \"f\": null}\n",
                "{\"s\": \"raw\\ttab A and 'q'\"}\n",
                "{\"ok\": \"already fine\"}\n",
                "\n",
                "{\"k\":1}\n",
            )
        );
        assert_eq!(r.lines, 6);
        assert_eq!(r.valid, 1);
        assert_eq!(r.repaired, 5);
        assert_eq!(r.unrepaired, 0);
        assert_eq!(
            r.fixes,
            FixCounts {
                trailing_comma: 2,
                duplicate_comma: 0,
                trailing_semicolon: 0,
                semicolon_separator: 0,
                leading_separator: 0,
                missing_comma: 0,
                missing_colon: 0,
                missing_bracket: 0,
                equals_separator: 0,
                python_literal: 3,
                js_literal: 0,
                sql_literal: 0,
                ruby_literal: 0,
                ruby_symbol: 0,
                non_finite: 3,
                number_syntax: 0,
                single_quote: 0,
                template_string: 0,
                string_prefix: 0,
                smart_quote: 0,
                full_width: 0,
                full_width_number: 0,
                unicode_space: 0,
                unescaped_quote: 0,
                comment: 0,
                unwrapped: 0,
                unquoted_key: 0,
                unquoted_value: 0,
                control_char: 1,
                bad_escape: 3,
                bom: 1,
            }
        );
        assert!(r.problems.is_empty());
        assert_eq!(
            r.summary(),
            "lines: 6 (already valid 1, repaired 5, unrepaired 0)"
        );
        assert_eq!(
            r.fixes.detail(),
            "trailing comma 2, python literal 3, non-finite 3, control character 1, \
             bad escape 3, BOM 1"
        );
    }

    #[test]
    fn hex_escapes_become_json_escapes_or_characters() {
        let (out, r) = run(br#"{"s":"\x27 \x0a \xff"}"#);
        assert_eq!(String::from_utf8(out).unwrap(), r#"{"s":"' \n \u00ff"}"#);
        assert_eq!(
            (
                r.repaired,
                r.unrepaired,
                r.fixes.bad_escape,
                r.fixes.total()
            ),
            (1, 0, 3, 3)
        );
        let (out, r) = run(br#"{"s":"\x22\x5c"}"#);
        assert_eq!(String::from_utf8(out).unwrap(), r#"{"s":"\"\\"}"#);
        assert_eq!(r.fixes.bad_escape, 2);
    }

    #[test]
    fn long_unicode_escapes_become_characters() {
        let input = concat!(
            r#"{"a": "\U0001F600"}"#,
            "\n",
            r#"{"a": "\u{1F600}"}"#,
            "\n",
            r#"{"a": "\u{41}\u{000042}"}"#,
            "\n",
            r#"{"a": "\U00000022\U0000005c"}"#,
            "\n",
            r#"{"a": "\U0000000a\u{9}"}"#,
            "\n",
            r#"{"a": "\U00110000\u{D800}\u{1234567}\u{}"}"#,
            "\n",
            r#"{"a": "\\U0001F600"}"#,
            "\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": \"😀\"}\n",
                "{\"a\": \"😀\"}\n",
                "{\"a\": \"AB\"}\n",
                r#"{"a": "\"\\"}"#,
                "\n",
                r#"{"a": "\n\t"}"#,
                "\n",
                r#"{"a": "\\U00110000\\u{D800}\\u{1234567}\\u{}"}"#,
                "\n",
                r#"{"a": "\\U0001F600"}"#,
                "\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 1, 6, 0));
        assert_eq!(r.fixes.bad_escape, 12);
        assert!(
            r.fixes.detail().contains("bad escape 12"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unknown_and_incomplete_escapes_keep_their_backslash() {
        let input = concat!(
            "{\"text\": \"root\\alpha\\omega\\gamma\"}\n",
            "{\"re\": \"\\d+\\w?\"}\n",
            "{\"u\": \"\\u12\"}\n",
            "{\"u\": \"\\u12x4\"}\n",
            "{\"x\": \"\\xZZ\"}\n",
            "{\"q\": \"\\q\"}\n",
            "{\"ok\": \"root\\\\alpha\\\\omega\\\\gamma\"}\n",
            "{\"uok\": \"\\u0041\"}\n",
            "{\"broken\": \"\\q\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "{\"text\": \"root\\\\alpha\\\\omega\\\\gamma\"}\n",
                "{\"re\": \"\\\\d+\\\\w?\"}\n",
                "{\"u\": \"\\\\u12\"}\n",
                "{\"u\": \"\\\\u12x4\"}\n",
                "{\"x\": \"\\\\xZZ\"}\n",
                "{\"q\": \"\\\\q\"}\n",
                "{\"ok\": \"root\\\\alpha\\\\omega\\\\gamma\"}\n",
                "{\"uok\": \"\\u0041\"}\n",
                "{\"broken\": \"\\q\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (9, 2, 6, 1));
        assert_eq!(r.fixes.bad_escape, 9);
        assert!(
            r.fixes.detail().contains("bad escape 9"),
            "{}",
            r.fixes.detail()
        );
    }

    #[test]
    fn unicode_bare_keys_and_values_become_strings() {
        let input = concat!(
            "{姓名: 张三, 城市: 北京}\n",
            "{名称：值}\n",
            "[你好, 世界]\n",
            "{\"姓名\": \"张三\"}\n",
            "{café: naïve}\n",
            "{emoji: 😀}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"姓名\": \"张三\", \"城市\": \"北京\"}\n",
                "{\"名称\":\"值\"}\n",
                "[\"你好\", \"世界\"]\n",
                "{\"姓名\": \"张三\"}\n",
                "{\"café\": \"naïve\"}\n",
                "{emoji: 😀}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 4, 1));
        assert_eq!(r.fixes.unquoted_key, 4);
        assert_eq!(r.fixes.unquoted_value, 6);
        assert_eq!(r.fixes.full_width, 1);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (6, 5, 0, 1)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn bare_word_values_inside_containers_become_strings() {
        let input = concat!(
            "{\"role\": assistant, \"status\": active}\n",
            "{role: assistant, content: hello}\n",
            "{\"a\": yes, \"b\": no}\n",
            "[foo, bar]\n",
            "{\"a\": hello \"b\": 2}\n",
            "{\"a\": [foo bar]}\n",
            "{\"a\": \"ok\"}\n",
            "{\"a\": hello world}\n",
            "[truefalse]\n",
            "{\"a\": True, \"b\": None}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"role\": \"assistant\", \"status\": \"active\"}\n",
                "{\"role\": \"assistant\", \"content\": \"hello\"}\n",
                "{\"a\": \"yes\", \"b\": \"no\"}\n",
                "[\"foo\", \"bar\"]\n",
                "{\"a\": \"hello\", \"b\": 2}\n",
                "{\"a\": [\"foo\", \"bar\"]}\n",
                "{\"a\": \"ok\"}\n",
                "{\"a\": \"hello world\"}\n",
                "[truefalse]\n",
                "{\"a\": true, \"b\": null}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 1, 8, 1));
        assert_eq!(r.fixes.missing_comma, 2);
        assert_eq!(r.fixes.python_literal, 2);
        assert_eq!(r.fixes.unquoted_key, 2);
        assert!(
            r.fixes.detail().contains("unquoted value 12"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 1));
        assert_eq!(r2.fixes.missing_comma, 0);
    }

    #[test]
    fn unquoted_multiword_values_become_strings() {
        let input = concat!(
            "{\"msg\": hello world}\n",
            "{\"name\": John Doe, \"city\": New York}\n",
            "{\"words\": hello   world, \"n\": 2}\n",
            "[hello world, foo-bar]\n",
            "{text: Hello World, n: 1}\n",
            "{\"a\": hello/world}\n",
            "{\"a\": 1 2}\n",
            "{\"s\": \"hello world\"}\n",
            "{\"a\": hello world \"b\": 2}\n",
            "{\"sep\": hello\tworld}\n",
            "{\"a\": true story}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"msg\": \"hello world\"}\n",
                "{\"name\": \"John Doe\", \"city\": \"New York\"}\n",
                "{\"words\": \"hello   world\", \"n\": 2}\n",
                "[\"hello\", \"world\", \"foo-bar\"]\n",
                "{\"text\": \"Hello World\", \"n\": 1}\n",
                "{\"a\": \"hello/world\"}\n",
                "{\"a\": 1 2}\n",
                "{\"s\": \"hello world\"}\n",
                "{\"a\": \"hello world\", \"b\": 2}\n",
                "{\"sep\": \"hello\\tworld\"}\n",
                "{\"a\": true story}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 1, 8, 2));
        assert_eq!(r.fixes.unquoted_value, 11);
        assert_eq!(r.fixes.missing_comma, 2);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 2));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_bare_values_with_inner_apostrophes_become_strings() {
        let input = concat!(
            "{\"name\": O'Brien}\n",
            "{\"msg\": don't stop}\n",
            "{\"team\": O'Brien and Sons}\n",
            "{\"a\": O'Brien's, \"b\": can't}\n",
            "[O'Brien, don't]\n",
            "{\"quoted\": 'it's fine'}\n",
            "{\"bad\": foo'}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"name\": \"O'Brien\"}\n",
                "{\"msg\": \"don't stop\"}\n",
                "{\"team\": \"O'Brien and Sons\"}\n",
                "{\"a\": \"O'Brien's\", \"b\": \"can't\"}\n",
                "[\"O'Brien\", \"don't\"]\n",
                "{\"quoted\": \"it's fine\"}\n",
                "{\"bad\": foo'}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 0, 6, 1));
        assert_eq!(r.fixes.unquoted_value, 7);
        assert_eq!(r.fixes.single_quote, 1);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_multiword_keys_become_strings() {
        let input = concat!(
            "{first name: John Doe}\n",
            "{first name : John}\n",
            "{\"x\": 1, first name: John}\n",
            "{user name: O'Brien, id: 2}\n",
            "{first name: hello world, last name: Doe}\n",
            "{first name}\n",
            "{a b: 1, c d: 2}\n",
            "{first name John}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"first name\": \"John Doe\"}\n",
                "{\"first name\" : \"John\"}\n",
                "{\"x\": 1, \"first name\": \"John\"}\n",
                "{\"user name\": \"O'Brien\", \"id\": 2}\n",
                "{\"first name\": \"hello world\", \"last name\": \"Doe\"}\n",
                "{\"first\": \"name\"}\n",
                "{\"a b\": 1, \"c d\": 2}\n",
                "{\"first\": \"name John\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_key, 11);
        assert_eq!(r.fixes.unquoted_value, 8);
        assert_eq!(r.fixes.missing_colon, 2);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_dates_times_and_uuids_become_strings() {
        let input = concat!(
            "{\"d\": 2024-01-01, \"ts\": 2024-01-01T12:30:00Z}\n",
            "{\"id\": 550e8400-e29b-41d4-a716-446655440000, \"t\": 12:30:00}\n",
            "{\"offset\": 2024-01-01T12:30:00+08:00, \"f\": 12:30:00.123}\n",
            "[2024-01-01]\n",
            "{\"s\": \"2024-01-01\", \"n\": 1.2.3}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"d\": \"2024-01-01\", \"ts\": \"2024-01-01T12:30:00Z\"}\n",
                "{\"id\": \"550e8400-e29b-41d4-a716-446655440000\", \"t\": \"12:30:00\"}\n",
                "{\"offset\": \"2024-01-01T12:30:00+08:00\", \"f\": \"12:30:00.123\"}\n",
                "[\"2024-01-01\"]\n",
                "{\"s\": \"2024-01-01\", \"n\": 1.2.3}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 0, 4, 1));
        assert_eq!(r.fixes.unquoted_value, 7);
        assert!(
            r.fixes.detail().contains("unquoted value 7"),
            "{}",
            r.fixes.detail()
        );
        assert_eq!(r.problems.len(), 1);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 1));
        assert_eq!(r2.fixes.unquoted_value, 0);
    }

    #[test]
    fn unquoted_network_addresses_become_strings() {
        let input = concat!(
            "{\"ip\": 192.168.1.1, \"gateway\": 10.0.0.1}\n",
            "{\"mac\": aa:bb:cc:dd:ee:ff, \"upper\": AA:BB:CC:DD:EE:FF}\n",
            "{\"v6\": fe80::1, \"full\": 2001:db8::8a2e:370:7334}\n",
            "[192.168.0.1, ::1, fe80::1]\n",
            "{\"s\": \"192.168.1.1\", \"n\": 1.2}\n",
            "{\"bad\": 1.2.3}\n",
            "{\"pair\": aa:bb}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"ip\": \"192.168.1.1\", \"gateway\": \"10.0.0.1\"}\n",
                "{\"mac\": \"aa:bb:cc:dd:ee:ff\", \"upper\": \"AA:BB:CC:DD:EE:FF\"}\n",
                "{\"v6\": \"fe80::1\", \"full\": \"2001:db8::8a2e:370:7334\"}\n",
                "[\"192.168.0.1\", \"::1\", \"fe80::1\"]\n",
                "{\"s\": \"192.168.1.1\", \"n\": 1.2}\n",
                "{\"bad\": 1.2.3}\n",
                "{\"pair\": aa:bb}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 1, 4, 2));
        assert_eq!(r.fixes.unquoted_value, 9);
        assert!(
            r.fixes.detail().contains("unquoted value 9"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (7, 5, 0, 2)
        );
        assert_eq!(r2.fixes.unquoted_value, 0);
    }

    #[test]
    fn unquoted_host_ports_become_strings() {
        let input = concat!(
            "{\"host\": localhost:8080, \"db\": db.internal:5432}\n",
            "{\"cache\": redis:6379, \"svc\": my-service:9000}\n",
            "[api.example.com:443, 10.0.0.1:8080]\n",
            "{\"quoted\": \"localhost:8080\", \"n\": 1}\n",
            "{\"bad\": foo:bar, \"big\": host:70000, \"space\": host: 8080}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"host\": \"localhost:8080\", \"db\": \"db.internal:5432\"}\n",
                "{\"cache\": \"redis:6379\", \"svc\": \"my-service:9000\"}\n",
                "[\"api.example.com:443\", \"10.0.0.1:8080\"]\n",
                "{\"quoted\": \"localhost:8080\", \"n\": 1}\n",
                "{\"bad\": foo:bar, \"big\": host:70000, \"space\": host: 8080}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 1, 3, 1));
        assert_eq!(r.fixes.unquoted_value, 6);
        assert!(
            r.fixes.detail().contains("unquoted value 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_schemeless_endpoints_become_strings() {
        let input = concat!(
            "{\"get\": api.example.com/v1/users}\n",
            "{\"health\": localhost:8080/health}\n",
            "{\"metrics\": db.internal:5432/metrics}\n",
            "{\"items\": [example.org/a/b, service.local/status]}\n",
            "{\"query\": api.example.com/v1/items?page=1&limit=10}\n",
            "{\"quoted\": \"localhost:8080/health\", \"n\": 1}\n",
            "{url: example.com/home}\n",
            "{\"plain\": example/status}\n",
            "{\"badport\": localhost:70000/x}\n",
            "{\"bare\": api.example.com}\n",
            "{\"empty\": api.example.com/}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"get\": \"api.example.com/v1/users\"}\n",
                "{\"health\": \"localhost:8080/health\"}\n",
                "{\"metrics\": \"db.internal:5432/metrics\"}\n",
                "{\"items\": [\"example.org/a/b\", \"service.local/status\"]}\n",
                "{\"query\": \"api.example.com/v1/items?page=1&limit=10\"}\n",
                "{\"quoted\": \"localhost:8080/health\", \"n\": 1}\n",
                "{\"url\": \"example.com/home\"}\n",
                "{\"plain\": \"example/status\"}\n",
                "{\"badport\": localhost:70000/x}\n",
                "{\"bare\": \"api.example.com\"}\n",
                "{\"empty\": api.example.com/}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 1, 8, 2));
        assert_eq!(r.fixes.unquoted_value, 9);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 9"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 2));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_durations_and_sizes_become_strings() {
        let input = concat!(
            "{\"latency\": 12ms, \"took\": 1.5s, \"wait\": 350µs, \"delta\": -12ms}\n",
            "{\"cpu\": 250ns, \"ttl\": 2h, \"greek\": 90μs}\n",
            "{\"size\": 10KB, \"mem\": 1.5MB, \"disk\": 2GiB, \"small\": 512B}\n",
            "[4us, 1MiB, 10KB]\n",
            "{\"quoted\": \"12ms\", \"n\": 10}\n",
            "{latency: 5s}\n",
            "{\"badunit\": 12msx, \"space\": 12 ms, \"bare\": 12}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"latency\": \"12ms\", \"took\": \"1.5s\", \"wait\": \"350µs\", ",
                "\"delta\": \"-12ms\"}\n",
                "{\"cpu\": \"250ns\", \"ttl\": \"2h\", \"greek\": \"90μs\"}\n",
                "{\"size\": \"10KB\", \"mem\": \"1.5MB\", \"disk\": \"2GiB\", ",
                "\"small\": \"512B\"}\n",
                "[\"4us\", \"1MiB\", \"10KB\"]\n",
                "{\"quoted\": \"12ms\", \"n\": 10}\n",
                "{\"latency\": \"5s\"}\n",
                "{\"badunit\": 12msx, \"space\": 12 ms, \"bare\": 12}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 1, 5, 1));
        assert_eq!(r.fixes.unquoted_value, 15);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 15"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn spaced_duration_phrases_become_strings() {
        let input = concat!(
            "{\"duration\": 5 minutes}\n",
            "{\"ttl\": 30 days, \"retry\": 2 hours}\n",
            "{\"short\": 500 ms, \"up\": 5s}\n",
            "{\"ago\": 2 days ago, \"mins\": 10 MINUTES}\n",
            "[15 minutes, 1.5 secs]\n",
            "{wait: 3 hrs}\n",
            "{\"quoted\": \"5 minutes\", \"n\": 5}\n",
            "{\"missing\": 5 min b: 2}\n",
            "{\"word\": 5 minutesx, \"bare\": 5}\n",
            "{\"colon\": 5 min: 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"duration\": \"5 minutes\"}\n",
                "{\"ttl\": \"30 days\", \"retry\": \"2 hours\"}\n",
                "{\"short\": \"500 ms\", \"up\": \"5s\"}\n",
                "{\"ago\": \"2 days ago\", \"mins\": \"10 MINUTES\"}\n",
                "[\"15 minutes\", \"1.5 secs\"]\n",
                "{\"wait\": \"3 hrs\"}\n",
                "{\"quoted\": \"5 minutes\", \"n\": 5}\n",
                "{\"missing\": \"5 min\", \"b\": 2}\n",
                "{\"word\": 5 minutesx, \"bare\": 5}\n",
                "{\"colon\": 5, \"min\": 2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 1, 8, 1));
        assert_eq!(r.fixes.unquoted_value, 11);
        assert_eq!(r.fixes.unquoted_key, 3);
        assert_eq!(r.fixes.missing_comma, 2);
        assert!(
            r.fixes.detail().contains("unquoted value 11"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn spaced_units_and_sizes_become_strings() {
        let input = concat!(
            "{\"temp\": 30 °C, \"cold\": -5 °C, \"f\": 98.6 °F}\n",
            "{\"speed\": 60 mph, \"power\": 100 W, \"freq\": 60 Hz}\n",
            "{\"mass\": 10 kg, \"dist\": 5 km, \"vol\": 5 V}\n",
            "{\"size\": 10 KB, \"mem\": 1.5 MB, \"disk\": 2 GiB}\n",
            "{\"rate\": 50 Mbps, \"pressure\": 101 kPa}\n",
            "[30 °C, 10 KB, 1920x1080]\n",
            "{latency: 5s}\n",
            "{\"quoted\": \"30 °C\", \"n\": 5}\n",
            "{\"missing\": 5 kg b: 2}\n",
            "{\"bad\": 30°Cx, \"bare\": 30}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"temp\": \"30 °C\", \"cold\": \"-5 °C\", \"f\": \"98.6 °F\"}\n",
                "{\"speed\": \"60 mph\", \"power\": \"100 W\", \"freq\": \"60 Hz\"}\n",
                "{\"mass\": \"10 kg\", \"dist\": \"5 km\", \"vol\": \"5 V\"}\n",
                "{\"size\": \"10 KB\", \"mem\": \"1.5 MB\", \"disk\": \"2 GiB\"}\n",
                "{\"rate\": \"50 Mbps\", \"pressure\": \"101 kPa\"}\n",
                "[\"30 °C\", \"10 KB\", \"1920x1080\"]\n",
                "{\"latency\": \"5s\"}\n",
                "{\"quoted\": \"30 °C\", \"n\": 5}\n",
                "{\"missing\": \"5 kg\", \"b\": 2}\n",
                "{\"bad\": 30°Cx, \"bare\": 30}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 1, 8, 1));
        assert_eq!(r.fixes.unquoted_value, 19);
        assert_eq!(r.fixes.unquoted_key, 2);
        assert_eq!(r.fixes.missing_comma, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 19"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_commands_with_flags_and_paths_become_strings() {
        let input = concat!(
            "{\"cmd\": kill -9 1234}\n",
            "{\"cmd\": kill -9 1234, \"ok\": true}\n",
            "{\"cmd\": git status --short}\n",
            "{\"cmd\": npm run build -- --watch}\n",
            "{\"cmd\": python script.py --flag value}\n",
            "{\"cmd\": ls -la /tmp}\n",
            "{\"cmd\": rm -rf /tmp/x}\n",
            "{\"cmd\": grep -r foo /var/log}\n",
            "{\"cmd\": curl -s https://example.com}\n",
            "{\"cmd\": chmod +x script.sh}\n",
            "{\"cmd\": docker run -it ubuntu bash}\n",
            "{\"cmd\": sudo -u root ls -la /tmp}\n",
            "{\"cmd\": /bin/ls -la /tmp}\n",
            "{\"cmd\": grep -rn \"foo bar\" /tmp}\n",
            "{\"cmd\": cat file.txt | sort | uniq -c}\n",
            "{\"cmd\": echo hi > /tmp/out.txt}\n",
            "{\"cmd\": echo a && echo b}\n",
            "{\"cmd\": echo a || echo b}\n",
            "{\"cmd\": FOO=bar npm test}\n",
            "{\"cmd\": ./script.sh --flag}\n",
            "{\"cmd\": ~/bin/run -v}\n",
            "{\"cmd\": echo \"hi there\"}\n",
            "{\"cmd\": echo \"hi there\", \"ok\": true}\n",
            "{\"cmd\": ls -la \"ok\": true}\n",
            "{\"cmd\": echo \"hi\" --flag}\n",
            "{\"cmd\": echo hello world}\n",
            "{\"cmd\": npm test}\n",
            "{\"cmd\": \"sudo apt-get update\"}\n",
            "{\"msg\": hello world}\n",
            "{\"a\": foo b: 2}\n",
            "{\"a\": true story}\n",
            "{\"a\": 1} -- trailing note\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"kill -9 1234\"}\n",
                "{\"cmd\": \"kill -9 1234\", \"ok\": true}\n",
                "{\"cmd\": \"git status --short\"}\n",
                "{\"cmd\": \"npm run build -- --watch\"}\n",
                "{\"cmd\": \"python script.py --flag value\"}\n",
                "{\"cmd\": \"ls -la /tmp\"}\n",
                "{\"cmd\": \"rm -rf /tmp/x\"}\n",
                "{\"cmd\": \"grep -r foo /var/log\"}\n",
                "{\"cmd\": \"curl -s https://example.com\"}\n",
                "{\"cmd\": \"chmod +x script.sh\"}\n",
                "{\"cmd\": \"docker run -it ubuntu bash\"}\n",
                "{\"cmd\": \"sudo -u root ls -la /tmp\"}\n",
                "{\"cmd\": \"/bin/ls -la /tmp\"}\n",
                "{\"cmd\": \"grep -rn \\\"foo bar\\\" /tmp\"}\n",
                "{\"cmd\": \"cat file.txt | sort | uniq -c\"}\n",
                "{\"cmd\": \"echo hi > /tmp/out.txt\"}\n",
                "{\"cmd\": \"echo a && echo b\"}\n",
                "{\"cmd\": \"echo a || echo b\"}\n",
                "{\"cmd\": \"FOO=bar npm test\"}\n",
                "{\"cmd\": \"./script.sh --flag\"}\n",
                "{\"cmd\": \"~/bin/run -v\"}\n",
                "{\"cmd\": \"echo \\\"hi there\\\"\"}\n",
                "{\"cmd\": \"echo \\\"hi there\\\"\", \"ok\": true}\n",
                "{\"cmd\": \"ls -la\", \"ok\": true}\n",
                "{\"cmd\": \"echo \\\"hi\\\" --flag\"}\n",
                "{\"cmd\": \"echo hello world\"}\n",
                "{\"cmd\": \"npm test\"}\n",
                "{\"cmd\": \"sudo apt-get update\"}\n",
                "{\"msg\": \"hello world\"}\n",
                "{\"a\": \"foo\", \"b\": 2}\n",
                "{\"a\": true story}\n",
                "{\"a\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (32, 1, 30, 1));
        assert_eq!(r.fixes.unquoted_value, 29);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert_eq!(r.fixes.missing_comma, 2);
        assert_eq!(r.fixes.comment, 1);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (31, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_double_dash_separators_stay_in_commands() {
        let input = concat!(
            "{\"url\": https://example.com -- trailing note}\n",
            "{\"note\": hello -- comment}\n",
            "{\"cmd\": git checkout -- file.txt}\n",
            "{\"cmd\": git diff -- README.md}\n",
            "{\"cmd\": git diff --stat -- src/main.rs}\n",
            "{\"cmd\": echo hello -- comment}\n",
            "{\"cmd\": echo \"hello world\" -- comment}\n",
            "{\"cmd\": ls -la -- /tmp}\n",
            "{\"cmd\": tar -xvf archive.tar -- directory}\n",
            "{\"cmd\": echo \"hi\" -- comment}\n",
            "{\"a\": 1} -- trailing note\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"url\": \"https://example.com\"}\n",
                "{\"note\": \"hello\"}\n",
                "{\"cmd\": \"git checkout -- file.txt\"}\n",
                "{\"cmd\": \"git diff -- README.md\"}\n",
                "{\"cmd\": \"git diff --stat -- src/main.rs\"}\n",
                "{\"cmd\": \"echo hello -- comment\"}\n",
                "{\"cmd\": \"echo \\\"hello world\\\" -- comment\"}\n",
                "{\"cmd\": \"ls -la -- /tmp\"}\n",
                "{\"cmd\": \"tar -xvf archive.tar -- directory\"}\n",
                "{\"cmd\": \"echo \\\"hi\\\" -- comment\"}\n",
                "{\"a\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 0, 11, 0));
        assert_eq!(r.fixes.unquoted_value, 10);
        assert_eq!(r.fixes.comment, 3);
        assert_eq!(r.fixes.missing_bracket, 2);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (11, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn trailing_double_dash_in_shell_commands_stays_whole() {
        let input = concat!(
            "{\"cmd\": ls --}\n",
            "{\"cmd\": git log --}\n",
            "{\"cmd\": echo --}\n",
            "{\"cmd\": ls -- \"file\"}\n",
            "{\"cmd\": ls -- /tmp}\n",
            "{\"cmd\": tar -- directory}\n",
            "{\"cmd\": ls --, \"ok\": true}\n",
            "{\"cmd\": ./deploy.sh -- prod}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"ls --\"}\n",
                "{\"cmd\": \"git log --\"}\n",
                "{\"cmd\": \"echo --\"}\n",
                "{\"cmd\": \"ls -- \\\"file\\\"\"}\n",
                "{\"cmd\": \"ls -- /tmp\"}\n",
                "{\"cmd\": \"tar -- directory\"}\n",
                "{\"cmd\": \"ls --\", \"ok\": true}\n",
                "{\"cmd\": \"./deploy.sh -- prod\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        assert_eq!(r.fixes.comment, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn semicolons_inside_shell_commands_stay_in_the_command() {
        let input = concat!(
            "{\"cmd\": echo a; echo b}\n",
            "{\"cmd\": echo a;echo b}\n",
            "{\"cmd\": cd /tmp; ls -la}\n",
            "{\"cmd\": echo a && echo b; echo c}\n",
            "{\"cmd\": echo a; echo b, \"ok\": true}\n",
            "{\"cmd\": echo \"a;b\"}\n",
            "{\"cmd\": echo 'a;b'}\n",
            "{\"cmd\": for i in 1 2; do echo $i; done}\n",
            "{\"cmd\": if true; then echo ok; fi}\n",
            "{\"cmd\": pwd; ls -la}\n",
            "{\"cmd\": echo a; \"next\": 1}\n",
            "{\"a\": foo; b: 2}\n",
            "{\"a\": 1; \"b\": 2}\n",
            "{\"cmd\": echo a;}\n",
            "[echo a; echo b]\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo a; echo b\"}\n",
                "{\"cmd\": \"echo a;echo b\"}\n",
                "{\"cmd\": \"cd /tmp; ls -la\"}\n",
                "{\"cmd\": \"echo a && echo b; echo c\"}\n",
                "{\"cmd\": \"echo a; echo b\", \"ok\": true}\n",
                "{\"cmd\": \"echo \\\"a;b\\\"\"}\n",
                "{\"cmd\": \"echo 'a;b'\"}\n",
                "{\"cmd\": \"for i in 1 2; do echo $i; done\"}\n",
                "{\"cmd\": \"if true; then echo ok; fi\"}\n",
                "{\"cmd\": \"pwd; ls -la\"}\n",
                "{\"cmd\": \"echo a\", \"next\": 1}\n",
                "{\"a\": \"foo\", \"b\": 2}\n",
                "{\"a\": 1, \"b\": 2}\n",
                "{\"cmd\": \"echo a\"}\n",
                "[\"echo a; echo b\"]\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (15, 0, 15, 0));
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (15, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_substitutions_and_expansions_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo $(date)}\n",
            "{\"cmd\": echo $(date +%Y-%m-%d)}\n",
            "{\"cmd\": echo $(echo $(date))}\n",
            "{\"cmd\": echo $(git log --oneline | head -5)}\n",
            "{\"cmd\": echo \"$(date)\"}\n",
            "{\"cmd\": echo ${HOME}/bin}\n",
            "{\"cmd\": echo ${HOME:-/tmp}}\n",
            "{\"cmd\": echo ${A:-${B}}}\n",
            "{\"cmd\": diff <(sort a) <(sort b)}\n",
            "{\"cmd\": cat <(ls) | wc -l}\n",
            "{\"cmd\": tee >(wc -l) file.txt}\n",
            "{\"cmd\": echo $(printf \"%s\" hi)}\n",
            "{\"cmd\": echo $((1 + 2))}\n",
            "{\"cmd\": export PATH=$(pwd)/bin:$PATH}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo $(date)\"}\n",
                "{\"cmd\": \"echo $(date +%Y-%m-%d)\"}\n",
                "{\"cmd\": \"echo $(echo $(date))\"}\n",
                "{\"cmd\": \"echo $(git log --oneline | head -5)\"}\n",
                "{\"cmd\": \"echo \\\"$(date)\\\"\"}\n",
                "{\"cmd\": \"echo ${HOME}/bin\"}\n",
                "{\"cmd\": \"echo ${HOME:-/tmp}\"}\n",
                "{\"cmd\": \"echo ${A:-${B}}\"}\n",
                "{\"cmd\": \"diff <(sort a) <(sort b)\"}\n",
                "{\"cmd\": \"cat <(ls) | wc -l\"}\n",
                "{\"cmd\": \"tee >(wc -l) file.txt\"}\n",
                "{\"cmd\": \"echo $(printf \\\"%s\\\" hi)\"}\n",
                "{\"cmd\": \"echo $((1 + 2))\"}\n",
                "{\"cmd\": \"export PATH=$(pwd)/bin:$PATH\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (14, 0, 14, 0));
        assert_eq!(r.fixes.unquoted_value, 14);
        assert_eq!(r.fixes.template_string, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (14, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_backtick_substitutions_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo `date`}\n",
            "{\"cmd\": echo `date +%Y-%m-%d`}\n",
            "{\"cmd\": echo `git log --oneline | head -5`}\n",
            "{\"cmd\": echo \"prefix `date` suffix\"}\n",
            "{\"cmd\": echo pre`date`post}\n",
            "{\"cmd\": echo `printf \"%s\" hi`}\n",
            "{\"cmd\": echo `date`; echo done}\n",
            "{\"tpl\": `x=${name}`}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo `date`\"}\n",
                "{\"cmd\": \"echo `date +%Y-%m-%d`\"}\n",
                "{\"cmd\": \"echo `git log --oneline | head -5`\"}\n",
                "{\"cmd\": \"echo \\\"prefix `date` suffix\\\"\"}\n",
                "{\"cmd\": \"echo pre`date`post\"}\n",
                "{\"cmd\": \"echo `printf \\\"%s\\\" hi`\"}\n",
                "{\"cmd\": \"echo `date`; echo done\"}\n",
                "{\"tpl\": \"x=${name}\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 7);
        assert_eq!(r.fixes.template_string, 1);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_c_style_for_loops_stay_whole() {
        let input = concat!(
            "{\"cmd\": for ((i=0; i<10; i++)); do echo $i; done}\n",
            "{\"cmd\": for ((i=0; i<10; i++)) do echo $i; done}\n",
            "{\"cmd\": for ((n=0; n<3; n++)); do ((total += n)); done}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"for ((i=0; i<10; i++)); do echo $i; done\"}\n",
                "{\"cmd\": \"for ((i=0; i<10; i++)) do echo $i; done\"}\n",
                "{\"cmd\": \"for ((n=0; n<3; n++)); do ((total += n)); done\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (3, 0, 3, 0));
        assert_eq!(r.fixes.unquoted_value, 3);
        assert_eq!(r.fixes.semicolon_separator, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (3, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_empty_c_style_for_loops_stay_whole() {
        let input = concat!(
            "{\"cmd\": for ((;;)); do break; done}\n",
            "{\"cmd\": for (( ; ; )); do echo x; break; done}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"for ((;;)); do break; done\"}\n",
                "{\"cmd\": \"for (( ; ; )); do echo x; break; done\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (2, 0, 2, 0));
        assert_eq!(r.fixes.unquoted_value, 2);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (2, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_escaped_single_quote_words_stay_whole() {
        let input = concat!(
            r#"{"cmd": echo 'it'\''s'}"#,
            "\n",
            r#"{"cmd": echo 'can'\''t stop'}"#,
            "\n",
            r#"{"cmd": grep -F 'it'\''s' file}"#,
            "\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                r#"{"cmd": "echo 'it'\\''s'"}"#,
                "\n",
                r#"{"cmd": "echo 'can'\\''t stop'"}"#,
                "\n",
                r#"{"cmd": "grep -F 'it'\\''s' file"}"#,
                "\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (3, 0, 3, 0));
        assert_eq!(r.fixes.unquoted_value, 3);
        assert_eq!(r.fixes.single_quote, 0);
        assert_eq!(r.fixes.unescaped_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (3, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_ansi_c_quoted_words_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo $'it\\'s'}\n",
            "{\"cmd\": echo $'can\\'t stop'}\n",
            "{\"cmd\": grep -F $'it\\'s' file}\n",
            "{\"cmd\": printf '%s\\n' $'a\\tb'}\n",
            "{\"cmd\": echo $'it\\'s'; echo x}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo $'it\\\\'s'\"}\n",
                "{\"cmd\": \"echo $'can\\\\'t stop'\"}\n",
                "{\"cmd\": \"grep -F $'it\\\\'s' file\"}\n",
                "{\"cmd\": \"printf '%s\\\\n' $'a\\\\tb'\"}\n",
                "{\"cmd\": \"echo $'it\\\\'s'; echo x\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 0, 5, 0));
        assert_eq!(r.fixes.unquoted_value, 5);
        assert_eq!(r.fixes.single_quote, 0);
        assert_eq!(r.fixes.unescaped_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (5, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_ansi_c_quotes_inside_expansions_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo $(printf $'it\\'s')}\n",
            "{\"cmd\": echo \"$(printf $'it\\'s')\"}\n",
            "{\"cmd\": echo ${A:-$'it\\'s'}}\n",
            "{\"cmd\": echo {a,$'b\\'c'}}\n",
            "{\"cmd\": diff <(printf $'a\\tb') <(echo x)}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo $(printf $'it\\\\'s')\"}\n",
                "{\"cmd\": \"echo \\\"$(printf $'it\\\\'s')\\\"\"}\n",
                "{\"cmd\": \"echo ${A:-$'it\\\\'s'}\"}\n",
                "{\"cmd\": \"echo {a,$'b\\\\'c'}\"}\n",
                "{\"cmd\": \"diff <(printf $'a\\\\tb') <(echo x)\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 0, 5, 0));
        assert_eq!(r.fixes.unquoted_value, 5);
        assert_eq!(r.fixes.single_quote, 0);
        assert_eq!(r.fixes.unescaped_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (5, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_ansi_c_options_after_colon_stay_whole() {
        let input = concat!(
            "{\"cmd\": git log --pretty=format:$'%h %s' -1}\n",
            "{\"cmd\": cmd --opt:$'a b'}\n",
            "{\"cmd\": echo foo:$'a b'}\n",
            "{\"cmd\": echo foo:$'it\\'s'}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"git log --pretty=format:$'%h %s' -1\"}\n",
                "{\"cmd\": \"cmd --opt:$'a b'\"}\n",
                "{\"cmd\": \"echo foo:$'a b'\"}\n",
                "{\"cmd\": \"echo foo:$'it\\\\'s'\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 0, 4, 0));
        assert_eq!(r.fixes.unquoted_value, 4);
        assert_eq!(r.fixes.single_quote, 0);
        assert_eq!(r.fixes.unescaped_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_words_with_attached_quotes_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo foo\"bar\"}\n",
            "{\"cmd\": echo foo\"bar\"baz}\n",
            "{\"cmd\": echo \"foo\"\"bar\"}\n",
            "{\"cmd\": echo pre\"mid\"post}\n",
            "{\"cmd\": echo foo'bar'}\n",
            "{\"cmd\": echo pre'mid'post}\n",
            "{\"cmd\": echo --flag=\"value\"}\n",
            "{\"cmd\": git log --pretty=format:\"%h %s\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo foo\\\"bar\\\"\"}\n",
                "{\"cmd\": \"echo foo\\\"bar\\\"baz\"}\n",
                "{\"cmd\": \"echo \\\"foo\\\"\\\"bar\\\"\"}\n",
                "{\"cmd\": \"echo pre\\\"mid\\\"post\"}\n",
                "{\"cmd\": \"echo foo'bar'\"}\n",
                "{\"cmd\": \"echo pre'mid'post\"}\n",
                "{\"cmd\": \"echo --flag=\\\"value\\\"\"}\n",
                "{\"cmd\": \"git log --pretty=format:\\\"%h %s\\\"\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        assert_eq!(r.fixes.single_quote, 0);
        assert_eq!(r.fixes.unescaped_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_operators_without_spaces_stay_whole() {
        let input = concat!(
            r#"{"cmd": a&&b}"#,
            "\n",
            r#"{"cmd": foo||bar}"#,
            "\n",
            r#"{"cmd": a&&b&&c}"#,
            "\n",
            r#"{"cmd": echo a&&echo b}"#,
            "\n",
            r#"{"cmd": true||false}"#,
            "\n",
            r#"{"cmd": echo a&& echo b}"#,
            "\n",
            r#"{"cmd": echo a|grep b}"#,
            "\n",
            r#"{"cmd": a;b}"#,
            "\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                r#"{"cmd": "a&&b"}"#,
                "\n",
                r#"{"cmd": "foo||bar"}"#,
                "\n",
                r#"{"cmd": "a&&b&&c"}"#,
                "\n",
                r#"{"cmd": "echo a&&echo b"}"#,
                "\n",
                r#"{"cmd": "true||false"}"#,
                "\n",
                r#"{"cmd": "echo a&& echo b"}"#,
                "\n",
                r#"{"cmd": "echo a|grep b"}"#,
                "\n",
                r#"{"cmd": "a;b"}"#,
                "\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_single_quoted_options_after_letters_stay_whole() {
        let input = concat!(
            r#"{"cmd": awk -F',' '{print $1}' file}"#,
            "\n",
            r#"{"cmd": awk -F',' -v x=1 '{print $1}' file}"#,
            "\n",
            r#"{"cmd": grep -F'foo bar' file}"#,
            "\n",
            r#"{"cmd": grep -f'pattern' file}"#,
            "\n",
            r#"{"cmd": awk -v FS=',' '{print $1}' file}"#,
            "\n",
            r#"{"cmd": sed -e 's/a/b/' file}"#,
            "\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                r#"{"cmd": "awk -F',' '{print $1}' file"}"#,
                "\n",
                r#"{"cmd": "awk -F',' -v x=1 '{print $1}' file"}"#,
                "\n",
                r#"{"cmd": "grep -F'foo bar' file"}"#,
                "\n",
                r#"{"cmd": "grep -f'pattern' file"}"#,
                "\n",
                r#"{"cmd": "awk -v FS=',' '{print $1}' file"}"#,
                "\n",
                r#"{"cmd": "sed -e 's/a/b/' file"}"#,
                "\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 0, 6, 0));
        assert_eq!(r.fixes.unquoted_value, 6);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_double_quotes_with_command_substitutions_stay_whole() {
        let input = concat!(
            r#"{"cmd": cd "$(dirname "$0")"}"#,
            "\n",
            r#"{"cmd": cd "$(dirname "$0")" && pwd}"#,
            "\n",
            r#"{"cmd": echo "$(date "+%Y-%m-%d")"}"#,
            "\n",
            r#"{"cmd": echo "$(printf "%s" x)"}"#,
            "\n",
            r#"{"cmd": echo "${HOME:-/tmp}"}"#,
            "\n",
            r#"{"cmd": echo "${HOME:-"fallback"}"}"#,
            "\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                r#"{"cmd": "cd \"$(dirname \"$0\")\""}"#,
                "\n",
                r#"{"cmd": "cd \"$(dirname \"$0\")\" && pwd"}"#,
                "\n",
                r#"{"cmd": "echo \"$(date \"+%Y-%m-%d\")\""}"#,
                "\n",
                r#"{"cmd": "echo \"$(printf \"%s\" x)\""}"#,
                "\n",
                r#"{"cmd": "echo \"${HOME:-/tmp}\""}"#,
                "\n",
                r#"{"cmd": "echo \"${HOME:-\"fallback\"}\""}"#,
                "\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 0, 6, 0));
        assert_eq!(r.fixes.unquoted_value, 6);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_dot_and_colon_builtins_stay_whole() {
        let input = concat!(
            "{\"cmd\": . env.sh}\n",
            "{\"cmd\": . .env}\n",
            "{\"cmd\": while :; do sleep 1; done}\n",
            "{\"cmd\": if true; then :; fi}\n",
            "{\"cmd\": case $x in a) :;; esac}\n",
            "{\"cmd\": : > out.txt}\n",
            "{\"cmd\": ! :}\n",
            "{\"cmd\": for ((i=0; i<10; i++)); do :; done}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \". env.sh\"}\n",
                "{\"cmd\": \". .env\"}\n",
                "{\"cmd\": \"while :; do sleep 1; done\"}\n",
                "{\"cmd\": \"if true; then :; fi\"}\n",
                "{\"cmd\": \"case $x in a) :;; esac\"}\n",
                "{\"cmd\": \": > out.txt\"}\n",
                "{\"cmd\": \"! :\"}\n",
                "{\"cmd\": \"for ((i=0; i<10; i++)); do :; done\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_redirection_to_bare_names_stays_whole() {
        let input = concat!(
            "{\"cmd\": echo hi > out.txt}\n",
            "{\"cmd\": pwd > out}\n",
            "{\"cmd\": cat < in.txt}\n",
            "{\"cmd\": echo hi < in}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo hi > out.txt\"}\n",
                "{\"cmd\": \"pwd > out\"}\n",
                "{\"cmd\": \"cat < in.txt\"}\n",
                "{\"cmd\": \"echo hi < in\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 0, 4, 0));
        assert_eq!(r.fixes.unquoted_value, 4);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_negated_plain_commands_stay_whole() {
        let input = concat!(
            "{\"cmd\": ! true}\n",
            "{\"cmd\": ! false}\n",
            "{\"cmd\": ! pwd}\n",
            "{\"cmd\": ! echo hi}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"! true\"}\n",
                "{\"cmd\": \"! false\"}\n",
                "{\"cmd\": \"! pwd\"}\n",
                "{\"cmd\": \"! echo hi\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 0, 4, 0));
        assert_eq!(r.fixes.unquoted_value, 4);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_negated_commands_stay_whole() {
        let input = concat!(
            "{\"cmd\": ! grep -q foo file}\n",
            "{\"cmd\": ! test -f a}\n",
            "{\"cmd\": ! [ -f a ]}\n",
            "{\"cmd\": ! [[ $x == a* ]]}\n",
            "{\"cmd\": ! git diff --quiet}\n",
            "{\"cmd\": ! grep -q 'foo bar' file}\n",
            "{\"cmd\": ! [ -f \"a b\" ]}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"! grep -q foo file\"}\n",
                "{\"cmd\": \"! test -f a\"}\n",
                "{\"cmd\": \"! [ -f a ]\"}\n",
                "{\"cmd\": \"! [[ $x == a* ]]\"}\n",
                "{\"cmd\": \"! git diff --quiet\"}\n",
                "{\"cmd\": \"! grep -q 'foo bar' file\"}\n",
                "{\"cmd\": \"! [ -f \\\"a b\\\" ]\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 0, 7, 0));
        assert_eq!(r.fixes.unquoted_value, 7);
        assert_eq!(r.fixes.single_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_arithmetic_commands_stay_whole() {
        let input = concat!(
            "{\"cmd\": ((i++))}\n",
            "{\"cmd\": ((--count))}\n",
            "{\"cmd\": ((total += value))}\n",
            "{\"cmd\": ((count++)) && echo ok}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"((i++))\"}\n",
                "{\"cmd\": \"((--count))\"}\n",
                "{\"cmd\": \"((total += value))\"}\n",
                "{\"cmd\": \"((count++)) && echo ok\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 0, 4, 0));
        assert_eq!(r.fixes.unquoted_value, 4);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_single_quoted_options_after_colon_stay_single_quoted() {
        let input = concat!(
            "{\"cmd\": git log --pretty=format:'%h %s' -5}\n",
            "{\"cmd\": git log --pretty:'%h %s' -4}\n",
            "{\"cmd\": cmd --opt:'a b'}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"git log --pretty=format:'%h %s' -5\"}\n",
                "{\"cmd\": \"git log --pretty:'%h %s' -4\"}\n",
                "{\"cmd\": \"cmd --opt:'a b'\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (3, 0, 3, 0));
        assert_eq!(r.fixes.unquoted_value, 3);
        assert_eq!(r.fixes.single_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (3, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_quoted_options_after_spaced_colon_stay_whole() {
        let input = concat!(
            "{\"cmd\": cmd --opt: 'a b'}\n",
            "{\"cmd\": git log --pretty=format: '%h %s' -1}\n",
            "{\"cmd\": cmd --opt: $'a b'}\n",
            "{\"cmd\": echo --sep: 'x y'}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"cmd --opt: 'a b'\"}\n",
                "{\"cmd\": \"git log --pretty=format: '%h %s' -1\"}\n",
                "{\"cmd\": \"cmd --opt: $'a b'\"}\n",
                "{\"cmd\": \"echo --sep: 'x y'\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 0, 4, 0));
        assert_eq!(r.fixes.unquoted_value, 4);
        assert_eq!(r.fixes.single_quote, 0);
        assert_eq!(r.fixes.unescaped_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_single_quoted_tokens_stay_single_quoted() {
        let input = concat!(
            "{\"cmd\": echo '$HOME'}\n",
            "{\"cmd\": echo '*.log'}\n",
            "{\"cmd\": find . -name '*.log'}\n",
            "{\"cmd\": grep -r 'a b' .}\n",
            "{\"cmd\": echo 'a\"b'}\n",
            "{\"cmd\": echo 'a\\b'}\n",
            "{\"cmd\": echo 'a;b'}\n",
            "{\"cmd\": sh -c 'echo $HOME && cd /tmp'}\n",
            "{\"cmd\": (cd /tmp && echo '$HOME')}\n",
            "{\"name\": 'Alice'}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo '$HOME'\"}\n",
                "{\"cmd\": \"echo '*.log'\"}\n",
                "{\"cmd\": \"find . -name '*.log'\"}\n",
                "{\"cmd\": \"grep -r 'a b' .\"}\n",
                "{\"cmd\": \"echo 'a\\\"b'\"}\n",
                "{\"cmd\": \"echo 'a\\\\b'\"}\n",
                "{\"cmd\": \"echo 'a;b'\"}\n",
                "{\"cmd\": \"sh -c 'echo $HOME && cd /tmp'\"}\n",
                "{\"cmd\": \"(cd /tmp && echo '$HOME')\"}\n",
                "{\"name\": \"Alice\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 0, 10, 0));
        assert_eq!(r.fixes.unquoted_value, 9);
        assert_eq!(r.fixes.single_quote, 1);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (10, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_backslash_escaped_tokens_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo a\\;b}\n",
            "{\"cmd\": echo a\\ b}\n",
            "{\"cmd\": echo a\\\"b}\n",
            "{\"cmd\": echo foo\\)bar}\n",
            "{\"cmd\": echo foo\\,bar}\n",
            "{\"cmd\": echo C:\\\\temp\\\\file}\n",
            "{\"cmd\": echo a\\|b}\n",
            "{\"cmd\": echo a\\&b}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo a\\\\;b\"}\n",
                "{\"cmd\": \"echo a\\\\ b\"}\n",
                "{\"cmd\": \"echo a\\\\\\\"b\"}\n",
                "{\"cmd\": \"echo foo\\\\)bar\"}\n",
                "{\"cmd\": \"echo foo\\\\,bar\"}\n",
                "{\"cmd\": \"echo C:\\\\\\\\temp\\\\\\\\file\"}\n",
                "{\"cmd\": \"echo a\\\\|b\"}\n",
                "{\"cmd\": \"echo a\\\\&b\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_case_statements_stay_whole() {
        let input = concat!(
            "{\"cmd\": case \"$x\" in a) echo a;; b) echo b;; esac}\n",
            "{\"cmd\": case $x in a) echo a;; esac}\n",
            "{\"cmd\": case \"$1\" in start) run;; stop) halt;; *) echo usage;; esac}\n",
            "{\"cmd\": case $file in *.log) echo 'log';; *.txt) echo \"text\";; esac}\n",
            "{\"cmd\": case $x in a|b) echo yes;; c) echo no;; esac}\n",
            "{\"cmd\": case $x in (a|b) echo yes;; esac}\n",
            "{\"cmd\": case $x in a) case $y in b) echo b;; esac;; esac}\n",
            "{\"cmd\": case $x in *) echo `date`;; esac}\n",
            "{\"cmd\": echo start && case $x in a) echo a;; esac}\n",
            "{\"cmd\": echo start; case $x in a) echo a;; esac}\n",
            "{\"cmd\": case $x in a) echo a; echo b;; esac}\n",
            "{\"cmd\": case $x in a) echo a;; esac | cat}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"case \\\"$x\\\" in a) echo a;; b) echo b;; esac\"}\n",
                "{\"cmd\": \"case $x in a) echo a;; esac\"}\n",
                "{\"cmd\": \"case \\\"$1\\\" in start) run;; stop) halt;; ",
                "*) echo usage;; esac\"}\n",
                "{\"cmd\": \"case $file in *.log) echo 'log';; ",
                "*.txt) echo \\\"text\\\";; esac\"}\n",
                "{\"cmd\": \"case $x in a|b) echo yes;; c) echo no;; esac\"}\n",
                "{\"cmd\": \"case $x in (a|b) echo yes;; esac\"}\n",
                "{\"cmd\": \"case $x in a) case $y in b) echo b;; esac;; esac\"}\n",
                "{\"cmd\": \"case $x in *) echo `date`;; esac\"}\n",
                "{\"cmd\": \"echo start && case $x in a) echo a;; esac\"}\n",
                "{\"cmd\": \"echo start; case $x in a) echo a;; esac\"}\n",
                "{\"cmd\": \"case $x in a) echo a; echo b;; esac\"}\n",
                "{\"cmd\": \"case $x in a) echo a;; esac | cat\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (12, 0, 12, 0));
        assert_eq!(r.fixes.unquoted_value, 12);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (12, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_brace_placeholders_stay_whole() {
        let input = concat!(
            "{\"cmd\": find . -type f -name \"*.log\" -exec rm {} \\;}\n",
            "{\"cmd\": find . -name '*.tmp' -exec echo {} +}\n",
            "{\"cmd\": xargs -I {} cp {} dest/}\n",
            "{\"cmd\": echo {}}\n",
            "{\"cmd\": rm -f {}}\n",
            "{\"cmd\": find . -name '*.log' -exec sh -c 'echo {}' \\;}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"find . -type f -name \\\"*.log\\\" -exec rm {} \\\\;\"}\n",
                "{\"cmd\": \"find . -name '*.tmp' -exec echo {} +\"}\n",
                "{\"cmd\": \"xargs -I {} cp {} dest/\"}\n",
                "{\"cmd\": \"echo {}\"}\n",
                "{\"cmd\": \"rm -f {}\"}\n",
                "{\"cmd\": \"find . -name '*.log' -exec sh -c 'echo {}' \\\\;\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 0, 6, 0));
        assert_eq!(r.fixes.unquoted_value, 6);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_brace_groups_and_functions_stay_whole() {
        let input = concat!(
            "{\"cmd\": function foo { echo hi; }}\n",
            "{\"cmd\": function foo { echo 'hi'; }}\n",
            "{\"cmd\": foo() { echo hi; }}\n",
            "{\"cmd\": { echo a; echo b; }}\n",
            "{\"cmd\": { echo 'a'; echo 'b'; } | cat}\n",
            "{\"cmd\": if true; then { echo yes; }; fi}\n",
            "{\"cmd\": function foo { echo \"hi there\"; }}\n",
            "{\"cmd\": time { echo a; }}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"function foo { echo hi; }\"}\n",
                "{\"cmd\": \"function foo { echo 'hi'; }\"}\n",
                "{\"cmd\": \"foo() { echo hi; }\"}\n",
                "{\"cmd\": \"{ echo a; echo b; }\"}\n",
                "{\"cmd\": \"{ echo 'a'; echo 'b'; } | cat\"}\n",
                "{\"cmd\": \"if true; then { echo yes; }; fi\"}\n",
                "{\"cmd\": \"function foo { echo \\\"hi there\\\"; }\"}\n",
                "{\"cmd\": \"time { echo a; }\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_array_assignments_stay_whole() {
        let input = concat!(
            "{\"cmd\": array=(a b c)}\n",
            "{\"cmd\": array=(a b c); echo \"${array[@]}\"}\n",
            "{\"cmd\": arr=(\"one\" \"two\")}\n",
            "{\"cmd\": declare -a items=(one two); echo \"${items[0]}\"}\n",
            "{\"cmd\": empty=()}\n",
            "{\"cmd\": arr=(a \"b c\" 'd'); echo ${arr[1]}}\n",
            "{\"cmd\": arr+=(more)}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"array=(a b c)\"}\n",
                "{\"cmd\": \"array=(a b c); echo \\\"${array[@]}\\\"\"}\n",
                "{\"cmd\": \"arr=(\\\"one\\\" \\\"two\\\")\"}\n",
                "{\"cmd\": \"declare -a items=(one two); echo \\\"${items[0]}\\\"\"}\n",
                "{\"cmd\": \"empty=()\"}\n",
                "{\"cmd\": \"arr=(a \\\"b c\\\" 'd'); echo ${arr[1]}\"}\n",
                "{\"cmd\": \"arr+=(more)\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 0, 7, 0));
        assert_eq!(r.fixes.unquoted_value, 7);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_brace_expansions_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo {a,b,c}}\n",
            "{\"cmd\": mkdir -p /data/{raw,processed}}\n",
            "{\"cmd\": cp file.{txt,bak} dest/}\n",
            "{\"cmd\": echo {1..5}}\n",
            "{\"cmd\": echo file{01..03}.log}\n",
            "{\"cmd\": echo {a,{b,c}}}\n",
            "{\"cmd\": echo {\"a\",\"b\"}}\n",
            "{\"cmd\": tar -czf out.tar.gz --exclude={tmp,log} src/}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo {a,b,c}\"}\n",
                "{\"cmd\": \"mkdir -p /data/{raw,processed}\"}\n",
                "{\"cmd\": \"cp file.{txt,bak} dest/\"}\n",
                "{\"cmd\": \"echo {1..5}\"}\n",
                "{\"cmd\": \"echo file{01..03}.log\"}\n",
                "{\"cmd\": \"echo {a,{b,c}}\"}\n",
                "{\"cmd\": \"echo {\\\"a\\\",\\\"b\\\"}\"}\n",
                "{\"cmd\": \"tar -czf out.tar.gz --exclude={tmp,log} src/\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_punctuation_after_brace_tokens_stays_whole() {
        let input = concat!(
            "{\"cmd\": for i in {1..5}; do echo \"$i\"; done}\n",
            "{\"cmd\": for i in {a,b}; do echo x; done}\n",
            "{\"cmd\": echo {1..5}; echo x}\n",
            "{\"cmd\": echo ${HOME}; echo x}\n",
            "{\"cmd\": echo ${HOME:-/tmp}; echo x}\n",
            "{\"cmd\": echo ${A:-{x,y}}; echo x}\n",
            "{\"cmd\": echo foo${HOME}; echo x}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"for i in {1..5}; do echo \\\"$i\\\"; done\"}\n",
                "{\"cmd\": \"for i in {a,b}; do echo x; done\"}\n",
                "{\"cmd\": \"echo {1..5}; echo x\"}\n",
                "{\"cmd\": \"echo ${HOME}; echo x\"}\n",
                "{\"cmd\": \"echo ${HOME:-/tmp}; echo x\"}\n",
                "{\"cmd\": \"echo ${A:-{x,y}}; echo x\"}\n",
                "{\"cmd\": \"echo foo${HOME}; echo x\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 0, 7, 0));
        assert_eq!(r.fixes.unquoted_value, 7);
        assert_eq!(r.fixes.semicolon_separator, 0);
        assert_eq!(r.fixes.missing_colon, 0);
        assert_eq!(r.fixes.unquoted_key, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_semicolon_chains_before_tests_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo a; [ -f b ]}\n",
            "{\"cmd\": echo a; [ -f b ] && echo yes}\n",
            "{\"cmd\": [ -f a ]; [ -d b ] && echo yes}\n",
            "{\"cmd\": cd /tmp; [ -d x ] && echo yes}\n",
            "{\"cmd\": true; [ -f a ] || echo no}\n",
            "{\"cmd\": echo a; [ -f b ] && echo yes; echo done}\n",
            "{\"cmd\": echo a; echo b}\n",
            "{\"cmd\": [ -f a ]; echo yes}\n",
            "{\"cmd\": true && echo ok}\n",
            "{\"cmd\": false || echo fallback}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo a; [ -f b ]\"}\n",
                "{\"cmd\": \"echo a; [ -f b ] && echo yes\"}\n",
                "{\"cmd\": \"[ -f a ]; [ -d b ] && echo yes\"}\n",
                "{\"cmd\": \"cd /tmp; [ -d x ] && echo yes\"}\n",
                "{\"cmd\": \"true; [ -f a ] || echo no\"}\n",
                "{\"cmd\": \"echo a; [ -f b ] && echo yes; echo done\"}\n",
                "{\"cmd\": \"echo a; echo b\"}\n",
                "{\"cmd\": \"[ -f a ]; echo yes\"}\n",
                "{\"cmd\": \"true && echo ok\"}\n",
                "{\"cmd\": \"false || echo fallback\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 0, 10, 0));
        assert_eq!(r.fixes.unquoted_value, 10);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (10, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_conditionals_and_bracket_globs_stay_whole() {
        let input = concat!(
            "{\"cmd\": if [ -f a ]; then echo yes; fi}\n",
            "{\"cmd\": if [ -f a ] && [ -d b ]; then echo yes; fi}\n",
            "{\"cmd\": while [ -f a ]; do rm a; done}\n",
            "{\"cmd\": if [[ -f a ]]; then echo yes; fi}\n",
            "{\"cmd\": [ -f a ]}\n",
            "{\"cmd\": [ -f a ] && echo yes}\n",
            "{\"cmd\": ls [ab]*.log}\n",
            "{\"cmd\": ls [a-z]*.log}\n",
            "{\"cmd\": cp file[0-9].txt backup/}\n",
            "{\"cmd\": echo [ab]}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"if [ -f a ]; then echo yes; fi\"}\n",
                "{\"cmd\": \"if [ -f a ] && [ -d b ]; then echo yes; fi\"}\n",
                "{\"cmd\": \"while [ -f a ]; do rm a; done\"}\n",
                "{\"cmd\": \"if [[ -f a ]]; then echo yes; fi\"}\n",
                "{\"cmd\": \"[ -f a ]\"}\n",
                "{\"cmd\": \"[ -f a ] && echo yes\"}\n",
                "{\"cmd\": \"ls [ab]*.log\"}\n",
                "{\"cmd\": \"ls [a-z]*.log\"}\n",
                "{\"cmd\": \"cp file[0-9].txt backup/\"}\n",
                "{\"cmd\": \"echo [ab]\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 0, 10, 0));
        assert_eq!(r.fixes.unquoted_value, 10);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (10, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_double_bracket_tests_stay_whole() {
        let input = concat!(
            "{\"cmd\": [[ $x == a* ]]}\n",
            "{\"cmd\": [[ $path =~ ^/usr/(bin|sbin) ]]}\n",
            "{\"cmd\": [[ -n \"$x\" && -f \"$x\" ]]}\n",
            "{\"cmd\": [[ $a == b* ]] && echo yes}\n",
            "{\"cmd\": [[ $x =~ \"foo bar\" ]]}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"[[ $x == a* ]]\"}\n",
                "{\"cmd\": \"[[ $path =~ ^/usr/(bin|sbin) ]]\"}\n",
                "{\"cmd\": \"[[ -n \\\"$x\\\" && -f \\\"$x\\\" ]]\"}\n",
                "{\"cmd\": \"[[ $a == b* ]] && echo yes\"}\n",
                "{\"cmd\": \"[[ $x =~ \\\"foo bar\\\" ]]\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 0, 5, 0));
        assert_eq!(r.fixes.unquoted_value, 5);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (5, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_function_declaration_variants_stay_whole() {
        let input = concat!(
            "{\"cmd\": foo () { echo hi; }}\n",
            "{\"cmd\": function foo () { echo hi; }}\n",
            "{\"cmd\": foo() ( echo hi )}\n",
            "{\"cmd\": function foo () ( echo hi )}\n",
            "{\"cmd\": foo () { echo hi; }; foo}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"foo () { echo hi; }\"}\n",
                "{\"cmd\": \"function foo () { echo hi; }\"}\n",
                "{\"cmd\": \"foo() ( echo hi )\"}\n",
                "{\"cmd\": \"function foo () ( echo hi )\"}\n",
                "{\"cmd\": \"foo () { echo hi; }; foo\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 0, 5, 0));
        assert_eq!(r.fixes.unquoted_value, 5);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (5, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_quoted_assignment_chains_stay_whole() {
        let input = concat!(
            "{\"cmd\": IFS=\" \" read -ra a b <<< \"$line\"}\n",
            "{\"cmd\": FOO=\"a b\"; echo \"$FOO\"}\n",
            "{\"cmd\": x=\"a b\"; y=\"c d\"; echo \"$y\"}\n",
            "{\"cmd\": export FOO=\"a b\"; echo \"$FOO\"}\n",
            "{\"cmd\": echo \"a b\"; echo \"$label\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"IFS=\\\" \\\" read -ra a b <<< \\\"$line\\\"\"}\n",
                "{\"cmd\": \"FOO=\\\"a b\\\"; echo \\\"$FOO\\\"\"}\n",
                "{\"cmd\": \"x=\\\"a b\\\"; y=\\\"c d\\\"; echo \\\"$y\\\"\"}\n",
                "{\"cmd\": \"export FOO=\\\"a b\\\"; echo \\\"$FOO\\\"\"}\n",
                "{\"cmd\": \"echo \\\"a b\\\"; echo \\\"$label\\\"\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 0, 5, 0));
        assert_eq!(r.fixes.unquoted_value, 5);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (5, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_words_with_commas_stay_whole() {
        let input = concat!(
            "{\"cmd\": IFS=, read -ra parts <<< \"$line\"}\n",
            "{\"cmd\": export IFS=,}\n",
            "{\"cmd\": FOO=a,b}\n",
            "{\"cmd\": foo=bar,baz; echo \"$foo\"}\n",
            "{\"cmd\": IFS=,}\n",
            "{\"cmd\": echo a,b}\n",
            "{\"cmd\": cp a,b c}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"IFS=, read -ra parts <<< \\\"$line\\\"\"}\n",
                "{\"cmd\": \"export IFS=,\"}\n",
                "{\"cmd\": \"FOO=a,b\"}\n",
                "{\"cmd\": \"foo=bar,baz; echo \\\"$foo\\\"\"}\n",
                "{\"cmd\": \"IFS=,\"}\n",
                "{\"cmd\": \"echo a,b\"}\n",
                "{\"cmd\": \"cp a,b c\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 0, 7, 0));
        assert_eq!(r.fixes.unquoted_value, 7);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_option_and_assignment_colons_keep_later_quotes_single() {
        let input = concat!(
            "{\"cmd\": awk -F: -v OFS=, '{print $1}' file}\n",
            "{\"cmd\": awk -F, -v OFS=: '{print $1}' file}\n",
            "{\"cmd\": awk -F: -v x=1 '{print $1}' file}\n",
            "{\"cmd\": cut -d: -f1 -f2 'a b'}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"awk -F: -v OFS=, '{print $1}' file\"}\n",
                "{\"cmd\": \"awk -F, -v OFS=: '{print $1}' file\"}\n",
                "{\"cmd\": \"awk -F: -v x=1 '{print $1}' file\"}\n",
                "{\"cmd\": \"cut -d: -f1 -f2 'a b'\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 0, 4, 0));
        assert_eq!(r.fixes.unquoted_value, 4);
        assert_eq!(r.fixes.single_quote, 0);
        assert_eq!(r.fixes.unescaped_quote, 0);
        assert_eq!(r.fixes.missing_colon, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_commands_with_ipv6_addresses_stay_whole() {
        let input = concat!(
            "{\"cmd\": ping -c 1 ::1}\n",
            "{\"cmd\": ping6 ::1}\n",
            "{\"cmd\": ping ::1}\n",
            "{\"cmd\": ssh ::1}\n",
            "{\"cmd\": nc -z ::1 22}\n",
            "{\"cmd\": echo 2001:db8::1}\n",
            "{\"cmd\": echo fe80::1}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"ping -c 1 ::1\"}\n",
                "{\"cmd\": \"ping6 ::1\"}\n",
                "{\"cmd\": \"ping ::1\"}\n",
                "{\"cmd\": \"ssh ::1\"}\n",
                "{\"cmd\": \"nc -z ::1 22\"}\n",
                "{\"cmd\": \"echo 2001:db8::1\"}\n",
                "{\"cmd\": \"echo fe80::1\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 0, 7, 0));
        assert_eq!(r.fixes.unquoted_value, 7);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_commands_with_colon_words_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo foo:bar}\n",
            "{\"cmd\": echo localhost:8080}\n",
            "{\"cmd\": echo status:ok}\n",
            "{\"cmd\": echo 12:34}\n",
            "{\"cmd\": echo user:pass}\n",
            "{\"cmd\": echo node:20}\n",
            "{\"cmd\": printf foo:bar}\n",
            "{\"cmd\": make target:dep}\n",
            "{\"cmd\": docker pull nginx:latest}\n",
            "{\"cmd\": git show HEAD:file.txt}\n",
            "{\"cmd\": docker tag app:latest myimage:v1}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo foo:bar\"}\n",
                "{\"cmd\": \"echo localhost:8080\"}\n",
                "{\"cmd\": \"echo status:ok\"}\n",
                "{\"cmd\": \"echo 12:34\"}\n",
                "{\"cmd\": \"echo user:pass\"}\n",
                "{\"cmd\": \"echo node:20\"}\n",
                "{\"cmd\": \"printf foo:bar\"}\n",
                "{\"cmd\": \"make target:dep\"}\n",
                "{\"cmd\": \"docker pull nginx:latest\"}\n",
                "{\"cmd\": \"git show HEAD:file.txt\"}\n",
                "{\"cmd\": \"docker tag app:latest myimage:v1\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 0, 11, 0));
        assert_eq!(r.fixes.unquoted_value, 11);
        assert_eq!(r.fixes.missing_colon, 0);
        assert_eq!(r.fixes.missing_comma, 0);
        assert_eq!(r.fixes.unquoted_key, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (11, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_commands_with_spaced_colon_phrases_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo key: value}\n",
            "{\"cmd\": echo foo: bar}\n",
            "{\"cmd\": echo status: ok}\n",
            "{\"cmd\": echo note: check logs}\n",
            "{\"cmd\": echo key: value, \"ok\": true}\n",
            "[echo key: value]\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo key: value\"}\n",
                "{\"cmd\": \"echo foo: bar\"}\n",
                "{\"cmd\": \"echo status: ok\"}\n",
                "{\"cmd\": \"echo note: check logs\"}\n",
                "{\"cmd\": \"echo key: value\", \"ok\": true}\n",
                "[\"echo key: value\"]\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 0, 6, 0));
        assert_eq!(r.fixes.unquoted_value, 6);
        assert_eq!(r.fixes.missing_comma, 0);
        assert_eq!(r.fixes.unquoted_key, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_colon_key_guards_keep_member_splits() {
        let input = concat!(
            "{\"cmd\": ls -la \"ok\": value}\n",
            "{\"msg\": hello note: true}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"ls -la\", \"ok\": \"value\"}\n",
                "{\"msg\": \"hello\", \"note\": true}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (2, 0, 2, 0));
        assert_eq!(r.fixes.unquoted_value, 3);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert_eq!(r.fixes.missing_comma, 2);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (2, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_option_delimiters_with_commas_and_colons_stay_whole() {
        let input = concat!(
            "{\"cmd\": cut -d, -f1 file}\n",
            "{\"cmd\": awk -F, '{print $1}' file}\n",
            "{\"cmd\": cut -d: -f1 file}\n",
            "{\"cmd\": cut -d,}\n",
            "{\"cmd\": cut -d:}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"cut -d, -f1 file\"}\n",
                "{\"cmd\": \"awk -F, '{print $1}' file\"}\n",
                "{\"cmd\": \"cut -d: -f1 file\"}\n",
                "{\"cmd\": \"cut -d,\"}\n",
                "{\"cmd\": \"cut -d:\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 0, 5, 0));
        assert_eq!(r.fixes.unquoted_value, 5);
        assert_eq!(r.fixes.single_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (5, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_assignment_commands_stay_whole() {
        let input = concat!(
            "{\"cmd\": x=$(date)}\n",
            "{\"cmd\": x=$(cd /tmp && ls)}\n",
            "{\"cmd\": x=`date`}\n",
            "{\"cmd\": PATH=$(pwd)/bin:$PATH}\n",
            "{\"cmd\": FOO=bar}\n",
            "{\"cmd\": FOO='a b'}\n",
            "{\"cmd\": FOO=\"a b\"}\n",
            "{\"cmd\": name='Alice'}\n",
            "{\"cmd\": x=$((1 + 2))}\n",
            "{\"cmd\": x=pre$(date)post}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"x=$(date)\"}\n",
                "{\"cmd\": \"x=$(cd /tmp && ls)\"}\n",
                "{\"cmd\": \"x=`date`\"}\n",
                "{\"cmd\": \"PATH=$(pwd)/bin:$PATH\"}\n",
                "{\"cmd\": \"FOO=bar\"}\n",
                "{\"cmd\": \"FOO='a b'\"}\n",
                "{\"cmd\": \"FOO=\\\"a b\\\"\"}\n",
                "{\"cmd\": \"name='Alice'\"}\n",
                "{\"cmd\": \"x=$((1 + 2))\"}\n",
                "{\"cmd\": \"x=pre$(date)post\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 0, 10, 0));
        assert_eq!(r.fixes.unquoted_value, 10);
        assert_eq!(r.fixes.single_quote, 0);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (10, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_subshells_inside_command_chains_stay_parenthesized() {
        let input = concat!(
            "{\"cmd\": pwd && (cd /tmp && ls)}\n",
            "{\"cmd\": pwd && (cd /tmp && ls) | head -5}\n",
            "{\"cmd\": cd /tmp; (ls -la)}\n",
            "{\"cmd\": echo a || (echo b && exit 1)}\n",
            "{\"cmd\": (cd /tmp && ls) && (pwd || true)}\n",
            "{\"cmd\": echo hi | (grep h && wc -l)}\n",
            "{\"cmd\": pwd && (cd /tmp && echo '$HOME')}\n",
            "{\"cmd\": pwd && (cd /tmp && echo `date`)}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"pwd && (cd /tmp && ls)\"}\n",
                "{\"cmd\": \"pwd && (cd /tmp && ls) | head -5\"}\n",
                "{\"cmd\": \"cd /tmp; (ls -la)\"}\n",
                "{\"cmd\": \"echo a || (echo b && exit 1)\"}\n",
                "{\"cmd\": \"(cd /tmp && ls) && (pwd || true)\"}\n",
                "{\"cmd\": \"echo hi | (grep h && wc -l)\"}\n",
                "{\"cmd\": \"pwd && (cd /tmp && echo '$HOME')\"}\n",
                "{\"cmd\": \"pwd && (cd /tmp && echo `date`)\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_glob_commands_become_strings() {
        let input = concat!(
            "{\"cmd\": ls *.log}\n",
            "{\"cmd\": ls *.log *.txt}\n",
            "{\"cmd\": cp *.txt backup/}\n",
            "{\"cmd\": cat file?.txt}\n",
            "{\"cmd\": rm -f *.tmp}\n",
            "{\"cmd\": git add *.rs}\n",
            "{\"cmd\": echo *.txt}\n",
            "{\"cmd\": python *.py --check}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"ls *.log\"}\n",
                "{\"cmd\": \"ls *.log *.txt\"}\n",
                "{\"cmd\": \"cp *.txt backup/\"}\n",
                "{\"cmd\": \"cat file?.txt\"}\n",
                "{\"cmd\": \"rm -f *.tmp\"}\n",
                "{\"cmd\": \"git add *.rs\"}\n",
                "{\"cmd\": \"echo *.txt\"}\n",
                "{\"cmd\": \"python *.py --check\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn shell_subshell_commands_stay_parenthesized() {
        let input = concat!(
            "{\"cmd\": (cd /tmp && ls)}\n",
            "{\"cmd\": (cd /tmp && ls) | head -5}\n",
            "{\"cmd\": (cd /tmp) && ls -la}\n",
            "{\"cmd\": (cd /tmp); ls -la}\n",
            "{\"cmd\": (echo a; echo b)}\n",
            "{\"cmd\": (export FOO=bar; echo $FOO)}\n",
            "{\"cmd\": (cd /tmp && echo \"hi there\")}\n",
            "{\"cmd\": (cd /tmp && echo `date`)}\n",
            "{\"cmd\": (cd /tmp && ls) > /tmp/out.txt}\n",
            "{\"cmd\": (cd /tmp && ls), \"ok\": true}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"(cd /tmp && ls)\"}\n",
                "{\"cmd\": \"(cd /tmp && ls) | head -5\"}\n",
                "{\"cmd\": \"(cd /tmp) && ls -la\"}\n",
                "{\"cmd\": \"(cd /tmp); ls -la\"}\n",
                "{\"cmd\": \"(echo a; echo b)\"}\n",
                "{\"cmd\": \"(export FOO=bar; echo $FOO)\"}\n",
                "{\"cmd\": \"(cd /tmp && echo \\\"hi there\\\")\"}\n",
                "{\"cmd\": \"(cd /tmp && echo `date`)\"}\n",
                "{\"cmd\": \"(cd /tmp && ls) > /tmp/out.txt\"}\n",
                "{\"cmd\": \"(cd /tmp && ls)\", \"ok\": true}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 0, 10, 0));
        assert_eq!(r.fixes.unquoted_value, 10);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (10, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn numeric_led_prose_phrases_become_strings() {
        let input = concat!(
            "{\"msg\": 10 out of 10}\n",
            "{\"msg\": 2 slices of bread}\n",
            "{\"msg\": 3 retries remaining}\n",
            "{\"msg\": 1 plus 2}\n",
            "{\"msg\": 1 in 10}\n",
            "{\"msg\": 2 of 3}\n",
            "{\"msg\": 3 times faster}\n",
            "{\"msg\": 5 more items}\n",
            "{\"msg\": 10 items left}\n",
            "{\"msg\": 10 out of 10, \"ok\": true}\n",
            "[10 out of 10, 2 slices of bread]\n",
            "{\"msg\": 10 out of 10 b: 2}\n",
            "{\"a\": 1, \"b\": 2}\n",
            "[1 2 3]\n",
            "{\"a\": 1 \"b\": 2}\n",
            "{\"a\": 1.5 times faster}\n",
            "{\"a\": -3 retries remaining}\n",
            "{\"a\": 1 b: 2}\n",
            "{\"a\": 10% of users}\n",
            "{\"a\": 10 days ago}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"msg\": \"10 out of 10\"}\n",
                "{\"msg\": \"2 slices of bread\"}\n",
                "{\"msg\": \"3 retries remaining\"}\n",
                "{\"msg\": \"1 plus 2\"}\n",
                "{\"msg\": \"1 in 10\"}\n",
                "{\"msg\": \"2 of 3\"}\n",
                "{\"msg\": \"3 times faster\"}\n",
                "{\"msg\": \"5 more items\"}\n",
                "{\"msg\": \"10 items left\"}\n",
                "{\"msg\": \"10 out of 10\", \"ok\": true}\n",
                "[\"10 out of 10\", \"2 slices of bread\"]\n",
                "{\"msg\": \"10 out of 10\", \"b\": 2}\n",
                "{\"a\": 1, \"b\": 2}\n",
                "[1, 2, 3]\n",
                "{\"a\": 1, \"b\": 2}\n",
                "{\"a\": \"1.5 times faster\"}\n",
                "{\"a\": \"-3 retries remaining\"}\n",
                "{\"a\": 1, \"b\": 2}\n",
                "{\"a\": \"10% of users\"}\n",
                "{\"a\": \"10 days ago\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (20, 1, 19, 0));
        assert_eq!(r.fixes.unquoted_value, 17);
        assert_eq!(r.fixes.missing_comma, 5);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (20, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn measurement_units_and_dimensions_become_strings() {
        let input = concat!(
            "{\"temp\": 30°C, \"cold\": -5°C, \"f\": 98.6°F, \"angle\": 90°}\n",
            "{\"mass\": 10kg, \"len\": 5cm, \"dist\": 10km, \"speed\": 60mph}\n",
            "{\"power\": 100W, \"volt\": 5V, \"freq\": 60Hz, \"res\": 1920x1080}\n",
            "{\"next\": [30°C, 10kg, 1920×1080], \"rate\": 50Mbps}\n",
            "{\"quoted\": \"30°C\", \"n\": 10}\n",
            "{temp: 20°C}\n",
            "{\"bad\": 30°Cx, \"space\": 30 °C}\n",
            "{\"hex\": 0x10, \"suffix\": 3L, \"m\": 4m}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"temp\": \"30°C\", \"cold\": \"-5°C\", \"f\": \"98.6°F\", ",
                "\"angle\": \"90°\"}\n",
                "{\"mass\": \"10kg\", \"len\": \"5cm\", \"dist\": \"10km\", ",
                "\"speed\": \"60mph\"}\n",
                "{\"power\": \"100W\", \"volt\": \"5V\", \"freq\": \"60Hz\", ",
                "\"res\": \"1920x1080\"}\n",
                "{\"next\": [\"30°C\", \"10kg\", \"1920×1080\"], \"rate\": \"50Mbps\"}\n",
                "{\"quoted\": \"30°C\", \"n\": 10}\n",
                "{\"temp\": \"20°C\"}\n",
                "{\"bad\": 30°Cx, \"space\": 30 °C}\n",
                "{\"hex\": 16, \"suffix\": 3, \"m\": 4}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 1, 6, 1));
        assert_eq!(r.fixes.unquoted_value, 17);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert_eq!(r.fixes.number_syntax, 3);
        assert!(
            r.fixes.detail().contains("unquoted value 17"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn rate_units_become_strings() {
        let input = concat!(
            "{\"speed\": 60 km/h}\n",
            "{\"speed\": 5 m/s}\n",
            "{\"speed\": 100 km/h, \"ok\": true}\n",
            "{\"net\": 10 MB/s}\n",
            "{\"flow\": 500 KB/s}\n",
            "{\"copy\": 12 MiB/s}\n",
            "{\"accel\": 9.8 m/s}\n",
            "{\"attached\": 60km/h}\n",
            "{\"fast\": 5m/s}\n",
            "{\"pace\": 12 km/hr}\n",
            "{\"flow\": 3 ft/min}\n",
            "[60 km/h, 5 m/s]\n",
            "{\"bad\": 60 foo/bar}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"speed\": \"60 km/h\"}\n",
                "{\"speed\": \"5 m/s\"}\n",
                "{\"speed\": \"100 km/h\", \"ok\": true}\n",
                "{\"net\": \"10 MB/s\"}\n",
                "{\"flow\": \"500 KB/s\"}\n",
                "{\"copy\": \"12 MiB/s\"}\n",
                "{\"accel\": \"9.8 m/s\"}\n",
                "{\"attached\": \"60km/h\"}\n",
                "{\"fast\": \"5m/s\"}\n",
                "{\"pace\": \"12 km/hr\"}\n",
                "{\"flow\": \"3 ft/min\"}\n",
                "[\"60 km/h\", \"5 m/s\"]\n",
                "{\"bad\": 60 foo/bar}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (13, 0, 12, 1));
        assert_eq!(r.fixes.unquoted_value, 13);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (12, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn currency_values_become_strings() {
        let input = concat!(
            "{\"euro\": €20, \"pound\": £5, \"yen\": ¥100, \"dollar\": $19.99}\n",
            "{\"neg\": -$5, \"signed\": $-5, \"spaced\": $ 5, \"cent\": 99¢}\n",
            "{\"group\": $1,299.99, \"code\": 100USD, \"spaced_code\": 50 EUR}\n",
            "{\"prefix\": USD 100, \"prefix_tight\": EUR50, \"lower\": 25gbp}\n",
            "{\"why\": ₹250, \"won\": ₩15000, \"ruble\": ₽100, \"btc\": ₿0.5}\n",
            "{\"quoted\": \"€20\", \"n\": 20}\n",
            "{price: €20}\n",
            "{\"bad\": €, \"bad2\": 100USDX, \"bad3\": -$x, \"plain\": 20}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"euro\": \"€20\", \"pound\": \"£5\", \"yen\": \"¥100\", ",
                "\"dollar\": \"$19.99\"}\n",
                "{\"neg\": \"-$5\", \"signed\": \"$-5\", \"spaced\": \"$ 5\", ",
                "\"cent\": \"99¢\"}\n",
                "{\"group\": \"$1,299.99\", \"code\": \"100USD\", ",
                "\"spaced_code\": \"50 EUR\"}\n",
                "{\"prefix\": \"USD 100\", \"prefix_tight\": \"EUR50\", ",
                "\"lower\": \"25gbp\"}\n",
                "{\"why\": \"₹250\", \"won\": \"₩15000\", \"ruble\": \"₽100\", ",
                "\"btc\": \"₿0.5\"}\n",
                "{\"quoted\": \"€20\", \"n\": 20}\n",
                "{\"price\": \"€20\"}\n",
                "{\"bad\": €, \"bad2\": 100USDX, \"bad3\": -$x, \"plain\": 20}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 1, 6, 1));
        assert_eq!(r.fixes.unquoted_value, 19);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 19"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn phone_numbers_become_strings() {
        let input = concat!(
            "{\"us\": +1-555-123-4567, \"paren\": (555) 123-4567}\n",
            "{\"tight\": (555)123-4567, \"dash\": 555-123-4567}\n",
            "{\"dot\": 555.123.4567, \"mixed\": +1 555-123-4567}\n",
            "{\"intl\": +44 20 7946 0958, \"cn\": +86 138 0013 8000}\n",
            "{\"combined\": +1 (555) 123-4567, \"tel\": [555-123-4567, (555) 123-4567]}\n",
            "{\"quoted\": \"555-123-4567\", \"n\": 12345}\n",
            "{phone: (555) 123-4567}\n",
            "{\"bad\": +1-555-123, \"short\": 555-12-3456, ",
            "\"tail\": 555-123-4567x, \"plain\": 555}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"us\": \"+1-555-123-4567\", \"paren\": \"(555) 123-4567\"}\n",
                "{\"tight\": \"(555)123-4567\", \"dash\": \"555-123-4567\"}\n",
                "{\"dot\": \"555.123.4567\", \"mixed\": \"+1 555-123-4567\"}\n",
                "{\"intl\": \"+44 20 7946 0958\", \"cn\": \"+86 138 0013 8000\"}\n",
                "{\"combined\": \"+1 (555) 123-4567\", ",
                "\"tel\": [\"555-123-4567\", \"(555) 123-4567\"]}\n",
                "{\"quoted\": \"555-123-4567\", \"n\": 12345}\n",
                "{\"phone\": \"(555) 123-4567\"}\n",
                "{\"bad\": +1-555-123, \"short\": 555-12-3456, ",
                "\"tail\": 555-123-4567x, \"plain\": 555}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 1, 6, 1));
        assert_eq!(r.fixes.unquoted_value, 12);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 12"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn full_user_agent_strings_become_strings() {
        let input = concat!(
            "{\"ua\": Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) ",
            "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 ",
            "Safari/537.36}\n",
            "{\"ua\": Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:120.0) ",
            "Gecko/20100101 Firefox/120.0}\n",
            "{\"bot\": Mozilla/5.0 (compatible; Googlebot/2.1; ",
            "+http://www.google.com/bot.html)}\n",
            "[Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 ",
            "Safari/537.36, Mozilla/5.0]\n",
            "{ua: Mozilla/5.0 (iPhone; CPU iPhone OS 17_2 like Mac OS X) ",
            "AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.2 ",
            "Mobile/15E148 Safari/604.1}\n",
            "{\"ua\": Mozilla/5.0 (X11; Linux x86_64; rv:120.0) ",
            "Gecko/20100101 Firefox/120.0, \"id\": 7}\n",
            "{\"ua\": Mozilla/5.0 (X11; Linux x86_64; rv:120.0) ",
            "Gecko/20100101 Firefox/120.0 \"id\": 8}\n",
            "{\"ua\": \"Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"ua\": \"Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) ",
                "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 ",
                "Safari/537.36\"}\n",
                "{\"ua\": \"Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:120.0) ",
                "Gecko/20100101 Firefox/120.0\"}\n",
                "{\"bot\": \"Mozilla/5.0 (compatible; Googlebot/2.1; ",
                "+http://www.google.com/bot.html)\"}\n",
                "[\"Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 ",
                "Safari/537.36\", \"Mozilla/5.0\"]\n",
                "{\"ua\": \"Mozilla/5.0 (iPhone; CPU iPhone OS 17_2 like ",
                "Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) ",
                "Version/17.2 Mobile/15E148 Safari/604.1\"}\n",
                "{\"ua\": \"Mozilla/5.0 (X11; Linux x86_64; rv:120.0) ",
                "Gecko/20100101 Firefox/120.0\", \"id\": 7}\n",
                "{\"ua\": \"Mozilla/5.0 (X11; Linux x86_64; rv:120.0) ",
                "Gecko/20100101 Firefox/120.0\", \"id\": 8}\n",
                "{\"ua\": \"Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 1, 7, 0));
        assert_eq!(r.fixes.unquoted_value, 8);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert_eq!(r.fixes.missing_comma, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 8"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_http_status_phrases_become_strings() {
        let input = concat!(
            "{\"status\": 200 OK, \"code\": 404 Not Found}\n",
            "{\"code\": 500 Internal Server Error, \"created\": 201 Created}\n",
            "[204 No Content, 301 Moved Permanently]\n",
            "{status: 200 OK}\n",
            "{\"quoted\": \"200 OK\", \"n\": 1}\n",
            "{\"low\": 99 Bad, \"high\": 600 Weird, \"tight\": 200OK, \"punct\": 200 OK!}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"status\": \"200 OK\", \"code\": \"404 Not Found\"}\n",
                "{\"code\": \"500 Internal Server Error\", \"created\": \"201 Created\"}\n",
                "[\"204 No Content\", \"301 Moved Permanently\"]\n",
                "{\"status\": \"200 OK\"}\n",
                "{\"quoted\": \"200 OK\", \"n\": 1}\n",
                "{\"low\": 99 Bad, \"high\": 600 Weird, \"tight\": 200OK, \"punct\": 200 OK!}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 4, 1));
        assert_eq!(r.fixes.unquoted_value, 7);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 7"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (5, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_bracketed_ipv6_endpoints_become_strings() {
        let input = concat!(
            "{\"local\": [::1]:8080, \"link\": [fe80::1]:443}\n",
            "{\"loop\": [::1], \"full\": [2001:db8::1]:8443}\n",
            "{\"health\": [::1]:8080/health, \"path\": [fe80::1]:443/metrics}\n",
            "[[::1]:9000]\n",
            "{\"quoted\": \"[::1]:8080\", \"n\": 1}\n",
            "{addr: [::1]:8080}\n",
            "{\"badport\": [::1]:70000}\n",
            "{\"badhost\": [zzzz::1]:8080}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"local\": \"[::1]:8080\", \"link\": \"[fe80::1]:443\"}\n",
                "{\"loop\": \"[::1]\", \"full\": \"[2001:db8::1]:8443\"}\n",
                "{\"health\": \"[::1]:8080/health\", \"path\": \"[fe80::1]:443/metrics\"}\n",
                "[\"[::1]:9000\"]\n",
                "{\"quoted\": \"[::1]:8080\", \"n\": 1}\n",
                "{\"addr\": \"[::1]:8080\"}\n",
                "{\"badport\": [::1]:70000}\n",
                "{\"badhost\": [zzzz::1]:8080}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 1, 5, 2));
        assert_eq!(r.fixes.unquoted_value, 8);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 8"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 2));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_messages_with_terminal_punctuation_become_strings() {
        let input = concat!(
            "{\"msg\": done!, \"q\": retry?}\n",
            "{\"msg\": hello world!, \"ask\": is it ready?}\n",
            "{\"zh\": 完成了!, \"ok\": fine}\n",
            "[done!, retry?, 完成了!]\n",
            "{\"quoted\": \"done!\", \"n\": 1}\n",
            "{msg: done!}\n",
            "{\"double\": done!!, \"space\": done !}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"msg\": \"done!\", \"q\": \"retry?\"}\n",
                "{\"msg\": \"hello world!\", \"ask\": \"is it ready?\"}\n",
                "{\"zh\": \"完成了!\", \"ok\": \"fine\"}\n",
                "[\"done!\", \"retry?\", \"完成了!\"]\n",
                "{\"quoted\": \"done!\", \"n\": 1}\n",
                "{\"msg\": \"done!\"}\n",
                "{\"double\": done!!, \"space\": done !}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 1, 5, 1));
        assert_eq!(r.fixes.unquoted_value, 10);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 10"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_query_like_values_become_strings() {
        let input = concat!(
            "{\"query\": a=b&c=d, \"n\": 1}\n",
            "{\"param\": page=2}\n",
            "{\"filter\": user_id=42&active=true}\n",
            "{\"expr\": x=1+2, \"zh\": city=北京&lang=zh}\n",
            "[a=1, b=2&c=3]\n",
            "{\"quoted\": \"a=b\", \"n\": 1}\n",
            "{q: a=b}\n",
            "{\"url\": https://example.com/?q=1&lang=en}\n",
            "{\"lead\": =foo}\n",
            "{\"spaced\": a = b}\n",
            "{\"empty\": a=}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"query\": \"a=b&c=d\", \"n\": 1}\n",
                "{\"param\": \"page=2\"}\n",
                "{\"filter\": \"user_id=42&active=true\"}\n",
                "{\"expr\": \"x=1+2\", \"zh\": \"city=北京&lang=zh\"}\n",
                "[\"a=1\", \"b=2&c=3\"]\n",
                "{\"quoted\": \"a=b\", \"n\": 1}\n",
                "{\"q\": \"a=b\"}\n",
                "{\"url\": \"https://example.com/?q=1&lang=en\"}\n",
                "{\"lead\": =foo}\n",
                "{\"spaced\": a = b}\n",
                "{\"empty\": \"a=\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 1, 8, 2));
        assert_eq!(r.fixes.unquoted_value, 10);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 10"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 2));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_colon_messages_become_strings() {
        let input = concat!(
            "{\"msg\": ERROR: failed}\n",
            "{\"msg\": WARN: retry later}\n",
            "{\"msg\": ERROR:, \"n\": 1}\n",
            "{\"text\": note: check logs}\n",
            "{\"empty\": INFO:}\n",
            "{\"zh\": 错误: 连接失败}\n",
            "{\"quoted\": \"ERROR: failed\", \"n\": 1}\n",
            "{msg: ERROR: failed}\n",
            "{\"pair\": aa:bb}\n",
            "{\"tight\": ERROR:failed}\n",
            "{\"spaced\": key : value}\n",
            "{\"colon\": : foo}\n",
            "[ERROR: failed, WARN: retry later]\n",
            "{\"punct\": ERROR: failed!}\n",
            "{\"q\": ERROR: is it ready?}\n",
            "{\"tab\": ERROR:\tfailed}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"msg\": \"ERROR: failed\"}\n",
                "{\"msg\": \"WARN: retry later\"}\n",
                "{\"msg\": ERROR:, \"n\": 1}\n",
                "{\"text\": \"note: check logs\"}\n",
                "{\"empty\": INFO:}\n",
                "{\"zh\": \"错误: 连接失败\"}\n",
                "{\"quoted\": \"ERROR: failed\", \"n\": 1}\n",
                "{\"msg\": \"ERROR: failed\"}\n",
                "{\"pair\": aa:bb}\n",
                "{\"tight\": ERROR:failed}\n",
                "{\"spaced\": key : value}\n",
                "{\"colon\": : foo}\n",
                "[\"ERROR: failed\", \"WARN: retry later\"]\n",
                "{\"punct\": \"ERROR: failed!\"}\n",
                "{\"q\": \"ERROR: is it ready?\"}\n",
                "{\"tab\": \"ERROR:\\tfailed\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (16, 1, 9, 6));
        assert_eq!(r.fixes.unquoted_value, 10);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 10"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (10, 0, 6));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_percentages_become_strings() {
        let input = concat!(
            "{\"cpu\": 50%, \"change\": -3.5%}\n",
            "[12%, .5%, +2%]\n",
            "{\"quoted\": \"50%\", \"n\": 10}\n",
            "{rate: 25%}\n",
            "{\"space\": 50 %, \"word\": 50%bad, \"plain\": 50}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cpu\": \"50%\", \"change\": \"-3.5%\"}\n",
                "[\"12%\", \".5%\", \"+2%\"]\n",
                "{\"quoted\": \"50%\", \"n\": 10}\n",
                "{\"rate\": \"25%\"}\n",
                "{\"space\": 50 %, \"word\": 50%bad, \"plain\": 50}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 1, 3, 1));
        assert_eq!(r.fixes.unquoted_value, 6);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn percent_phrases_and_spaced_signs_become_strings() {
        let input = concat!(
            "{\"discount\": 50% off}\n",
            "{\"sale\": 20% discount, \"q\": 1}\n",
            "{\"space\": 50 %, \"change\": -3.5 %}\n",
            "{\"phrase\": 10% per year}\n",
            "[15% off, +2 %]\n",
            "{rate: 25% off}\n",
            "{\"missing\": 50% b: 2}\n",
            "{\"quoted\": \"50% off\", \"n\": 50}\n",
            "{\"word\": 50%bad}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"discount\": \"50% off\"}\n",
                "{\"sale\": \"20% discount\", \"q\": 1}\n",
                "{\"space\": \"50 %\", \"change\": \"-3.5 %\"}\n",
                "{\"phrase\": \"10% per year\"}\n",
                "[\"15% off\", \"+2 %\"]\n",
                "{\"rate\": \"25% off\"}\n",
                "{\"missing\": \"50%\", \"b\": 2}\n",
                "{\"quoted\": \"50% off\", \"n\": 50}\n",
                "{\"word\": 50%bad}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (9, 1, 7, 1));
        assert_eq!(r.fixes.unquoted_value, 9);
        assert_eq!(r.fixes.unquoted_key, 2);
        assert_eq!(r.fixes.missing_comma, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 9"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn percent_with_tab_before_sign_is_escaped() {
        let input = "{\"p\": 50\t% off, \"q\": -3.5\t%}\n";
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            "{\"p\": \"50\\t% off\", \"q\": \"-3.5\\t%\"}\n"
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (1, 0, 1, 0));
        assert_eq!(r.fixes.unquoted_value, 2);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (1, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_local_paths_become_strings() {
        let input = concat!(
            "{\"path\": /var/log/app.log}\n",
            "{\"rel\": ./config/app.toml, \"up\": ../shared/data.csv}\n",
            "{\"home\": ~/notes/todo.md, \"dir\": /var/log/}\n",
            "{\"win\": C:\\logs\\app.log}\n",
            "{\"winfwd\": C:/logs/app.log}\n",
            "[./a.txt, /tmp/b.log, C:\\Temp\\c.txt]\n",
            "{path: /tmp/x \"n\": 2}\n",
            "{\"quoted\": \"/tmp/x\", \"n\": 1}\n",
            "{\"bare\": foo/bar}\n",
            "{\"slash\": /}\n",
            "{\"dots\": ./}\n",
            "{\"drive\": C:\\}\n",
            "{数据: /资料/题库.jsonl}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"path\": \"/var/log/app.log\"}\n",
                "{\"rel\": \"./config/app.toml\", \"up\": \"../shared/data.csv\"}\n",
                "{\"home\": \"~/notes/todo.md\", \"dir\": \"/var/log/\"}\n",
                "{\"win\": \"C:\\\\logs\\\\app.log\"}\n",
                "{\"winfwd\": \"C:/logs/app.log\"}\n",
                "[\"./a.txt\", \"/tmp/b.log\", \"C:\\\\Temp\\\\c.txt\"]\n",
                "{\"path\": \"/tmp/x\", \"n\": 2}\n",
                "{\"quoted\": \"/tmp/x\", \"n\": 1}\n",
                "{\"bare\": \"foo/bar\"}\n",
                "{\"slash\": /}\n",
                "{\"dots\": ./}\n",
                "{\"drive\": C:\\}\n",
                "{\"数据\": \"/资料/题库.jsonl\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (13, 1, 9, 3));
        assert_eq!(r.fixes.unquoted_value, 13);
        assert_eq!(r.fixes.unquoted_key, 2);
        assert_eq!(r.fixes.missing_comma, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 13"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (10, 0, 3));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unquoted_urls_become_strings_without_losing_their_body() {
        let input = concat!(
            "{\"url\": http://example.com/a?b=1#frag}\n",
            "{\"s\": \"https://example.com/x\"}\n",
            "{url: https://example.com/a, \"n\": 1}\n",
            "[ftp://files.example.com/pub/file.txt]\n",
            "{\"bad\": http://}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"url\": \"http://example.com/a?b=1#frag\"}\n",
                "{\"s\": \"https://example.com/x\"}\n",
                "{\"url\": \"https://example.com/a\", \"n\": 1}\n",
                "[\"ftp://files.example.com/pub/file.txt\"]\n",
                "{\"bad\": http://}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 1, 3, 1));
        assert_eq!(r.fixes.unquoted_value, 3);
        assert_eq!(r.fixes.unquoted_key, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 3"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 1));
        assert_eq!(r2.fixes.unquoted_value, 0);
    }

    #[test]
    fn bare_word_values_with_hyphens_and_dots_become_strings() {
        let input = concat!(
            "{\"model\": gpt-4o, \"version\": v1.2.3}\n",
            "{\"name\": claude-3.5-sonnet}\n",
            "[foo-bar, baz.qux]\n",
            "{\"a\": hello-world \"b\": 2}\n",
            "{\"a\": true-ish}\n",
            "{\"a\": 1.2.3}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"model\": \"gpt-4o\", \"version\": \"v1.2.3\"}\n",
                "{\"name\": \"claude-3.5-sonnet\"}\n",
                "[\"foo-bar\", \"baz.qux\"]\n",
                "{\"a\": \"hello-world\", \"b\": 2}\n",
                "{\"a\": true-ish}\n",
                "{\"a\": 1.2.3}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 0, 4, 2));
        assert_eq!(r.fixes.missing_comma, 1);
        assert!(
            r.fixes.detail().contains("unquoted value 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 2));
        assert_eq!(r2.fixes.missing_comma, 0);
    }

    #[test]
    fn bare_email_values_and_at_keys_are_quoted() {
        let input = concat!(
            "{email: alice@example.com}\n",
            "{email: bob+tag@example.org, id: 1}\n",
            "{user@example.com: 1, @type: note}\n",
            "{handle: @alice, domain: @example.com}\n",
            "{\"email\": \"carol+tag@example.com\"}\n",
            "{a+b: 1}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"email\": \"alice@example.com\"}\n",
                "{\"email\": \"bob+tag@example.org\", \"id\": 1}\n",
                "{\"user@example.com\": 1, \"@type\": \"note\"}\n",
                "{\"handle\": \"@alice\", \"domain\": \"@example.com\"}\n",
                "{\"email\": \"carol+tag@example.com\"}\n",
                "{\"a+b\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 5, 0));
        assert_eq!(r.fixes.unquoted_key, 8);
        assert_eq!(r.fixes.unquoted_value, 5);
        assert!(
            r.fixes.detail().contains("unquoted key 8"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 0));
    }

    #[test]
    fn lowercase_python_non_finite_words_become_null() {
        let input = concat!(
            "{\"x\": nan, \"y\": inf, \"z\": -inf}\n",
            "{\"a\": +inf, \"b\": info}\n",
            "{\"n\": NaN, \"i\": Infinity}\n",
            "{\"ok\": 1}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"x\": null, \"y\": null, \"z\": null}\n",
                "{\"a\": null, \"b\": \"info\"}\n",
                "{\"n\": null, \"i\": null}\n",
                "{\"ok\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 1, 3, 0));
        assert_eq!(r.fixes.non_finite, 6);
        assert_eq!(r.fixes.unquoted_value, 1);
        assert!(
            r.fixes.detail().contains("non-finite 6"),
            "{}",
            r.fixes.detail()
        );
        assert!(
            r.fixes.detail().contains("unquoted value 1"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 0));
    }

    #[test]
    fn signed_uppercase_nan_literals_become_null() {
        let input = concat!(
            "{\"a\": +NaN, \"b\": -NaN}\n",
            "{\"a\": [+NaN, -NaN, +nan, -nan, +Infinity, -Infinity]}\n",
            "[+NaN]\n",
            "-NaN\n",
            "{\"a\": \"+NaN\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": null, \"b\": null}\n",
                "{\"a\": [null, null, null, null, null, null]}\n",
                "[null]\n",
                "null\n",
                "{\"a\": \"+NaN\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 1, 4, 0));
        assert_eq!(r.fixes.non_finite, 10);
        assert!(
            r.fixes.detail().contains("non-finite 10"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (5, 0, 0));
        assert_eq!(r2.fixes.non_finite, 0);
    }

    #[test]
    fn python_tuple_literals_become_arrays() {
        let input = concat!(
            "{\"point\": (1, 2)}\n",
            "{\"empty\": ()}\n",
            "{\"one\": (1,)}\n",
            "{\"nested\": ((1, 2), (3, 4))}\n",
            "{\"group\": (1)}\n",
            "{'quoted': ('a', 'b')}\n",
            "(1, 2)\n",
            "{\"inside\": [(), (1,)]}\n",
            "{\"valid\": \"(1, 2)\"}\n",
            "{\"bad\": (1 2)}\n",
            "{\"cut\": (1, 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"point\": [1, 2]}\n",
                "{\"empty\": []}\n",
                "{\"one\": [1]}\n",
                "{\"nested\": [[1, 2], [3, 4]]}\n",
                "{\"group\": 1}\n",
                "{\"quoted\": [\"a\", \"b\"]}\n",
                "[1, 2]\n",
                "{\"inside\": [[], [1]]}\n",
                "{\"valid\": \"(1, 2)\"}\n",
                "{\"bad\": (1 2)}\n",
                "{\"cut\": (1, 2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 1, 8, 2));
        assert_eq!(r.fixes.python_literal, 11);
        assert_eq!(r.fixes.single_quote, 3);
        assert!(
            r.fixes.detail().contains("python literal 11"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 2));
    }

    #[test]
    fn unquoted_keys_with_hyphens_and_dots_are_quoted() {
        let input = concat!(
            "{user-name: alice, user-id: 1}\n",
            "{user.name: bob, user.age: 30}\n",
            "{\"user-name\": alice, \"x-y\": 1}\n",
            "{true: 1, false: 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"user-name\": \"alice\", \"user-id\": 1}\n",
                "{\"user.name\": \"bob\", \"user.age\": 30}\n",
                "{\"user-name\": \"alice\", \"x-y\": 1}\n",
                "{\"true\": 1, \"false\": 2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 0, 4, 0));
        assert_eq!(r.fixes.unquoted_key, 6);
        assert_eq!(r.fixes.unquoted_value, 3);
        assert!(
            r.fixes.detail().contains("unquoted key 6"),
            "{}",
            r.fixes.detail()
        );
        assert!(
            r.fixes.detail().contains("unquoted value 3"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 0));
    }

    #[test]
    fn numeric_keys_are_quoted() {
        let input = concat!(
            "{1: \"one\", 2: \"two\"}\n",
            "{1.5: \"x\", -2: \"y\"}\n",
            "{\"1\": \"ok\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"1\": \"one\", \"2\": \"two\"}\n",
                "{\"1.5\": \"x\", \"-2\": \"y\"}\n",
                "{\"1\": \"ok\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (3, 1, 2, 0));
        assert_eq!(r.fixes.unquoted_key, 4);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (3, 0, 0));
    }

    #[test]
    fn equals_and_arrow_separators_become_colons() {
        let input = concat!(
            "{a=1, b=2}\n",
            "{\"a\"=>1, \"b\"=>2}\n",
            "{'a'=>1, 'b'=2}\n",
            "{\"a\" = \"b\", \"c\" = \"d\"}\n",
            "[{\"x\"=1}]\n",
            "{\"s\": \"a=1\", \"t\": \"x=>y\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\":1, \"b\":2}\n",
                "{\"a\":1, \"b\":2}\n",
                "{\"a\":1, \"b\":2}\n",
                "{\"a\" : \"b\", \"c\" : \"d\"}\n",
                "[{\"x\":1}]\n",
                "{\"s\": \"a=1\", \"t\": \"x=>y\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 5, 0));
        assert_eq!(r.fixes.unquoted_key, 2);
        assert_eq!(r.fixes.single_quote, 2);
        assert_eq!(r.fixes.missing_colon, 0);
        assert_eq!(r.fixes.equals_separator, 9);
        assert!(
            r.fixes.detail().contains("equals separator 9"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 0));
        assert_eq!(r2.fixes.equals_separator, 0);
    }

    #[test]
    fn missing_colons_after_quoted_keys_are_inserted() {
        let input = concat!(
            "{\"a\" 1, \"b\" 2}\n",
            "{\"a\" \"x\"}\n",
            "{\"a\" [1, 2], \"b\" {\"c\" 3}}\n",
            "{\"a\" true}\n",
            "{\"a\" bare}\n",
            "{\"a\": 1}\n",
            "{\"a\" 1 \"b\" 2}\n",
            "{\"a\"}\n",
            "{\"a\":, \"b\": 2}\n",
            "{\"a\" \"b\": 2}\n",
            "{a 1, b 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1, \"b\": 2}\n",
                "{\"a\": \"x\"}\n",
                "{\"a\": [1, 2], \"b\": {\"c\": 3}}\n",
                "{\"a\": true}\n",
                "{\"a\": \"bare\"}\n",
                "{\"a\": 1}\n",
                "{\"a\": 1, \"b\": 2}\n",
                "{\"a\"}\n",
                "{\"a\":, \"b\": 2}\n",
                "{\"a\" \"b\": 2}\n",
                "{\"a\": 1, \"b\": 2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 1, 7, 3));
        assert_eq!(r.fixes.missing_colon, 12);
        assert_eq!(r.fixes.missing_comma, 1);
        assert_eq!(r.fixes.unquoted_key, 2);
        assert_eq!(r.fixes.unquoted_value, 1);
        assert!(
            r.fixes.detail().contains("missing colon 12"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 3));
        assert_eq!(r2.fixes.missing_colon, 0);
    }

    #[test]
    fn bare_keys_without_colons_are_quoted_with_a_colon_inserted() {
        let input = concat!(
            "{a 1, b 2}\n",
            "{a [1, 2], b {\"c\" 3}}\n",
            "{1 2, -3 4}\n",
            "{a}\n",
            "{a: 1, b 2}\n",
            "{true 1}\n",
            "{\"a\": 1 b 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1, \"b\": 2}\n",
                "{\"a\": [1, 2], \"b\": {\"c\": 3}}\n",
                "{\"1\": 2, \"-3\": 4}\n",
                "{a}\n",
                "{\"a\": 1, \"b\": 2}\n",
                "{\"true\": 1}\n",
                "{\"a\": 1, \"b\": 2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 0, 6, 1));
        assert_eq!(r.fixes.unquoted_key, 10);
        assert_eq!(r.fixes.missing_colon, 10);
        assert_eq!(r.fixes.missing_comma, 1);
        assert!(
            r.fixes.detail().contains("unquoted key 10"),
            "{}",
            r.fixes.detail()
        );
        assert!(
            r.fixes.detail().contains("missing colon 10"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 1));
        assert_eq!(r2.fixes.unquoted_key, 0);
        assert_eq!(r2.fixes.missing_colon, 0);
    }

    #[test]
    fn spaced_number_signs_are_normalized() {
        let input = concat!(
            "{\"a\": - 1, \"b\": + 2}\n",
            "{\"a\": - 1.5, \"b\": + .5}\n",
            "{\"a\": [+ 3, - 4, - 0x10, + 0b11]}\n",
            "{\"a\": - 0.25e+2}\n",
            "- 7\n",
            "{\"a\": \"- 1\"}\n",
            "{\"a\": - Infinity, \"b\": + nan}\n",
            "{\"a\": -  NaN, \"b\": +  inf}\n",
            "{\"a\": - }\n",
            "{\"a\": - 1 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": -1, \"b\": 2}\n",
                "{\"a\": -1.5, \"b\": 0.5}\n",
                "{\"a\": [3, -4, -16, 3]}\n",
                "{\"a\": -0.25e+2}\n",
                "-7\n",
                "{\"a\": \"- 1\"}\n",
                "{\"a\": null, \"b\": null}\n",
                "{\"a\": null, \"b\": null}\n",
                "{\"a\": - }\n",
                "{\"a\": - 1 2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 1, 7, 2));
        assert_eq!(r.fixes.number_syntax, 10);
        assert_eq!(r.fixes.non_finite, 4);
        assert!(
            r.fixes.detail().contains("number syntax 10"),
            "{}",
            r.fixes.detail()
        );
        assert!(
            r.fixes.detail().contains("non-finite 4"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (10, 8, 0, 2)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn loose_number_syntax_is_normalized() {
        let input = concat!(
            "{\"a\": +1, \"b\": .5}\n",
            "{\"a\": -.5, \"b\": 1.}\n",
            "{\"a\": +0.25, \"b\": 1.e2}\n",
            "{\"a\": [+1, .5, -0.5, 1.]}\n",
            "+1\n",
            ".5\n",
            "1.\n",
            "{\"a\": +01}\n",
            "{\"a\": 1.2.3}\n",
            "{\"a\": 1e+2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1, \"b\": 0.5}\n",
                "{\"a\": -0.5, \"b\": 1.0}\n",
                "{\"a\": 0.25, \"b\": 1.0e2}\n",
                "{\"a\": [1, 0.5, -0.5, 1.0]}\n",
                "1\n",
                "0.5\n",
                "1.0\n",
                "{\"a\": 1}\n",
                "{\"a\": 1.2.3}\n",
                "{\"a\": 1e+2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 1, 8, 1));
        assert_eq!(r.fixes.number_syntax, 13);
        assert!(
            r.fixes.detail().contains("number syntax 13"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 1));
        assert_eq!(r2.fixes.number_syntax, 0);
    }

    #[test]
    fn numeric_type_suffixes_are_dropped() {
        let input = concat!(
            "{\"a\": 1.5f, \"b\": 2D, \"c\": 3L, \"d\": 10u, \"e\": 4m, \"f\": 5n}\n",
            "{\"a\": 0xFFL, \"b\": 0b1010u, \"c\": 0o17l}\n",
            "{\"a\": 1_000L, \"b\": 1e3f, \"c\": -2.5d, \"d\": +3U}\n",
            "{\"s\": \"1.5f\", \"t\": \"2L\"}\n",
            "{\"a\": 1x}\n",
            "{\"a\": 2f3}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1.5, \"b\": 2, \"c\": 3, \"d\": 10, \"e\": 4, \"f\": 5}\n",
                "{\"a\": 255, \"b\": 10, \"c\": 15}\n",
                "{\"a\": 1000, \"b\": 1e3, \"c\": -2.5, \"d\": 3}\n",
                "{\"s\": \"1.5f\", \"t\": \"2L\"}\n",
                "{\"a\": 1x}\n",
                "{\"a\": 2f3}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 3, 2));
        assert_eq!(r.fixes.number_syntax, 13);
        assert!(
            r.fixes.detail().contains("number syntax 13"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 2));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn long_numeric_type_suffixes_are_dropped() {
        let input = concat!(
            "{\"a\": 1.0f64, \"b\": 2u32, \"c\": 10UL, \"d\": 3LL, \"e\": 4ULL, \"f\": 5usize}\n",
            "{\"a\": 6i8, \"b\": 7isize, \"c\": 8f32, \"d\": 9.5F64}\n",
            "{\"a\": 0xFFu8, \"b\": 0b1010UL, \"c\": 0o17usize}\n",
            "{\"a\": 2f3, \"b\": 1x}\n",
            "{\"a\": 1u32x}\n",
            "{\"s\": \"2u32\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1.0, \"b\": 2, \"c\": 10, \"d\": 3, \"e\": 4, \"f\": 5}\n",
                "{\"a\": 6, \"b\": 7, \"c\": 8, \"d\": 9.5}\n",
                "{\"a\": 255, \"b\": 10, \"c\": 15}\n",
                "{\"a\": 2f3, \"b\": 1x}\n",
                "{\"a\": 1u32x}\n",
                "{\"s\": \"2u32\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 3, 2));
        assert_eq!(r.fixes.number_syntax, 13);
        assert!(
            r.fixes.detail().contains("number syntax 13"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 2));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn radix_integers_are_written_as_decimal() {
        let input = concat!(
            "{\"a\": 0x1F}\n",
            "{\"a\": -0X10, \"b\": 0b101, \"c\": 0o17}\n",
            "{\"a\": 0xFFFFFFFFFFFFFFFF}\n",
            "[\"0x1F\", 0x0, 0b0, 0o0]\n",
            "{\"a\": +0xA}\n",
            "{\"a\": 0x}\n",
            "{\"a\": 0x1G}\n",
            "{\"a\": 0b102}\n",
            "{\"a\": 0o18}\n",
            "{\"a\": 0x1.5}\n",
            "{\"a\": 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 31}\n",
                "{\"a\": -16, \"b\": 5, \"c\": 15}\n",
                "{\"a\": 18446744073709551615}\n",
                "[\"0x1F\", 0, 0, 0]\n",
                "{\"a\": 10}\n",
                "{\"a\": 0x}\n",
                "{\"a\": 0x1G}\n",
                "{\"a\": 0b102}\n",
                "{\"a\": 0o18}\n",
                "{\"a\": 0x1.5}\n",
                "{\"a\": 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 0, 5, 6));
        assert_eq!(r.fixes.number_syntax, 9);
        assert!(
            r.fixes.detail().contains("number syntax 9"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (5, 0, 6));
        assert_eq!(r2.fixes.number_syntax, 0);
    }

    #[test]
    fn digit_separators_are_removed_from_numbers() {
        let input = concat!(
            "{\"a\": 1_000, \"b\": 0.000_1}\n",
            "{\"a\": 1_0.2_5e1_0}\n",
            "{\"a\": 0xFF_FF, \"b\": 0b1010_1010, \"c\": 0o1_7}\n",
            "1_000\n",
            "{\"a\": 1__0}\n",
            "{\"a\": 1_}\n",
            "{\"a\": 0x_FF}\n",
            "{\"a\": 1_.5}\n",
            "{\"a\": 1._5}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1000, \"b\": 0.0001}\n",
                "{\"a\": 10.25e10}\n",
                "{\"a\": 65535, \"b\": 170, \"c\": 15}\n",
                "1000\n",
                "{\"a\": 1__0}\n",
                "{\"a\": 1_}\n",
                "{\"a\": 0x_FF}\n",
                "{\"a\": 1_.5}\n",
                "{\"a\": 1._5}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (9, 0, 4, 5));
        assert_eq!(r.fixes.number_syntax, 7);
        assert!(
            r.fixes.detail().contains("number syntax 7"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (4, 0, 5));
        assert_eq!(r2.fixes.number_syntax, 0);
    }

    #[test]
    fn leading_zeros_in_integer_parts_are_dropped() {
        let input = concat!(
            "{\"id\": 007, \"zip\": 02134}\n",
            "[00, 0, -007, 00.5, 0.5, 1e007]\n",
            "{\"s\": \"007\", \"v\": \"02134\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"id\": 7, \"zip\": 2134}\n",
                "[0, 0, -7, 0.5, 0.5, 1e007]\n",
                "{\"s\": \"007\", \"v\": \"02134\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (3, 1, 2, 0));
        assert_eq!(r.fixes.number_syntax, 5);
        assert!(
            r.fixes.detail().contains("number syntax 5"),
            "{}",
            r.fixes.detail()
        );
        assert!(r.problems.is_empty());
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (3, 0, 0));
        assert_eq!(r2.fixes.number_syntax, 0);
    }

    #[test]
    fn trailing_commas_after_json_values_are_removed() {
        let input = concat!(
            "{\"a\": 1},\n",
            "{\"a\": 1},   \n",
            "[1, 2],,\n",
            "{\"a\": 1}, {\"b\": 2}\n",
            "{\"a\": 1} ,\n",
            "{\"a\": 1}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1}\n",
                "{\"a\": 1}   \n",
                "[1, 2]\n",
                "{\"a\": 1}, {\"b\": 2}\n",
                "{\"a\": 1} \n",
                "{\"a\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 4, 1));
        assert_eq!(r.fixes.trailing_comma, 4);
        assert_eq!(r.fixes.duplicate_comma, 1);
        assert!(
            r.fixes.detail().contains("trailing comma 4"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (6, 5, 0, 1)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn runs_of_trailing_semicolons_after_json_values_are_removed() {
        let input = concat!(
            "{\"a\": 1};;\n",
            "{\"a\": 1}; ;  \n",
            "[1, 2];;;\n",
            "{\"a\": 1};\n",
            "{\"a\": 1}; {\"b\": 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1}\n",
                "{\"a\": 1}   \n",
                "[1, 2]\n",
                "{\"a\": 1}\n",
                "{\"a\": 1}; {\"b\": 2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 0, 4, 1));
        assert_eq!(r.fixes.trailing_semicolon, 8);
        assert!(
            r.fixes.detail().contains("trailing semicolon 8"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (5, 4, 0, 1)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn trailing_semicolons_after_json_values_are_removed() {
        let input = concat!(
            "{\"a\": 1};\n",
            "{\"a\": 1};   \n",
            "{'b': 2};\n",
            "{\"a\": 1} ;\n",
            "{\"a\": 1}; {\"b\": 2}\n",
            "{\"a\": 1};;\n",
            "{\"a\": 1}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1}\n",
                "{\"a\": 1}   \n",
                "{\"b\": 2}\n",
                "{\"a\": 1} \n",
                "{\"a\": 1}; {\"b\": 2}\n",
                "{\"a\": 1}\n",
                "{\"a\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 1, 5, 1));
        assert_eq!(r.fixes.trailing_semicolon, 6);
        assert_eq!(r.fixes.single_quote, 1);
        assert!(
            r.fixes.detail().contains("trailing semicolon 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (6, 0, 1));
        assert_eq!(r2.fixes.trailing_semicolon, 0);
    }

    #[test]
    fn missing_commas_between_members_and_elements_are_inserted() {
        let input = concat!(
            "{\"a\": 1 \"b\": 2}\n",
            "{\"a\": \"x\" \"b\": \"y\"}\n",
            "{\"a\": true \"b\": false}\n",
            "{\"a\": [1, 2] \"b\": {\"c\": 3}}\n",
            "{\"a\": 1 \"b\": 2 \"c\": 3}\n",
            "{\"a\":1\"b\":2}\n",
            "[1 2 3]\n",
            "[\"a\" \"b\"]\n",
            "[[1] [2] {\"k\": 4}]\n",
            "[true false null]\n",
            "{\"a\":1,\"b\":2}\n",
            "{\"a\": 1,}\n",
            "{\"a\": 1 \"b\"}\n",
            "[truefalse]\n",
            "[\"a\" \"b\"] trailing\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1, \"b\": 2}\n",
                "{\"a\": \"x\", \"b\": \"y\"}\n",
                "{\"a\": true, \"b\": false}\n",
                "{\"a\": [1, 2], \"b\": {\"c\": 3}}\n",
                "{\"a\": 1, \"b\": 2, \"c\": 3}\n",
                "{\"a\":1,\"b\":2}\n",
                "[1, 2, 3]\n",
                "[\"a\", \"b\"]\n",
                "[[1], [2], {\"k\": 4}]\n",
                "[true, false, null]\n",
                "{\"a\":1,\"b\":2}\n",
                "{\"a\": 1}\n",
                "{\"a\": 1 \"b\"}\n",
                "[truefalse]\n",
                "[\"a\" \"b\"] trailing\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (15, 1, 11, 3));
        assert_eq!(r.fixes.missing_comma, 14);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert!(
            r.fixes.detail().contains("missing comma 14"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (12, 0, 3));
        assert_eq!(r2.fixes.missing_comma, 0);
    }

    #[test]
    fn unfixable_lines_are_left_alone_and_counts_are_not_claimed() {
        let input = b"{\"a\":}\n{\"a\":1,} junk\n";
        let (out, r) = run(input);
        assert_eq!(out, input);
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (2, 0, 0, 2));
        assert_eq!(r.fixes, FixCounts::default());
        assert_eq!(r.problems.len(), 2);
        assert_eq!(r.problems[0].line, 1);
        assert_eq!(r.problems[0].at, 0);
        assert!(
            r.problems[0]
                .message
                .contains("a value is missing after the key"),
            "{}",
            r.problems[0].message
        );
        assert_eq!(r.problems[1].line, 2);
        assert_eq!(r.problems[1].at, 7);
        assert!(
            r.problems[1].message.contains("still invalid after fixes")
                && r.problems[1]
                    .message
                    .contains("more text after the line's JSON value"),
            "{}",
            r.problems[1].message
        );
    }

    #[test]
    fn valid_lines_blank_lines_and_file_bom_are_copied_byte_for_byte() {
        for input in [
            b"  {\"a\": 1}  \r\n\r\n{\"b\":2}".as_slice(),
            b"\xEF\xBB\xBF{\"a\":1}\n".as_slice(),
        ] {
            let (out, r) = run(input);
            assert_eq!(out, input);
            assert_eq!((r.repaired, r.unrepaired), (0, 0));
        }
    }

    #[test]
    fn crlf_and_lines_without_a_break_keep_their_endings() {
        let (out, r) = run(b"{\"a\":1,}\r\n{\"b\":2}\r\n[1,]");
        assert_eq!(out, b"{\"a\":1}\r\n{\"b\":2}\r\n[1]");
        assert_eq!((r.lines, r.valid, r.repaired), (3, 1, 2));
    }

    #[test]
    fn words_and_punctuation_inside_strings_are_untouched() {
        let input = b"{\"s\":\"True False None NaN Infinity -Infinity ,]} True\"}\n";
        let (out, r) = run(input);
        assert_eq!(out, input);
        assert_eq!(
            (r.lines, r.valid, r.repaired, r.fixes.total()),
            (1, 1, 0, 0)
        );
    }

    #[test]
    fn python_and_javascript_quoting_and_bare_keys_become_json() {
        let input = concat!(
            "{'a': 'it\\'s fine', 'q': 'say \"hi\"', 'u': \"ok\"}\n",
            "{a: 1, b: 'two', c: undefined, d: {e: [True, None]}, f: 'tab\there'}\n",
            "{'bad': 'x',}\n",
            "{'unrepaired': }\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "{\"a\": \"it's fine\", \"q\": \"say \\\"hi\\\"\", \"u\": \"ok\"}\n",
                "{\"a\": 1, \"b\": \"two\", \"c\": null, \"d\": {\"e\": [true, null]}, \
                 \"f\": \"tab\\there\"}\n",
                "{\"bad\": \"x\"}\n",
                "{'unrepaired': }\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 0, 3, 1));
        assert_eq!(
            r.fixes,
            FixCounts {
                trailing_comma: 1,
                duplicate_comma: 0,
                trailing_semicolon: 0,
                semicolon_separator: 0,
                leading_separator: 0,
                missing_comma: 0,
                missing_colon: 0,
                missing_bracket: 0,
                equals_separator: 0,
                python_literal: 2,
                js_literal: 1,
                sql_literal: 0,
                ruby_literal: 0,
                ruby_symbol: 0,
                non_finite: 0,
                number_syntax: 0,
                single_quote: 9,
                template_string: 0,
                string_prefix: 0,
                smart_quote: 0,
                full_width: 0,
                full_width_number: 0,
                unicode_space: 0,
                unescaped_quote: 0,
                comment: 0,
                unwrapped: 0,
                unquoted_key: 6,
                unquoted_value: 0,
                control_char: 1,
                bad_escape: 0,
                bom: 0,
            }
        );
        assert_eq!(r.problems.len(), 1);
        assert_eq!(r.problems[0].line, 4);
        assert!(
            r.problems[0].message.contains("still invalid after fixes"),
            "{}",
            r.problems[0].message
        );
    }

    #[test]
    fn single_quoted_strings_decode_hex_escapes() {
        let (out, r) = run(br#"{'s': '\x41'}"#);
        assert_eq!(String::from_utf8(out).unwrap(), "{\"s\": \"A\"}");
        assert_eq!(
            (
                r.repaired,
                r.unrepaired,
                r.fixes.single_quote,
                r.fixes.bad_escape
            ),
            (1, 0, 2, 1)
        );
    }

    #[test]
    fn single_quotes_inside_valid_json_strings_are_left_alone() {
        let input = b"{\"a\": \"it's fine\"}\n{\"b\": \"bare key {a: 1}, 'x'\"}\n";
        let (out, r) = run(input);
        assert_eq!(out, input);
        assert_eq!(
            (r.lines, r.valid, r.repaired, r.fixes.total()),
            (2, 2, 0, 0)
        );
    }

    #[test]
    fn smart_quotes_become_json_string_delimiters() {
        let input = concat!(
            "{“name”: “Alice”, “n”: 1}\n",
            "{‘a’: ‘b’}\n",
            "{“k”: 1,}\n",
            "{\"text\": \"他说“你好”\"}\n",
            "{\"text\": \"他说“你好”\",}\n",
            "{“quote”: “she said \"hi\"”}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "{\"name\": \"Alice\", \"n\": 1}\n",
                "{\"a\": \"b\"}\n",
                "{\"k\": 1}\n",
                "{\"text\": \"他说“你好”\"}\n",
                "{\"text\": \"他说“你好”\"}\n",
                "{\"quote\": \"she said \\\"hi\\\"\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 5, 0));
        assert_eq!(r.fixes.trailing_comma, 2);
        assert!(
            r.fixes.detail().contains("smart-quoted string 8"),
            "{}",
            r.fixes.detail()
        );
        assert!(r.problems.is_empty());
        // An unmatched smart quote is not guessed at: the line stays as it was.
        let (out, r) = run("{“bad”: “unterminated}\n".as_bytes());
        assert_eq!(out, "{“bad”: “unterminated}\n".as_bytes());
        assert_eq!((r.lines, r.repaired, r.unrepaired), (1, 0, 1));
    }

    #[test]
    fn full_width_quotes_become_json_string_delimiters() {
        let input = concat!(
            "{＂name＂: ＂Alice＂, ＂n＂: 1}\n",
            "{＇a＇: ＇b＇}\n",
            "{＂k＂: 1,}\n",
            "{\"text\": \"他说＂你好＂\"}\n",
            "{\"text\": \"他说＂你好＂\",}\n",
            "{＂quote＂: ＂she said \"hi\"＂}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "{\"name\": \"Alice\", \"n\": 1}\n",
                "{\"a\": \"b\"}\n",
                "{\"k\": 1}\n",
                "{\"text\": \"他说＂你好＂\"}\n",
                "{\"text\": \"他说＂你好＂\"}\n",
                "{\"quote\": \"she said \\\"hi\\\"\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 5, 0));
        assert_eq!(r.fixes.trailing_comma, 2);
        assert_eq!(r.fixes.full_width, 8);
        assert!(
            r.fixes.detail().contains("full-width punctuation 8"),
            "{}",
            r.fixes.detail()
        );
        assert!(r.problems.is_empty());
        let (out, r) = run("{＂bad＂: ＂unterminated}\n".as_bytes());
        assert_eq!(out, "{＂bad＂: ＂unterminated}\n".as_bytes());
        assert_eq!((r.lines, r.repaired, r.unrepaired), (1, 0, 1));
    }

    #[test]
    fn comments_are_stripped_and_comment_only_lines_are_removed() {
        let input = concat!(
            "{\"a\":1} // trailing\n",
            "// banner\n",
            "  /* lead */{\"b\": [1, 2,]}/* tail */\n",
            "{\"url\": \"https://example.com/a//b\", \"s\": \"/* not */\"}\n",
            "{\"d\": 1,/* trailing */} // note\n",
            "{\"e\": 1} /* unclosed\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "{\"a\":1}\n",
                "  {\"b\": [1, 2]}\n",
                "{\"url\": \"https://example.com/a//b\", \"s\": \"/* not */\"}\n",
                "{\"d\": 1}\n",
                "{\"e\": 1} /* unclosed\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 4, 1));
        assert_eq!(r.fixes.trailing_comma, 2);
        assert!(
            r.fixes.detail().contains("comment 6"),
            "{}",
            r.fixes.detail()
        );
        assert_eq!(r.problems.len(), 1);
        assert_eq!(r.problems[0].line, 6);
        let (out, r) = run(b"{\"a\":1}\r\n// gone\r\n{\"b\":2}\r\n");
        assert_eq!(out, b"{\"a\":1}\r\n{\"b\":2}\r\n");
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (3, 2, 1, 0));
    }

    #[test]
    fn hash_comments_are_stripped_and_comment_only_lines_are_removed() {
        let input = concat!(
            "{\"a\": 1} # trailing note\n",
            "# banner\n",
            "   # indented\n",
            "{\"b\": 2,} # after comma\n",
            "{\"s\": \"keep # this\"}\n",
            "{\"c\": 3}#tight\n",
            "{\"d\": 4} #\n",
            "{\"frag\": \"http://example.com/#part\"}\n",
            "{'a': '#1'}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1}\n",
                "{\"b\": 2}\n",
                "{\"s\": \"keep # this\"}\n",
                "{\"c\": 3}\n",
                "{\"d\": 4}\n",
                "{\"frag\": \"http://example.com/#part\"}\n",
                "{\"a\": \"#1\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (9, 2, 7, 0));
        assert_eq!(r.fixes.comment, 6);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert_eq!(r.fixes.single_quote, 2);
        assert!(
            r.fixes.detail().contains("comment 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (7, 0, 0));
    }

    #[test]
    fn double_slash_paths_stay_whole() {
        let input = concat!(
            "{\"cmd\": echo //server/share}\n",
            "{\"cmd\": cp //server/share/file /tmp/}\n",
            "{\"cmd\": ls //server/share}\n",
            "{\"cmd\": //server/share}\n",
            "{\"path\": //server/share/file.txt}\n",
            "{\"url\": //cdn.example.com/app.js}\n",
            "{\"a\": 1} // trailing\n",
            "{\"cmd\": ls /*}\n",
            "{\"list\": [1, //server/share]}\n",
            "{\"cmd\": echo //note}\n",
            "{\"a\": 2} //see/docs\n",
            "[1, 2] //see/docs\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"cmd\": \"echo //server/share\"}\n",
                "{\"cmd\": \"cp //server/share/file /tmp/\"}\n",
                "{\"cmd\": \"ls //server/share\"}\n",
                "{\"cmd\": \"//server/share\"}\n",
                "{\"path\": \"//server/share/file.txt\"}\n",
                "{\"url\": \"//cdn.example.com/app.js\"}\n",
                "{\"a\": 1}\n",
                "{\"cmd\": \"ls /*\"}\n",
                "{\"list\": [1, \"//server/share\"]}\n",
                "{\"cmd\": \"echo\"}\n",
                "{\"a\": 2}\n",
                "[1, 2]\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (12, 0, 12, 0));
        assert_eq!(r.fixes.comment, 4);
        assert_eq!(r.fixes.unquoted_value, 9);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (12, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn comment_markers_attached_to_values_are_quoted_not_truncated() {
        let input = concat!(
            "{\"lang\": C#}\n",
            "{\"lang2\": F#}\n",
            "{\"frag\": foo#bar}\n",
            "{\"path\": foo//bar}\n",
            "{\"both\": C#/dotnet}\n",
            "{\"comment\": 1} # trailing note\n",
            "{\"comment2\": 2}#tight\n",
            "# banner\n",
            "   # indented\n",
            "{\"s\": \"keep # and // raw\"}\n",
            "{\"url\": http://example.com/a?b=1#frag}\n",
            "{\"badmix\": foo/*x*/bar}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"lang\": \"C#\"}\n",
                "{\"lang2\": \"F#\"}\n",
                "{\"frag\": \"foo#bar\"}\n",
                "{\"path\": \"foo//bar\"}\n",
                "{\"both\": \"C#/dotnet\"}\n",
                "{\"comment\": 1}\n",
                "{\"comment2\": 2}\n",
                "{\"s\": \"keep # and // raw\"}\n",
                "{\"url\": \"http://example.com/a?b=1#frag\"}\n",
                "{\"badmix\": foo/*x*/bar}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (12, 1, 10, 1));
        assert_eq!(r.fixes.comment, 4);
        assert_eq!(r.fixes.unquoted_value, 6);
        assert!(
            r.fixes.detail().contains("comment 4"),
            "{}",
            r.fixes.detail()
        );
        assert!(
            r.fixes.detail().contains("unquoted value 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn slash_bearing_values_are_quoted_whole() {
        let input = concat!(
            "{\"ratio\": 1/2}\n",
            "{\"frac\": 3/4}\n",
            "{\"chain\": 1/2/3}\n",
            "{\"neg\": -1/2}\n",
            "{\"speed\": 100km/h}\n",
            "{\"rate\": 10MB/s}\n",
            "{\"type\": text/plain}\n",
            "{\"ct\": application/json}\n",
            "{\"vendor\": application/vnd.api+json}\n",
            "{\"ua\": Mozilla/5.0}\n",
            "{\"route\": foo/bar}\n",
            "{\"api\": users/42}\n",
            "{\"version\": 1.2.3/rc1}\n",
            "{\"expr\": true/false}\n",
            "{\"state\": on/off}\n",
            "{\"path\": foo/bar/baz}\n",
            "{\"query\": a/b/c?d=e}\n",
            "{\"pair\": cat/dog}\n",
            "{\"score\": 7/10}\n",
            "{\"cidr\": 192.168.1.0/24}\n",
            "{\"trailing\": foo/}\n",
            "{\"comment\": 1} // trailing note\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"ratio\": \"1/2\"}\n",
                "{\"frac\": \"3/4\"}\n",
                "{\"chain\": \"1/2/3\"}\n",
                "{\"neg\": \"-1/2\"}\n",
                "{\"speed\": \"100km/h\"}\n",
                "{\"rate\": \"10MB/s\"}\n",
                "{\"type\": \"text/plain\"}\n",
                "{\"ct\": \"application/json\"}\n",
                "{\"vendor\": \"application/vnd.api+json\"}\n",
                "{\"ua\": \"Mozilla/5.0\"}\n",
                "{\"route\": \"foo/bar\"}\n",
                "{\"api\": \"users/42\"}\n",
                "{\"version\": \"1.2.3/rc1\"}\n",
                "{\"expr\": \"true/false\"}\n",
                "{\"state\": \"on/off\"}\n",
                "{\"path\": \"foo/bar/baz\"}\n",
                "{\"query\": \"a/b/c?d=e\"}\n",
                "{\"pair\": \"cat/dog\"}\n",
                "{\"score\": \"7/10\"}\n",
                "{\"cidr\": \"192.168.1.0/24\"}\n",
                "{\"trailing\": foo/}\n",
                "{\"comment\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (22, 0, 21, 1));
        assert_eq!(r.fixes.comment, 1);
        assert_eq!(r.fixes.unquoted_value, 20);
        assert!(
            r.fixes.detail().contains("unquoted value 20"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (21, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn hash_bearing_values_are_quoted_not_stripped_as_comments() {
        let input = concat!(
            "{\"tag\": #urgent}\n",
            "{\"id\": #123}\n",
            "{\"color\": #ff00aa}\n",
            "{\"todo\": [#todo]}\n",
            "{\"tags\": [alpha, #bar]}\n",
            "{\"nested\": {\"tag\": #nested}}\n",
            "{\"comment\": 1} # trailing note\n",
            "{\"comment2\": 2}#tight\n",
            "{\"s\": \"#keep\"}\n",
            "{\"colors\": [#fff, #000]}\n",
            "{\"fw\": ＃urgent}\n",
            "{\"hash\": #banner trailing}\n",
            "# banner\n",
            "   # indented\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"tag\": \"#urgent\"}\n",
                "{\"id\": \"#123\"}\n",
                "{\"color\": \"#ff00aa\"}\n",
                "{\"todo\": [\"#todo\"]}\n",
                "{\"tags\": [\"alpha\", \"#bar\"]}\n",
                "{\"nested\": {\"tag\": \"#nested\"}}\n",
                "{\"comment\": 1}\n",
                "{\"comment2\": 2}\n",
                "{\"s\": \"#keep\"}\n",
                "{\"colors\": [\"#fff\", \"#000\"]}\n",
                "{\"fw\": \"＃urgent\"}\n",
                "{\"hash\": #banner trailing}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (14, 1, 12, 1));
        assert_eq!(r.fixes.comment, 4);
        assert_eq!(r.fixes.unquoted_value, 10);
        assert!(
            r.fixes.detail().contains("comment 4"),
            "{}",
            r.fixes.detail()
        );
        assert!(
            r.fixes.detail().contains("unquoted value 10"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (11, 0, 1));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn sql_style_and_full_width_hash_comments_are_removed() {
        let input = concat!(
            "-- leading note\n",
            "{\"a\": 1} -- trailing note\n",
            "{\"a\": 2, -- after comma\n",
            "[1, 2] -- end\n",
            "{\"a\": \"x\" -- after string\n",
            "{\"a\": \"x\" // after string\n",
            "{\"s\": \"a -- b\"}\n",
            "{\"a\": foo--bar}\n",
            "{\"a\": 1} ＃ full-width note\n",
            "＃ only comment\n",
            "{\"s\": \"＃ keep\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1}\n",
                "{\"a\": 2}\n",
                "[1, 2]\n",
                "{\"a\": \"x\"}\n",
                "{\"a\": \"x\"}\n",
                "{\"s\": \"a -- b\"}\n",
                "{\"a\": \"foo--bar\"}\n",
                "{\"a\": 1}\n",
                "{\"s\": \"＃ keep\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 2, 9, 0));
        assert_eq!(r.fixes.comment, 8);
        assert_eq!(r.fixes.full_width, 2);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert_eq!(r.fixes.unquoted_value, 1);
        assert!(
            r.fixes.detail().contains("comment 8"),
            "{}",
            r.fixes.detail()
        );
        assert!(
            r.fixes.detail().contains("full-width punctuation 2"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (9, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn backtick_template_strings_become_json_strings() {
        let input = concat!(
            "{\"s\": `hello`}\n",
            "{'s': `say \"hi\"`}\n",
            "{`key`: `value`}\n",
            "{\"n\": `line\\nnext`}\n",
            "{\"tick\": `a \\`b\\` c`}\n",
            "{\"tpl\": `x=${name}`}\n",
            "{\"ok\": \"`raw`\"}\n",
            "{`braces`: `{not json}`}\n",
            "{\"bad\": `unclosed}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"s\": \"hello\"}\n",
                "{\"s\": \"say \\\"hi\\\"\"}\n",
                "{\"key\": \"value\"}\n",
                "{\"n\": \"line\\nnext\"}\n",
                "{\"tick\": \"a `b` c\"}\n",
                "{\"tpl\": \"x=${name}\"}\n",
                "{\"ok\": \"`raw`\"}\n",
                "{\"braces\": \"{not json}\"}\n",
                "{\"bad\": `unclosed}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (9, 1, 7, 1));
        assert_eq!(r.fixes.template_string, 9);
        assert_eq!(r.fixes.single_quote, 1);
        assert!(
            r.fixes.detail().contains("template string 9"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (8, 0, 1));
        assert_eq!(r2.fixes.template_string, 0);
    }

    #[test]
    fn python_string_prefixes_are_dropped_and_raw_strings_stay_literal() {
        let input = concat!(
            r#"{"a": b"bytes"}"#,
            "\n",
            r#"{"a": u'unicode'}"#,
            "\n",
            r#"{"a": f"hello {name}"}"#,
            "\n",
            r#"{"a": rb'raw\n'}"#,
            "\n",
            r#"{"a": R"say \"hi\""}"#,
            "\n",
            r#"{"a": b'\x41'}"#,
            "\n",
            r#"{"ok": "b\"x\""}"#,
            "\n",
            r#"{"bad": R"unclosed}"#,
            "\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                r#"{"a": "bytes"}"#,
                "\n",
                r#"{"a": "unicode"}"#,
                "\n",
                r#"{"a": "hello {name}"}"#,
                "\n",
                r#"{"a": "raw\\n"}"#,
                "\n",
                r#"{"a": "say \\\"hi\\\""}"#,
                "\n",
                r#"{"a": "A"}"#,
                "\n",
                r#"{"ok": "b\"x\""}"#,
                "\n",
                r#"{"bad": R"unclosed}"#,
                "\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 1, 6, 1));
        assert_eq!(r.fixes.string_prefix, 6);
        assert_eq!(r.fixes.single_quote, 3);
        assert_eq!(r.fixes.bad_escape, 1);
        assert!(
            r.fixes.detail().contains("string prefix 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (8, 7, 0, 1)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unescaped_apostrophes_between_letters_in_single_quoted_strings_stay_literal() {
        let input = concat!(
            r#"{"#,
            r#"'text': 'it's fine'}"#,
            "\n",
            r#"{"#,
            r#"'it's': 1}"#,
            "\n",
            r#"{"#,
            r#"'words': 'can't won't'}"#,
            "\n",
            r#"['x' 1]"#,
            "\n",
            r#"{"#,
            r#"'a': 'it\'s', 'b': 'x'}"#,
            "\n",
            r#"{"#,
            r#"'ok': "it's fine"}"#,
            "\n",
            r#"{"plain": "it's fine"}"#,
            "\n",
            r#"{"#,
            r#"'bad': 'unclosed}"#,
            "\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                r#"{"text": "it's fine"}"#,
                "\n",
                r#"{"it's": 1}"#,
                "\n",
                r#"{"words": "can't won't"}"#,
                "\n",
                r#"["x", 1]"#,
                "\n",
                r#"{"a": "it's", "b": "x"}"#,
                "\n",
                r#"{"ok": "it's fine"}"#,
                "\n",
                r#"{"plain": "it's fine"}"#,
                "\n",
                r#"{"#,
                r#"'bad': 'unclosed}"#,
                "\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 1, 6, 1));
        assert_eq!(r.fixes.single_quote, 11);
        assert_eq!(r.fixes.unescaped_quote, 4);
        assert_eq!(r.fixes.missing_comma, 1);
        assert!(
            r.fixes.detail().contains("unescaped quote 4"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (8, 7, 0, 1)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn full_width_colon_comma_and_semicolon_outside_strings_become_ascii() {
        let input = concat!(
            r#"{"a"： 1， "b"： 2}"#,
            "\n",
            r#"{“c”： 3， "d"： 4}"#,
            "\n",
            r#"{"a"： [1， 2，]}"#,
            "\n",
            r#"{"s": "1，2：3"}"#,
            "\n",
            r#"{'k'： 'v'}"#,
            "\n",
            r#"{"a"： 1}；"#,
            "\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                r#"{"a": 1, "b": 2}"#,
                "\n",
                r#"{"c": 3, "d": 4}"#,
                "\n",
                r#"{"a": [1, 2]}"#,
                "\n",
                r#"{"s": "1，2：3"}"#,
                "\n",
                r#"{"k": "v"}"#,
                "\n",
                r#"{"a": 1}"#,
                "\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 5, 0));
        assert_eq!(r.fixes.full_width, 12);
        assert_eq!(r.fixes.smart_quote, 1);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert_eq!(r.fixes.single_quote, 2);
        assert_eq!(r.fixes.trailing_semicolon, 1);
        assert!(
            r.fixes.detail().contains("full-width punctuation 12"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (6, 6, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn full_width_brackets_and_parens_outside_strings_become_ascii() {
        let input = concat!(
            "｛\"a\": 1｝\n",
            "［1， 2］\n",
            "（1, 2）\n",
            "{\"p\": （3, 4）}\n",
            "｛\"s\": \"（1，2）\"｝\n",
            "｛\"a\": 1，｝\n",
            "｛\"a\": \"x\"｝\n",
            "｛\"n\": ［1， 2］｝\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1}\n",
                "[1, 2]\n",
                "[1, 2]\n",
                "{\"p\": [3, 4]}\n",
                "{\"s\": \"（1，2）\"}\n",
                "{\"a\": 1}\n",
                "{\"a\": \"x\"}\n",
                "{\"n\": [1, 2]}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 0, 8, 0));
        assert_eq!(r.fixes.full_width, 21);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert_eq!(r.fixes.python_literal, 2);
        assert!(
            r.fixes.detail().contains("full-width punctuation 21"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (8, 8, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn full_width_equals_separators_become_colons() {
        let input = concat!(
            "{\"a\" ＝ 1, \"b\" ＝ \"x\"}\n",
            "{\"a\"＝>2}\n",
            "{'a' ＝ 'b'}\n",
            "{\"s\": \"＝>\", \"t\": \"a＝b\"}\n",
            "{\"a\"： 1, \"b\" ＝ 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\" : 1, \"b\" : \"x\"}\n",
                "{\"a\":2}\n",
                "{\"a\" : \"b\"}\n",
                "{\"s\": \"＝>\", \"t\": \"a＝b\"}\n",
                "{\"a\": 1, \"b\" : 2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 1, 4, 0));
        assert_eq!(r.fixes.full_width, 6);
        assert_eq!(r.fixes.equals_separator, 5);
        assert_eq!(r.fixes.single_quote, 2);
        assert!(
            r.fixes.detail().contains("equals separator 5"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (5, 5, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn full_width_signs_before_non_finite_become_null() {
        let input = concat!(
            "{\"a\": ＋inf, \"b\": －NaN}\n",
            "{\"a\": ＋ Infinity, \"b\": －  nan}\n",
            "{\"a\": \"＋inf\", \"b\": \"－NaN\"}\n",
            "{\"a\": ＋1, \"b\": － 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": null, \"b\": null}\n",
                "{\"a\": null, \"b\": null}\n",
                "{\"a\": \"＋inf\", \"b\": \"－NaN\"}\n",
                "{\"a\": 1, \"b\": -2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 1, 3, 0));
        assert_eq!(r.fixes.non_finite, 4);
        assert_eq!(r.fixes.full_width_number, 6);
        assert_eq!(r.fixes.number_syntax, 2);
        assert!(
            r.fixes.detail().contains("non-finite 4"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (4, 4, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn full_width_digits_and_number_signs_become_ascii() {
        let input = concat!(
            "{\"a\": １２３, \"b\": ４．５}\n",
            "[－１, ＋２, ０．２５]\n",
            "{\"s\": \"１２３＋－．inside\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 123, \"b\": 4.5}\n",
                "[-1, 2, 0.25]\n",
                "{\"s\": \"１２３＋－．inside\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (3, 1, 2, 0));
        assert_eq!(r.fixes.full_width_number, 14);
        assert_eq!(r.fixes.number_syntax, 1);
        assert!(
            r.fixes.detail().contains("full-width number 14"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (3, 3, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unicode_spaces_outside_strings_become_ascii_spaces() {
        let input = concat!(
            "{\u{3000}\"a\":\u{3000}1, \"b\":\u{00a0}2}\n",
            "[1,\u{3000}2,\u{00a0}3]\n",
            "{\"s\": \"keep\u{3000}\u{00a0}inside\"}\n",
            "{\"a\": 1,\u{3000}}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{ \"a\": 1, \"b\": 2}\n",
                "[1, 2, 3]\n",
                "{\"s\": \"keep\u{3000}\u{00a0}inside\"}\n",
                "{\"a\": 1 }\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 1, 3, 0));
        assert_eq!(r.fixes.unicode_space, 6);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert!(
            r.fixes.detail().contains("Unicode space 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (4, 4, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn other_horizontal_unicode_spaces_become_ascii_spaces() {
        let input = concat!(
            "{\u{2003}\"a\":\u{2009}1, \"b\":\u{202f}2}\n",
            "[1,\u{205f}2,\u{1680}3]\n",
            "{\"s\": \"keep\u{2003}\u{2009}\u{202f}inside\"}\n",
            "{\"a\": 1,\u{2000}}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{ \"a\": 1, \"b\": 2}\n",
                "[1, 2, 3]\n",
                "{\"s\": \"keep\u{2003}\u{2009}\u{202f}inside\"}\n",
                "{\"a\": 1 }\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 1, 3, 0));
        assert_eq!(r.fixes.unicode_space, 6);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert!(
            r.fixes.detail().contains("Unicode space 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (4, 4, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn byte_order_mark_after_leading_spaces_or_tabs_is_stripped() {
        let input = concat!(
            "  \u{feff}{\"a\": 1}\n",
            "\t\u{feff}{'b': 2,}\n",
            "  {\"c\": 3}\n",
            "{\"s\": \"\u{feff}x\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "  {\"a\": 1}\n",
                "\t{\"b\": 2}\n",
                "  {\"c\": 3}\n",
                "{\"s\": \"\u{feff}x\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 2, 2, 0));
        assert_eq!(r.fixes.bom, 2);
        assert_eq!(r.fixes.single_quote, 1);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert!(r.fixes.detail().contains("BOM 2"), "{}", r.fixes.detail());
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (4, 4, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn uppercase_sql_literals_become_json_values() {
        let input = concat!(
            "{\"a\": TRUE, \"b\": FALSE, \"c\": NULL}\n",
            "[TRUE, FALSE, NULL]\n",
            "{\"s\": \"TRUE FALSE NULL\"}\n",
            "{\"a\": True, \"b\": None}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": true, \"b\": false, \"c\": null}\n",
                "[true, false, null]\n",
                "{\"s\": \"TRUE FALSE NULL\"}\n",
                "{\"a\": true, \"b\": null}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (4, 1, 3, 0));
        assert_eq!(r.fixes.sql_literal, 6);
        assert_eq!(r.fixes.python_literal, 2);
        assert!(
            r.fixes.detail().contains("SQL literal 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (4, 4, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn ruby_nil_becomes_null() {
        let input = concat!(
            "{\"a\": nil, \"b\": nil}\n",
            "[nil, {\"c\": nil}]\n",
            "{\"s\": \"nil\", \"n\": nilly, \"w\": a-nil}\n",
            "{\"nil\": 1}\n",
            "{\"a\": nil,}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": null, \"b\": null}\n",
                "[null, {\"c\": null}]\n",
                "{\"s\": \"nil\", \"n\": \"nilly\", \"w\": \"a-nil\"}\n",
                "{\"nil\": 1}\n",
                "{\"a\": null}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (5, 1, 4, 0));
        assert_eq!(r.fixes.ruby_literal, 5);
        assert_eq!(r.fixes.unquoted_value, 2);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert!(
            r.fixes.detail().contains("ruby literal 5"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (5, 5, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn ruby_symbols_become_strings() {
        let input = concat!(
            "{\"status\": :ok}\n",
            "{\"compact\":ok}\n",
            "{\"items\": [:a, :b_c]}\n",
            "{\"note\": :\"in progress\"}\n",
            "{\"quoted\": :'single'}\n",
            "{\"s\": \"x:y\", \"plain\": ok}\n",
            "{\"plain\": \"a:b\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"status\": \"ok\"}\n",
                "{\"compact\":\"ok\"}\n",
                "{\"items\": [\"a\", \"b_c\"]}\n",
                "{\"note\": \"in progress\"}\n",
                "{\"quoted\": \"single\"}\n",
                "{\"s\": \"x:y\", \"plain\": \"ok\"}\n",
                "{\"plain\": \"a:b\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 1, 6, 0));
        assert_eq!(r.fixes.ruby_symbol, 5);
        assert_eq!(r.fixes.unquoted_value, 2);
        assert_eq!(r.fixes.single_quote, 1);
        assert!(
            r.fixes.detail().contains("ruby symbol 5"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (7, 7, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn dates_with_times_and_slashes_become_strings() {
        let input = concat!(
            "{\"d\": 2024-01-01 12:30}\n",
            "{\"d\": 2024-01-01 12:30:45.123}\n",
            "{\"d\": 2024-01-01 12:30:45+08:00}\n",
            "{\"d\": 01/02/2024}\n",
            "{\"d\": 2024/01/02}\n",
            "{\"d\": 1/2/2024}\n",
            "{\"ratio\": 1/2}\n",
            "{\"d\": 2024-01-01 nope}\n",
            "{\"d\": 2024-01-01 12}\n",
            "{\"ratio\": 1/2/3}\n",
            "{\"d\": \"2024-01-01 12:30\"}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"d\": \"2024-01-01 12:30\"}\n",
                "{\"d\": \"2024-01-01 12:30:45.123\"}\n",
                "{\"d\": \"2024-01-01 12:30:45+08:00\"}\n",
                "{\"d\": \"01/02/2024\"}\n",
                "{\"d\": \"2024/01/02\"}\n",
                "{\"d\": \"1/2/2024\"}\n",
                "{\"ratio\": \"1/2\"}\n",
                "{\"d\": 2024-01-01 nope}\n",
                "{\"d\": 2024-01-01 12}\n",
                "{\"ratio\": \"1/2/3\"}\n",
                "{\"d\": \"2024-01-01 12:30\"}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 1, 8, 2));
        assert_eq!(r.fixes.unquoted_value, 8);
        assert!(
            r.fixes.detail().contains("unquoted value 8"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (11, 9, 0, 2)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn dotted_dates_become_strings() {
        let input = concat!(
            "{\"d\": 02.01.2024}\n",
            "{\"d\": 2024.01.02}\n",
            "{\"d\": 1.2.2024}\n",
            "{\"d\": 02.01.2024 12:30}\n",
            "{\"d\": 2024.01.02 12:30 PM}\n",
            "[02.01.2024, 2024.01.02]\n",
            "02.01.2024\n",
            "{\"v\": 1.2.3}\n",
            "{\"v\": 12.34}\n",
            "{\"v\": 2024.01.02.1}\n",
            "{\"v\": 2024.123.4}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"d\": \"02.01.2024\"}\n",
                "{\"d\": \"2024.01.02\"}\n",
                "{\"d\": \"1.2.2024\"}\n",
                "{\"d\": \"02.01.2024 12:30\"}\n",
                "{\"d\": \"2024.01.02 12:30 PM\"}\n",
                "[\"02.01.2024\", \"2024.01.02\"]\n",
                "\"02.01.2024\"\n",
                "{\"v\": 1.2.3}\n",
                "{\"v\": 12.34}\n",
                "{\"v\": 2024.01.02.1}\n",
                "{\"v\": 2024.123.4}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (11, 1, 7, 3));
        assert_eq!(r.fixes.unquoted_value, 8);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (11, 8, 0, 3)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn named_month_dates_become_strings() {
        let input = concat!(
            "{\"d\": 2 Jan 2024}\n",
            "{\"d\": 02 January 2024}\n",
            "{\"d\": Jan 2, 2024}\n",
            "{\"d\": September 15 2023}\n",
            "{\"d\": 2 Jan 2024 12:30}\n",
            "{\"d\": Jan 2, 2024 3:45 PM}\n",
            "[2 Jan 2024, Jan 2, 2024]\n",
            "{\"d\": \"2 Jan 2024\"}\n",
            "{\"d\": Jan 2,2024}\n",
            "{\"d\": 2 jan 2024}\n",
            "Jan 2, 2024\n",
            "{\"d\": 2 Jan}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"d\": \"2 Jan 2024\"}\n",
                "{\"d\": \"02 January 2024\"}\n",
                "{\"d\": \"Jan 2, 2024\"}\n",
                "{\"d\": \"September 15 2023\"}\n",
                "{\"d\": \"2 Jan 2024 12:30\"}\n",
                "{\"d\": \"Jan 2, 2024 3:45 PM\"}\n",
                "[\"2 Jan 2024\", \"Jan 2, 2024\"]\n",
                "{\"d\": \"2 Jan 2024\"}\n",
                "{\"d\": \"Jan 2,2024\"}\n",
                "{\"d\": \"2 jan 2024\"}\n",
                "\"Jan 2, 2024\"\n",
                "{\"d\": 2 Jan}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (12, 1, 10, 1));
        assert_eq!(r.fixes.unquoted_value, 11);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (12, 11, 0, 1)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn spaced_meridiem_times_become_strings() {
        let input = concat!(
            "{\"time\": 12:30 PM}\n",
            "{\"time\": 3:45 PM}\n",
            "{\"time\": 12:30:45 PM}\n",
            "{\"time\": 12:30 AM}\n",
            "{\"time\": 3:45 pm}\n",
            "{\"time\": 12:30 p.m.}\n",
            "{\"time\": 9:00 a.m., \"ok\": true}\n",
            "{\"date\": 2024-01-01 12:30 PM}\n",
            "{\"date\": 2024-01-01 12:30:45 p.m.}\n",
            "{\"date\": 01/02/2024 3:45 PM}\n",
            "{\"time\": 12:30 PM, \"next\": 1}\n",
            "[12:30 PM, 3:45 AM]\n",
            "{\"time\": 12:30 PM EST}\n",
            "{\"msg\": meet at 12:30 PM}\n",
            "12:30 PM\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"time\": \"12:30 PM\"}\n",
                "{\"time\": \"3:45 PM\"}\n",
                "{\"time\": \"12:30:45 PM\"}\n",
                "{\"time\": \"12:30 AM\"}\n",
                "{\"time\": \"3:45 pm\"}\n",
                "{\"time\": \"12:30 p.m.\"}\n",
                "{\"time\": \"9:00 a.m.\", \"ok\": true}\n",
                "{\"date\": \"2024-01-01 12:30 PM\"}\n",
                "{\"date\": \"2024-01-01 12:30:45 p.m.\"}\n",
                "{\"date\": \"01/02/2024 3:45 PM\"}\n",
                "{\"time\": \"12:30 PM\", \"next\": 1}\n",
                "[\"12:30 PM\", \"3:45 AM\"]\n",
                "{\"time\": \"12:30 PM EST\"}\n",
                "{\"msg\": \"meet at 12:30 PM\"}\n",
                "\"12:30 PM\"\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (15, 0, 15, 0));
        assert_eq!(r.fixes.unquoted_value, 16);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (15, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn slash_date_times_and_spaced_zones_become_strings() {
        let input = concat!(
            "{\"d\": 01/02/2024 12:30}\n",
            "{\"d\": 01/02/2024 12:30:45}\n",
            "{\"t\": 12:30 UTC}\n",
            "{\"t\": 12:30:45 UTC}\n",
            "{\"d\": 01/02/2024 12:30 UTC}\n",
            "{\"t\": 12:30 GMT}\n",
            "{\"t\": 9:00 am EST}\n",
            "[01/02/2024 12:30, 2024-01-01 12:30]\n",
            "01/02/2024 12:30\n",
            "12:30 UTC\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"d\": \"01/02/2024 12:30\"}\n",
                "{\"d\": \"01/02/2024 12:30:45\"}\n",
                "{\"t\": \"12:30 UTC\"}\n",
                "{\"t\": \"12:30:45 UTC\"}\n",
                "{\"d\": \"01/02/2024 12:30 UTC\"}\n",
                "{\"t\": \"12:30 GMT\"}\n",
                "{\"t\": \"9:00 am EST\"}\n",
                "[\"01/02/2024 12:30\", \"2024-01-01 12:30\"]\n",
                "\"01/02/2024 12:30\"\n",
                "\"12:30 UTC\"\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 0, 10, 0));
        assert_eq!(r.fixes.unquoted_value, 11);
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!((r2.valid, r2.repaired, r2.unrepaired), (10, 0, 0));
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn semicolons_inside_containers_become_commas_or_vanish() {
        let input = concat!(
            "{\"a\": 1; \"b\": 2}\n",
            "{\"a\": 1, \"b\": 2;}\n",
            "[1; 2;]\n",
            "{\"a\": 1;; \"b\": 2}\n",
            "{\"a\": \"x;y\"}\n",
            "{\"a\": 1\u{ff1b} \"b\": 2}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1, \"b\": 2}\n",
                "{\"a\": 1, \"b\": 2}\n",
                "[1, 2]\n",
                "{\"a\": 1, \"b\": 2}\n",
                "{\"a\": \"x;y\"}\n",
                "{\"a\": 1, \"b\": 2}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 5, 0));
        assert_eq!(r.fixes.semicolon_separator, 4);
        assert_eq!(r.fixes.trailing_semicolon, 2);
        assert_eq!(r.fixes.duplicate_comma, 1);
        assert_eq!(r.fixes.full_width, 1);
        assert!(
            r.fixes.detail().contains("semicolon separator 4"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (6, 6, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn leading_separators_inside_containers_are_dropped() {
        let input = concat!(
            "{, \"a\": 1}\n",
            "{; \"a\": 1}\n",
            "[, 1, 2]\n",
            "[; 1]\n",
            "{ , \"a\": [ , 1]}\n",
            "{\u{ff0c} \"a\": 1}\n",
            "{\u{ff1b} \"a\": 1}\n",
            "{,}\n",
            "{\"a\": \", 1\"}\n",
            "{\"a\": 1}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{ \"a\": 1}\n",
                "{ \"a\": 1}\n",
                "[ 1, 2]\n",
                "[ 1]\n",
                "{  \"a\": [  1]}\n",
                "{ \"a\": 1}\n",
                "{ \"a\": 1}\n",
                "{}\n",
                "{\"a\": \", 1\"}\n",
                "{\"a\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 2, 8, 0));
        assert_eq!(r.fixes.leading_separator, 8);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert_eq!(r.fixes.full_width, 2);
        assert!(
            r.fixes.detail().contains("leading separator 8"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (10, 10, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn missing_closing_brackets_at_the_end_are_added() {
        let input = concat!(
            "{\"a\": 1\n",
            "{\"a\": [1, 2\n",
            "[1, 2\n",
            "{\"a\": 1 // note\n",
            "{\"a\": \"unterminated\n",
            "{\"a\": 1}\n",
            "{\"a\": 1,\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\": 1}\n",
                "{\"a\": [1, 2]}\n",
                "[1, 2]\n",
                "{\"a\": 1}\n",
                "{\"a\": \"unterminated\n",
                "{\"a\": 1}\n",
                "{\"a\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (7, 1, 5, 1));
        assert_eq!(r.fixes.missing_bracket, 6);
        assert_eq!(r.fixes.comment, 1);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert!(
            r.fixes.detail().contains("missing bracket 6"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (7, 6, 0, 1)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn repeated_commas_outside_strings_are_dropped() {
        let input = concat!(
            r#"{"a": 1,, "b": 2}"#,
            "\n",
            r#"[1,, 2,,, 3]"#,
            "\n",
            r#"{"a": 1,,}"#,
            "\n",
            r#"{"s": "a,,b"}"#,
            "\n",
            r#"{'a': 1，，“b”： 2}"#,
            "\n",
            r#"[1, ,2]"#,
            "\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                r#"{"a": 1, "b": 2}"#,
                "\n",
                r#"[1, 2, 3]"#,
                "\n",
                r#"{"a": 1}"#,
                "\n",
                r#"{"s": "a,,b"}"#,
                "\n",
                r#"{"a": 1,"b": 2}"#,
                "\n",
                r#"[1, 2]"#,
                "\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (6, 1, 5, 0));
        assert_eq!(r.fixes.duplicate_comma, 7);
        assert_eq!(r.fixes.trailing_comma, 1);
        assert_eq!(r.fixes.full_width, 3);
        assert_eq!(r.fixes.single_quote, 1);
        assert!(
            r.fixes.detail().contains("duplicate comma 7"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run(&out);
        assert_eq!(again, out);
        assert_eq!(
            (r2.lines, r2.valid, r2.repaired, r2.unrepaired),
            (6, 6, 0, 0)
        );
        assert_eq!(r2.fixes.total(), 0);
    }

    #[test]
    fn unescaped_quotes_inside_strings_are_escaped() {
        let input = concat!(
            "{\"q\": \"say \"hi\" now\"}\n",
            "[\"a \"b\" c\"]\n",
            "{\"key\" with \"quote\": 1}\n",
            "{\"q\": \"say \\\"hi\\\"\"}\n",
            "[\"a\" \"b\"]\n",
            "{\"q\": \"unclosed \"quote}\n",
            "{\"q\": \"trailing \"} more\"}\n",
            "{\"q\":\"比例 \"1:2\" ok\"}\n",
            "{\"q\": \"say \"hi\"\"}\n",
            "{\"say \"hi\"\": 1}\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "{\"q\": \"say \\\"hi\\\" now\"}\n",
                "[\"a \\\"b\\\" c\"]\n",
                "{\"key\\\" with \\\"quote\": 1}\n",
                "{\"q\": \"say \\\"hi\\\"\"}\n",
                "[\"a\", \"b\"]\n",
                "{\"q\": \"unclosed \"quote}\n",
                "{\"q\": \"trailing \"} more\"}\n",
                "{\"q\":\"比例 \\\"1:2\\\" ok\"}\n",
                "{\"q\": \"say \\\"hi\\\"\"}\n",
                "{\"say \\\"hi\\\"\": 1}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (10, 1, 7, 2));
        assert_eq!(r.fixes.unescaped_quote, 12);
        assert_eq!(r.fixes.missing_comma, 1);
        assert!(
            r.fixes.detail().contains("unescaped quote 12"),
            "{}",
            r.fixes.detail()
        );
        let valid = br#"{"q":"say \"hi\""}"#;
        let (out, r) = run(valid);
        assert_eq!(out, valid);
        assert_eq!((r.valid, r.fixes.total()), (1, 0));
    }

    #[test]
    fn unwrap_option_unpacks_one_layer_of_double_encoded_records() {
        let input = concat!(
            "\"{\\\"a\\\":1}\"\n",
            "\"[\\\"x\\\", {\\\"y\\\":2}]\"\n",
            "\"hello\"\n",
            "{\"b\":2}\n",
            "\"  {\\\"c\\\": 3}  \"\n",
            "\"{\\n \\\"a\\\":1\\n}\"\n",
            "\"{\\\"d\\\":4,}\"\n",
            "\u{feff}\"{\\\"e\\\":5}\"\n",
        );
        let (out, r) = run(input.as_bytes());
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "\"{\\\"a\\\":1}\"\n",
                "\"[\\\"x\\\", {\\\"y\\\":2}]\"\n",
                "\"hello\"\n",
                "{\"b\":2}\n",
                "\"  {\\\"c\\\": 3}  \"\n",
                "\"{\\n \\\"a\\\":1\\n}\"\n",
                "\"{\\\"d\\\":4,}\"\n",
                "\"{\\\"e\\\":5}\"\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired), (8, 7, 1));
        assert_eq!(r.fixes.total(), 1);
        assert_eq!(r.fixes.bom, 1);
        let opts = FixOptions { unwrap: true };
        let (out, r) = run_opts(input.as_bytes(), opts);
        assert_eq!(
            String::from_utf8(out.clone()).unwrap(),
            concat!(
                "{\"a\":1}\n",
                "[\"x\", {\"y\":2}]\n",
                "\"hello\"\n",
                "{\"b\":2}\n",
                "{\"c\": 3}\n",
                "\"{\\n \\\"a\\\":1\\n}\"\n",
                "\"{\\\"d\\\":4,}\"\n",
                "{\"e\":5}\n",
            )
        );
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (8, 4, 4, 0));
        assert_eq!(r.fixes.unwrapped, 4);
        assert_eq!(r.fixes.bom, 1);
        assert!(
            r.fixes.detail().contains("unwrapped string 4"),
            "{}",
            r.fixes.detail()
        );
        let (again, r2) = run_opts(&out, opts);
        assert_eq!(again, out);
        assert_eq!((r2.repaired, r2.fixes.unwrapped), (0, 0));
    }

    #[test]
    fn observer_reports_one_edit_per_changed_line_with_exact_offsets() {
        let input = "{\"名\":1}\r\n{\"b\": True}\r\n{\"c\":2,}\r\n{\"d\": \"x\"}\n";
        let (_f, t) = buf(input.as_bytes());
        let mut out = Vec::new();
        let mut edits: Vec<crate::fix_journal::Edit> = Vec::new();
        let r = fix_lines_observed(
            &t,
            &mut out,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
            &mut |edit| edits.push(edit),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            out,
            "{\"名\":1}\r\n{\"b\": true}\r\n{\"c\":2}\r\n{\"d\": \"x\"}\n".as_bytes()
        );
        assert_eq!((r.lines, r.valid, r.repaired), (4, 2, 2));
        assert_eq!(
            edits,
            vec![
                crate::fix_journal::Edit {
                    at: 11,
                    line: 2,
                    before: b"{\"b\": True}\r\n".to_vec(),
                    after: b"{\"b\": true}\r\n".to_vec(),
                },
                crate::fix_journal::Edit {
                    at: 24,
                    line: 3,
                    before: b"{\"c\":2,}\r\n".to_vec(),
                    after: b"{\"c\":2}\r\n".to_vec(),
                },
            ]
        );
    }

    #[test]
    fn observer_reports_no_edits_for_already_valid_lines() {
        let input = b"{\"a\":1}\r\n{\"b\":2}\n{\"c\":3}";
        let (_f, t) = buf(input);
        let mut out = Vec::new();
        let mut edits: Vec<crate::fix_journal::Edit> = Vec::new();
        let r = fix_lines_observed(
            &t,
            &mut out,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
            &mut |edit| edits.push(edit),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, input);
        assert_eq!((r.lines, r.valid, r.repaired), (3, 3, 0));
        assert!(edits.is_empty());
    }

    #[test]
    fn observer_records_removed_lines_as_empty_after_edits() {
        let input = b"{\"a\":1}\r\n// gone\r\n{\"b\":2}\r\n";
        let (_f, t) = buf(input);
        let mut out = Vec::new();
        let mut edits: Vec<crate::fix_journal::Edit> = Vec::new();
        let r = fix_lines_observed(
            &t,
            &mut out,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
            &mut |edit| edits.push(edit),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"{\"a\":1}\r\n{\"b\":2}\r\n");
        assert_eq!((r.lines, r.valid, r.repaired), (3, 2, 1));
        assert_eq!(
            edits,
            vec![crate::fix_journal::Edit {
                at: 9,
                line: 2,
                before: b"// gone\r\n".to_vec(),
                after: Vec::new(),
            }]
        );
    }

    #[test]
    fn observer_records_quarantine_removal_as_one_edit() {
        let input = b"{\"a\":1}\r\nnot json\r\n{\"b\":2}\r\n";
        let (_f, t) = buf(input);
        let (mut out, mut bad) = (Vec::new(), Vec::new());
        let mut edits: Vec<crate::fix_journal::Edit> = Vec::new();
        let r = fix_lines_with_quarantine_observed(
            &t,
            &mut out,
            &mut bad,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
            &mut |edit| edits.push(edit),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"{\"a\":1}\r\n{\"b\":2}\r\n");
        assert_eq!((r.lines, r.valid, r.repaired, r.unrepaired), (3, 2, 0, 1));
        assert_eq!(
            edits,
            vec![crate::fix_journal::Edit {
                at: 9,
                line: 2,
                before: b"not json\r\n".to_vec(),
                after: Vec::new(),
            }]
        );
    }

    #[test]
    fn observer_reports_final_line_without_newline() {
        let input = b"{\"a\":1}\n{\"b\": True}";
        let (_f, t) = buf(input);
        let mut out = Vec::new();
        let mut edits: Vec<crate::fix_journal::Edit> = Vec::new();
        let r = fix_lines_observed(
            &t,
            &mut out,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
            &mut |edit| edits.push(edit),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"{\"a\":1}\n{\"b\": true}");
        assert_eq!((r.lines, r.valid, r.repaired), (2, 1, 1));
        assert_eq!(
            edits,
            vec![crate::fix_journal::Edit {
                at: 8,
                line: 2,
                before: b"{\"b\": True}".to_vec(),
                after: b"{\"b\": true}".to_vec(),
            }]
        );
    }

    #[test]
    fn lost_write_is_unconfirmed_and_never_counted_as_repaired() {
        let (_f, t) = buf(b"{\"a\": True}\n");
        let mut out = Vec::new();
        let mut r = fix_lines(
            &t,
            &mut out,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"{\"a\": true}\n");
        assert_eq!((r.repaired, r.confirmed, r.unconfirmed), (1, 0, 0));
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.jsonl");
        std::fs::write(&target, b"{\"a\": True}\n").unwrap();
        let check = r.apply_proof(&target);
        assert!(!check.agrees());
        assert_eq!((r.repaired, r.confirmed, r.unconfirmed), (0, 0, 1));
        assert_eq!(r.not_confirmed.len(), 1);
        assert_eq!(r.not_confirmed[0].target, "line 1");
        assert_eq!(
            r.not_confirmed[0].status,
            crate::readback::ProofStatus::Unconfirmed
        );
        assert_ne!(r.not_confirmed[0].expected, r.not_confirmed[0].observed);
        let s = r.summary();
        assert!(s.contains("1 unconfirmed"), "{s}");
        assert!(s.contains("line 1"), "{s}");
        assert!(s.contains(&r.not_confirmed[0].expected), "{s}");
    }

    #[test]
    fn landing_write_is_confirmed_on_disk() {
        let (_f, t) = buf(b"{\"a\": True}\n");
        let mut out = Vec::new();
        let mut r = fix_lines(
            &t,
            &mut out,
            FixOptions::default(),
            &CancelFlag::new(),
            None,
        )
        .unwrap()
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.jsonl");
        std::fs::write(&target, &out).unwrap();
        let check = r.apply_proof(&target);
        assert!(check.agrees(), "{}", check.words());
        assert_eq!((r.repaired, r.confirmed, r.unconfirmed), (1, 1, 0));
        assert!(r.not_confirmed.is_empty());
        assert_eq!(
            r.summary(),
            "lines: 1 (already valid 0, repaired 1, unrepaired 0)"
        );
    }
}
