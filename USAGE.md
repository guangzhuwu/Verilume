# Using Verilume

The command line, the `verilume-cli` commands for scripts and the keyboard shortcuts. Every
feature is described in [FEATURES.md](FEATURES.md).

## Command line

```
verilume [OPTIONS] [FILE[:LINE] ...]

  FILE:LINE        open FILE at line LINE (FILE:LINE:COLUMN, as compilers and grep -n
                   print it, works too)
  FOLDER           show FOLDER's files in the side bar
  PROJECT.session  open the work a project file kept: its folder, its files and how
                   each of them was being read
  user@host:/path  a file on a server, read over ssh with your keys (with -f: its
                   last megabyte, then what is added); also ssh://user@host:port/path
  https://URL      a file on the web, read in parts as they are shown (downloaded
                   whole when the server cannot send parts)
  s3://bucket/key  an S3 object, read the same way and signed with the AWS keys of
                   the environment or ~/.aws (AWS_PROFILE); a public object without
                   them; AWS_ENDPOINT_URL for MinIO and other S3-compatible stores
  -                read standard input, following it as it grows
                   (e.g.  journalctl -f | verilume -)
  -n, --line N     go to line N in the last file
  --find TEXT      search for TEXT (from the start, or from --line)
  --regex RE       search for a regular expression; the engine has no
                   look-around and no backreferences, and the error names the
                   rewrite (a capture is reused in the replacement with $1),
                   while a remote search sends the pattern to the server's
                   grep -P, which accepts both
  -f, --follow     follow the files as they grow and are rotated, like tail -F
  --hex            open the files in the hex view
  --new-window     open a window of its own (files otherwise open in the
                   Verilume already running)
  -h, --help       show this help
  -V, --version    print the version
```

## Commands for scripts

For scripts, **`verilume-cli`** (in every download; `verilume --filter …` works too, with the two
dashes: a bare name is a file for `verilume`) runs the same streaming code without a window:

```
verilume-cli filter [-v] [-i] [-w] [-E] PATTERN FILE [-o OUT] [--actor NAME]   lines with (-v: without) a match
verilume-cli levels ERROR,WARN FILE [-o OUT] [--actor NAME]                    lines of these log levels
verilume-cli count [-v] [-i] [-w] [-E] PATTERN FILE             number of matching lines
verilume-cli extract [-E] [-g N] [--count] PATTERN FILE [--actor NAME]          only the matched texts (or counts)
verilume-cli split (--size 100MB | --lines N | --time 1h) FILE [--out-dir DIR] [--csv] [--repeat-header] [--actor NAME]
                                                                parts; a CSV between records;
                                                                --time cuts on the log's own clock
verilume-cli grep [-i] [-w] [-E] PATTERN FILES... | -r DIR      find in files (file:line:text)
verilume-cli head [-n N] FILE / tail [-n N] FILE [--actor NAME]                the first / last N lines
verilume-cli replace [-E] [-k] PATTERN REPLACEMENT FILE | -r DIR [--names '*.log;*.gz'] [--except 'vendor; *.bak'] [--in-place [--bak] [--force]] [--actor NAME]
                                                                Replace All, streamed; -r does every file
                                                                of a folder, one atomic swap each; -k
                                                                writes the replacement in the case the
                                                                match it answers stood in
verilume-cli replace [-k] --pairs LIST FILE | --pairs LIST -r DIR --in-place [--bak] [--force] [--actor NAME]
                                                                each line of LIST is a pair to swap:
                                                                FIND<TAB>WITH or FIND=>WITH. All the
                                                                pairs are found in one pass over the
                                                                file, the list read top down; -k shapes
                                                                each line by the case its match stood in
verilume-cli rename [FILES...] | -r DIR [--names '*.jpg;*.png'] [--except 'vendor; *.bak'] [--take-out X --put-in Y] [-E] [--prefix P] [--suffix S] [--case lower|upper|title] [--number 1[,STEP[,WIDTH]]] [--whole] [--csv] | --apply [--actor NAME]
                                                                the side bar's Rename files… as a batch: the plan answers, --apply writes
verilume-cli dupes DIR [--min 4KB] [--hidden] [--names '*.jpg;*.png'] [--top N] [--csv] [-o OUT] [--actor NAME]
                                                                which files of a folder hold the same bytes
verilume-cli workspace index DIR --out INDEX [--names '*.jsonl;*.md'] [--actor NAME]
                                [--except 'vendor;node_modules'] [--hidden] [--max N] [--follow-links]
                                                                a persistent JSON Lines manifest of a folder's files
verilume-cli workspace refresh INDEX [--root DIR] [--names LIST] [--except LIST] [--hidden] [--actor NAME]
                                [--max N] [--limit N] [--follow-links] [--json]
                                                                update a manifest in place and print what moved
verilume-cli workspace diff A B | INDEX [--limit N] [--json]   compare two manifests, or one with its folder
verilume-cli workspace search INDEX PATTERN [-i] [-w] [-E] [--names LIST] [--except LIST] [--jobs N] [--limit N] [--max-file SIZE] [--json]
                                                                search the manifest's files in parallel, in manifest order
verilume-cli workspace stats INDEX [--json]                     files, bytes and the extension breakdown of a manifest
verilume-cli workspace audit INDEX [--ledger LEDGER]... [--schema] [--shape REF] [--chat] [--actor NAME]
                                [--limit N] [--max N] [--jobs N] [--quiet] [--json]
                                                                open every file the manifest names and say which cannot be trusted
verilume-cli saved / filter --saved NAME [--settings FILE]     searches saved in the app
verilume-cli slice FILE --lines A-B | --bytes A-B | --from T --to T [--with-header] [--actor NAME]   a part, by binary search
verilume-cli diff A B [-w] [-i] [-t] [--mask RE] [-U N] [-q] [--words] [-o OUT] [--actor NAME]
                                                                a unified diff; --words marks the
                                                                words that moved inside a line
verilume-cli diff-bytes A B [-l] [--max N] [--actor NAME]       byte by byte, like cmp (-l: the places as CSV)
verilume-cli diff-dir A B [--by content|size] [--names '*.c;*.h'] [-i] [--hidden] [-q] [--csv] [-o OUT] [--actor NAME]
                                                                two folders compared name by name
verilume-cli only-in A B [-t] [--mask RE] [--actor NAME]        lines of A nowhere in B
verilume-cli diff-table A B --on COL [--actor NAME]             tables compared by key
verilume-cli keydiff BEFORE AFTER [--key F[,F...]] [--patch OUT] [--json] [--actor NAME]   JSON Lines records compared by key
verilume-cli keydiff --against BEFORE FILE... [-r DIR [--names PAT] [--except PAT]] [--key F[,F...]] [--all-findings] [--patch-dir DIR [--force]] [--json] [--actor NAME]
                                                                a folder's records compared against one corpus
verilume-cli sort [-r] [-n] [-i] [-u] [--natural] [--length] [-k FIELD [-t SEP]] FILE / uniq [-c] FILE / words FILE [--actor NAME]    any size, temp runs; -k by column; words gives count word
verilume-cli transform --op upper|lower|title|toggle|numbers|noblanks|merge|trim FILE [--actor NAME]  text ops, streamed
verilume-cli hash FILE... [--algo sha256|all]           the SHA-2 digests, as shasum writes them
verilume-cli format FILE [--style pretty|minify] [--actor NAME]                JSON formatting, streamed
verilume-cli stats FILE...                                      size, lines, encoding, first/last time
verilume-cli merge FILE FILE... [-o OUT] [--actor NAME]                        logs merged by time
verilume-cli convert FILE --to json|jsonl|md|xlsx|csv [-o OUT] [--actor NAME]  tables (JSON Lines, logfmt, web and syslog logs → CSV)
verilume-cli query FILE -q '.status >= 500 and .method = POST' [--actor NAME]   lines that meet a field query (JSON, logfmt, web, syslog)
verilume-cli report FILE [--urls | --minutes | --slow] [--top N] [--actor NAME]  web log: top URLs, 5xx per minute, slowest
verilume-cli redact FILE [-o OUT] [--ips] [--pattern RE]... [--actor NAME]    secrets and e-mails hidden, to share it
verilume-cli sqldump FILE [tables | extract TABLE[,TABLE] | rows TABLE | split] [-o OUT] [--out-dir DIR] [--format csv|jsonl] [--actor NAME]  SQL dump tables, a table's rows as CSV / JSON Lines
verilume-cli sqlite FILE [info | tables | rows TABLE] [-o OUT] [--format csv|jsonl] [--limit N] [--actor NAME]  a SQLite database and the -wal beside it, read without SQLite
verilume-cli parquet FILE [--json] [--actor NAME]                              a Parquet / Arrow file's columns, statistics, row groups
verilume-cli parquet FILE --rows|--jsonl [--columns A,B] [--head N] [-o OUT] [--actor NAME]  its rows as CSV / JSON Lines
verilume-cli validate FILE [--as csv|json|jsonl] [--numeric 3,5] [--chat]  malformed CSV / TSV rows, JSON
                                                                --chat: JSON Lines as chat records
verilume-cli validate -r DIR [--names PAT] [--except PAT] [--as csv|json|jsonl] [--numeric 3,5] [--chat]
                                                                a folder checked file by file, with totals
verilume-cli jsonl-fix FILE... [-o OUT | --in-place [--bak] [--force] | --dry-run] [--actor NAME]
                                [--json] [--unwrap] [--quarantine BAD | --quarantine-dir DIR]
                                [--ledger FILE]
                                                                JSON Lines repaired line by line
verilume-cli jsonl-fix -r DIR [--names PAT] [--except PAT] [--in-place [--bak] [--force] | --dry-run] [--actor NAME]
                                [--json] [--unwrap] [--quarantine-dir DIR] [--ledger FILE]
                                                                JSON Lines batch repaired in place or previewed
verilume-cli jsonl-fix --revert JOURNAL [--dry-run] [--json] [--actor NAME]
                                                                restore a journal's files
verilume-cli csv-fix FILE... [-o OUT | --in-place [--bak] [--force] | --dry-run] [--actor NAME]
                                [--json] [--quarantine BAD | --quarantine-dir DIR] [--ledger FILE]
                                                                stray and unclosed CSV / TSV quotes repaired
verilume-cli csv-fix -r DIR [--names PAT] [--except PAT] [--in-place [--bak] [--force] | --dry-run] [--actor NAME]
                                [--json] [--quarantine-dir DIR] [--ledger FILE]
                                                                CSV / TSV batch repaired in place or previewed
verilume-cli csv-fix --revert JOURNAL [--dry-run] [--json] [--actor NAME]
                                                                restore files from either format
verilume-cli eval-check EVAL [--against TRAIN] [--field PATH] [--threshold 0.8] [--top N] [--actor NAME]
                                                                [--keep OUT] [--keep-train OUT] [-o OUT] [--json]
                                                                near-duplicate or shared
                                                                evaluation records
verilume-cli eval-check -r DIR [--names PAT] [--except PAT] [--against TRAIN] [--field PATH] [--actor NAME]
                                                                [--threshold 0.8] [--top N] [--json]
                                                                a folder checked file by file
verilume-cli schema FILE... [--top N] [-o OUT] [--json] [--actor NAME]          where the records disagree about their fields
verilume-cli schema -r DIR [--names PAT] [--except PAT] [--top N] [-o OUT] [--json] [--actor NAME]
                                                                a folder's records checked file by file, with totals
verilume-cli shapediff BEFORE AFTER [--top N] [-o OUT] [--json] [--actor NAME]      how two corpora differ in shape
verilume-cli shapediff --against REF FILE... [-r DIR [--names PAT] [--except PAT]] [--top N] [--json] [--actor NAME]
                                                                a folder against a reference shape
verilume-cli repair TARGET [TARGET ...] --patches PATCH [--patches PATCH ...] [--patch-dir DIR] [--key id] [--no-add] [--merge-patch] [--strict] [--quiet] [--all-findings] [--protect F[,F ...]] [--write-only F[,F ...]] [--in-place [--bak] [--force] | -o OUT] [--dry-run] [--verify] [--ledger FILE] [--revert LEDGER [--revert LEDGER ...]] [--replay LEDGER [--replay LEDGER ...]] [--all-files] [--actor NAME]
                                                                JSON Lines records corrected by key, the other bytes untouched
verilume-cli csv FILE cut|drop COLS | sort --by COL | where COND... | stats COL | group COL | replace [-i] [-w] [-E] COL PATTERN REPLACEMENT [--actor NAME]
                                                                the table view's column tools; replace changes one column's values only
verilume-cli values FIELD FILE [-o OUT] [--actor NAME]                         a JSON Lines / logfmt field's values
verilume-cli ledger LEDGER... [-r DIR --names '*.jsonl' [--except 'drafts']] [--merge -o OUT] [--force] [--files] [--quiet] [--all-findings] [--patch-dir DIR] [--merge-patch] [--actor NAME]
                                                                a repair's undo records, read or folded into one
verilume-cli ledger-entries LEDGER... [-r DIR --names '*.jsonl' [--except 'drafts']] [--field F] [--record R] [--origin O] [--file F] [--limit N] [--all-findings] [--json]
                                                                which round wrote a record over, one change to a line
verilume-cli reconcile LEDGER... [-r DIR --names '*.jsonl' [--except 'drafts']] [--report OUT] [--json]
                                                                the file against its ledger: matching, superseded, drifted, missing
verilume-cli proposal list [ROOT] [--json]                      the patch inbox read-only, as the app lists it
verilume-cli gaps FILE [--min 30s] [--top N] [--bursts]         silences and storms, by line number
                                                                --bursts: the storms of ten stamps
                                                                inside one second of each other
verilume-cli patterns FILE [--top N] [--rare] [-o OUT] [--actor NAME]          message templates with counts
verilume-cli compare-logs BEFORE AFTER [--top N] [--actor NAME]                 before / after a deploy, as Markdown
verilume-cli traces FILE [--sort slowest|errors|spans|start] [--top N]  distributed traces (OTLP, Jaeger, Zipkin JSON) as CSV
verilume-cli traces FILE TRACE_ID                                one trace as a text waterfall
verilume-cli case CASE add FILE:LINE [--lines N] [--note TEXT] [--actor NAME]   a line into an investigation case
verilume-cli case CASE [show | check [--relocate] | report [-o OUT | --report OUT]] [--actor NAME]  its files and lines, are they in place
verilume-cli ask FILE QUESTION... [--plan] [--json]            the AI assistant (AI → AI settings)
```

`--actor NAME` is an audit label carried into ledger and journal entries; it is stored verbatim
(up to 128 single-line characters) and is never consulted for permission. Writing commands accept it
on the command line and as the `actor` argument of the matching protocol tools. The window records
`window` as the entry point and uses fixed internal labels; the command line and protocol record their
own entry point automatically.

`verilume-cli --help` lists every command; `verilume-cli COMMAND --help` (or `-h`) prints only that
command's part.
`validate FILE --chat` reads JSON Lines as chat training data and names each record that cannot
train as written: a record without `messages`, `conversations` or `prompt`/`completion`, a message
with an unknown role or missing content, an empty conversation, or an assistant tool call without
its `function` name or arguments. The same check is the **Chat records** box in Check JSON, where
each finding jumps to its line and byte.
`validate` also takes several files or a folder (`-r DIR [--names PAT] [--except PAT]`): every file
is checked as the kind it looks like, each problem is prefixed with its file, a file that cannot
be read is named while the rest continue, and the closing counts on stderr say how many files were
clean, had problems, were skipped or failed, with the total number of problems listed. Work files
Verilume leaves beside a file (`.verilume.tmp`, `.bigtext.tmp`, `.bak.tmp`, `.bak`) are skipped.
The exit code is 0 when every file is clean, 1 when any file has a problem and 2 when a file
failed to check.
`jsonl-fix FILE...` repairs the usual syntax dirt in JSON Lines, line by line and streaming:
comments (`//`, `#`, `--` and full-width `＃` to the end of the line and `/* ... */` on the
same line; a `//` that begins a double-slash path such as `//server/share` or
`//cdn.example.com/app.js` stays in the value), a
trailing comma before a closing bracket or after a line's JSON value, repeated commas outside
strings, a run of trailing
semicolons after a line's JSON value, semicolons inside objects and arrays written as commas or
dropped before a closing bracket, a leading comma or semicolon at the start of an object or array
dropped, a missing comma between object members or array elements,
a missing colon or `=` / `=>` separator between an object key and its value, missing closing
braces, brackets or parentheses at the end of a line when the rest reads as JSON, bare word values
(identifiers, including letters from other scripts, hyphens, apostrophes between letters,
dots, `@` and `+`, unquoted shell commands with flags, paths, quoted arguments
(single-quoted shell tokens kept single-quoted, including options after a colon such as
`git log --pretty=format:'%h %s'` or with a space `cmd --opt: 'a b'`, and option or
assignment colons before another token such as `awk -F: -v x=1 '{print $1}'` and
`awk -F, -v OFS=: '{print $1}'`, IPv6 addresses such as `ping -c 1 ::1` and
`echo 2001:db8::1`, colon-bearing shell words such as `echo foo:bar`,
`docker pull nginx:latest`, `git show HEAD:file.txt` and
`cp //server/share/file /tmp/`, trailing and separating `--` in commands
(`ls --`, `git log --`, `ls -- "file"`, `ls -- /tmp`, `tar -- directory`,
`./deploy.sh -- prod`, `ls --, "ok": true`; a single plain word such as
`hello -- comment` still sheds its comment), spaced colon phrases such as
`echo key: value` and `echo note: check logs` (an unquoted word followed
by a colon, space and word stays in the command, while a quoted key or a
`true` value after the colon still starts a member), letter-prefixed
options such as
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
`true||false`), parenthesized subshell commands (`(cd /tmp && ls)`, including after `&&`, `||`, `;`
and `|`), arithmetic commands (`((i++))`, `((count++)) && echo ok`), C-style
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
`git checkout -- file.txt`,
`curl -s https://example.com`, `FOO=bar npm test`), and unquoted
dates and times, including a date and time split by a space (`2024-01-01 12:30`,
`01/02/2024 12:30`), slash- or dot-separated dates (`02.01.2024`, `2024.01.02`),
month-name dates (`2 Jan 2024`, `Jan 2, 2024`, `2 Jan 2024 12:30`), times with a
spaced AM/PM marker
(`12:30 PM`, `9:00 a.m.`, `12:30 PM EST`) and a spaced upper-case zone (`12:30 UTC`),
UUIDs,
URLs (including protocol-relative `//cdn.example.com/app.js`), local file paths (absolute,
relative, home `~/`, double-slash `//server/share` and Windows drive paths, with backslashes
escaped), percentages (`50%`, `50 %`, `-3.5%`, `20% off` and `10% per year`),
`host:port` endpoints such as
`localhost:8080` and `api.example.com:443`, scheme-less endpoints with a path such as
`api.example.com/v1/users` and `localhost:8080/health`, durations (`12ms`, `1.5s`, `350µs`),
spaced durations (`5 minutes`, `2 days ago`), numeric-led prose phrases (`10 out of 10`,
`2 slices of bread`, `3 retries remaining`, `1 in 10`, `3 times faster`, `5 more items`),
byte sizes (`10KB`, `1.5MB`, `2GiB`, `512B`),
spaced units (`30 °C`, `60 mph`, `10 KB`, `50 Mbps`, `60 km/h`, `5 m/s`, `10 MB/s`),
measurement units such as temperatures
(`30°C`, `-5°C`, `98.6°F`, `90°`, `30℃`, `98.6℉`), mass and length (`10kg`, `5cm`, `10km`),
speed (`60mph`), power and voltage (`100W`, `5V`), frequency (`60Hz`), pressure (`101kPa`) and
data rates (`50Mbps`), dimensions such as `1920x1080` and `3840×2160`, currency amounts
such as `€20`, `$19.99`, `-$5`, `$1,299.99`, `100USD`, `USD 100`, `99¢` and `25gbp`, phone
numbers such as `+1-555-123-4567`, `(555) 123-4567` and `555-123-4567`, and
HTTP status phrases such as `200 OK` and
`404 Not Found`, bracketed IPv6 endpoints such as `[::1]`, `[::1]:8080` and
`[::1]:8080/health`, query-like values containing `=` such as `a=b&c=d` and `page=2`, colon
messages such as `ERROR: failed` and `note: check logs`, marker-bearing values such as `C#`,
`F#`, `foo#bar` and `foo//bar` (a `#`, `＃` or `//` attached to a word stays in it; an
attached `/*` leaves the line unreported), slash-bearing values such as `1/2`, `text/plain`,
`Mozilla/5.0` and `foo/bar` (a token with a slash, not ending in it and without a colon, and
full `Mozilla/5.0 (...)` user-agent strings with balanced parentheses and semicolons kept),
hash values such as `#urgent`, `#123`, `#ff00aa` and `＃tag` (a `#` or `＃` directly before
a word or digit after a colon, or after `[`, `(` or a comma inside an array or tuple, stays
in the value; other `#` and `＃` markers start comments), words ending in `!` or `?` such as
`done!` and `retry?`, and IPv4, MAC or IPv6 network addresses) inside objects and arrays,
including runs of words separated by spaces or tabs in an object value
written as one quoted string with tabs escaped
(both
repaired only when the rest of the line is plain JSON, so ambiguous or dirtier lines are left
alone), Python's `True`, `False` and `None`, Python tuple literals (`()` and `(1, 2)` written
as arrays, `(1,)` as a one-element array, `(1)` unwrapped), JavaScript's
`undefined` (written as `null`), SQL's uppercase `TRUE`, `FALSE` and `NULL` (written as
JSON `true`, `false` and `null`), Ruby's `nil` (written as `null`), Ruby symbols (`:ok` and
`:"in progress"`, written as strings), `NaN` (also `+NaN` and
`-NaN`), `Infinity`, `-Infinity` and
`+Infinity`, lowercase `nan`, `inf`, `-inf` and `+inf` (written as `null`), loose numbers (`+1`,
`.5`, `1.` and `1.e2`, normalized to `1`, `0.5`, `1.0` and `1.0e2`), both also with optional
spaces after a leading sign or a full-width `＋`/`－` sign, integer parts with
leading zeros (`007`, `02134`, written as `7`, `2134`), radix integers (`0x1F`,
`0b101` and `0o17`, written as decimal when they fit in 128 bits), digit separators (`1_000`,
`0xFF_FF`, written without underscores), numeric type suffixes (`1.5f`, `2D`, `3L`, `10u`,
`4m`, `5n`, Rust widths like `2u32` and `2.0f64`, and C forms like `10UL` and `3LL`, written
without the suffix), single-quoted strings, Python-prefixed strings
(`b`, `u`, `f`, `r`, `rb`/`br` and `fr`/`rf`, with raw strings keeping backslashes literal),
backtick-quoted template strings (written as JSON strings, `${...}` kept as text), smart-quoted
strings (`“…”` and `‘…’`, written with ASCII double quotes), full-width commas, colons,
semicolons, equals signs, braces, brackets, parentheses and quotation marks outside strings
(`，`, `：`, `；`, `＝`, `｛`, `｝`, `［`, `］`, `（`, `）`, `＂`, `＇`, written as ASCII `,`,
`:`, `;`, `=`, `{`, `}`, `[`, `]`, `(`, `)`, or as JSON string delimiters for `＂…＂` and
`＇…＇`),
full-width digits, plus, minus and decimal point (`０`–`９`, `＋`, `－`, `．`, written as
ASCII), horizontal Unicode spaces (`U+00A0`, `U+1680`, `U+2000`–`U+200A`, `U+202F`,
`U+205F` and `U+3000`, written as ASCII spaces), unescaped
double quotes inside double-quoted strings, unescaped apostrophes between letters inside
single-quoted strings, objects whose bare keys are identifiers, numbers or signed numbers
(letters from other scripts, hyphens, dots, `@` and `+` allowed) or runs of words
separated by spaces or tabs before a colon, raw control
characters inside strings, `\'`, `\xHH`, Python `\UXXXXXXXX` and Rust/JavaScript `\u{...}`
escapes, and unknown or incomplete escapes (`\q`, a short `\u`, a malformed `\xHH`, an
out-of-range `\U` or `\u{...}`), which keep their backslash as a literal, and a byte order mark
at the start of a line or after leading spaces or tabs. Comments inside strings are untouched,
a comment marker attached to a word (`C#`, `foo#bar`, `foo//bar`, `foo/*x*/bar`) is kept with
it rather than starting a comment, a `#` or `＃` in a value position stays as a quoted value, a
block comment without its
closing `*/` is not
stripped, and a line that held only a comment is removed while its line break goes with it. An
unescaped double quote inside a double-quoted string is escaped when the text after it cannot end
the string; a quote followed by another string opener that does not end it is left alone by that
rule. A
line that is already valid, and every blank line, is copied byte for byte with its own
line ending, and the file's own byte order mark is kept. A typographic quote pair is read as a
string delimiter only outside an ASCII-quoted string, so curly quotation marks inside a valid
value stay as content; an unmatched typographic quote is not guessed at and leaves the line
unrepaired. A line is repaired only when the
repaired bytes are valid JSON again; a line that cannot be made valid is left exactly as it was
and listed on stderr, and none of its tentative repairs are counted. With `--unwrap`, a valid
JSON string whose content is one single-line JSON object or array is rewritten to that inner
value, one layer per run, and counts under `unwrapped`; a string holding a line break, invalid
JSON, or any other value is left as it was. `-o OUT` writes the result
to `OUT` instead of the console; naming `FILE` itself or giving `--in-place` rewrites it through a
temporary copy, refusing a file marked read-only or one another program wrote while the run
worked (`--bak` keeps the old copy, `--force` goes past both checks), and `--in-place` cannot be
given with `-o`. A compressed file cannot be rewritten in place; give `-o OUT` with another
name. `--dry-run` reports the same counts, fixes and unrepaired lines without writing anything or
printing repaired lines, and cannot be given with `-o` or `--in-place`. Several `FILE`s, or every
file `-r DIR` reaches (limited by `--names` and cleared by `--except`, which both need `-r`), are
repaired together in place: `--in-place` is required to write and `--dry-run` previews the batch
without touching a file, `-o` has no meaning for a batch, files of Verilume's own work
(`.verilume.tmp`, `.bigtext.tmp`, `.bak.tmp`, `.bak`) are skipped, and a file that cannot be read
or written is reported while the run goes on. In a batch the report goes to stderr with each
changed or still-invalid file by name and then the totals; the exit code is 0 when every line is
valid after the run, 1 when any line is still invalid, and 2 for an error or a failed file. The
counts of a `--dry-run` batch say what would change without touching a file. With `--quarantine BAD`
on one `FILE` repaired with `-o OUT` or `--in-place`, every line that stays invalid is written to
`BAD` as a JSON Lines record naming its 1-based `line`, starting byte `at`, repair `message` and its
`text` without the line break, and is left out of the repaired output with its line ending; a clean
file still writes an empty `BAD`, replacing a stale one. `BAD` may not name the input or output and
refuses a read-only file; writing the sidecar is atomic with the repaired file, so if `BAD` cannot
be written neither is written. A batch and `--dry-run` refuse `--quarantine`. In a batch repaired
with `--in-place`, `--quarantine-dir DIR` writes one sidecar per file into `DIR`, named after the
input with `.bad.jsonl` added, and leaves every line that stays invalid out of its repaired file; a
clean file still writes an empty sidecar, replacing a stale one, and a recursive run does not
ingest sidecars in `DIR`. `DIR` is created if missing, may not be a file, and refuses two inputs
with the same file name or a sidecar that would land on an input; it cannot be combined with
`--quarantine` or `--dry-run`. The batch report names `DIR` once, each per-file JSON record carries
`quarantine` and `quarantined`, and with either switch the exit code is 0 when every line that
stays invalid was quarantined. `--json` writes the
report as JSON records on stdout instead of text on stderr: one record per file naming its file,
`mode` (`preview`, `copy` or `in-place`), whether it `changed`, line counts, `fixes` by kind and
`problems`, `confirmed`, `unconfirmed`, `drifted`, and `not_confirmed` (each target with its
`status`, `expected` and `observed` digests and `reason`), and for a batch a closing
`{"status":"total",...}` record with the file counts and totals; a failed file still goes to stderr
and is counted. An `unconfirmed` target was published and left in place rather than rolled back;
inspect it and its two digests before trusting it, and use `--revert JOURNAL` if it must be taken
back. It goes with `--dry-run`, `-o OUT` or
`--in-place`, because repaired lines written to stdout leave no room for the report.
`--ledger FILE` records every in-place repair in a portable line-fix journal at `FILE`, appending
one entry per changed file before its target is replaced; it needs `--in-place` and refuses
`--dry-run`. Each entry stores the target path relative to the journal, before and after SHA-256
digests and only the changed byte ranges, so a journal stays small for large files. The journal may
not be a file being repaired, and a recursive batch leaves the journal itself out of its scan.
`--revert JOURNAL` restores the files recorded in a journal in reverse order, checking each target's
digest before writing and refusing an entry whose target has changed since the repair; it accepts
only `--dry-run` (which reports what would be restored and writes nothing) and `--json`, refusing
target files, repair flags, recursion, names, quarantine and output options. It reads journals from
`jsonl-fix`, `csv-fix` and the repair workshop window, so entries of both formats can share one
journal; the exit code is 0 when every entry was restored or already undone, and 2 when an entry is
refused or the journal cannot be read. Each restoration appends an undo record, so a second
`--revert` reports the entries as already undone and exits 0. With a `data` folder holding
`dirty.jsonl` and `dirty.csv`:

```
verilume-cli jsonl-fix data/dirty.jsonl --in-place --ledger fix.jsonl
verilume-cli csv-fix data/dirty.csv --in-place --ledger fix.jsonl
verilume-cli jsonl-fix --revert fix.jsonl --dry-run
verilume-cli csv-fix --revert fix.jsonl
```

Both repairs share `fix.jsonl`, the dry run reports both files without writing, and either command's
revert restores both formats in reverse order.
**Save fixed copy…**
in Check JSON writes the same result from the window for the JSON Lines document being checked.
**Save fixed copy…** in Check rows does the same for CSV / TSV when a stray or unclosed quote was
found, refusing to overwrite a file that is open.
`csv-fix FILE...` repairs the quote syntax of a CSV / TSV file, record by record and streaming: a
quote inside an unquoted field, text after a field's closing quote and a quoted field left open at
the end of the file are written again so each reads back as the same value, encoded in the file's
own encoding. Every other byte, line endings and other fields included, is copied as it is. A
record whose field count differs from the table's is counted and listed on stderr, not rewritten.
The table is guessed as in `csv`; `--delimiter`, `--quote`, `--skip`, `--header` and `--no-header`
describe it when guessing is not wanted. Output modes, guarded `--in-place` (`--bak`, `--force`),
`--dry-run`, batches (`FILE...` or `-r DIR [--names PAT] [--except PAT]`) and `--json` records and
their closing total follow `jsonl-fix`; a batch needs `--in-place` or `--dry-run` and refuses `-o`
and compressed files. With `--quarantine BAD` on one `FILE` repaired with `-o OUT` or `--in-place`,
every record whose field count differs is written to `BAD` as a JSON Lines record naming its 1-based
`line`, starting byte `at`, `got` and `want` field counts, `message` and its `text` without the
trailing line break, and is left out of the repaired output with its line ending; a clean file
still writes an empty `BAD`, replacing a stale one. `BAD` may not name the input or output and
refuses a read-only file; writing the sidecar is atomic with the repaired file, so if `BAD` cannot
be written neither is written. A batch and `--dry-run` refuse `--quarantine`. In a batch repaired
with `--in-place`, `--quarantine-dir DIR` writes one sidecar per file into `DIR`, named after the
input with `.bad.jsonl` added, and leaves every record whose field count differs out of its
repaired file; a clean file still writes an empty sidecar, replacing a stale one, and a recursive
run does not ingest sidecars in `DIR`. `DIR` is created if missing, may not be a file, and refuses
two inputs with the same file name or a sidecar that would land on an input; it cannot be combined
with `--quarantine` or `--dry-run`. The batch report names `DIR` once, each per-file JSON record
carries `quarantine` and `quarantined`, and with either switch the exit code is 0 when every record
that differs was quarantined. The exit code is 0 when every record has the table's field count
after the run, 1 when any record still differs, and 2 for an error or a failed file.
`--ledger FILE` records in-place repairs in the same line-fix journal as `jsonl-fix`, and
`--revert JOURNAL` restores files recorded by either command or the window under the same rules;
for example, `csv-fix data/dirty.csv --in-place --ledger fix.jsonl` adds to the journal
`jsonl-fix` writes, and `csv-fix --revert fix.jsonl` restores both formats.
`eval-check EVAL` reads an evaluation set in JSON Lines and names records that repeat or nearly
repeat an earlier record; with `--against TRAIN` it names evaluation records that also appear in
the training file, which is the leakage a benchmark must not have. The text is read from
`messages`, `conversations`, `prompt`/`completion`, `instruction`/`input` or a common field such as
`text`, `question` or `input`, and `--field PATH` names another field (a dotted path reaches
nested values). Similarity is estimated from a MinHash sketch of word shingles (character
shingles for short text), found through a banded-LSH index, so the check streams any size of file
rather than holding its records in memory; a pair is reported at or above `--threshold` (0.8,
from 0 to 1) with both lines, offsets and its estimated similarity. Text lists ten pairs unless
`--top N` says otherwise, and `--json` lists every pair unless `--top` is given. With `--keep OUT`,
the evaluation file is written again without the records that matched an earlier kept record (or,
with `--against`, a record of `TRAIN`), while every other line is copied byte for byte; the report
keeps the matches and names the lines kept and records dropped. With `--keep-train OUT`, which
needs `--against TRAIN`, the training file is written again without the records that match `EVAL`
(`EVAL` is indexed and `TRAIN` is streamed), and the kept lines and dropped records count
`TRAIN`'s lines. `--keep` and `--keep-train` cannot be used together, and both refuse to write
over `EVAL`, `TRAIN` or the report output; the report output refuses to write over `EVAL` or
`TRAIN`. Exit code 1 when any pair is found, and 2 when no record held text to compare. Several
`EVAL` files, or every file `-r DIR` reaches (limited by `--names`, cleared by `--except`), are
checked in one run: each file's report is printed in turn, work files are skipped, a file that
cannot be read is named on stderr while the rest continue, and closing counts name the clean,
finding, skipped and failed files and the total matches; `--json` writes each file's records and
total and closes with a `{"status":"total",...}` record of the same counts and matches. `--keep`,
`--keep-train` and `-o` write one file, so a batch refuses them, and the exit code is 2 when a
file failed.
`--json` gives one JSON record per line on filter, levels, grep, count, stats, replace and saved
(`{file, line, offset, text}`, errors as `{"error": …}`); `replace --in-place` instead gives
`{file, replaced}`, and with `-r` one record for each file it passed over too, its `passed` naming why
(`binary`, `packed`, `read-only`, `io`, `changed`); on `repair` it is the one record of
the run, with its counts, the fields its records gained or lost, and every change — except that a
repair refused by rounds that disagree writes one `{"disagree": …}` record for every field the rounds
said differently, its `said` array naming each round's file, line and value (a round that takes the
field out says `remove`), and then the error that counts them; on `schema` it is one record per
file and, for a batch, a closing total record, on `shapediff` one record for the pair or, for a
batch, one per comparison and a closing total record, on `keydiff` one record for each finding
and then the totals, and for a batch a closing total record after each pair's totals;
on `jsonl-fix` one record per file and, for a batch, a closing total record; with `--ledger` each
record adds `journal` and whether it was `recorded`, and the total adds `journal` and the `recorded`
count;
on `csv-fix` the same per-file records and closing batch total, with record and field counts,
`fixes` split into `stray_quote` and `unclosed_quote`, `journal` and `recorded` when a ledger was
given, and `quarantine` and `quarantined` when a sidecar was named;
on `--revert` one record per entry with `file`, `line`, `ordinal`, `status` (`restored`,
`already_restored`, `would_restore` or `refused`), optional `reason`, and any `quarantine` outcome,
then a closing total with `mode`, `files`, `restored`, `refused`, `skipped` and `dry_run`;
on `eval-check` one record for each matching pair and then the totals (with `--keep` or
`--keep-train`, the totals carry a `clean` or `clean_train` object naming the output and its
kept lines and dropped records), and for a batch a closing batch total after the per-file totals;
on `ledger-entries` one record for each change the rounds left and then the totals, whose `cut`
says the list hit its limit (including when the cap fell inside one entry) and that more changes
exist in the ledgers than were listed;
on `proposal list` one record holding the `proposals`, the `problems` and the `counts`: each
proposal carries its metadata with `state` (`pending`, `applied` or `dismissed`) and, once applied,
an `applied` object of `{at, ledger, undone}` with the ledger path relative to the root when it lies
inside it; malformed or escaping entries are listed in `problems` beside the valid proposals, and
the command creates, changes and deletes nothing, exiting 1 when problems were found and 2 when the
root is missing, not a folder or unreadable;
`workspace index` prints one summary record, `workspace search` one `{file, line, offset, text}` record per
match, and `workspace stats` one summary record with the extension breakdown. `workspace refresh` and
`workspace diff` each print one record with the counts and a `rows` array of `{path, status, from, to}`, where
`status` is `added`, `removed`, `changed`, `missing`, `unreadable` or `over_limit` and `from` and `to` are
`{size, mtime, mtime_ns}` — the side that has no file says so by leaving that half out. `workspace audit`
prints one record with the status counts and a `rows` array of `{path, status, findings, details}`, where
`status` is `ok`, `findings`, `changed`, `missing`, `unreadable`, `skipped` or `skipped_binary`, with
`error` on the rows where nothing was read and `size` and `mtime_ns` on the rows that opened a file.
When a stage honours a cap of its own and leaves records, lines, rows or values out, every report
that summarises the run says so instead of reading as clean: the affected JSON records and the
unified report carry `skipped_over_limit` (how many were skipped), `limit_bytes` (the largest byte
limit behind them, or 0 when the cap counted something else) and a `skips` array of objects naming
each stage, its count, unit, limit name and limit value; text reports append `skipped over limit:
...` to the summary or totals, and the repair workshop window and exported reports show the same
notice. A short count is therefore never mistaken for a clean one, and a run whose records were all
skipped says `none processed` rather than `no findings`. Exit codes stay as documented for each
command (for example `filter` still exits 0 on a short result), so a script that must refuse a short
answer reads the skip fields rather than the exit status. `stats --json` carries
`skipped_over_limit` and `limit_bytes` for the same reason.
`filter`, `count` and `levels` take several files, `*.log` patterns (expanded on Windows too) and
`-r DIR --names '*.log;*.gz'`, printing `file:` before each line (count: per file and a total),
or `--out-dir DIR` for one output per input; compressed inputs are unpacked on the way.
`--except 'vendor; *.bak'` keeps names out of that walk, folder names among them, and a folder named
there is not entered at all; a rule that took nothing away is said on stderr, since the answer on its
own cannot tell a folder the run skipped from a folder whose name was typed a letter wrong. The rule
belongs to the walk rather than to the spelling: `-r DIR` stands
for a whole folder whether anyone meant it or not, while a name written out in a pattern was asked for
by hand — `grep ERROR -r logs --except access.log` passes those files over, and `grep ERROR
'logs/*/*.log'` reads them.
A pattern reaches into folders, because campaigns and log trees are not one flat drawer: `*` and `?`
match inside a folder name too (`logs/*/access.log`, `rounds/w?/*.jsonl`), and `**` stands for any
depth (`data/**/rec.jsonl`). A name with no folder in front of it, `L*.jsonl`, is read in the folder
the command runs in and its files come back as typed, so `L*.jsonl` and `./L*.jsonl` name one file
rather than two. A name that begins with a dot is skipped the way a shell and the side
bar skip it, so `.*` or the folder's own name is how a person asks for one; a name that matches no
file is said as a mistake rather than read as an empty list.
`replace -r DIR --in-place` does Replace All over a folder rather than in one file: each file whose
name fits `--names` and no `--except` rule is read in its own encoding, written to a temp beside it and
swapped in with one
rename, so a run that stops halfway leaves every file either exactly as it was or exactly as the run
made it. What it will not write is reported and passed over: a file that is not text, an archive such
as a rotated `.gz` (its bytes are not the text inside them, and plain text put there opens as nothing),
a file its owner marked read-only, and a file another program changed while the run worked — a sweep
of a thousand logs takes minutes, and a log is being written. `--bak` leaves `file.bak` beside each
file it changed, and a later run passes those copies over, since a second sweep that edited them would
spend the only way back. `--force` writes over the mark and over the newer text alike. Each changed
file prints one line (`N replaced in FILE`); exit code 1 means nothing matched anywhere.
`replace --pairs LIST FILE` swaps a whole list in one pass instead of one pair at a time, which is
what a bulk correction of a text a program wrote wants: the name a transcript misheard, the term a
project renamed. Each line of `LIST` is a pair, the finding and the writing split by a tab, or by
`=>` where a tab is hard to type; `#` starts a comment line and an empty line is skipped. The list
is read the way any file here is read, so a list saved by Notepad brings its Chinese whole. All the
lines are searched at once, and where two of them reach the same place the earlier line of the list
answers it, the way a person working down the list means it. A line's own writing may name its own
groups: with `-E` each finding is a pattern and `$1` in its writing is that pattern's first group,
while a plain line treats `$1` and `\u` as the text they were typed as. `-w` matches each line only
as a whole word, and `-i` folds the case of every one. `-r DIR --in-place` does the same list to
every file of a folder, one swap per file.
`rename` is the one rule the side bar's Rename files… window uses, over a batch given by name or by
`-r DIR` with `--names`. Nothing is written unless `--apply` says so: without it the command prints the
name each file would take and, for the names the folder cannot hold, the reason that stands on the row —
another file of the batch wants the same name, the folder already has that name for something else, two
files want each other's place, or the letters are not letters a folder takes. `--number
START[,STEP[,WIDTH]]` is the window's three boxes, and a field left empty keeps its own default there
too, so `--number 1,,3` counts by one and writes three digits. A run that quietly skipped
three of a thousand names would read as one that finished, so the reasons are the point of the list.
With `--apply` the renames go in the order that leaves each name free before it is claimed, and a folder
this same run renamed carries its contents along. A name the system refuses stops the run where it
stands: what went through stays through, because taking it back would be a second chance to lose a name,
and the line says how many were written before the folder said no.
`workspace` works over folders with many small files. `workspace index DIR --out INDEX` writes a
persistent JSON Lines manifest: a header record naming the root, then one `{path, size, mtime}` record per
file in deterministic order, with `mtime_ns` when the filesystem reports a nanosecond — it is what tells two
writes in the same second apart, so a manifest of a folder you are editing does not go stale unnoticed. Hidden folders are skipped unless `--hidden`; `--names` and `--except` use the
same masks as `grep -r`; the cap is 1,000,000 files by default (`--max` changes it) and a capped run says
so on stderr. The manifest is written atomically, skips `.verilume.tmp` files and never indexes the
destination manifest itself. By default a directory link is not walked and a file link is listed
only when it resolves inside the folder; a link that leaves the folder is skipped.
`--follow-links` walks directory links inside the folder, skipping loops, and refuses a directory
link that leads outside. `workspace search INDEX PATTERN [-i] [-w] [-E]` searches the manifest's
files
with a fixed worker pool (`--jobs`, default available CPUs at most 16) and prints results in manifest order
as `file:line:text` or JSON records; `--limit` caps matches (1,000; one file contributes at most that
many) and `--max-file SIZE` skips larger files. Missing, binary, unreadable, over-limit and
changed-since-index files are counted on stderr; exit code 0 means a match, 1 no match, 2 an error.
`workspace refresh INDEX [--root DIR]` updates a manifest in place and prints the paths that moved: `added`,
`removed` and `changed`, with everything else counted as `same`. It builds the new manifest beside the old one
and moves it over the original only when it is complete, so a cancelled or failing run leaves the manifest as it
was; `--names`, `--except`, `--hidden`, `--max` and `--follow-links` mean what they mean in `index`,
and a manifest built with `--follow-links` keeps following on later refreshes. Past a `--max` cut the
paths an index still names are `over_limit` rather than `removed`, because the folder does hold them.
A folder that is gone is an error: `--root DIR` is how you say the folder moved.
`workspace diff A B` compares two manifests (what B added, dropped and saw change since A), and `workspace diff
INDEX` checks a manifest against the folder it names — read-only, which is the whole difference from `refresh`.
A path with no file there is `missing` when entries are checked one by one and `removed` when a side of the
comparison no longer names it. Neither form opens a file, so nothing is counted as binary. `--limit` caps the
rows printed (1,000) while the counts still cover the comparison, and `truncated` says rows were left out.
`workspace stats INDEX` reports files, bytes and the extension breakdown. A manifest written past `--max`
ends with a record naming where that walk stopped, and both `stats` and `diff` report it as `partial` —
in JSON the number, in prose the sentence "the index stopped at a --max of N" — because the files past N
are in the folder and in neither count. A manifest that covers its folder reports no such number.
`workspace audit INDEX [--ledger LEDGER]... [--schema] [--shape REF] [--chat] [--limit N] [--max N]
[--jobs N] [--quiet] [--json]`
opens every file the manifest names and says what is wrong in it, one row per file: `findings` (a
CSV record with the wrong field count, an unclosed quote, a JSON line that does not parse),
`changed` (the file moved
since the index), `missing` (no file behind the name), `unreadable` (there and not readable, with
what the folder answered kept in `error`), `skipped` (past `--max`) and `skipped_binary` (bytes no
text checker reads). Only the extensions a checker exists for are opened, so a clean row is a checked
file rather than an unchecked one, and `checked_formats()` names them. A row with findings carries
`first_line` (counted from one), the line its first complaint sits on, in `--json` and the exported
report; clicking a finding in the window opens the file at that line. An index that was itself written
past a `--max` is named in the report's notices, because the files its walk left out were never opened
by anything and no row can show that. `--ledger` names a repair
ledger whose newest round each audited file must still agree with; it is repeatable and read-only,
so the audit reports drift, missing records and an undone file without repairing anything.
`--schema` counts what JSON or JSON Lines records do not agree on: fields missing from some
records, fields holding more than one kind of value, and close names that read as each other
misspelled. `--shape REF` compares each JSON or JSON Lines file's shape with the JSON records of
the reference file, naming fields dropped, added, changed in kind and held by every record on only
one side; a reference with no JSON records is refused. `--chat` checks each JSON Lines record as a
chat conversation instead of only as JSON: message roles and content, tool calls, ShareGPT
`conversations` or the legacy `prompt`/`completion` pair, while JSON documents keep the document
check. All three are opt-in and write nothing, and `--json` carries `schema`, `shape` and `chat`.
The audit shares one per-file
measuring with `search`, so the two cannot disagree about a changed or a binary file. `--max` caps
files opened (1,000,000), `--jobs` workers (default available CPUs at most 16), `--limit` rows shown
to a person (1,000) while the counts still cover every file; `--json` emits every row and `--quiet`
none. When a checker's own limit leaves part of a file unread, the audit is short rather than clean:
the JSON adds `skipped_over_limit`, `limit_bytes` and `skips`, the text names each skipped stage
under `short of the whole file`, and the window and exported report carry the same notice. Exit code
0 when nothing needs a person, 1 when some file is `findings`, `changed`, `missing`
or `unreadable`, 2 for an error. The workspace window offers the same ledger check with **Use
repair ledgers…**; the chosen ledgers show as `Checked against ledgers:` above the rows, and the
exported JSON carries `ledgers` while the Markdown report names them in its notices. **JSON schema
findings** and **Use shape reference…** with **Clear** choose the same schema and shape checks in
the window, show the shape reference above the rows, and carry `schema` and `shape` in the exported
JSON while the Markdown report names them. **Chat records** chooses the chat check for JSON Lines,
carries `chat` in the exported JSON and names it in the Markdown report.
`ask` uses the provider set up in the app (or `--provider ID --model M --url URL`, the key from
the provider's environment variable such as `ANTHROPIC_API_KEY`, or the keychain; `--workspace ID`
or `ANTHROPIC_WORKSPACE_ID` for an Anthropic organization key not scoped to a workspace). The
provider chosen in **AI → AI settings** is the switch: switched off, `ask` names that and connects
to nothing, even with `--url` given. The model plans
Verilume's steps, which run on your computer, and gets only the file's profile and the steps'
short results. It prints each step on stderr and the answer on stdout, never changes the file
(a step that would is refused and the model told why, since there is no **Apply** here),
and `--plan` prints the first step planned without running it.
`print` cuts the file into the pages a sheet would hold: `--paper
A4|A3|A5|LETTER|LEGAL|TABLOID` (A4 by default), `--landscape`, `--margins MM` (20) and
`--font-size PT` (10) describe the sheet, or `--cols N` and `--rows N` say the page outright.
Text comes out with a form feed between the pages, which is what a print queue cuts sheets on,
and `--html` writes one file whose `@page` rule says where its own sheets end — carrying the
text's characters rather than a font's glyphs, so Chinese prints as Chinese. `--numbers` prints
the file's line numbers, which cost width as they do in the window; `--no-wrap` cuts a line at
the edge instead of continuing it below; `--tab N` moves the tab stops. `--header` and
`--footer` print once on every page, where `{file}`, `{page}`, `{pages}`, `{date}` and `{time}`
are answered and a tab divides the words between the left edge, the centre and the right edge.
`--pages A` or `--pages A-B` prints part of the file, and exit code 1 says the range holds no
page of it. `-o OUT` writes a file instead of the console. `--pdf` prints the sheet itself: the
page is set in a real TrueType face — `--font PATH`, or the first installed one that has Chinese
in it — and the glyphs the file needed travel inside the document, so the pages read the same on
a machine with no Chinese font and still give their text back to be copied and searched. The
columns are counted from that face, which is why a serif one holds fewer of them than a terminal
width; `--cols` and `--rows` still win, and a sheet tighter than the font says so on stderr.
`mcp` serves the commands above to another program as an [MCP](https://modelcontextprotocol.io)
server over the process's own standard input and output — one JSON-RPC message per line, the answer
on the line back, revision `2026-07-28`, with the older `initialize` handshake understood — so an
agent can ask what is in a file of any size without the file ever leaving the machine. Nothing
listens on a port: the program that launches the server is the one that trusts it (`claude mcp add`,
`codex`, `cursor` and the rest all take one), and the server stops when that program closes the
pipe. Each command that only reads is one tool (`verilume_stats`, `verilume_filter`,
`verilume_csv`, …) whose parameters are that command's own switches and paths, read out of the
help, so a command added to Verilume is callable here without a second list to update;
`verilume_help` prints the index or
one command's whole entry. What a tool returns is what the command printed, with the secrets in it
hidden as **AI → AI settings** say and at most `--limit` bytes of it (16K by default). The commands
that would change a file (`replace`, `print`, `rename`, `repair`, `ledger`, `case`, `split` and
`sqldump`) are not offered, nor `ask`, which would spend the provider's credits, nor `proposal`,
which only lists the proposal inbox for a person, nor `mcp`, which would only start another server;
naming one says why. `ledger-entries` is that campaign read with
the writing left out, so a caller that may not change a file is handed that one. `-o` and
its like write nothing unless `--allow-write` was given, and then only to a name that is not there
yet and is not a link. With `--allow-write`, `verilume_propose` files a correction proposal as a
pair of new files under the `.verilume/proposals` folder of the root that holds the target: the
target's relative path, the key fields (`id` unless told), a reason and a JSON Lines patch keyed by
those fields. It never changes a records file and refuses a target outside the root, so the
suggestion is a separate artifact until a person previews it in File → Audit & Repair → Patch
proposals… and applies it through Repair records, which keeps its ledger. `--root DIR` says what
the caller may read
(repeatable; else the working directory), and a
path reaching outside every root — or a link that leads out of one — is refused rather than run,
including a file named in `args`, which is held to the same rule as one named in a parameter.
`--settings FILE` takes the privacy of another settings file, and `--no-redact` passes the text
through as it is. The boundary is fixed rather than advisory: path parameters, `args` tokens that
name an existing file, and output paths all stay inside the roots — traversal segments, absolute
paths outside every root, links that resolve outside a root, and malformed or percent-encoded
spellings do not reach a file beyond them, with an encoded spelling either refused or read as the
literal name inside the root. Each answer's structured fields state `bytes`, `truncated` and how
many places redaction `hidden`; `--no-redact` disables hiding only and never raises the byte cap.
Rewriting switches (`--in-place`, `--apply`, `--force`, `--bak`, `--revert`, `--replay`, `--merge`,
`--merge-patch`, `--all-files` and `--relocate`) are refused in every mode, including
`--allow-write`; other output switches are refused unless `--allow-write`, and then create only a
new file that is not a link and never overwrite one that is there. `verilume_propose` refuses
before touching the workspace unless `--allow-write` was given, refuses unknown parameters, targets
outside the roots, escaping links, malformed patch JSON and missing key fields, and with
`--allow-write` creates only a new `.proposal.json` and patch pair under the target's workspace
root without changing any records file or overwriting an existing proposal. Malformed JSON or
non-UTF-8 lines, non-object and batch requests, unknown methods, invalid parameter shapes and
unsupported protocol versions answer one JSON-RPC error (codes -32700, -32600, -32601, -32602 and
-32022 respectively) with the caller's id when one was given, and the server keeps serving;
notifications, including `notifications/cancelled`, are accepted without a reply and a later result
truthfully states whether the work had already completed; closing standard input ends the server
with status 0 after its responses are flushed. `tests/mcp_boundary.rs` holds this contract against
the real program over standard input and output with temporary folders and no network or provider.
`--print-config` starts no server: it prints the setup a client needs as JSON —
`mcpServers` with the program to run and the switches that reproduce this server's roots,
read-only state and privacy, beside a `verilume` key that says the same in words — so connecting
Verilume to an agent is a paste rather than a read of this manual. The whole thing, from the folder
whose files the agent may read:

```
verilume-cli mcp --print-config --root ~/work/data
```
The same answer is in **AI → AI settings**: a group there reads out what a caller would hold with
these folders open — which folders, whether a file may be created, whether secrets come back
hidden, how much text one answer carries, and how many commands are offered because the rest would
write, spend credits or start another server — and *Copy client config* puts that JSON on the
clipboard. Both are built by the one function `--print-config` prints, so the window cannot
describe a narrower access than the command hands out. The checkbox that adds `--allow-write`
belongs to the copy rather than to the settings: close the window and the next copy is read-only
again. Nothing in what a client is told names a place to connect, because there is none.
The server reads until its input closes and keeps its own lines on stderr, which
is what leaves the protocol's channel clean.
`filter` and `count` take more patterns: `-e PAT` (each must match, or one of them with `--any`)
and `--not PAT`. `filter` and `levels` take `-A N` / `-B N` / `-C N` (lines after / before / around each match),
`--entries` (whole log entries) and `-n` (line numbers, `12:` a match and `13-` context), with
`--` between groups like grep, and `--from TIME` / `--to TIME` (only the lines between two
times).
`parquet` reads Parquet files, Arrow IPC files (Feather v2) and Arrow IPC streams (`.arrows`):
without `--rows` it prints the footer's information (`--json` for the same as JSON); `--rows`
writes CSV (nested values as text), `--jsonl` JSON Lines (nested values as JSON), `--columns`
only those top-level columns in that order, `--head N` the first N rows. A damaged file, an
unknown column or a build without the `parquet` feature is exit code 2 with a message.
`schema` reads the same fields a JSON file's records actually have and names where they stop agreeing:
the fields not every record has (rarest first, with how many records held them), the fields seen as
more than one kind of value, and the fields of one record whose names read as each other misspelled —
`explaintion` beside `explanation`, which is the shape a hand-written patch takes before it is applied.
Array items are never called missing for an empty array, and a field under a field some records lack is
named once, with its parent. `--top N` lists N of each kind (10); `--json` gives one record per file,
and `stats --fields` writes the whole census as CSV without judging it. Several files, or every file
`-r DIR` reaches (`--names`/`--except`), are audited in one run: Verilume's work files are skipped,
a file that cannot be read is named on stderr while the rest continue, and closing counts on stderr
say how many files were clean, had findings, were skipped or failed, with the total findings listed;
`--json` closes the batch with a `{"status":"total",...}` record of the same counts and findings.
The exit code is 2 when any file failed, 1 when any file has a finding and 0 otherwise.
`shapediff BEFORE AFTER` compares two corpora of records rather than two documents, which is the
check a repaired file passes after a round: the fields the second file no longer has, the fields it
grew, the fields whose kinds changed, and the field every record used to hold that only some of them
hold now. Each is named with the records that held it, so a field lost from 3 of 3 records reads
differently from one that was already rare. A share that merely moves is not a finding, because two
corpora of different sizes are not expected to fill alike; only the move between *every record* and
*not every record* is, since that is the one that breaks what reads the file. `--top N` lists N of
each kind (10), `--json` gives one record for the pair, and the exit code is 0 when the shapes agree
and 1 when they do not. With `--against REF`, every `FILE` or every file `-r DIR` reaches
(limited by `--names`, cleared by `--except`) is compared against `REF`'s shape in one run: each
report names the file and the reference, work files are skipped, a file that cannot be read is
named on stderr while the rest continue, and closing counts give the clean, finding, skipped and
failed files and the total findings. `--json` writes one record per file and closes with a
`{"status":"total",...}` record of the same counts and findings. `-o` writes one comparison, so a
batch refuses it, and the exit code is 2 when a file failed.
`keydiff BEFORE AFTER` reads the same two corpora *record by record* instead of field by field,
which is the question a repair round leaves behind: which records did the corrections touch, and
which field of each. Both files are bucketed on the key their records hold (`--key id`, or a comma
list of them, `id` when nothing says otherwise), so the order of the records and the order of the
fields inside one do not matter, and a record whose fields all agree is the same record however it
was written — while `7` and `7.0` are not, since a value is what it means rather than how it was
spelled. Each changed field is named with what it said and what it says now, and `--patch OUT`
writes the whole difference as an RFC 7386 merge patch, which is exactly what
`repair BEFORE --patch OUT --merge-patch` reads: apply it and the diff comes back empty, but for the
records that came or went, which no patch can say. The buckets live on disk, so a corpus of any size
diffs; lines that are no JSON object, records that hold no key, and keys that more than one record
holds are counted and said rather than guessed with. The exit code is 0 when the records agree and
1 when one differs. With `--against BEFORE`, every `FILE` or every file `-r DIR` reaches (limited
by `--names`, cleared by `--except`) is compared against `BEFORE` in one run: each report names
the file and the reference, work files are skipped, a file that cannot be read is named on stderr
while the rest continue, and closing counts give the clean, finding, skipped and failed files and
the total findings. `--json` writes each finding naming both files and then that pair's total
record, and closes the batch with a `{"status":"total",...}` record of the same counts and
findings. `--patch` and `-o` write one pair's output, so a batch refuses them. In a batch,
`--patch-dir DIR` writes one merge patch per changed file, named as `repair --patch-dir` reads it
(`<name>.patch.jsonl`, a repeated name numbered) and turning that file back to BEFORE rather than
forward: a field the reference lacked is written as `null` for `--merge-patch` to take away, and a
record that came or went stays beyond a patch, which the closing lines count. Each patch is written
under a temporary name and moved into place whole, exists only where a record changed, and an
existing patch is refused unless `--force` is given. The closing lines count the patches and
records and print the `repair` command that puts the files back, with the run's `--key` when it is
not `id` and `--merge-patch` where a patch takes a field out; the total JSON record names
`patch_file` beside `patched`. A single pair writes its patch with `--patch OUT` and refuses
`--patch-dir`, and `--force` without `--patch-dir` is refused too. The exit code is 2 when a file
failed.
`JSON findings…` (View) answers the parse, schema, shape, key and duplicate questions in the
window: choose the first file and an optional second, set the key fields, and **Check** lists the
findings with kind chips and a text filter. The duplicate check compares each record's text from
the standard dataset fields or the **Text field** box, reports pairs at or above **Similarity**
(0.8 by default), and with a second file looks for evaluation records that also appear in it;
without one it finds records that repeat an earlier record in the same file. Clicking a row opens
the file a finding names, and a parse or duplicate finding goes to its line; exporting schema,
shapediff, keydiff or eval writes JSON Lines equal to the matching command's `--json` without
changing either input, and **Save clean copy…** writes the evaluation file without its matched
records, copying every other line byte for byte, without changing either input. With a second
file chosen, **Save clean training copy…** writes that training file without the records that
match the evaluation file, with the same byte-for-byte copy and neither input changed.
Read-only tabs say why they are held read-only when the status bar's READ-ONLY field is hovered:
a Parquet / Arrow row copy or an unpacked temporary copy writes nothing back to its source and
saves only as a separate file; a remote file writes nothing back to its server or URL; a
read-only file on disk refuses writes until its mark is cleared. The **Parquet / Arrow file
info…** window reads only the footer, the **SQLite database…** window parses the database pages
without writing back, and a grid preview says when it shows only its first 100 rows. A
before-and-after preview says when only its first lines are shown or a long line was cut for the
display; the applied change still covers the whole selection and keeps long lines whole.
`repair` writes corrected records back into a JSON Lines file by key (`--key a,b`, or `id` when
nothing says otherwise): the patch file has the same shape as the records file, and each of its
lines rewrites only the fields it names in the record it matches, adding one at the end when the
record lacks it and taking that record's own spacing for the new member, so a file written with
spaces after its commas and colons is still written that way after a repair. A patch read the ordinary
way says what a field should say, never that it should be gone, so only an undo
takes a field out — unless the run is told to read it as a merge patch, which is what `--merge-patch`
says. Nothing is guessed: a key two records share, a patch that says two things about
one field and a record that names a field twice are left as they are, each counted, and the run
says how many of them were left alone for naming it twice — a round that did less than it was told
should not read as one that finished. `--in-place`
reads the new bytes back and checks them against the corrections before it swaps the file, and
refuses a file another program changed while it ran or one the system marks read-only
(`--force` anyway, `--bak` keeps the old one); `-o OUT` leaves the target alone. After a write is
published the touched byte ranges are read back from the file afresh: a target whose bytes do not
read back as written is reported `unconfirmed` and left out of the repaired count rather than rolled
back, and a target that changed between preview and apply is reported `drifted` with both digests.
A quiet run names no targets; a run with unconfirmed or drifted targets names them in the report,
and `--json` carries `confirmed`, `unconfirmed`, `drifted` and `not_confirmed` (each with `target`,
`status`, `expected`, `observed` and `reason`), with `repaired` counting only confirmed records on a
verified write. `unconfirmed` is not a prompt to undo automatically: the new bytes were already
published and are left in place, while reading the touched ranges back from the path did not
confirm them. What it asks of the person is to inspect that target and compare the expected and
observed digests before trusting the records; if the bytes are wrong or cannot be trusted, take the
round back deliberately with `repair ... --revert LEDGER` (or `jsonl-fix` / `csv-fix --revert
JOURNAL`), which checks before restoring. `drifted` means another writer changed the file between
preview and apply, and both digests show what the round expected and what the file held. A records file kept
packed — `.jsonl.gz`, `.zst`, `.xz`, `.bz2` — is repaired where it stands too: the run reads the
records through the container and writes the file back packed, so an archive is not something a
campaign has to unpack first, and `--bak` of one is the packed file as it was. A patch file packed
the same way is read for its corrections, and an output whose name promises no container unpacks the
records on the way out. The container is taken from the bytes, so a repair of records never repacks a
plain file that happens to carry a `.gz` name — it leaves the mismatch as it found it. `--ledger FILE`
appends every change with the value that was there before it, which is what `--revert LEDGER`
writes back; the line goes into the ledger before the file is swapped, so a change that cannot be
recorded does not happen. A campaign goes and comes again record for record, and an undo reads what
to write back from the ledger itself, so `--revert` needs no `--patches`. Rounds can also come at
once: `--patches` given for each patch file merges them into one set of corrections before the
records file is read, so a campaign of five rounds is one pass over a big file instead
of five, and two patches about one field of one record are refused with both files named rather
than resolved by the order they were read in. That refusal names every disagreement the read found
rather than the first it tripped over: it counts the fields and the records they belong to, quotes
twenty of them at most with each side's file, line and the value it wanted, and `--all-findings` quotes
all. A field three rounds want three ways is one line naming three sides, since it is one field to
settle and not three. A campaign
told of three disagreements in one report fixes three rounds in one sitting instead of rerunning to
learn of the second. `--revert` is repeated the same way, which puts every
round of one file back with a single write, oldest recorded value first — ledgers written with a
different key are refused, because one write cannot find the records of both. One ledger can hold the
rounds of several records files, since a campaign keeps its rounds in the ledger it chose rather than
in one each file owns, and an undo of that ledger puts one file back: the entries say which file each
change came from, so the values of a sibling round are never written here, and the run names on stderr
the files it left standing. A run asked about a file those ledgers never repaired, when they speak of
several, is refused with the files named rather than restoring nothing and calling it verified; a
ledger of one file still answers for a copy or a renamed one, which is how a round is audited after
the folder moved. `--all-files` drops that naming altogether: it takes no TARGET, reads the files
the ledgers hold rounds of, and puts each of them back with a write of its own, printing the report
of each under its name. It needs `--in-place`, `--dry-run` or `--verify`, because the records of
several files cannot come out of one stdout as though they were one stream, and it refuses `-o`.
A file the ledgers name that is no longer there is reported as skipped rather than written, and the
run exits 1 when any file was left standing, which is a campaign that came back except for one.
`--replay LEDGER` reads the very same rounds the other way round: where an undo writes back what the
oldest round found there, a replay writes what the newest round that spoke of each field left there,
and takes out the field the newest round took out. That last half is the reason the option exists: a
patch read the ordinary way can say what a field is to be told, never that a field is to go, so the
drift made of a column a round removed is beyond the patch files an ordinary
`ledger --files --patch-dir` hands back — and rerunning
the patches is only an option while somebody still keeps them, whereas the ledger is the artifact a
campaign leaves behind. `ledger LEDGER... --files --patch-dir DIR --merge-patch` is the answer that stays a
patch: it writes each removal into the folder as a `null` and prints the `repair` command that reads the
null back as a removal, so a drift of a dropped column is closed without the ledger standing in for it.
The same rounds answer a narrower question, which is the one a person asks when a repaired file does
not say what they expected: not how a folder of rounds went, but which round wrote this record over
and what it left there. `ledger-entries LEDGER... --field answer` lists one field
of one record to a line, oldest round first, with the value on each side whole, and it opens the
ledgers only: the records file stays shut, so an edit afterwards cannot change the answer, which
is what a reconciliation of the file cannot promise. `--field` looks for a name the round did not
spell, and `--record` for the text a key carries, so a digit finds every record whose key holds it.
`--origin` keeps one entry point (`window`, `command line`, `protocol` or `unknown`) and `--file`
the entries whose records file name holds the text. Each row also says its ledger file and entry
line, the actor and whether the round's staged read-back confirmed it, and when a later round
changed the same field of the same record it names that round.
`--limit N` is how many are listed, 100 unless told and 0 for all, and the run closes
with how many entries the ledgers hold against how many it read, because a short list that does not
mention its own cut is read as the whole campaign. The rounds take the order `--revert` would give
them, so a row saying a round left a value and the run that could put it back cannot disagree.
`--json` is one record per change and a closing record of counts, keys and files, and
a command that writes nothing is one an agent can be handed: `ledger` is withheld from the server
for the folder of patches it can write, and this is the half of it that only reads.
`reconcile LEDGER...` asks the companion question about the records files as they are now: it
walks every recorded field in the order a revert walks the rounds and reports it as still matching
what the entry left, superseded by a later round, drifted (with the key, field, expected and
observed values), or missing its target (reported for every entry that named it, with the walk
continuing over the other files). It reads only the ledgers and target files and writes nothing
unless `--report OUT` is given; `--json` writes one row per recorded field with its `status`,
`expected`, `observed`, `reason`, `ledger` path and `entry_line`, then a closing record with
`entries`, `rows`, `still_matching`, `superseded`, `drifted`, `missing_targets` and `files`.
`--report OUT` saves the same walk as a Markdown and JSON report pair beside each other, every row
citing the ledger path and entry line it came from. The exit code is 1 when any field drifted or
any target is missing, 2 when a ledger cannot be read, and 0 otherwise.
A replay needs nothing else: `repair rec.jsonl --replay camp.jsonl --in-place`
puts the file back to what its rounds left. It is repeated per ledger the way `--revert` is, with the
newest value winning rather than the oldest; it takes its corrections and its key from the ledgers, so
`--patches`, `--patch-dir`, `--key`, `--merge-patch` and `--revert` are refused in the same run, one
command reading a ledger one way;
and unlike an undo it accepts `--no-add`, because a replay is the run that could quietly grow back a
field the records lost. `--dry-run`, `--verify`, `--in-place` and `--all-files` ask it the same
questions they ask an undo, `--json` names the ledgers under `replay`, and the counts line says
`replayed` where an undo says `restored`; a read-back failure on a replay is reported `unconfirmed`
and leaves that target out of the restored count rather than reverting the write. Running it again
changes nothing, since the file already says what the rounds left.
Any run over several files closes with the counts behind that code: `3 records files: 2 took a change
or already had it, 1 refused`, with `took nothing` for a file with no correction of its own, `do not`
for a file that disagrees under `--verify`, `not there` for a file no longer where the ledgers read
it, `refused` for a file the run would not write as asked, and `1 correction none of them holds` for
a correction no file of the run has a record of — named once by the run as `no file of this run holds:
{"id":9} (line 3 of p.jsonl)` rather than in the report of every file that lacks it, because which file
the patch meant is what only the whole run answers. `--json` leaves the line out, because
a sentence among one record per file is a parse error.
Several TARGETs at once is the same walk in the other direction, because one patch set commonly
corrects a folder of corpora: `repair a.jsonl b.jsonl --patches p.jsonl --in-place --ledger
camp.jsonl` repairs each file with a write of its own, prints each report under its name, and appends
the rounds of all of them to the one ledger — the ledger `--all-files` then puts back in a command.
Naming several files with `--revert` puts each of them back apiece from that same ledger, and a file
the ledgers hold no rounds of is refused rather than written from a sibling's rounds; naming only some
of the files a ledger speaks of leaves the others standing, which the run says on stderr. Such a run
needs `--in-place`, `--dry-run` or `--verify` and refuses `-o`, for the same reason `--all-files` does,
and a TARGET that is not there is said before any file is written, so a mistyped last name costs the
campaign nothing. Asked of several files, `--verify` counts a correction of a record another of them
holds as nothing this file can disagree with, which is what a folder corrected by one patch set reads
clean by; the corrections no file of the run holds are named once for the whole of it, since a mistyped
id in a patch is invisible in each report taken alone — every file agrees, and nothing was repaired.
Such a run exits 1. Asked of one file, `--verify` keeps asking whether every correction reached it.
A name of TARGET, `--patches`, `--revert` or `--replay`
can carry `*` and `?` in a folder name too, and `**` for any depth — `rounds/w*/*.jsonl`,
`data/**/rec.jsonl` — which is how the files of a campaign are given at once; a pattern that
matches the records file among the patches is refused with that file named. `--dry-run` reports and
writes nothing. `--no-add` keeps a patch from giving a record a field it never had, which is the
shape a misspelling in a patch has: the record is repaired in the fields it does have and each
refusal is named on stderr with the patch file and line that asked for it and, when one of the
record's own fields is close in spelling, that name too. Rounds merged by `--patches` are named the
same way: the line is the round that spoke of that field, not the one where the record was first
mentioned, so the report leads back to the file that can be edited. `--protect F[,F ...]` is the
stricter rule for a column a person decides, such as an answer key: no run writes it, whatever its
patch says it found there, and every line that reached for it is named the same way. The two refusals
are counted apart, because they ask different things to fix: a refused field says the patch misspelt
a name, a
protected one says the patch was wrong to decide that column. `--json` lists them as `refused` and
`protected`. An undo obeys `--protect` too, and needs no second telling where the round was kept to
it: a ledger never records a protected field, so it holds no old value of one to write back.
`--write-only F[,F ...]` is the same protection read the other way: the run writes the fields named
and holds back every other, which is the rule a patch of whole records needs. A generated corpus
that still carries its old columns says more than a round was asked to change, and a list of what
to write keeps holding on the day the corpus grows a column nobody put in a denylist. The held
columns are reported exactly like protected ones, because the run's reason for leaving them is the
same. A field named in both lists is held: the denylist is about the column, the allowlist only
about which patches to honour. An undo given the list holds back every column outside it, so a
round the list stopped cannot be quietly restored by an undo asked about another one. The lists of
a run are named
twenty deep and then counted, because a round written against the wrong file has a line for every
record in it. A key the file does not hold carries the patch file and line
that asked for it, or the ledger an undo was read from, so a campaign finds the stale round instead
of reopening all of them.
`--merge-patch` reads a patch the way a merge patch is written, which is the shape
[RFC 7386](https://datatracker.ietf.org/doc/html/rfc7386) gives the word: a field whose patch value is
`null` is taken out of the record, and a field given a value is written as it always was. The reading is
asked for rather than assumed, because a records file may well hold a column whose values are nulls, and
a run that read those as removals would empty the file unasked. A `null` naming a field the record does
not have is nothing to do rather than a refusal, so a merge patch stays idempotent the way every repair
does and `--no-add` has nothing to say about it: a field the record lacks is one it goes on lacking, not a
column the run grew. A `null` of a field `--protect` or `--write-only` holds is kept back the way that
field's value would be and named in the same line of the report. Each removal is a change like any other,
so `--ledger` records the value that stood there, `--revert` puts the field back, `--verify` asks whether
the record stopped holding it, an applied line reads `-field`, and the shape of the run says so as
`-q in 1 record`. The option is about how a patch is read, so it belongs alike to `--patches` and to
`--patch-dir`, and a folder written by `ledger --files --patch-dir DIR --merge-patch` is applied by
`repair TARGET... --patch-dir DIR --merge-patch --in-place`. Asked of `--revert` or `--replay` it is
refused, since those corrections come from a ledger, which has always spelled a removal, and one command
reading a ledger one way is what keeps its counts followable.
The report also names the fields a run gave to records and the ones it took out, `+answer in 5
records, -tmp in 2 records` — the same move that `--no-add` refuses, seen from the side where it is
allowed. Past six names the rest are left to a count, because a wrong column says its wrong name
everywhere, and the line that totals the run counts the fields a run refused, so a round the rule
stopped says so where its counts are read. `--json` says them as `added_fields`
and `removed_fields`, and marks every change `added` so a field the record never held is not read as
one that held `null`, which looks the same once both are written as JSON. A record the rule leaves
exactly as it stood is not counted as already said, because the patch did say more than the file
does; a run whose every line was refused this way repairs nothing. `--strict` is what turns that
count into the run's exit code: the command leaves 1 when a correction found no field of the record
to answer it, when a key stood for more than one record, when a record named a field twice, when the
one file named did not hold the key at all, or — of a run over several files — when no file of it
holds the record a patch line named. A field `--protect` or `--write-only` held back is not such a
finding, since holding it is what the run was told to do; across several files a key one file lacks
is its sibling's record instead, so the finding is the correction that was written nowhere, which the
run names once with the patch line that asked for it. It is the half a nightly campaign needs beside
`--no-add`: the rule makes a misspelt field a refusal, and the flag makes the refusal fail the job.
`--quiet` is the same report read for its findings only: a file that wrote no correction and had
nothing to complain about keeps its lines to itself, which is what a folder of a hundred untouched
files otherwise prints. A file that wrote one, was refused one, or had a column held back is still
described, the run still answers once for the correction no file of it holds, its tally of files
still closes the report, and no exit code moves. `--json` carries every finding of every file already,
so `--quiet` leaves a machine run alone. `--all-findings` is about how much of what was found is named
rather than about what was found: every record is read and every correction applied either way, and a
report otherwise speaks of twenty of a kind and counts the rest — which is what a run read from the top
wants, since a folder whose five hundred records drifted is decided by its count rather than by a page of
keys. Asked to name everything it lists the records that still disagree, the keys it could not find, the
fields it refused or held back and the changes it wrote, and `--json` carries the drift with its values
instead of the first twenty pairs. The sentence about the file's shape still leads with the six columns a
round moved most, because it sits among the counts as prose rather than as a list. `--verify` asks the question a
merged campaign asks afterwards: does the file say what the corrections say? It writes nothing, names
the keys that still disagree, the ones the file never held, and the ones whose record has gone since
the ledger wrote them; `--json` gives the same as one record. Given `--no-add`, `--protect` or
`--write-only` too, it does not blame the file for what the run refused, which is why the rules are
asked together with
it — without them the refused fields are corrections the file does not hold. An undo takes no
`--no-add`: a ledger records values the file really did have. `--patch-dir DIR` is the same run read by
folder rather than by file: it takes the patches a reconciliation wrote
(`ledger LEDGER... --files --patch-dir DIR`) and gives each TARGET the patch named for it, so the files
a campaign drifted in are put back by one command and no file is asked with a patch cut for its sibling.
The pairing is the folder's own naming — `x.patch.jsonl` answers the `x.jsonl` spelled so, since a name
differing from it only in case is another file's patch, and a TARGET kept packed is
answered by the name of the records inside it — so a folder that cannot say which patch belongs to which
file is refused with both sides named and nothing written: two patches of one name, or two files of the
run answering to one name. A patch no TARGET answers is named rather than dropped, and the notes a
campaign keeps in the folder are read as neither. Each file is repaired by the run it would be by alone,
so its report stands under its name and every other option keeps the meaning it has there, and the run
closes with the files it asked, the ones no patch here answered and the ones it could not pair. A run
naming several files still asks for `--in-place`, `--dry-run` or `--verify`, since a folder writes several
places at once; one file answers for itself, as it does with `--patches`. Without `-o`, `--in-place` or
`--dry-run` the repaired records are all stdout carries, so the report of the run goes to stderr.
`ledger` reads those records back without opening the records file: the file a round repaired and
whether it is still there, the other files the same ledger holds rounds of, the key its records were
found by, how many records and which fields it
can put back, when it was written, which records a later entry changed again, and the lines an undo
would refuse. It writes nothing, and exits 1 when none of the ledgers named holds a record. A name
can carry `*` and `?`, and `-r DIR --names 'l*.jsonl'` finds a folder's rounds, so a campaign is one
argument; a ledger two names match is read once.
`--merge -o OUT` folds the ledgers into one, which is what lets the files of a campaign that
finished be archived together: the entry it writes for a record holds what the oldest round found
there and what the newest left there, keeping the file each round came from, so `--revert OUT` puts a
file back the way `--revert` given every round of it does and `--replay OUT` puts it forward the way
`--replay` given every round of it does, `ledger OUT` reads the result like any
other ledger, and the merge prints the undo command for each file the rounds speak of besides the
one command, `repair --revert OUT --all-files --in-place`, that puts a whole campaign back and the
`repair --replay OUT --all-files --in-place` that puts it forward again. Every one of those lines ends
in `--in-place`, because a command a person copies from a report is meant to write rather than to print
the records at them. The rounds it read are
left alone; a ledger that is one of them, even under the other name a pattern gave it, and one that
already holds records, are both refused (`--force` over the second), and a round with nothing to undo
is an error rather than an empty file. An `OUT` named as a packed file is written packed, which is how
the rounds of a finished campaign go into the archive with the records they repaired: a repair appends
its rounds, so `--ledger` refuses a packed name, while `--revert` reads a packed merged ledger the
same way it reads a plain one.
`--files` answers the question an audit cannot, because an audit judges a round by what it recorded and
a file can be edited, replaced or deleted after the round that recorded it. The ledgers are read as the
campaign they add up to, and every records file they name is opened and asked whether it still says what
the newest round that wrote each field left there — one expectation per record, which is why two rounds
that both corrected `{"id":1}` are checked once rather than twice. Each file gets one line with its
rounds, entries, records and changes, then either that it holds what its rounds left or the records that
say otherwise — each with the field, the value the file holds there and the one the rounds left — and the
ones no longer in the file, and a file that is not where the ledgers read it was — or beside the ledger
that recorded it, or under its own name here — is said to be not there rather than
clean. A file that says what the oldest round found rather than what the newest left is called out as
looking undone, which is the difference between a campaign to rerun and a ledger to trust; `--json`
says so as `undone`. `--patch-dir DIR` answers the drift as well as finding it: each file that disagrees
gets a patch file in `DIR` holding, for every record it disagrees about, the key as the round spelled it
and what the newest round left each of that record's fields saying, spelled with the same bytes — a patch
rebuilt from parsed values would say `2` where the round left `2.0`, and the next audit would find the
same drift again. Each patch is named for the records file it answers, so `x.jsonl` gives
`x.patch.jsonl` and `-2` goes on the name when two records files of one name are in one campaign, and
applying one is an ordinary `repair TARGET --patches DIR/x.patch.jsonl --in-place` — which each drifted
file prints ready to copy, the way a merge prints the undo of every file it folded, and with `--key` on it
when the rounds were keyed by more than the default field, because the same patch read by `id` alone finds
several records and refuses the run. A folder of them is applied at once by
`repair TARGET... --patch-dir DIR --in-place`, which pairs each file with the patch named for it; the walk
prints that line too, once, with the TARGETs left for the run to name. A field the rounds took out is
beyond a plain patch, which has no way to say a field is to go, so it is left out rather than written
wrong: the walk counts those fields in `patch_holds_back` as the ones only an undo takes out again, and a
file whose drift is made of nothing else gets no patch file. `--merge-patch` turns that count into the
patch itself: each removal is written into the file as `"field":null`, which is the value
`repair TARGET --patches P --merge-patch` reads as the field to take out, the count moves to
`patch_removals`, and the line of each drifted file — and the folder line — carry the option whenever the
patch holds a null, so the walk prints the only command that can read what it wrote. A patch written this
way is still an ordinary repair going the other way: `--in-place` verifies the record after the field
left it, and `--ledger` of the run holds the value that was there for an undo to write back. Asked without
`--patch-dir` the option is refused, because a walk that writes no patch has nothing for a null to say. A
record the file no longer holds is beyond any patch, which finds its record by key and cannot make one, so
where the drift is more than the patch carries the same report prints the
run that reads the ledger forward instead, `repair TARGET --replay LEDGER --in-place`, because the ledger
knows every removal the rounds left: a patch that stops short of the drift leaves the field standing, and the
next audit says so. A patch already in `DIR` is refused, which `--force` writes over.
`--quiet` passes by the files that hold what their rounds left, which is how a campaign of a hundred of
them is read as the handful that moved: the files that drifted, went away or could not be read keep their
lines, and so does the count the walk closes with, and no exit code moves. `--json` prints one row per
file whatever `--quiet` was asked with, because its rows are the record of the walk rather than the report
of it. Without `--files` there is no file to pass by, so the option is refused.
`--all-findings` names what a read otherwise leaves to its count: the walk samples twenty records of each
file that says otherwise, and asked for everything it prints every one of them with the value on both
sides, while a plain read of a ledger names every line it could not read rather than twenty. The closing
counts and the exit code are the same either way, and `--patch-dir` cuts the same patch as ever, because
the records a patch carries come from the rounds rather than from what the report had room to say.
Without `--patch-dir` the run writes nothing; either way it exits 1 when a file drifted or went missing and
2 when one could not be read or a patch was refused. `--json` gives one record per file, with the drifted
values of that file in it as `drift`, the key its records are found by as `key`, and, under `--patch-dir`,
the patch as `patch` with its records in
`patched` and the fields it could not carry in `patch_holds_back`, or, under `--merge-patch`, the fields
it carries with a null in `patch_removals`, or the reason it was refused in
`patch_refused`, and a run over one file prints no closing count. A round whose entries name no file is left
out, as `--revert --all-files` leaves it out, so a folder of hand-written ledgers says so instead of
reconciling nothing.
`case CASE add` creates the case file when it is missing (`--title TEXT` names it) and adds `N`
lines from `LINE` on; `check` reads only each file's start and the evidence's bytes, and
`--relocate` moves the lines it finds again to where they are now and saves the case.
`case CASE report` prints the case as Markdown, `-o OUT` writes it to a file, and
`--report OUT` writes the Markdown and JSON pair beside each other, OUT naming either half and
its sibling holding the other, the same pair the case window saves with redaction.

### Exit codes

| Code | Meaning | Commands |
| --- | --- | --- |
| 0 | Done: something was found, or the files are the same | all |
| 1 | Nothing was found | `filter`, `grep`, `count`, `levels`, `extract`, `jsonl` / `query`, `values`, `gaps`, `traces` (no spans, or no such trace), `report` (no requests), `csv … where`, `csv … replace` (no cell changed), `head`, `tail`, `slice`, `replace`, `rename` (no name changed), `dupes` (no copies), `workspace search` (no match), `saved`, `sqldump tables` and `sqldump split` (no tables), `sqldump rows` (no rows), `sqlite tables` (no objects), `sqlite rows` (no rows), `split` (an empty file), `repair` (no key matched, or every correction was refused with `--no-add`, `--protect` or `--write-only`), `ledger` (no record to undo) |
| 1 | The files differ, or the check found problems | `diff`, `diff-bytes`, `diff-dir` (the folders do not agree),
`workspace refresh` (a path added, removed, changed or unreadable), `workspace diff` (the sides do not agree),
`workspace audit` (a file with findings, changed, missing or unreadable),
`only-in` (lines only in A), `jsondiff`, `diff-table`, `keydiff` (a record whose fields differ, or one that came or went), `validate`, `jsonl-fix` (a line still invalid), `eval-check` (a record repeats or leaks), `schema` (a field the records do not agree on), `shapediff` (a field whose shape differs), `repair --verify` (a correction the file does not hold, or one that still disagrees; across several files, a disagreement, a record its ledger says was there, or a correction no file of the run holds), `ledger --files` (a file that no longer says what its rounds left, or one that is not there), `repair --strict` (a correction no record of the file answered, or one no file of the run answered), `case check` (a line not in place or not checked) |
| 2 | An error: a wrong option, a file that cannot be read or written; with several files, any of them; for `ask`, the provider's error | all |

The commands that write a converted or reordered file (`convert`, `sort`, `uniq`, `transform`,
`format`, `derive`, `pivot`, `join`, `merge`, `redact`, `patterns`, `compare-logs`, `stats`, `csv … cut`, `drop`,
`sort`, `stats` and `group`, `sqldump extract`) exit with 0 even when the result is empty.

### What scripts can rely on

From 1.0 until 2.0, these do not change; an option that gets a better name keeps its old name
working until 2.0:

- the command names, their options and what each option means;
- the exit codes above;
- CSV headers and the order of their columns, and the fields of JSON records (including the manifest
  header and `{path, size, mtime}` records written by `workspace index` (`mtime_ns` when the filesystem
  reports one; this build reads manifests of versions 1 to 4, and an older build reads 1 to 3 - version
  4 may end with a `{"trailer":{"capped":N}}` record saying the indexing walk stopped at `--max`, and a
  build that predates it refuses the file by version rather than reporting a capped index as a whole
  folder);
- the `status` words and the `rows` fields of `workspace refresh`, `workspace diff` and `workspace audit`;
- that a file written with `-o` keeps the input's encoding and line breaks.

These can change in any release: text written for people (the output of `stats`, `report`,
`merge`, `gaps`, `jsondiff`, `validate`, `eval-check` and the `dupes`, `diff-dir` and `rename`
reports, and the `file:` in front of each line when several files are searched), help and error
messages (errors from the system
come in its
language), and
speed. Until 1.0 the list above can still change, as it did in 0.15.

## Environment variables

| Variable | Effect |
| --- | --- |
| `VERILUME_INDEX_THREADS` | Threads that count a large local file's lines (1 to 64; default: the cores, at most 8). `1` reads with one thread, which can be faster on a spinning disk Windows does not report as one. |
| `VERILUME_SEARCH_THREADS` | Threads for Find All, filters and the `verilume-cli` searches of a local file over 64 MB (1 to 16; default: the cores, at most 4). `1` searches with one thread and less memory. |

Network and removable drives (and, on Linux, spinning disks) always use one thread.

## Long menus

When a menu is too tall for the window, move the pointer over it and scroll with the wheel
or trackpad, or use the scrollbar. In a submenu, scrolling leaves the parent menu in place.
Press Tab to move the focus through the commands and Enter to choose one. In a long Markdown
outline, scroll to a heading and click it to jump to that section.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| Ctrl+O / Ctrl+N | Open / new |
| Ctrl+Shift+O / Ctrl+Shift+E | Open a folder in the side bar / show or hide the side bar (the toolbar's labeled **Side bar** button restores it after **×**; the header's **Open folder…** button switches root) |
| Ctrl+Shift+U | Open a remote file (SSH) or a URL |
| Ctrl+P | Go to file in the open folder (`name:42` opens at line 42) |
| Ctrl+R | Go to symbol: the functions and classes of a code file |
| Ctrl+S / Ctrl+Shift+S | Save / save as |
| Ctrl+W | Close tab |
| Alt+Shift+T | Reopen the last closed tab (newest first; gone or open paths skipped) |
| Ctrl+1 … Ctrl+8, Ctrl+9 | Tab 1 … 8, the last tab |
| Ctrl+PageDown / Ctrl+PageUp | Next / previous tab in the bar |
| F4 / Shift+F4 | Next / previous entry of the list under the text (Find All, filter, Find in files) |
| Ctrl+Tab / Ctrl+Shift+Tab | Tabs in most-recently-used order (hold Ctrl, release to switch) |
| Ctrl+F / Ctrl+H | Find / replace (Enter = next, Shift+Enter = previous, Esc = close) |
| F3 / Shift+F3 | Find next / previous (with the find bar's **Sel** toggle, inside the selected block) |
| Ctrl+Shift+F | Filter: show only the lines with a match |
| Ctrl+Alt+F | Find in files |
| Ctrl+Alt+H | Replace in files |
| Ctrl+Alt+D | Compare folders |
| Ctrl+Alt+U | Find duplicate files |
| Ctrl+Alt+R | Rename files… |
| F8 / Shift+F8 | Next / previous error line (or line of the levels shown) |
| Ctrl+Shift+H | Time histogram |
| Ctrl+Shift+I | Follow the id at the caret (or the selected text) |
| Ctrl+Shift+V | Paste from the history of copied texts |
| Ctrl+I | File properties (lines, line breaks, longest line, SHA-256) |
| Ctrl+Shift+L | Log fields of the caret's line |
| Ctrl+] | Go to the matching bracket or tag |
| Ctrl+Shift+J | JSON structure |
| Ctrl+Alt+P | Markdown preview (View → Markdown preview) |
| Ctrl+Alt+M | Markdown preview beside the text (View → Markdown preview beside the text) |
| Ctrl+Alt+Shift+P | Print…: the document as the pages of a sheet (File → Print…) |
| Ctrl+Shift+C | Copy file:line |
| Ctrl+Shift+P | Command palette |
| Ctrl+K | Ask Verilume: the AI assistant (set up in AI → AI settings…) |
| Alt+Left / Alt+Right | Back to where the caret jumped from / forward again (also the mouse's side buttons) |
| Ctrl+G / Ctrl+Shift+G | Go to line / go to byte offset (decimal or `0x` hex; also `50%`, `+100` / `-100` from the caret, `$-100` from the end) |
| Ctrl+Shift+T | Go to time (first log line at or after a timestamp) |
| Ctrl+Alt+T | Go to this time in all tabs |
| Ctrl+Shift+R | Run a command on the selection |
| Ctrl+Shift+{ / Ctrl+Shift+} | Fold / unfold the object, array or element at the caret |
| Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z) | Undo / redo, also past a save |
| Ctrl+X / Ctrl+C / Ctrl+V | Cut / copy / paste |
| Ctrl+A | Select all |
| Ctrl+D | Select the word, then add its next occurrence as another cursor |
| Alt+F3 | Select every occurrence of the selection (or of the word at the caret), a cursor at each |
| Ctrl+Alt+↑ / Ctrl+Alt+↓ | Add a cursor on the line above / below, in the same column |
| Alt+Shift+I | Split the selection into lines, a cursor at the end of each |
| Ctrl+click, Alt+click | Add a cursor (Ctrl+drag: add a selection; Esc: back to one cursor) |
| Ctrl+Shift+D / Ctrl+Shift+K | Duplicate line (or selection) / delete line |
| Alt+↑ / Alt+↓ | Move the caret's or selection's lines up / down |
| Ctrl+Enter / Ctrl+Shift+Enter | Insert an empty line below / above, keeping the line's indent |
| Ctrl+/ | Toggle comment on the selected lines (or the caret's) |
| Ctrl+Space | Complete the word at the caret from the words of this file (Edit → Complete word) |
| Ctrl+Shift+M | Insert the date and time in the format you choose (Edit → Insert date/time…) |
| F9 / F10 | Record a keyboard macro / play it (Edit → Macros) |
| Ctrl+←/→, Ctrl+Backspace/Delete | Word movement / delete word |
| Home / End, Ctrl+Home / Ctrl+End | Line start (smart) / end, document start / end |
| Ctrl+wheel, Ctrl+= / Ctrl+- / Ctrl+0 | Zoom |
| Alt+Z | Toggle word wrap |
| Ctrl+F2 / F2 / Shift+F2 | Toggle bookmark on the line, or on every line of the selection / next / previous bookmark |
| Ctrl+Shift+F2 | Note on this line (bookmarks it; Edit → Bookmarks… lists them) |
| Ctrl+Alt+F2 | Add the line (or the selected lines) to the investigation case |
| Ctrl+\\ | Split view |
| Edit / Split / Preview (top bar right, Markdown file) | Sets the view: the file's own text, the text beside the rendering, or the rendering alone. The view in force is pressed and clicking it again changes nothing. The segments stand in the toolbar when it is shown and otherwise on the menu bar row; a narrow window shows a compact Edit ▾ / Split ▾ / Preview ▾ menu listing the three views (also View → View mode → Markdown source / Markdown preview beside the text / Markdown preview) |
| Double / triple click | Select word / line |
| Click a word (Markdown preview) | Puts the caret on its byte, in a table's cell as in prose |
| Click an address (Markdown preview) | Opens http, https or mailto; other schemes place the caret |
| Email address (Markdown preview) | In brackets or on its own it is a link that opens a letter under mailto: |
| www. address (Markdown preview) | Written without its scheme it is a link that opens over https; in brackets it stays as written |
| Picture in the file (Markdown preview) | Leaves the words written for it, which stand for the picture and open its address |
| ~~Words~~ (Markdown preview) | A pair of tildes draws a line through its words; one tilde, or an unshut pair, stays as written |
| Line of marks (Markdown preview) | Three or more dashes, stars or underscores draw a division, spaced or not; a shorter run, a mix of two marks, or a line with a word in it stays text |
| ~~~ fence (Markdown preview) | Tildes open a fenced block as backticks do; it shuts on the same mark, at least as many of it, alone on its line |
| Rendering fidelity (Markdown preview) | Bold and italic use real faces; inline code sits on a chip; a fence is one framed block coloured by its language with its fences hidden; a table's columns are shared by every row and aligned by its colon dashes; h1/h2 carry a hairline and the words stop at a comfortable measure |
| Find (Markdown preview) | Lights its match on the rendered words; the markup about them stays dark |
| Find all (Markdown preview) | Lights every hit on the pane's bar, as the source's bar does |
| Press the pane's bar (Markdown preview) | A lit row near the press answers it; the block the mark opens comes to the top |
| Hover the pane's bar (Markdown preview) | Says what the nearest lit row holds and the line it sits on |
| Escape (Markdown preview) | Closes the find's field, as it does in the source; the page keeps the keyboard after a press on its bar |
| Page, End or its bar (Markdown preview) | Moves the rendering, and stands back at its last block instead of blanking at the end of a file |
| Alt+drag, Shift+Alt+arrows | Column (block) selection |
| Right click | Menu for the text, a line number, a table cell or a row number |
| Right click (side bar) | Menu of the file or folder: New file / New folder, New Folder with Selection, Cut, Copy, Duplicate, Paste, Move Here, Get Info, Compress, Rename, Move to the Recycle Bin, plus Find in files, Find duplicates, Open terminal here, Show in folder, Copy path and Open |
| Ctrl/Cmd+click, Shift+click (side bar) | Add a row to the choice / take the rows down to it |
| Drag onto a folder (side bar) | Move the row, or the whole choice; Alt/Option+drag copies instead |
| Arrows, Home, End, PageUp, PageDown (side bar) | Walk the visible rows; Shift+Arrow extends the choice from the anchor |
| Right / Left (side bar) | Open a folder and step into its first child / close a folder or step to its parent |
| F4, Ctrl/Cmd+↓ (side bar) | Open the chosen file in a tab, or open and close the chosen folder |
| Ctrl/Cmd+C / Ctrl/Cmd+X / Ctrl/Cmd+V (side bar) | Copy, cut or paste the chosen rows; paste goes into the chosen folder, or the open folder, and asks before replacing a name |
| Alt/Option+Ctrl/Cmd+V (side bar) | Move Here: move the clipboard's files into the chosen folder |
| Ctrl/Cmd+D, F5 (side bar) | Duplicate the chosen rows |
| Shift+F6, F2, Return (side bar) | Rename one chosen row (two or more rows: Rename these… in the menu) |
| F6 (side bar) | Move the chosen rows to a folder picked in the system folder dialog |
| Ctrl/Cmd+Delete, Ctrl/Cmd+Backspace, Delete (side bar) | Move every chosen row to the Recycle Bin / Trash after one confirmation |
| Ctrl/Cmd+Shift+N, Ctrl+Alt+N (Ctrl+Option+N on macOS) (side bar) | New folder in the open or chosen folder |
| Control+Command+N (macOS side bar) | New Folder with Selection |
| Ctrl/Cmd+I / Ctrl/Cmd+A (side bar) | Get Info for one chosen row / select every row shown |
| Ctrl+Alt+E | File workspace: two folder panes side by side — the view a fresh launch opens into; opening a file edits, closing the last returns. The toolbar's labeled **Files** button toggles it (View → File workspace); each pane's **Open folder…** button opens another folder as a tab |
| F5 / F6 (file workspace) | Copy / move the chosen rows into the other pane |
| Alt/Option+Tab (file workspace) | Hop to the other pane |
| Arrows, Home, End, Enter, Backspace (file workspace) | Walk the rows, open the chosen row, go to the parent folder |
| Ctrl/Cmd+A / Esc (file workspace) | Select every row shown / clear the filter and the choice |
| F12 | Performance overlay (frame time, private memory, index size) |

View → View mode → Hex view (File → Open in another way → Open in hex view… opens a file in it; there Shift+arrows or a drag
select bytes and Ctrl+C copies them as hex), View → File workspace, View → Follow file → Follow (tail), View → Appearance → Syntax highlighting,
View → Appearance → ANSI colours, View → Marks → Right-to-left text in reading order, File → Open recent,
File → Comparison → Compare with…, File → Comparison → Compare folders…, File → Audit & Repair → Find duplicate files…, File → File in the system → Rename files…, File → Audit & Repair → Repair records from a patch file…,
File → Reopen with encoding, File → Save options → Line endings on save,
File → Save options → Keep backup (.bak) on save, Edit → Read-only, Help → About.

**File → Save options → Remember line counts of big files** (on by default) keeps the count of newlines per 64 KB
of a file of 8 MB or more, so that opening such a file again gives its exact line numbers at once
instead of counting them a second time. The count is used only while the file still holds the bytes
it was counted of; a file that was rewritten, grown or read with another encoding is counted again.
Turning the item off empties the folder the counts live in, which is a sibling of the settings file
and never holds text.

**Keys in the hex view** write the byte under the caret and no other, so a file of any size can be
open in it without a slip of a finger costing a renumbering: two hex digits make one byte, and the
first one waits on the row as `F?` until its pair arrives; a click in the letters column makes the
keys mean the character instead, one byte at a time. Ctrl+V writes the paste at the caret, read back
as hex pairs (or as the characters, in the letters column), and stops at the end of the file. `+` and
`-` step the byte under the caret up or down by one and leave the caret there; the right-click menu
does the same two and adds **Fill the selection with** the byte the caret is on (1 MB of bytes at a
time, the width a copy takes). Ctrl+Z
and Ctrl+Shift+Z (or Ctrl+Y) take the bytes back and forth, one byte to a step. A comparison window
and a read-only file refuse the keys and say so.

**Edit → Macros** (F9 to record, F10 to play) is for the run of operations repeated on the next file,
and the one after it. F9 starts with an empty macro and adds the text commands run from there: the
operations of Edit → Text, Select all, Duplicate line, Move line up and down, Insert line above
and below, Delete line, Toggle comment, Add next occurrence. It adds nothing else on purpose — a
macro that reopened a dialog would stop at it and wait for an answer nobody means to give it, and
one that saved or compared files would do that to
whatever tab is open rather than to the file remembered. The submenu says how many steps the macro
has, and the count beside **Play macro** is how many times the play runs them, up to a thousand;
one Ctrl+Z takes the whole run back, not the last step of it. **Save macro** puts the steps under a
name, and a name kept is played from the list below, where the hover text shows its steps in order
and `×` forgets it. Saving the same name again replaces what it held rather than adding a second
macro beside it. A kept macro plays once whatever the count says, because the count belongs to the
draft being made; the macros are kept with the rest of the session and go across with the portable
settings, and a step a version does not know is dropped from the read-back so an older program still
plays the rest.

**Bind a key** in the row of a kept macro asks for one key, and the next key pressed becomes the key
that plays it — from the Macros submenu or from the macro's row in **Help → Keyboard shortcuts**. It
has to be a function key, or a key with Ctrl or Alt: a bare letter or Shift+A is what a person types,
so Verilume refuses it and leaves the capture open for another key. A key a command or another macro
waits for is taken from it, as rebinding a command does, and the message names what lost it;
**Esc** cancels the capture and **Backspace** at its prompt leaves the macro unbound. The key goes
with the macro, so deleting the macro (or **Reset all** in the shortcuts window) takes it back, and
the keys are kept with the macros in the settings file.

**Reopen closed tab** (File → Reopen closed tab, or **Alt+Shift+T**) reads back the file of the tab
you last closed, and each further press walks back to the one before it, thirty closings at most.
Only real files go on the stack: an untitled buffer, a folder or an unpacked archive copy has
nothing to read back. A press whose newest closing has been deleted, renamed away, or opened again
in the meantime steps past it, so the key either brings a tab back or the banner says there is
nothing left to reopen; Ctrl+Shift+T stays on Go to time.

**Play on every tab** takes the steps you recorded and runs them on each tab that accepts edits, in the
order of the tab bar, then returns you to the tab you were standing on — the same cleanup on this log
file, the next one and the one after it, without clicking through them first. The count beside the
command is per tab, so three tabs at `times` 2 get two plays each. Every tab's run is one undo step of
its own: Ctrl+Z on a tab takes that tab's run back and leaves the other files where they are. A tab that
cannot take the run — closed, read-only, opened as hex, or still loading — is passed over rather than
waited on, and the message at the end says how many tabs took it. The row is greyed until two tabs are
open that will take edits, because one tab is what **Play macro** already does.

**Replace all in every tab** (the **Every tab** button beside Replace All, or **Search → Replace all in
every tab**) runs the panel's find and replace over every tab that takes edits, one tab at a time on its
own worker. A tab that is read-only, still loading, or mid-save is passed over rather than waited on, and
the sweep touches whole files — the Sel toggle narrows the tab you stand on, not this. A pattern that will
not compile is refused before any tab is touched, so no half of the tabs come back changed while the rest
stand; a tab with more matches than the undo stack holds goes on to the disk path its own Replace All
would have taken. The message at the end separates the matches replaced from the tabs that held them
("Replaced 12 matches on 3 tabs"), and Ctrl+Z on any one tab takes only that tab's replacement back, the
same per-tab undo every other edit here keeps. The button is greyed until two tabs take edits, because for
one tab Replace All is already the whole of it.

**Replace with a list of pairs** (**Search → Replace with a list of pairs…**) is for
a correction you have as a list rather than as one find. Each line carries what to find and what
to write, apart by a tab — which is what two columns pasted out of a spreadsheet are — or by `=>`,
with `#` notes and empty lines left out so the list can say what it is for. The whole list is
looked for in one pass over the document, so the text a line wrote is not searched again by the
lines after it, and where two lines reach the same place the one written first speaks. Lines are
plain text by default: `(a)` and `c++` ask for those characters rather than for a group and a
repetition, so a list of names, addresses or identifiers needs no escaping by hand. Tick **The
finding is a pattern** when a line is one, and its writing may name that line's own groups as
`${1}` — the braces matter, because a reference runs to the letters after it and `$1tter` names a
group `1tter`. **Count the matches** walks the file on a worker and answers with the number it
made, **Stop** gives up on a long one, and **Replace all** writes the way Replace All in the
search panel does: one undoable step up to 50,000 replacements, the rewrite on disk beyond that
with the confirm window it always shows. A count belongs to the text it was made on, so editing the
file makes the window ask you to run it again rather than go on quoting the old number. The list
stays between the times the window opens, which is what a list you are still correcting is.

**Replacements kept undoable** (**File → Save options**) is the number that decides how a write
happens. Up to it, Replace All, a list of pairs and Delete lines change the document in memory, so
one Ctrl+Z brings the file back whole; past it the result is streamed to a new file that atomically
replaces the one open, and undo cannot reach that. Fifty thousand is where it starts: lower it on a
machine that runs short of memory while a large edit is on the stack, raise it to keep a correction
of a hundred thousand replacements undoable. The offer of the disk path names the number its own run
was measured against, so changing the setting while a replacement is on a worker leaves that window
saying what was used rather than what stands now.

**Find in open tabs** (Search, or the **Open tabs only** tick in the Find in Files dialog) searches the
files that are already open instead of a folder — the sweep for "the line is wrong in one of these files
on my screen", which needs no folder named and no assurance that the folder on disk still holds the tabs
you opened yesterday. It uses the same pattern, the same options, the same hit list you click through, and
the same replace path afterwards as the folder walk, so a search does not answer one way in a folder and
another way on your tabs. A tab with no file behind it — untitled, a converter preview, still loading —
stands outside the sweep, because the list names files and the text worth searching there is already in
front of you on that tab; a sweep that would find nothing says so rather than showing an empty list that
reads like "no matches". While the tick stands the folder fields go dim, and clearing it returns the walk
with pattern and file names as you left them. Opening the dialog with **Ctrl+Alt+F** keeps whatever scope
the last search used, so the tick survives between runs until you clear it.

**Edit → Complete word** (**Ctrl+Space**) writes the rest of the word the caret stands at the end of, taken
from the words this file already holds — the name you have typed the same way in a dozen lines. The list is
the distinct words of the file, the most used first and words of the same count by name, and a run longer
than 64 characters is data rather than vocabulary, so the hash of a log line is never offered as a word.
The words are read on a worker off a snapshot of the buffer, which is what keeps the asking cheap in a
400 MB log, and the letters you type while the popup stands only narrow the list rather than reading the
file again. **↑ ↓** choose a row, **Tab**, **Enter** or a click takes it, **Esc** leaves the word as you
typed it, and only the letters the word was missing are written — as one undo step of its own, so one
Ctrl+Z takes the completion back and leaves the letters you typed standing. The list hangs under the caret
where an input method's window hangs, and a file with no word that goes on with yours says so there rather
than standing empty.

**Edit → Insert date/time…** (**Ctrl+Shift+M**) writes the machine's clock into the text in the shape you
ask for, over the selection or at the caret, the way the date menu of Notepad++ and *Insert Current
Date/Time* of UltraEdit do it. The shape is the codes of `strftime`, so a format that prints the right
string from `date +'%Y-%m-%d %H:%M'` prints it here too, and the dialog shows what yours writes as a sample
that moves while the dialog stands open. Six ready shapes are offered as the strings they produce rather
than under a name — `2026-12-19 19:04` is easier to recognise than the words "ISO 8601" — and a click puts
one in the field, where it stays yours to edit. **UTC** stamps the clock logs are kept in instead of the
zone this machine sits in, and `%z` then writes `Z`. A code outside the list stands for itself, so a format
holding `100%` writes `100%` and carries on, while `%%`, `%n` and `%t` write a percent sign, a newline and
a tab. **Enter** or **Insert** writes the text as one undo step, so one Ctrl+Z takes it back and leaves the
rest of the line standing, and the dialog closes on the format it used: the next one opens with it, and it
is kept with your other settings. Nothing is written where the text cannot be written — the button says so
instead. The zone behind a local stamp is the system's own for the instant being stamped, so a zone half an
hour east of UTC and a date inside daylight saving both come out as this machine has them, without a time
zone database riding along with the program.

**Every line the selection touches** is for the batch rather than the single mark: select the lines that
were looked at together and the clock goes at the start or the end of every one of them — **Stamp the
lines** writes the whole block as one undo step, so one Ctrl+Z takes the block back at once — and **Leave
lines with nothing on them** keeps the blank and spaces-only lines of the block exactly as they stand,
which is the shape a log wants when the gaps in it mean something. The break each line came with is put
back unchanged, so a file holding the CRLF of the machine that wrote it and the LF of the one that
appended to it still holds both afterwards. A block bigger than 8 MB is refused
with the cap named, and so is one whose lines hold bytes the document's own encoding cannot make back,
because writing into those would change the text you did not ask about; a block of nothing but blanks is
refused too, with the dialog left open for you to change the selection.

**Edit → Hash of selection…** gives the SHA-2 digests of the selected bytes — SHA-224, SHA-256,
SHA-384 and SHA-512, in lowercase hex on a line each with its own **Copy** button, which is what
the digest commands under UltraEdit's Advanced menu and EmEditor's Convert menu are for. The
numbers are taken as the dialog opens, so the text can go on changing underneath while a checksum
someone read out is being compared against them. A selection past 256 MB is refused with a line
pointing at **File → Properties…**, where the whole file's SHA-256 is computed in the background
instead of on the screen's own thread; MD5 and SHA-1 are not offered, because collisions for both
are already built and a dialog should not make quoting them look like proof.

**Edit → Text → Sort by column…** orders the lines of the selection, or of the whole document, by the
field at one position in each line instead of by its first bytes — the column sorts of EmEditor and
UltraEdit, and `sort -k` on the command line. *Column* counts the fields from 1 and *Separator* is the
character between them: click one of `,` `;` ⇥ `|` ␣, or type your own, and a separator nobody types
stays behind as the mark rather than a blank you cannot tell from the other. **Numbers in the column**
reads the field for a number so that 9 sizes comes out 1, 9, 10 rather than 1, 10, 9; **Match case**
leaves A and a as different letters, which a mixed-case listing usually does not want; **Reverse the
order** turns the run around. **Smart order, 1.2.9 before 1.2.10** reads every run of digits
inside the text as the number it is written with, which is the order a folder of versioned files and a
`part-2`-before-`part-10` listing are said in; it asks the same of the named column and of the whole
line that settles the ties, and the plain spelling of one number stands before the padded one. The dialog shows the first twelve lines before and after side by side
under whatever you have set, so the order you accept is the order you saw, and pressing **Sort by
column** writes it as one undo step. Lines the field cannot be found in go last whichever way the run
goes, and lines with the same field are settled by the whole line, so two runs over the same listing
answer the same way. Ticking **Drop lines repeating the column's value** keeps the first line of each
value of that column and lets the repeats go — the one line per customer out of a month of orders —
under the same case and number settings, and lines the column was not found in are all kept rather
than collapsed into one of themselves. `verilume-cli sort -u -k FIELD [-t SEP]` is the same
pass on a file. The order is the sorting engine's own rule, the one `verilume-cli sort -k` uses,
and a whole document of a saved file that is too big for memory is ordered through temporary runs on
disk behind the same question the whole-line sorts ask, with the same optional `.bak`; a *selection*
that big is refused with the size named, because there is no merge answer for a block cut out of the
middle of a file.

**Edit → Text → Prefix and suffix…** writes the same text at the start and at the end of the lines of
the selection, or of the whole document with nothing selected — the prefix and suffix of EditPad Pro's
Block menu and the string UltraEdit inserts every nth line. *Every* and *Starting at line* are the
rhythm: two spaces on every second line from the second indents a listing and leaves its first line
standing alone, and because the count begins at the first line of what is being changed, a selection of
the last two lines dresses those two and counts them as one and two. A backslash before an `n`, an `r`
or a `t` writes the line break or the tab it names, which is how a separator line comes between the
records rather than at the end of one; a backslash before anything else stays as it was typed, so a
Windows path is the path it shows. **Tab** and **Line break** press those two escapes in for you, and
the dialog shows the first twelve lines before and after under whatever you have set, so the text you
accept is the text you saw. Pressing **Add prefix and suffix** writes it as one undo step. Past the
64 MB the dialog holds at once the lines are dressed on disk instead: the ask names the size, the
file is rewritten piece by piece in the rhythm the preview showed, and the result atomically takes
the place of the old one — which, as with a sort of the same size, leaves no undo and wants the
document saved to a file first.

**View → Appearance → ANSI colours** is for a log a program coloured as it wrote it: the words take the red or
the green the line asked for, and the escape sequences that asked for them stay on the screen,
dimmed, so the letters keep their columns — the unprintable escape stands as the caret `cat -v`
writes it with, so the line reads `^[31m` rather than hiding a byte. It is a way of *looking*, and
it changes nothing: the file on disk keeps every byte. **Edit → Convert the selection → Strip ANSI
escapes** is the answer when the codes are the junk to get rid of — the words and the line breaks
stay and one undo brings the sequences back; `verilume-cli transform --op ansi FILE -o OUT` does the
same to a file, and `--op` there also takes `upper`, `lower`, `trim` and `tabs`.

**File → File in the system → Rename files…** (Ctrl+Alt+R) renames the rows chosen in the side bar — two of them or two
thousand — and shows the whole plan before it touches the folder. *Take out* and *Put in* are the
middle of a name: with **Pattern** off, *Take out* is the text itself and every place it occurs goes;
with it on, *Put in* may write `$1` to `$99` for the groups of the match and `$$` for a dollar sign.
*Before* and *After* stand at the ends, and *After* stops short of the extension unless **Whole name**
is asked for, so a hundred photos do not come back as `.JPG`, `.jpg` and `.Jpg` side by side. **Number
them** counts the files from *from* by *by*, filled with zeros to *digits*; `{n}` in any of the four
boxes writes the number where the rule wants it (`{n}` in *After* gives `clip-01.mp4`, and a *Put in*
of `$1 {n}` keeps a name and adds its place in the batch), and with no other rule to write it into,
the number goes after the name. **Letters** leaves the case as written or makes it lower, upper or each
word. A row that cannot be written stays out of the run and carries its reason on the row: two names
wanting one place, a name the folder already holds for something the batch does not give up, a rule
that wrote a path instead of a name, a pattern that could not be read, or a swap of two names, which is
refused rather than done through a temporary name. The names that can be written go in the order that
leaves each one free before the next claims it, so renaming a folder and a file inside it in one run
arrives with both; a tab open on one of the names comes back where the file now stands. A name the
system itself refuses stops the run there, and the notice says how many were written — the list, not
the run, is where a mistake is meant to be caught.

A tick beside a row takes that one file out of the run and leaves it under the name it has, which is how
a batch of two thousand with three names wrong is answered without losing the batch: the row goes dim
but keeps the name the rule would have given it, so ticking it back puts the file in exactly the place
the list showed it. Ticks are held by the name the file has, so editing the rule and reordering the list
does not move a tick onto another file, and a run that renames a folder carries the tick of a file
inside it to the folder's new name. The count under the buttons keeps the files a hand left out apart
from the names the folder refused; when the ticks have emptied the run, it says so.

**File → File in the system → Undo the last rename** takes the batch back. What a run wrote is remembered with the name each
file stood under before, so the command works after the window is closed and after the folder list has
moved on; the names go back in the reverse order, which is what lets a file inside a folder the batch
renamed return before the folder does. Nothing is asked per file, and nothing is half-done: every name
the batch wrote has to be where the run left it and every name it took has to be free, and one file that
moved on its own meanwhile stops the undo with its name in the message and the folder untouched —
renaming over what stands there would be a second way to lose a name. A run that stopped partway goes
back up to where it stopped, and a refusal leaves the batch on the list, so the way can be cleared and
the same command tried again. There is deliberately no shortcut for it, and it is not folded into
Ctrl+Z: undoing text cannot reach the names a folder holds, and a stray keystroke that returned half of
a large batch would leave a person reading a folder they no longer recognise.

**Working on files in the side bar** keeps its keys apart from the editor's and follows the habits
people bring from IntelliJ IDEA and Finder. While a side bar row was clicked last and no text field
has focus, the arrows, Home/End and PageUp/PageDown walk the visible rows, Shift+Arrow extends the
choice from the anchor, Right opens a folder or steps to its first child, and Left closes a folder
or steps to its parent. The action keys borrow IDEA's keymap where it has the action — F4 opens,
Shift+F6 renames (with F2 and Return beside it), F6 moves to a folder picked in the system dialog,
Ctrl/Cmd+Delete moves to the Trash, F5 duplicates, and Ctrl+Alt+N (Control+Option+N on macOS)
makes a folder — and Finder's where IDEA does not: Ctrl/Cmd+C, X and V copy, cut and paste;
Alt/Option+Ctrl/Cmd+V moves the clipboard into the chosen folder (**Move Here**); Ctrl/Cmd+D
duplicates; Ctrl/Cmd+Backspace (or Delete) moves to the Trash; Ctrl/Cmd+A selects the rows shown;
Ctrl/Cmd+Shift+N makes a folder; Ctrl/Cmd+I opens **Get Info**; and Control+Command+N on macOS
makes a **New Folder with Selection**. Delete and the Trash shortcuts ask once before moving the
choice. Right-click menus show the primary chord for each item on the current platform. Paste,
drag and drop ask before a name is replaced: **Keep Both** gives the incoming item the next free
numbered name, **Replace** takes the existing name, and **Cancel** leaves both places as they
were; copying an item into its own folder never replaces the original. **Get Info** shows one
item's name, kind, file size, modified time and folder, without walking a folder for its size.
**Compress** writes a zip beside the first chosen item (`report.txt.zip` for one item,
`Archive.zip` for several) on a task with progress and Cancel, and removes a partial archive when
cancelled or failed. **New Folder with Selection** asks for a name, creates the folder beside the
first item and moves the choice inside. Out of scope, so the side bar does not pretend to be
Finder: Quick Look previews, Finder tags, Share/AirDrop, the system's "Open With…" chooser,
aliases, undoing copy, move or trash beyond the operating system's Trash and external Finder drag
sources.

**Replace in this column…** (right-click a table header) rewrites one column's values and leaves the
rest of the table as it stands. The pattern is the find bar's, and the cell is the whole text it is:
`^` and `$` stand at the ends of the value rather than of its line, **W** (whole word) will not reach
into a longer word beside it, and `$1` is the group of that cell's own match — so `$` fills a column
from its suffix, `^$` gives every empty cell a value, and `(\w+)\s+(\w+)` with `$2 $1` turns a column
of names inside-out. **Aa** takes case, and **.* makes the pattern a regular expression; without it it
is plain text, while `\n` and `\t` in the replacement are a line break and a tab. The dialog lists what
the rows on screen would become, `before → after`, before anything is written, and it counts the cells
it changed rather than the lines: a column the pattern finds nothing in is said so, because a count of
none in a table of thousands would otherwise read as work done. A change to a table up to 64 MB is one
undo (Ctrl+Z); a bigger file is asked about first and then rewritten as a new file that takes its place.
`verilume-cli csv FILE replace COL PATTERN REPLACEMENT` does the same to a file without a
window, asked of a cell's value the same way; the table goes to stdout or to `-o OUT`, and
nothing matched is the exit code 1 with the column named on stderr.

File → Audit & Repair → Repair records from a patch file… opens the window that answers before it writes (see
[FEATURES.md](FEATURES.md)); its dialog picks several patch files, and **Add files…** joins more
rounds to the list, which merge into one set of corrections as `--patches` does. **Verify the file**
is the same question as `repair --verify`: what the records still fail to say, and which corrections
the file has no record for. **Never add a field the record does not have** is `--no-add`: a patch
field the record never had is refused and named with the round and line that asked for it and the
field of the record it reads as a misspelling of, and the look, the write and the check afterwards
are all asked under the rule, so the window does not disagree with itself about what it wrote.
**Protect fields** is `--protect`, which is the same refusal for the columns a person decides rather
than a name a patch got wrong: the list, comma separated, is what no round writes, the record keeps
the value it has, and each line that reached for one is named apart from the refusals with the round
and line that asked. A round kept to the rule writes no value of it to the ledger, so the undo has
none to write back. **Write only these fields** is `--write-only`, the same list read the other way:
the columns named are the only ones the round may write, so a patch of whole records repairs the one
column a campaign asked for and leaves the rest of the record as the file has it. Both boxes hold
their list across the look, the write and the check, and a column in both is held. **Undo this
repair** reads its corrections from the ledger the run wrote, and a ledger naming a records file that
is still there is refused rather than written into the open document — the command line puts a renamed
or copied file back from such a ledger, because the run that asks names both files. **Put the rounds
back** reads that same ledger the other way, taking the values its rounds *left* instead of the values
they found, which is the run no patch list can be: a field a round took out of a record is missing from
the patches too. It reads the file the ledger box names, so an undo is not where the road ends, and a
ledger a campaign left behind is enough to put an open document back.

The same window also takes a workspace choice. **Repair selection** in the Workspace window builds a
plan, and **Apply** opens Repair records with the chosen files already chosen, without writing or
picking patches. One patch list and one set of rules are previewed and written file by file, with
per-file counts, refusals and failures listed beside the totals; a multi-file run uses one shared
ledger beside the first file so **Undo this repair** and **Put the rounds back** reach only the
files the run changed. A selection holding a file with unsaved edits in a tab is refused until the
tab is saved, and a batch cancelled partway keeps the undo record of the files it already wrote.

File → Audit & Repair → Reconcile a campaign against its ledgers… asks the campaign, rather than one file, what its
files say now: its ledgers are picked together, their rounds fold into one answer per records file, and
each file is answered as holding what its rounds left, saying otherwise, not being readable, or not
being there. A file that disagrees names the record, the field and the value on each side, so a hand edit
is told from an older copy put back, and a file saying what the oldest round found is marked as one
someone undid. **Patch folder** cuts one patch per drifted file, which **Repair this file** then hands to
the window above with the records file and the key the rounds used; **Show patch** opens the folder where
it lies. The walk shows its progress in the status bar and can be cancelled there, which stops it where it
stands and says how many files were asked.

The same window writes the campaign too. **Put the whole campaign back** runs every file its ledgers name
through the undo their rounds describe, and **Replay the campaign forward** runs them to what those rounds left, so a
folder of records files goes back or on without one command per file. The files come from the rounds, in the order the
rounds first named them. Each one gets its own row: how many records the run changed, how many the file already said,
how many lines no round spoke of, and how many corrections the file would not take — the last named a few at a time,
with the patch each came from, because a record with no such field, a key standing for two records and a key no
longer in the file are three different things to go and correct. A file that is not where its ledgers read it was
counts as missing and a file that cannot be read as refused, and the refusal is printed in the words the engine
itself uses, which are the words `verilume-cli` prints for the same folder. A file another
program wrote while its corrections were being folded is refused rather than swapped, so
nothing of it is guessed at.

The run is a worker with the progress bar and the Cancel button of the status bar: a cancel caught in its middle
reports the files it reached and says the run was cut short. Afterwards every open tab holding a file the run moved
is read again, and the window asks the walk again when anything moved, so it does not go on showing a drift it has
just written away. Pressing either button before any ledger is chosen writes nothing and says to choose the
ledgers of the campaign first, because a run over an empty folder of rounds would report a campaign it never ran.

File → Audit & Repair → Ledger browser… answers the question a folder of rounds cannot answer by
itself: which round touched this record, and what it wrote over. The same ledgers are picked
together, and the list holds one field of one record per row, naming the round that wrote it, the
line the record stood on, the field, and the value before and after. The rows come from the reader
an undo trusts and in the order the rounds ran rather than the order the files were named, so a list
saying a field changed cannot disagree with the run that could put the value back; a ledger whose
rounds find their records by another key is refused by name instead of being mixed into the
numbering. The line number is the button that opens the records file at that line. **Field** lists
the changes whose field name holds the word, **Records** the records whose key holds the text, and
each answers when the word is typed out rather than on every keystroke, because the folder is read
again after every round that lands. The list holds 400 changes and says how many entries it read to
reach them, so forty rows are not read as proof that nothing else changed; a walk the status bar
cancels gives the window back with the list it can stand behind rather than part of one.

File → Audit & Repair → Patch proposals… lists the corrections an agent filed under the
workspace root's `.verilume/proposals` folder. Each row names the records file, the key fields,
the patch row count, the creation time and the reason, beside its lifecycle state — **Pending**,
**Applied** or **Dismissed** — the applied time and ledger path relative to the root, and an
undone marker when the records file no longer satisfies an applied patch; the header counts
pending, applied, dismissed and undone, and dismissed pairs stay in the history with no actions.
**Choose folder…** picks another root (including the proposals folder itself), and **Refresh**
reads it again. **Preview** opens that patch in Repair records under the proposal's own key,
composite keys included, so what is previewed is what the agent meant and nothing is written until
the repair is applied and its ledger recorded; an apply writes a small `<id>.applied.json` record
beside the proposal without touching its metadata, storing the ledger relative to the root or
omitting it when it lies outside, never an absolute user path, and previews, failures and
zero-change runs write no record. Restoring or reverting the records file leaves the pair
**Pending** marked undone with its applied time and ledger kept, and reapplying it shows
**Applied** again. **Dismiss** renames the metadata and patch to `.dismissed` instead of deleting
them. The records file is never changed by listing, previewing or dismissing, and
`verilume-cli proposal list [ROOT] [--json]` reads the same model from a script without creating,
changing, renaming or deleting anything.

File → Print… (Ctrl+Alt+Shift+P) is the `print` command's sheet inside a window: the paper with its
direction, the margins in millimetres and the type size in points, the line numbers and wrapping,
and the two bands answering `{file}`, `{page}`, `{pages}`, `{date}` and `{time}` — a tab in a band
moves its words to the centre or the right edge, where a page usually carries a name, a title and a
number. The line under the fields says what one page holds at the sizes typed
(`A4 portrait: 80 places across, 52 rows down`), so a sheet is measured before it is written; a PDF
set in a real face has that face's own widths, and the notice names the places and rows it used.
**Write it as** picks the file: a PDF, an HTML sheet whose `@page` rule tells the browser where
its pages end, or plain text with a form feed between the pages, which is what `lpr` and `enscript`
have always cut on. **Send it to the default printer** adds the queue to that, and since the file is
written first, a printer that is off or that refuses the job leaves the sheet behind and names the
file rather than leaving nothing. **Pages** takes one page or the first and last of a run (`7`,
`3-9`); a page the document never makes is refused with the count it did make, and **Cancel** in the
status bar stops a long run without leaving a part-written file.
