//! Verilume's commands as tools for another program, over the process's own standard input and
//! output (the Model Context Protocol, revision 2026-07-28, with the handshake era understood).
//!
//! The reason a text tool wants a server like this is specific: the file does not leave. An agent
//! asked to say what is in a 4 GB log would otherwise have to be shown the log; here it asks
//! [`crate::headless`] — `stats`, `gaps`, `filter`, `csv` — and gets the few hundred bytes of what
//! Verilume found, with the secrets in those bytes hidden the way the user's own AI settings say.
//! The commands are already written, already named and already documented in one place, so this
//! module is a translation layer, and it goes out of its way to stay one: the tools, their
//! parameters and their descriptions are read back out of [`headless::USAGE`], which is what lets a
//! command added tomorrow be callable here without a change to this file.
//!
//! Three choices are worth their reasons:
//!
//! * **stdio, not a socket.** The client launches this process, so whoever launched it is already
//!   trusted. There is no port to defend, no token to keep secret, and nothing listening once the
//!   app is closed. [`crate::instance`] stays the only thing in Verilume that opens one.
//! * **The commands that read, and none that write.** `replace`, `rename`, `repair`, `ledger`,
//!   `case`, `split`, `sqldump` and `ask` change files or spend the user's AI credits, so they are
//!   not offered at all ([`HIDDEN`]), and neither is `mcp`, which would only open another server.
//!   Of the rest, only `-o OUT`-style output would have written
//!   anything, and that is refused unless the server was started with `--allow-write` — and then
//!   only to a file that is not there yet, under a root, and not through a link, which would put
//!   the answer wherever the link points.
//! * **One request at a time.** A run over a folder can take minutes. Answering it while a second
//!   is open would mean the engine being reentrant, which it is not and the protocol does not ask.
//!   `notifications/cancelled` is accepted, and a result says when the work it describes had
//!   already gone past the point where it could be stopped.
//!
//! Absent on purpose: resources and prompts (the file is not a prompt and the commands are the
//! interface), server-initiated requests (forbidden on stdio), and HTTP or SSE.

use std::io::{BufRead, Write};
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::ai::config::AiConfig;
use crate::ai::privacy::{Privacy, Redact};
use crate::headless;
use crate::proposal;

/// The revision this speaks without a handshake: every request says what it speaks.
const MODERN: &str = "2026-07-28";

/// The revisions of the `initialize` era this answers as well, newest first. A client that opens
/// with `server/discover` is modern; one that opens with `initialize` is not, and gets the shape
/// its own era expects — including no `resultType`, which an era-2025 client would not know.
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const K_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const K_CAPS: &str = "io.modelcontextprotocol/clientCapabilities";
const K_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
/// The revision a request asked for is not one this speaks.
const UNSUPPORTED_VERSION: i64 = -32022;

/// The commands not offered, and what each would have done to the files it was pointed at. Read
/// aloud in `instructions`, so a caller that looks for one learns why it is not there.
const HIDDEN: [(&str, &str); 11] = [
    ("replace", "it rewrites the file it is given (--in-place)"),
    (
        "print",
        "it writes the sheet it is told to (--pdf, --html, -o OUT)",
    ),
    ("rename", "--apply renames the files"),
    ("repair", "it applies a patch set to the files"),
    ("ledger", "--patch-dir writes a folder of patches"),
    ("proposal", "it only lists the proposal inbox for a person"),
    ("case", "add and check --relocate save the case file"),
    (
        "split",
        "it writes its parts beside the file unless told where",
    ),
    ("sqldump", "its split action writes beside the file"),
    ("ask", "it spends the user's AI provider credits"),
    (
        "mcp",
        "starting another server is the caller's own business",
    ),
];

/// Switches refused in any call, from any source: they change a file that is already there.
const NEVER: [&str; 10] = [
    "--in-place",
    "--apply",
    "--force",
    "--bak",
    "--revert",
    "--replay",
    "--merge",
    "--merge-patch",
    "--all-files",
    "--relocate",
];

/// Switches whose value is a file or folder the command writes.
const WRITE: [&str; 9] = [
    "-o",
    "--out",
    "--output",
    "--out-dir",
    "--patch",
    "--patch-dir",
    "--keep",
    "--keep-train",
    "--report",
];

/// The placeholders in a synopsis that stand for something on disk, which is what a root is
/// compared against. Anything else a command asks for is text — a pattern, a column, a time.
const PATHS: [&str; 20] = [
    "FILE", "FILES", "OUT", "DIR", "A", "B", "PATH", "FOLDER", "TARGET", "TARGETS", "LEFT",
    "RIGHT", "BEFORE", "AFTER", "LEDGER", "PATCH", "CASE", "INDEX", "EVAL", "TRAIN",
];

/// How much of a command's own error text is passed back beside the result.
const ERR_TAIL: usize = 2048;

/// The longest line this server will hold. One message is one line, and a client that sends
/// something else — a log dump, a binary — gets an answer rather than a server that grows with it.
const MAX_LINE: usize = 1 << 20;

/// Which shape of the protocol a message is being answered in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Era {
    Modern,
    Legacy,
}

/// One parameter of one command, as its part of the help spells it.
#[derive(Clone)]
struct Param {
    /// Its name in the tool's `inputSchema`: the switch without its dashes, or the placeholder
    /// lowercased for something that stands on its own.
    key: String,
    /// As it is typed, empty for a positional.
    switch: String,
    /// `None` for a switch that only turns something on.
    value: Option<Value>,
    /// A path, and so one of the roots' business.
    path: bool,
    /// `FILE...`, which is given as a list.
    many: bool,
    /// Whether every call of the command wants it, which is true only of what stands outside the
    /// brackets ahead of any alternative or operation: `csv FILE cut COLS | where COND` needs the
    /// file either way and the columns in only one of the branches.
    fixed: bool,
    /// The synopsis fragment itself, which is the clearest thing to say about a parameter.
    doc: String,
}

impl Param {
    /// The JSON Schema of this parameter, which never says `number`: the protocol does not allow a
    /// tool to ask for one, so a count or a size goes to the command as the text it would read.
    fn schema(&self) -> Value {
        let item = self
            .value
            .clone()
            .unwrap_or_else(|| json!({ "type": "boolean" }));
        let mut v = if self.value.is_some() && self.many {
            json!({ "type": "array", "items": item })
        } else {
            item
        };
        if let Some(o) = v.as_object_mut() {
            // Said rather than required: a caller can give the same thing through `args`, and a
            // schema that demanded it here would refuse a call the command would have run.
            let mut d = self.doc.clone();
            if self.fixed {
                d.push_str(" — the command wants this");
            }
            o.insert("description".into(), json!(d));
        }
        v
    }
}

/// The name the help gives a parameter: `--out-dir` is `out_dir`, `FILE...` is `file`.
fn key_of(word: &str) -> String {
    let mut k = String::new();
    for c in word.chars() {
        if c.is_ascii_alphanumeric() {
            k.push(c.to_ascii_lowercase());
        } else if !k.ends_with('_') {
            k.push('_');
        }
    }
    let k = k.trim_matches('_').to_string();
    if k.is_empty() {
        "arg".to_string()
    } else {
        k
    }
}

/// Whether `w` is a placeholder for a value (`FILE`, `TRACE_ID`, `ERROR,WARN,INFO,DEBUG`) rather
/// than a word of English or one of the operations a command takes.
fn placeholder(w: &str) -> bool {
    let mut letters = false;
    for c in w.chars() {
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            letters = true;
        } else if !(c.is_ascii_uppercase() || "_.,[]$".contains(c)) {
            return false;
        }
    }
    letters
}

/// Whether `w` stands for something on disk. A placeholder made of several words (`A,B`,
/// `a,b.c`) is a list of columns, which is why the name has to be one of them on its own.
fn path_like(w: &str) -> bool {
    let one = w.trim_end_matches('.');
    !one.contains(',') && PATHS.iter().any(|p| p.eq_ignore_ascii_case(one))
}

/// The synopsis of `cmd` out of its own part of the help: the line naming it — or naming a command
/// that shares the entry, as head and tail do — and the lines indented under it. The description
/// eight spaces in is not part of it, so it ends the synopsis. With `keep` false the word
/// naming the command is cut off each line, which is what leaves only what the caller can type.
fn walk(cmd: &str, keep: bool) -> String {
    let Some(help) = headless::command_help(cmd) else {
        return String::new();
    };
    let cmds = headless::commands();
    let mut out = String::new();
    for line in help.lines() {
        let depth = line.len() - line.trim_start_matches(' ').len();
        let mut text = line.trim();
        let word = text.split_whitespace().next().unwrap_or("");
        let names = word == cmd || cmds.iter().any(|c| word.starts_with(c));
        if depth == 2 && names {
            if !keep {
                text = text[word.len()..].trim_start();
            }
        } else if !(depth >= 10 && !out.is_empty()) {
            break;
        }
        out.push_str(text);
        out.push(' ');
    }
    out.trim().to_string()
}

/// The synopsis of `cmd` as the help prints it, with the command's own name on it.
fn synopsis(cmd: &str) -> String {
    walk(cmd, true)
}

/// What a caller of `cmd` types, which is the same lines without the names.
fn sig(cmd: &str) -> String {
    walk(cmd, false)
}

/// The synopsis cut into atoms, with the characters that group it standing on their own, so that
/// `[-o OUT]` and `(--size 100MB | --lines 1000000)` come out as the same kind of thing.
fn atoms(s: &str) -> Vec<String> {
    s.replace('[', " [ ")
        .replace(']', " ] ")
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace('|', " | ")
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// What `cmd`'s caller can give it, in the order the synopsis meets it, with `op` for the
/// operations a subcommand-shaped command takes. Repeated names come once: `head` and `tail` say
/// the same thing twice, and so does an option that appears in every branch of an alternative.
fn params(cmd: &str) -> Vec<Param> {
    let toks = atoms(&sig(cmd));
    let mut ps: Vec<Param> = Vec::new();
    let mut depth = 0i32;
    let mut aside = 0i32;
    // Once the synopsis offers a choice, what follows belongs to one branch rather than to every
    // call, so nothing past it is something the caller has to give.
    let mut branch = false;
    let mut i = 0;
    while i < toks.len() {
        let t = toks[i].clone();
        match t.as_str() {
            "[" | "(" => {
                depth += 1;
                // `(--size 100MB | --lines 1000000)` lists parameters; `(the same)` says something.
                if t == "("
                    && !toks
                        .get(i + 1)
                        .is_some_and(|n| n.starts_with('-') || placeholder(n))
                {
                    aside = depth;
                }
                i += 1;
                continue;
            }
            "]" | ")" => {
                if aside == depth {
                    aside = 0;
                }
                depth -= 1;
                i += 1;
                continue;
            }
            "|" => {
                if depth == 0 {
                    branch = true;
                }
                i += 1;
                continue;
            }
            _ => {}
        }
        if aside != 0 || t == "--" || t.chars().all(|c| c == '.') {
            i += 1;
            continue;
        }
        let optional = depth > 0;
        let fixed =
            !optional && !branch && !ps.iter().any(|p| p.key == "op" && p.switch.is_empty());
        if t.starts_with('-') && t.len() > 1 {
            let next = toks.get(i + 1).cloned().unwrap_or_default();
            let takes = !next.is_empty()
                && !next.starts_with('-')
                && !matches!(next.as_str(), "[" | "]" | "(" | ")" | "|");
            let mut value = None;
            let mut ph = String::new();
            if takes {
                i += 1;
                ph = toks[i].trim_matches('\'').to_string();
                let mut alts = vec![ph.clone()];
                // `--agg sum|mean|min` lists values for this option; `--size 100MB | --lines N`
                // starts a new parameter after the bar, which is not one of this option's values.
                while toks.get(i + 1).map(String::as_str) == Some("|") {
                    match toks.get(i + 2) {
                        Some(w) if !w.starts_with('-') => {
                            alts.push(w.clone());
                            i += 2;
                        }
                        _ => break,
                    }
                }
                value = Some(
                    if alts.len() > 1
                        && alts
                            .iter()
                            .all(|a| a.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
                    {
                        json!({ "type": "string", "enum": alts })
                    } else {
                        json!({ "type": "string" })
                    },
                );
            }
            let doc = if takes {
                format!("{t} {ph}")
            } else {
                t.clone()
            };
            push(
                &mut ps,
                Param {
                    key: key_of(&t),
                    switch: t,
                    value,
                    path: takes && path_like(&ph),
                    many: false,
                    fixed,
                    doc,
                },
            );
            i += 1;
            continue;
        }
        let many = t.ends_with("...");
        let word = t.trim_end_matches('.').trim_matches('\'').to_string();
        if word.is_empty() {
            i += 1;
            continue;
        }
        if placeholder(&word) {
            // Not a parameter: a name for the group of switches that pull lines around a match,
            // which each command spells out in its own note rather than in its synopsis.
            if word != "CONTEXT" {
                push(
                    &mut ps,
                    Param {
                        key: key_of(&word),
                        switch: String::new(),
                        value: Some(json!({ "type": "string" })),
                        path: path_like(&word),
                        many,
                        fixed,
                        doc: t,
                    },
                );
            }
        } else if word.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            // A subcommand-shaped command: `csv FILE cut COLS`. The first word names the position
            // the operation is typed at, and the rest of them join its list of choices.
            if let Some(p) = ps.iter_mut().find(|x| x.key == "op") {
                if let Some(Value::Array(alt)) = p.value.as_mut().and_then(|v| v.get_mut("enum")) {
                    if !alt.iter().any(|a| a.as_str() == Some(word.as_str())) {
                        alt.push(json!(word));
                    }
                }
            } else {
                push(
                    &mut ps,
                    Param {
                        key: "op".into(),
                        switch: String::new(),
                        value: Some(json!({ "type": "string", "enum": [word] })),
                        path: false,
                        many: false,
                        fixed,
                        doc: t,
                    },
                );
                // What follows belongs to the branch this operation opened, not to every call.
                branch = true;
            }
        }
        i += 1;
    }
    ps
}

/// Adds a parameter unless one of that name is already there, which is how `head` and `tail`, or an
/// option repeated in every branch of an alternative, come once. `merge FILE FILE...` says the same
/// thing twice with the second one open-ended, so the wider form wins.
fn push(ps: &mut Vec<Param>, p: Param) {
    if let Some(x) = ps
        .iter_mut()
        .find(|x| x.key == p.key && x.switch == p.switch)
    {
        x.many |= p.many;
        return;
    }
    if ps.iter().any(|x| x.key == p.key) {
        let mut p = p;
        let mut n = 2;
        while ps.iter().any(|x| x.key == format!("{}_{}", p.key, n)) {
            n += 1;
        }
        p.key = format!("{}_{}", p.key, n);
        p.doc = format!("{} (#{n})", p.doc);
        ps.push(p);
        return;
    }
    ps.push(p);
}

/// Why a command is not among the tools, if it is not.
fn hidden(cmd: &str) -> Option<&'static str> {
    HIDDEN.iter().find(|(c, _)| *c == cmd).map(|(_, why)| *why)
}

/// What the commands are for, in the words the commands themselves use.
fn describe(cmd: &str) -> String {
    let help = headless::command_help(cmd).unwrap_or_default();
    format!(
        "Runs verilume-cli {cmd} and returns what it printed: the report, not the file. \
         Switches and paths the synopsis lists are parameters below; anything else it takes \
         goes in args. Exit code 1 means nothing was found or the files disagree; 2 is an \
         error, which comes back as isError.\n{help}"
    )
}

/// How to use this server, for the model rather than the programmer.
fn instructions() -> String {
    let mut s = format!(
        "Verilume reads files of any size; its tools are its command line. Each returns the \
         command's own output as text, capped at {} bytes, with secrets in it hidden as the \
         user's AI settings say; --no-redact turns hiding off but never raises the cap, and \
         each answer reports bytes, truncated and hidden. Nothing here writes unless the server \
         was started with --allow-write: rewriting switches are refused in every mode, and an \
         output path may only create a new file, never overwriting one or writing through a \
         link. Paths stay inside the folders the server was started with; traversal, absolute \
         paths outside them, links leading out and malformed or encoded spellings are refused \
         or read as literal names inside a root, and file tokens in args are held to the same \
         roots. Without --allow-write verilume_propose is refused before touching the \
         workspace; with it, only a new proposal pair is filed under .verilume/proposals and \
         no records file changes. A command with no matches answers exit 1, which is a result \
         and not an error. Malformed JSON, non-object or batch requests, messages missing their \
         method or JSON-RPC 2.0, unknown methods, invalid params and unsupported versions \
         answer JSON-RPC errors while the server keeps serving; cancellation notifications are \
         accepted without a reply and closing input exits 0. Use verilume_help with no argument \
         to see every command, and with one to read that command's whole help.",
        Privacy::default().limit
    );
    let held: Vec<String> = HIDDEN
        .iter()
        .map(|(c, why)| format!("{c} ({why})"))
        .collect();
    s.push_str(&format!(
        "\nThese are not offered, with the reason: {}.",
        held.join(", ")
    ));
    s.push_str(
        "\nWith --allow-write, verilume_propose files a new patch proposal under the root's \
         .verilume/proposals folder without changing any records file; the user previews and \
         applies it in the app, where the ledger makes the change reversible.",
    );
    s
}

/// One tool per command this server is willing to run, and a way to read the help beside them.
fn tools() -> Vec<Value> {
    let mut ts: Vec<Value> = headless::commands()
        .iter()
        .filter(|c| hidden(c).is_none())
        .map(|c| {
            let mut props = Map::new();
            for p in params(c) {
                props.insert(p.key.clone(), p.schema());
            }
            props.insert(
                "args".into(),
                json!({
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Anything else the command takes, spelled as it would be on the \
                                    command line: the CONTEXT groups (-A, -B, -C, -n, --entries, \
                                    --from, --to), repeated -e patterns, --json where the help has \
                                    it. Taken from the server's working directory, not its roots.",
                }),
            );
            let schema = json!({ "type": "object", "properties": props });
            json!({
                "name": format!("verilume_{c}"),
                "title": format!("Verilume {c}"),
                "description": describe(c),
                "inputSchema": schema,
            })
        })
        .collect();
    ts.push(json!({
        "name": "verilume_help",
        "title": "Verilume help",
        "description": "The help text Verilume carries for its own commands: every command \
                        with its synopsis when asked for nothing, or one command's whole entry \
                        when its name is given.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "command": { "type": "string", "description": "the command to read up on" },
            },
        },
    }));
    ts.push(json!({
        "name": "verilume_propose",
        "title": "Verilume patch proposal",
        "description": "Files a patch proposal for one records file under the workspace root's \
                        .verilume/proposals folder without changing the records file. The user \
                        previews, applies or dismisses it in Verilume. Requires --allow-write. \
                        patch is JSON Lines text, one object per record, each holding every key \
                        field and at least one field to change.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "target": {
                    "type": "string",
                    "description": "The records file, relative to the first root or absolute \
                                    under a root.",
                },
                "patch": {
                    "type": "string",
                    "description": "JSON Lines text: one object per record, with every key \
                                    field and at least one correction.",
                },
                "key": {
                    "type": "string",
                    "description": "Comma separated key fields; defaults to id.",
                },
                "reason": {
                    "type": "string",
                    "description": "Why the corrections are suggested; shown in the inbox.",
                },
            },
            "required": ["target", "patch"],
        },
    }));
    ts
}

/// The versions this server speaks, modern first, which is what a client picks from after a
/// refusal and what `server/discover` reports.
fn supported() -> Vec<&'static str> {
    let mut v = vec![MODERN];
    v.extend(LEGACY);
    v
}

fn server_info() -> Value {
    json!({ "name": "verilume", "version": env!("CARGO_PKG_VERSION"), "title": "Verilume" })
}

/// The next message line: its bytes, and whether it ran past `cap` on the way. `None` is the
/// client closing its side. Bytes past `cap` are looked at until the newline and then dropped, so
/// a client that writes a body rather than a message cannot make the server hold all of it.
fn next_line(inp: &mut dyn BufRead, cap: usize) -> std::io::Result<Option<(Vec<u8>, bool)>> {
    let mut buf: Vec<u8> = Vec::new();
    let mut over = false;
    loop {
        let filled = inp.fill_buf()?;
        if filled.is_empty() {
            return Ok(if buf.is_empty() {
                None
            } else {
                Some((buf, over))
            });
        }
        let end = filled
            .iter()
            .position(|&b| b == b'\n')
            .map_or(filled.len(), |p| p + 1);
        let whole = filled[..end].contains(&b'\n');
        over |= buf.len() + end > cap;
        let keep = end.min(cap.saturating_sub(buf.len()));
        buf.extend_from_slice(&filled[..keep]);
        inp.consume(end);
        if whole {
            return Ok(Some((buf, over)));
        }
    }
}

fn error(id: Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut e = Map::new();
    e.insert("code".into(), json!(code));
    e.insert("message".into(), json!(message));
    if let Some(d) = data {
        e.insert("data".into(), d);
    }
    let mut m = Map::new();
    m.insert("jsonrpc".into(), json!("2.0"));
    m.insert("id".into(), id);
    m.insert("error".into(), Value::Object(e));
    Value::Object(m)
}

/// An answer, in the shape the era that asked for it reads: the modern one names the result's
/// kind and says who answered, the old one does neither.
fn reply(id: Value, era: Era, mut result: Map<String, Value>) -> Value {
    if era == Era::Modern {
        result.insert("resultType".into(), json!("complete"));
        let mut meta = Map::new();
        meta.insert(K_SERVER_INFO.into(), server_info());
        result.insert("_meta".into(), Value::Object(meta));
    }
    let mut m = Map::new();
    m.insert("jsonrpc".into(), json!("2.0"));
    m.insert("id".into(), id);
    m.insert("result".into(), Value::Object(result));
    Value::Object(m)
}

/// A whole result object with the keys an ordered iterator gives, so that the shape of a `discover`
/// answer is written once.
fn map(rows: Vec<(&'static str, Value)>) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in rows {
        m.insert(k.to_string(), v);
    }
    m
}

/// The path `p` means with `.` and `..` carried out, which is how a root is compared without
/// touching the file system.
fn clean(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Where the caller's words are relative to. Every root is made absolute first, because `.` cleaned
/// on its own would be nothing at all, and then nothing could be shown to lie inside it.
fn roots_or_cwd(roots: Vec<PathBuf>) -> Vec<PathBuf> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut rs: Vec<PathBuf> = Vec::with_capacity(roots.len().max(1));
    if roots.is_empty() {
        rs.push(cwd.clone());
    } else {
        for r in roots {
            let joined = if r.is_absolute() { r } else { cwd.join(r) };
            rs.push(clean(&joined));
        }
    }
    rs
}

/// What the user's saved settings say about sending their text anywhere else.
fn privacy_of(settings: Option<&Path>) -> Privacy {
    let path = match settings {
        Some(p) => p.to_path_buf(),
        None => crate::settings_file::state_file().unwrap_or_default(),
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return Privacy::default();
    };
    let lines: Vec<String> = String::from_utf8_lossy(&bytes)
        .lines()
        .filter(|l| l.starts_with("ai_"))
        .map(str::to_string)
        .collect();
    AiConfig::from_lines(&lines).privacy
}

/// The server: what it may read, whether it may write, and what it may send.
pub struct Server {
    roots: Vec<PathBuf>,
    allow_write: bool,
    privacy: Privacy,
}

impl Default for Server {
    fn default() -> Server {
        Server::new(Vec::new(), None, false)
    }
}

impl Server {
    /// A server that reads under `roots` (the working directory when given nothing), writes
    /// nothing unless `allow_write`, and sends no more than the settings' share allows.
    pub fn new(roots: Vec<PathBuf>, settings: Option<&Path>, allow_write: bool) -> Server {
        Server {
            roots: roots_or_cwd(roots),
            allow_write,
            privacy: privacy_of(settings),
        }
    }

    /// One line of the protocol in, the answer to it as a value — or nothing, for a message that
    /// asked for none. `serve` writes what comes back as one line; a value cannot hold a newline
    /// once it is serialized, which is what the framing needs.
    pub fn message(&mut self, line: &str) -> Option<Value> {
        let req: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => return Some(error(Value::Null, PARSE_ERROR, "Parse error", None)),
        };
        if !req.is_object() {
            return Some(error(
                Value::Null,
                INVALID_PARAMS,
                "A message is an object",
                None,
            ));
        }
        let id = req.get("id").cloned().filter(|i| !i.is_null());
        // A message claiming another JSON-RPC is not this protocol, and answering it in this one
        // would be a guess. Claiming none is the older era, which is served all the same.
        if req
            .get("jsonrpc")
            .is_some_and(|v| v.as_str() != Some("2.0"))
        {
            return id.map(|i| error(i, INVALID_REQUEST, "A message speaks JSON-RPC 2.0", None));
        }
        let Some(method) = req.get("method").and_then(Value::as_str) else {
            return id.map(|i| error(i, INVALID_REQUEST, "A message must name a method", None));
        };
        let notify = id.is_none();
        let meta = req.get("params").and_then(|p| p.get("_meta"));
        let said = meta.and_then(|m| m.get(K_VERSION)).and_then(Value::as_str);
        // The era comes from how the client opens: metadata on the message means this revision,
        // and so does `server/discover`, which only exists here. Anything else is the older era.
        let era = if meta.is_some() || method == "server/discover" {
            Era::Modern
        } else {
            Era::Legacy
        };
        if era == Era::Modern {
            let bad = match (said, meta.and_then(|m| m.get(K_CAPS))) {
                (None, _) => Some((
                    INVALID_PARAMS,
                    "a request must carry io.modelcontextprotocol/protocolVersion in its _meta",
                    None,
                )),
                (Some(_), None) => Some((
                    INVALID_PARAMS,
                    "a request must carry io.modelcontextprotocol/clientCapabilities in its _meta",
                    None,
                )),
                (Some(v), Some(_)) if !supported().contains(&v) => Some((
                    UNSUPPORTED_VERSION,
                    "Unsupported protocol version",
                    Some(json!({ "supported": supported(), "requested": v })),
                )),
                (Some(_), Some(_)) => None,
            };
            if let Some((code, msg, data)) = bad {
                return if notify {
                    None
                } else {
                    Some(error(id.unwrap_or(Value::Null), code, msg, data))
                };
            }
        }
        if notify {
            return None;
        }
        let params = req.get("params");
        let id = id.unwrap_or(Value::Null);
        let r = match method {
            "server/discover" => Ok(discover()),
            "initialize" if era == Era::Legacy => Ok(initialize(params)),
            "ping" => Ok(Map::new()),
            "tools/list" => Ok(tools_result()),
            "tools/call" => Ok(self.call(params)),
            _ if method.starts_with("notifications/") => return None,
            _ => Err((METHOD_NOT_FOUND, format!("unknown method {method}"), None)),
        };
        match r {
            Ok(m) => Some(reply(id, era, m)),
            Err((code, msg, data)) => Some(error(id, code, &msg, data)),
        }
    }

    /// Reads every line until the client closes its side, which is how a stdio server is shut
    /// down, and answers each one that asked to be answered — holding no line longer than
    /// [`MAX_LINE`], so a client that writes a body instead of a message gets a refusal rather than
    /// a server that grows with it.
    pub fn serve(
        &mut self,
        inp: &mut dyn BufRead,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> i32 {
        let n = tools().len();
        let rs: Vec<String> = self.roots.iter().map(|r| r.display().to_string()).collect();
        let _ = writeln!(
            err,
            "verilume mcp: {n} tools, reading {rs:?}, writing {}",
            if self.allow_write {
                "new files only"
            } else {
                "nothing"
            }
        );
        // A stream that failed or closed is a client that is gone: there is nobody left to answer.
        while let Ok(Some((bytes, over))) = next_line(inp, MAX_LINE) {
            let answer = match (over, String::from_utf8(bytes)) {
                (true, _) => Some(error(
                    Value::Null,
                    PARSE_ERROR,
                    &format!("a line of more than {MAX_LINE} bytes is not a message"),
                    None,
                )),
                (false, Ok(text)) => self.message(text.trim()),
                (false, Err(_)) => Some(error(
                    Value::Null,
                    PARSE_ERROR,
                    "a line that is not UTF-8 text is not a message",
                    None,
                )),
            };
            if let Some(answer) = answer {
                if writeln!(out, "{answer}").is_err() || out.flush().is_err() {
                    break;
                }
            }
        }
        0
    }

    /// What the caller asked for, as a result the protocol reads: the text to show the model,
    /// whether to read it as a failure, and the machine-readable shape beside it.
    fn call(&mut self, given: Option<&Value>) -> Map<String, Value> {
        let Some(p) = given.and_then(Value::as_object) else {
            return refused("tools/call needs its name in params".into());
        };
        let Some(name) = p.get("name").and_then(Value::as_str) else {
            return refused("tools/call needs a tool name".into());
        };
        let Some(tool) = name.strip_prefix("verilume_") else {
            return refused(format!(
                "no tool {name} here; they are named verilume_COMMAND, and verilume_help \
                 reads up any command"
            ));
        };
        let args = match p.get("arguments") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(m)) => m.clone(),
            Some(_) => return refused("arguments must be an object".into()),
        };
        if tool == "help" {
            return match args.get("command").and_then(Value::as_str) {
                Some(c) if !headless::commands().contains(&c) => refused(format!(
                    "no command {c}; verilume_help with no argument lists them"
                )),
                Some(c) => match args.keys().find(|k| k.as_str() != "command") {
                    Some(k) => refused(format!("unknown parameter {k}; help takes command")),
                    None => completed(
                        headless::command_help(c).unwrap_or_default(),
                        json!({ "command": c }),
                    ),
                },
                None => completed(index(), json!({ "commands": headless::commands() })),
            };
        }
        if tool == "propose" {
            return self.propose(&args);
        }
        if !headless::commands().contains(&tool) {
            return refused(format!(
                "no command {tool}; verilume_help with no argument lists them"
            ));
        }
        if let Some(why) = hidden(tool) {
            return refused(format!("verilume {tool} is not offered here: {why}"));
        }
        let ps = params(tool);
        let argv = match self.argv(tool, &ps, &args) {
            Ok(a) => a,
            Err(e) => return refused(e),
        };
        let (mut o, mut e) = (Vec::new(), Vec::new());
        let code = headless::run_for(crate::attribution::Origin::Protocol, &argv, &mut o, &mut e);
        let text = String::from_utf8_lossy(&o).into_owned();
        let tail = String::from_utf8_lossy(&e).into_owned();
        let mut red = Redact::new(&self.privacy);
        let said = red.text(&text);
        let erred = red.text(&tail);
        let (mut body, cut) = fit(&said, self.privacy.limit);
        if cut {
            body.push_str(&format!(
                "\n… {} of {} bytes not shown; the run was asked too broadly, or the server was \
                 started with a smaller --limit",
                said.len() - body.len(),
                said.len()
            ));
        }
        if red.hidden > 0 {
            body.push_str(&format!(
                "\n… {} places where the user's privacy settings hid a secret",
                red.hidden
            ));
        }
        if code == 1 {
            body.push_str(
                "\n(exit 1: nothing matched, or the files disagree — a result, not a failure)",
            );
        }
        if !erred.trim().is_empty() {
            let (t, _) = fit(erred.trim(), ERR_TAIL);
            body.push_str(&format!("\nstderr: {t}"));
        }
        if body.trim().is_empty() {
            body = match code {
                0 => "(the command printed nothing)".to_string(),
                _ => "(the command printed nothing on stdout)".to_string(),
            };
        }
        let mut done = completed(
            body,
            json!({
                "command": tool,
                "argv": argv,
                "exit": code,
                "bytes": text.len(),
                "truncated": cut,
                "hidden": red.hidden,
            }),
        );
        done.insert("isError".into(), json!(code >= 2));
        done
    }

    /// Files a patch proposal under the root that holds `target`, without touching the records
    /// file. The proposal is a pair of new files, so a caller with --allow-write still cannot
    /// overwrite a person's data or an older proposal.
    fn propose(&self, args: &Map<String, Value>) -> Map<String, Value> {
        if let Some(k) = args
            .keys()
            .find(|k| !matches!(k.as_str(), "target" | "patch" | "key" | "reason"))
        {
            return refused(format!(
                "verilume_propose has no parameter {k}; it has key, patch, reason, target"
            ));
        }
        if !self.allow_write {
            return refused(
                "verilume_propose writes a proposal file. Start the server with --allow-write \
                 to let proposals be filed; the records files are never changed by it"
                    .into(),
            );
        }
        let Some(target) = args.get("target").and_then(Value::as_str) else {
            return refused("verilume_propose needs target as a string".into());
        };
        let Some(patch_text) = args.get("patch").and_then(Value::as_str) else {
            return refused("verilume_propose needs patch as a string".into());
        };
        let key: Vec<String> = match args.get("key") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::String(s)) => s
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            Some(Value::Array(xs)) => {
                let mut out = Vec::new();
                for x in xs {
                    let Some(s) = x.as_str() else {
                        return refused("key should be text fields, one per entry".into());
                    };
                    if !s.trim().is_empty() {
                        out.push(s.trim().to_string());
                    }
                }
                out
            }
            Some(_) => {
                return refused(
                    "key should be a comma separated list or a list of field names".into(),
                )
            }
        };
        let reason = match args.get("reason") {
            None | Some(Value::Null) => "",
            Some(Value::String(s)) => s.as_str(),
            Some(_) => return refused("reason should be text".into()),
        };
        let here = match self.inside(target) {
            Ok(p) => p,
            Err(e) => return refused(e),
        };
        let real = match std::fs::canonicalize(&here) {
            Ok(p) => p,
            Err(e) => {
                return refused(format!(
                    "the target file {target} is not under the folders this server reads: {e}"
                ))
            }
        };
        let Some(root) = self.roots.iter().find(|r| {
            std::fs::canonicalize(r)
                .map(|rr| real.starts_with(rr))
                .unwrap_or(false)
        }) else {
            return refused(format!(
                "{target} is outside the folders this server reads ({}), so no proposal was filed",
                self.names()
            ));
        };
        let shown = real
            .strip_prefix(
                self.roots
                    .iter()
                    .find_map(|r| {
                        std::fs::canonicalize(r)
                            .ok()
                            .filter(|rr| real.starts_with(rr))
                    })
                    .unwrap_or_else(|| root.clone()),
            )
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| target.to_string());
        let p = match proposal::create(root, &shown, &key, patch_text, reason) {
            Ok(p) => p,
            Err(e) => return refused(format!("verilume_propose refused: {e}")),
        };
        let text = format!(
            "Filed proposal {} for {} ({} records; key fields: {}). No records file changed. \
             Preview it in Verilume under Audit & Repair → Patch proposals…, then apply it \
             through Repair records so the run keeps its ledger.",
            p.id,
            p.target,
            p.rows,
            p.key.join(",")
        );
        completed(
            text,
            json!({
                "proposal": p.id,
                "target": p.target,
                "patch": format!("{}/{}", proposal::DIR, p.patch),
                "rows": p.rows,
                "key": p.key,
                "created": p.created,
            }),
        )
    }

    /// The command line a call means, with every path it names put where the roots are.
    fn argv(
        &self,
        tool: &str,
        ps: &[Param],
        args: &Map<String, Value>,
    ) -> Result<Vec<String>, String> {
        let mut keys: Vec<&str> = ps.iter().map(|p| p.key.as_str()).collect();
        keys.push("args");
        if let Some(k) = args.keys().find(|k| !keys.contains(&k.as_str())) {
            let mut want: Vec<&str> = ps.iter().map(|p| p.key.as_str()).collect();
            want.sort_unstable();
            return Err(format!(
                "{tool} has no parameter {k}; it has {} and args",
                if want.is_empty() {
                    "none".to_string()
                } else {
                    want.join(", ")
                }
            ));
        }
        let mut switches: Vec<String> = vec![tool.to_string()];
        let mut pos: Vec<String> = Vec::new();
        for p in ps.iter().filter(|p| !p.switch.is_empty()) {
            let Some(v) = args.get(&p.key) else { continue };
            match (v, &p.value) {
                (Value::Bool(b), None) => {
                    if *b {
                        switches.push(p.switch.clone());
                    }
                }
                (Value::String(s), Some(_)) => {
                    switches.push(p.switch.clone());
                    switches.push(self.claim(p, s)?);
                }
                (Value::Array(xs), Some(_)) if p.many => {
                    switches.push(p.switch.clone());
                    for x in xs.iter().filter_map(Value::as_str) {
                        switches.push(self.claim(p, x)?);
                    }
                }
                (Value::Number(_), _) => {
                    return Err(format!(
                        "{} is given as a number; give the text the command reads ({})",
                        p.key, p.doc
                    ))
                }
                _ => return Err(format!("{} should be {}", p.key, p.doc)),
            }
        }
        let mut gap = None;
        for p in ps.iter().filter(|p| p.switch.is_empty()) {
            match args.get(&p.key) {
                None => gap = gap.or(Some(p.key.clone())),
                Some(v) => {
                    if let Some(missing) = &gap {
                        return Err(format!(
                            "{} was given but {} before it was not, and the command reads them in \
                             the order of its synopsis",
                            p.key, missing
                        ));
                    }
                    match (v, p.many) {
                        (Value::String(s), _) => pos.push(self.claim(p, s)?),
                        (Value::Array(xs), true) => {
                            for x in xs.iter().filter_map(Value::as_str) {
                                pos.push(self.claim(p, x)?);
                            }
                            if let Some(x) = xs.iter().find(|x| !x.is_string()) {
                                return Err(format!("{} should be a list of text, not {x}", p.key));
                            }
                        }
                        _ => return Err(format!("{} should be {}", p.key, p.doc)),
                    }
                }
            }
        }
        let mut argv = switches;
        if let Some(Value::Array(xs)) = args.get("args") {
            for x in xs {
                let Some(s) = x.as_str() else {
                    return Err("args is a list of text, one argument each".to_string());
                };
                argv.push(self.spotted(s)?);
            }
        } else if let Some(x) = args.get("args") {
            return Err(format!("args should be a list of text, not {x}"));
        }
        self.check(&mut argv)?;
        if !pos.is_empty() && !argv.iter().any(|a| a == "--") {
            argv.push("--".to_string());
            argv.extend(pos);
        } else {
            argv.extend(pos);
        }
        Ok(argv)
    }

    /// A parameter that names a file, put under a root — or refused for reaching past one.
    fn claim(&self, p: &Param, raw: &str) -> Result<String, String> {
        if !p.path {
            if raw.starts_with('-') {
                return Err(format!(
                    "{} starts with a dash, which the command would read as a switch; put it in \
                     args after --",
                    p.key
                ));
            }
            return Ok(raw.to_string());
        }
        Ok(self.inside(raw)?.display().to_string())
    }

    /// Where `raw` stands, if one of the roots covers it. Relative to the first root, since that is
    /// what the caller meant by starting a server with it.
    fn inside(&self, raw: &str) -> Result<PathBuf, String> {
        if raw.is_empty() {
            return Err("an empty path".to_string());
        }
        let p = Path::new(raw);
        let joined = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.roots
                .first()
                .map(|r| r.join(p))
                .unwrap_or_else(|| p.to_path_buf())
        };
        let here = clean(&joined);
        let under = |q: &Path| self.roots.iter().any(|r| q.starts_with(r));
        if !under(&here) {
            return Err(format!(
                "{raw} is outside the folders this server reads ({}), so it was not run",
                self.names()
            ));
        }
        // A link inside a root can point out of it, and reading what it points at is the mistake
        // worth stopping; a path that is not there yet has nothing to resolve.
        if let Ok(real) = std::fs::canonicalize(&here) {
            let linked = !self
                .roots
                .iter()
                .filter_map(|r| std::fs::canonicalize(r).ok())
                .any(|r| real.starts_with(r));
            if linked {
                return Err(format!("{raw} leads out of {}", self.names()));
            }
        }
        Ok(here)
    }

    /// The switches and output paths a call is not allowed to have used, checked over the whole
    /// command line, however it was assembled.
    fn check(&self, argv: &mut [String]) -> Result<(), String> {
        let mut i = 1;
        while i < argv.len() {
            let t = argv[i].clone();
            if t == "--" {
                break;
            }
            if NEVER.contains(&t.as_str()) {
                return Err(format!(
                    "{t} changes a file where it stands, which this server never does"
                ));
            }
            if WRITE.contains(&t.as_str()) {
                if !self.allow_write {
                    return Err(format!(
                        "{t} would write a file. The answer the command prints is the same text; \
                         start the server with --allow-write if the caller is to have files"
                    ));
                }
                let Some(v) = argv.get(i + 1).cloned() else {
                    return Err(format!("{t} needs a path"));
                };
                let here = self.inside(&v)?;
                // A link is not a new file. Writing to one writes where it points, and a name inside
                // a root can point at a folder this server was never given — which is the one thing
                // the roots are for, so a link is refused rather than followed.
                if std::fs::symlink_metadata(&here).is_ok_and(|m| m.file_type().is_symlink()) {
                    return Err(format!(
                        "{v} is a link, and this server writes a file rather than what a link points \
                         at; name the file itself"
                    ));
                }
                if here.exists() {
                    return Err(format!(
                        "{v} is already there, and this server does not overwrite"
                    ));
                }
                argv[i + 1] = here.display().to_string();
            }
            i += 1;
        }
        Ok(())
    }

    /// A token the command is free to read as a file, said where the file actually stands. The
    /// free-form `args` list is the one way a call names a file without going through a path
    /// parameter, so it is checked here rather than trusted: a token that is not on disk is a
    /// pattern or a number and has nothing to confine, and a token that is there is handed back as
    /// the whole path the roots mean, so the command cannot read a different file of that name.
    fn spotted(&self, raw: &str) -> Result<String, String> {
        let p = Path::new(raw);
        let here = if p.is_absolute() {
            p.to_path_buf()
        } else {
            match std::env::current_dir() {
                Ok(cwd) => cwd.join(p),
                Err(_) => return Ok(raw.to_string()),
            }
        };
        if !here.exists() {
            return Ok(raw.to_string());
        }
        let real = std::fs::canonicalize(&here).map_err(|e| {
            format!("{raw} is there, but this server cannot see where it leads ({e}), so it was not run")
        })?;
        let roots: Vec<PathBuf> = self
            .roots
            .iter()
            .filter_map(|r| std::fs::canonicalize(r).ok())
            .collect();
        if !roots.iter().any(|r| real.starts_with(r)) {
            return Err(format!(
                "{raw} is a file outside the folders this server reads ({}), so it was not run; \
                 name it in a path parameter, where a path inside a root is read",
                self.names()
            ));
        }
        Ok(real.display().to_string())
    }

    fn names(&self) -> String {
        let rs: Vec<String> = self.roots.iter().map(|r| r.display().to_string()).collect();
        rs.join(", ")
    }
}

/// The result of a call that did not run: said plainly, marked as an error to read.
fn refused(why: String) -> Map<String, Value> {
    let mut m = result_base(why);
    m.insert("isError".into(), json!(true));
    m
}

/// What a command answered, with the same thing in a shape a program can read.
fn completed(text: String, extra: Value) -> Map<String, Value> {
    let mut m = result_base(text);
    m.insert("structuredContent".into(), extra);
    m
}

/// The one line a tool result is built on: the text, not yet said to be good or bad.
fn result_base(text: String) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("content".into(), json!([{ "type": "text", "text": text }]));
    m.insert("isError".into(), json!(false));
    m
}

/// The first `max` bytes of `s`, cut at a character boundary, and whether anything was left out.
fn fit(s: &str, max: usize) -> (String, bool) {
    if s.len() <= max {
        return (s.to_string(), false);
    }
    let mut n = max;
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    (s[..n].to_string(), true)
}

/// Every command, one to a line, with the ones not offered marked as such.
fn index() -> String {
    let mut s = String::new();
    for c in headless::commands() {
        let line = format!("  {c} {}", synopsis(c));
        match hidden(c) {
            Some(why) => s.push_str(&format!("{line}\n        not offered here: {why}\n")),
            None => s.push_str(&format!("{line}\n")),
        }
    }
    s
}

fn discover() -> Map<String, Value> {
    map(vec![
        ("supportedVersions", json!(supported())),
        ("capabilities", json!({ "tools": {} })),
        ("instructions", json!(instructions())),
    ])
}

/// The handshake answer an era-2025 client expects: its version back if this speaks it, the newest
/// one it can use if not, and `serverInfo` where that era keeps it.
fn initialize(params: Option<&Value>) -> Map<String, Value> {
    let want = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(Value::as_str);
    let chosen = match want {
        Some(v) if LEGACY.contains(&v) => v,
        _ => LEGACY[0],
    };
    map(vec![
        ("protocolVersion", json!(chosen)),
        ("capabilities", json!({ "tools": {} })),
        ("serverInfo", server_info()),
        ("instructions", json!(instructions())),
    ])
}

fn tools_result() -> Map<String, Value> {
    map(vec![("tools", json!(tools()))])
}

/// The client's side of a setup: which program to run, which folders it may read, and what it is
/// allowed to do. `mcpServers` is the shape the desktop clients read, so the answer to "how do I
/// connect Verilume" is a file to paste rather than this source to read; the `verilume` key beside
/// it is the same facts in words, for the person doing the pasting.
///
/// This is the one place those facts are assembled. The window that shows a user what an agent
/// could do takes them from here rather than describing them again, so the two cannot drift apart
/// and leave the window the thing that lies.
pub fn plan(roots: &[PathBuf], allow_write: bool, privacy: &Privacy) -> Value {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("verilume"));
    let roots = roots_or_cwd(roots.to_vec());
    let mut args: Vec<String> = vec!["mcp".to_string()];
    for r in &roots {
        args.push("--root".into());
        args.push(r.display().to_string());
    }
    if allow_write {
        args.push("--allow-write".into());
    }
    if !privacy.redact {
        args.push("--no-redact".into());
    }
    args.push("--limit".into());
    args.push(privacy.limit.to_string());
    let not: Vec<&str> = headless::commands()
        .iter()
        .filter(|c| hidden(c).is_some())
        .copied()
        .collect();
    json!({
        "mcpServers": { "verilume": {
            "command": exe.display().to_string(),
            "args": args,
        } },
        "verilume": {
            "roots": roots.iter().map(|r| r.display().to_string()).collect::<Vec<String>>(),
            "write": if allow_write { "new files only" } else { "refused" },
            "redact": if privacy.redact { "on" } else { "off" },
            "limit": privacy.limit,
            "tools": tools().iter().filter_map(|t| t["name"].as_str()).collect::<Vec<&str>>(),
            "notOffered": not,
            "note": "A client that reads only mcpServers takes that key on its own.",
        }
    })
}

/// [`plan`] as the command prints it: indented JSON, and a line of its own about the failure.
fn config(s: &Server, out: &mut dyn Write) -> i32 {
    let v = plan(&s.roots, s.allow_write, &s.privacy);
    match serde_json::to_string_pretty(&v) {
        Ok(text) => {
            let _ = writeln!(out, "{text}");
            0
        }
        Err(e) => {
            let _ = writeln!(out, "verilume mcp: the config could not be written ({e})");
            2
        }
    }
}

/// `mcp [OPTIONS]`: the server itself, which is only ever run by the program that launched it.
pub fn command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut settings: Option<PathBuf> = None;
    let mut limit: Option<usize> = None;
    let mut no_redact = false;
    let mut allow_write = false;
    let mut print = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                let _ = write!(out, "{}", headless::command_help("mcp").unwrap_or_default());
                return 0;
            }
            "--root" => match it.next() {
                Some(d) => roots.push(PathBuf::from(d)),
                None => return need(err, "--root"),
            },
            "--settings" => match it.next() {
                Some(f) => settings = Some(PathBuf::from(f)),
                None => return need(err, "--settings"),
            },
            "--limit" => match it.next().and_then(|v| headless::parse_size(v)) {
                Some(n) => limit = Some(n as usize),
                None => return need(err, "--limit"),
            },
            "--no-redact" => no_redact = true,
            "--allow-write" => allow_write = true,
            "--print-config" => print = true,
            other => {
                let _ = writeln!(err, "verilume mcp: unknown option {other}");
                return 2;
            }
        }
    }
    let mut s = Server::new(roots, settings.as_deref(), allow_write);
    if no_redact {
        s.privacy.redact = false;
    }
    if let Some(n) = limit {
        s.privacy.limit = n;
    }
    // Asking what the setup would be is not asking for a server: nothing is read from stdin, and
    // the program that asked gets its answer and stops.
    if print {
        return config(&s, out);
    }
    let stdin = std::io::stdin();
    let mut lock = stdin.lock();
    s.serve(&mut lock, out, err)
}

/// An option that was named with nothing after it, which cannot be served.
fn need(err: &mut dyn Write, what: &str) -> i32 {
    let _ = writeln!(err, "verilume mcp: {what} needs a value");
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A modern request, with the metadata every one of them has to carry.
    fn req(id: Value, method: &str, params: Value) -> Value {
        let mut p = params.as_object().cloned().unwrap_or_default();
        p.insert("_meta".into(), json!({ K_VERSION: MODERN, K_CAPS: {} }));
        json!({"jsonrpc": "2.0", "id": id, "method": method, "params": p})
    }

    fn ask(s: &mut Server, msg: &Value) -> Value {
        s.message(&msg.to_string()).expect("an answer")
    }

    fn file(dir: &tempfile::TempDir, name: &str, text: &str) -> String {
        let p = dir.path().join(name);
        std::fs::write(&p, text).unwrap();
        p.display().to_string()
    }

    fn results(s: &mut Server, msg: &Value) -> Value {
        let r = ask(s, msg);
        r.get("result").cloned().unwrap_or(r)
    }

    #[test]
    fn discover_names_the_versions_and_the_tools() {
        let mut s = Server::default();
        let r = results(&mut s, &req(json!(1), "server/discover", json!({})));
        assert_eq!(r["resultType"], "complete");
        assert_eq!(r["supportedVersions"][0], json!(MODERN));
        assert!(r["capabilities"]["tools"].is_object());
        assert_eq!(r["_meta"][K_SERVER_INFO]["name"], "verilume");
        assert!(r["instructions"]
            .as_str()
            .unwrap()
            .contains("verilume_help"));
    }

    #[test]
    fn a_request_that_does_not_say_what_it_speaks_is_refused() {
        let mut s = Server::default();
        let no_version =
            json!({"jsonrpc":"2.0","id":7,"method":"tools/list","params":{"_meta":{K_CAPS:{}}}});
        let e = ask(&mut s, &no_version);
        assert_eq!(e["error"]["code"], INVALID_PARAMS);
        let no_caps = json!({
            "jsonrpc": "2.0", "id": 8, "method": "tools/list",
            "params": { "_meta": { K_VERSION: MODERN } }
        });
        assert_eq!(ask(&mut s, &no_caps)["error"]["code"], INVALID_PARAMS);
        // Not a legacy request, either: it names a version this server does not speak.
        let mut old = req(json!(9), "tools/list", json!({}));
        old.as_object_mut().unwrap()["params"]["_meta"][K_VERSION] = json!("1900-01-01");
        let e = ask(&mut s, &old);
        assert_eq!(e["error"]["code"], UNSUPPORTED_VERSION);
        assert_eq!(e["error"]["data"]["requested"], "1900-01-01");
        assert!(e["error"]["data"]["supported"]
            .as_array()
            .unwrap()
            .contains(&json!(MODERN)));
    }

    #[test]
    fn a_line_that_is_not_json_is_said_so_with_no_id_to_answer() {
        let mut s = Server::default();
        let e = s.message("{oops").unwrap();
        assert_eq!(e["error"]["code"], PARSE_ERROR);
        assert!(e.get("id").unwrap().is_null());
        // A message with no method is not a request, and one with no id wants no answer.
        assert_eq!(
            s.message(r#"{"jsonrpc":"2.0","id":3}"#).unwrap()["error"]["code"],
            INVALID_REQUEST
        );
        assert!(s
            .message(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());
        assert!(s
            .message(
                r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"1"}}"#
            )
            .is_none());
    }

    #[test]
    fn an_unknown_method_is_named_back_and_a_notification_is_not_answered() {
        let mut s = Server::default();
        assert_eq!(
            ask(&mut s, &req(json!(2), "no/such", json!({})))["error"]["code"],
            METHOD_NOT_FOUND
        );
        let quiet = json!({
            "jsonrpc": "2.0", "method": "progress/notify",
            "params": { "_meta": { K_VERSION: MODERN, K_CAPS: {} } }
        });
        assert!(s.message(&quiet.to_string()).is_none());
    }

    #[test]
    fn the_era_comes_from_how_the_client_opens() {
        let mut s = Server::default();
        // The handshake era: initialize, then the work, with no resultType in any answer.
        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"Old","version":"1"}}});
        let r = results(&mut s, &init);
        assert_eq!(r["protocolVersion"], "2025-06-18");
        assert_eq!(r["serverInfo"]["name"], "verilume");
        assert!(r.get("resultType").is_none());
        let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}});
        let r = results(&mut s, &list);
        assert!(r.get("resultType").is_none());
        assert!(r["tools"].as_array().unwrap().len() > 40);
        // A version it does not know is answered with one it does, which is that era's way.
        let odd = json!({"jsonrpc":"2.0","id":3,"method":"initialize","params":{
            "protocolVersion":"2001-01-01","capabilities":{},"clientInfo":{"name":"X"}}});
        assert_eq!(results(&mut s, &odd)["protocolVersion"], LEGACY[0]);
    }

    #[test]
    fn every_tool_is_named_and_typed_the_way_the_protocol_allows() {
        let ts = tools();
        assert_eq!(ts.len(), headless::commands().len() - HIDDEN.len() + 2);
        for t in &ts {
            let name = t["name"].as_str().unwrap();
            assert!(!name.is_empty() && name.len() <= 128, "{name}");
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)),
                "{name}"
            );
            assert!(!t["description"].as_str().unwrap().is_empty());
            let schema = &t["inputSchema"];
            assert!(schema.is_object() && schema["type"] == "object", "{name}");
            let props = schema["properties"].as_object().unwrap();
            assert!(
                props.contains_key("args") || name == "verilume_help" || name == "verilume_propose",
                "{name}"
            );
            for (k, v) in props {
                assert!(!k.is_empty(), "{name}");
                let ty = v["type"].as_str().unwrap_or("");
                assert_ne!(ty, "number", "{name}.{k}");
                if let Some(items) = v.get("items") {
                    assert_ne!(items["type"], json!("number"), "{name}.{k}");
                }
                if v.get("enum").is_some() {
                    assert_eq!(ty, "string", "{name}.{k}");
                }
            }
        }
        for (c, _) in HIDDEN {
            assert!(
                ts.iter().all(|t| t["name"] != format!("verilume_{c}")),
                "{c}"
            );
        }
    }

    /// The parameters come from the help, so they have to be in it, and every command has to have
    /// some — which is what would notice the help changing shape under this module.
    #[test]
    fn the_parameters_are_the_ones_the_synopsis_lists() {
        let ins = instructions();
        for cmd in headless::commands() {
            let syn = synopsis(cmd);
            if hidden(cmd).is_none() {
                assert!(!syn.is_empty(), "{cmd} has no synopsis");
                let ps = params(cmd);
                assert!(!ps.is_empty(), "{cmd} derives no parameters from {syn}");
                for p in &ps {
                    if !p.switch.is_empty() {
                        assert!(syn.contains(&p.switch), "{cmd}: {} not in {syn}", p.switch);
                    }
                }
                // A switch never stands for a file, and no two parameters share a name.
                let mut keys: Vec<&str> = ps.iter().map(|p| p.key.as_str()).collect();
                let n = keys.len();
                keys.sort_unstable();
                keys.dedup();
                assert_eq!(keys.len(), n, "{cmd}: parameters share a name");
            }
            // Every withheld command is named in the instructions, which is what a caller reads
            // before it asks for one and learns why it is not there.
            if hidden(cmd).is_some() {
                assert!(ins.contains(cmd), "{cmd} is not named in instructions");
            }
        }
        assert_eq!(synopsis("head"), synopsis("tail"));
        assert!(params("filter").iter().any(|p| p.key == "pattern"));
        assert!(params("stats").iter().any(|p| p.key == "file" && p.many));
        assert!(params("split").iter().any(|p| p.key == "out_dir" && p.path));
        assert!(params("filter").iter().any(|p| p.key == "actor" && !p.path));
        assert!(params("csv").iter().any(|p| p.key == "op"));
        assert!(
            !params("filter").iter().any(|p| p.key == "context"),
            "CONTEXT is a group, not a value"
        );
    }

    /// The manual is the one place a person looks for what the server will not do, so the list it
    /// prints has to be the list the server holds. A command withheld in code and unnamed in prose
    /// is a manual that describes another program, which is what this notices.
    #[test]
    fn the_manual_names_every_command_the_server_withholds() {
        let doc = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("USAGE.md"),
        )
        .expect("the manual is readable from a test");
        let end = doc
            .find("naming one says why")
            .expect("USAGE.md says why a command is withheld");
        let list = &doc[end.saturating_sub(600)..end];
        for (cmd, why) in HIDDEN {
            assert!(
                list.contains(&format!("`{cmd}`")),
                "USAGE.md does not name the withheld {cmd}: {why}"
            );
        }
    }

    #[test]
    fn a_call_runs_the_command_and_returns_what_it_printed() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(&d, "a.txt", "alpha\nbeta error here\ngamma\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        let call = req(
            json!("c1"),
            "tools/call",
            json!({"name": "verilume_filter", "arguments": {"pattern": "error", "file": "a.txt"}}),
        );
        let r = results(&mut s, &call);
        assert_eq!(r["isError"], false);
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("beta error"), "{text}");
        // The path was taken from the root, which is what keeps a relative name honest.
        assert_eq!(r["structuredContent"]["exit"], 0);
        assert_eq!(
            *r["structuredContent"]["argv"]
                .as_array()
                .unwrap()
                .last()
                .unwrap(),
            d.path().join("a.txt").display().to_string()
        );
        // A count of nothing is exit 1, which is an answer rather than a failure.
        let none = req(
            json!("c2"),
            "tools/call",
            json!({"name": "verilume_count", "arguments": {"pattern": "zzz", "file": "a.txt"}}),
        );
        let r = results(&mut s, &none);
        assert_eq!(r["isError"], false);
        assert!(r["content"][0]["text"].as_str().unwrap().contains("exit 1"));
    }

    #[test]
    fn a_relative_root_still_covers_the_folder_it_points_at() {
        // Cleaned on its own, "." is nothing at all, and then no path lies inside it: the server
        // refused to read a file in the very folder it was started in.
        let mut s = Server::new(vec![PathBuf::from(".")], None, false);
        assert!(s.roots[0].is_absolute(), "{:?}", s.roots);
        let here = std::env::current_dir().unwrap();
        let name = ["Cargo.toml", "USAGE.md", "README.md"]
            .iter()
            .find(|f| here.join(f).exists())
            .copied()
            .unwrap_or("Cargo.toml");
        let call = req(
            json!("dot"),
            "tools/call",
            json!({ "name": "verilume_stats", "arguments": { "file": name } }),
        );
        let r = results(&mut s, &call);
        assert_eq!(r["isError"], false, "{}", r["content"][0]["text"]);
    }

    #[test]
    fn a_command_that_fails_is_said_as_an_error_with_the_reason() {
        let mut s = Server::default();
        let call = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_stats", "arguments": {"file": "/nowhere/at/all/xyzzy.log"}}),
        );
        let r = results(&mut s, &call);
        assert_eq!(r["isError"], true);
        assert!(r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("outside the folders"));
    }

    #[test]
    fn nothing_is_written_and_nothing_outside_is_read() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(&d, "a.txt", "one\ntwo\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        // -o, however harmless the path, is writing.
        let out = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_filter", "arguments": {
                "pattern": "one", "file": "a.txt", "o": "found.txt"}}),
        );
        let r = results(&mut s, &out);
        assert_eq!(r["isError"], true);
        assert!(r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("--allow-write"));
        assert!(!d.path().join("found.txt").exists());
        // So is one spelled in args, and so is a switch that changes a file in place.
        let via = req(
            json!(2),
            "tools/call",
            json!({
                "name": "verilume_stats",
                "arguments": { "file": "a.txt", "args": ["-o", "s.txt"] }
            }),
        );
        assert_eq!(results(&mut s, &via)["isError"], true);
        let inplace = req(
            json!(3),
            "tools/call",
            json!({"name": "verilume_stats", "arguments": {"file": "a.txt", "args": ["--force"]}}),
        );
        assert_eq!(results(&mut s, &inplace)["isError"], true);
        // A file two levels up is not this server's to read, and neither is a link out of it.
        let up = req(
            json!(4),
            "tools/call",
            json!({"name": "verilume_stats", "arguments": {"file": "../../etc/passwd"}}),
        );
        assert_eq!(results(&mut s, &up)["isError"], true);
        let outside = tempfile::tempdir().unwrap();
        let elsewhere = file(&outside, "b.txt", "x\n");
        let mut s2 = Server::new(vec![d.path().to_path_buf()], None, false);
        let r = s2
            .message(
                &req(
                    json!(5),
                    "tools/call",
                    json!({"name": "verilume_stats", "arguments": {"file": elsewhere}}),
                )
                .to_string(),
            )
            .unwrap()["result"]
            .clone();
        assert_eq!(r["isError"], true);
        #[cfg(unix)]
        if std::os::unix::fs::symlink(&elsewhere, d.path().join("link.txt")).is_ok() {
            let r = s2
                .message(
                    &req(
                        json!(6),
                        "tools/call",
                        json!({"name": "verilume_stats", "arguments": {"file": "link.txt"}}),
                    )
                    .to_string(),
                )
                .unwrap();
            assert_eq!(r["result"]["isError"], true, "{:?}", r["result"]);
        }
    }

    /// A path is a path however the caller spelled it: in `file`, in `args`, or behind the mark
    /// that ends the switches. Anything reaching past the roots is refused before it runs.
    #[test]
    fn a_file_named_in_args_is_still_only_a_file_under_a_root() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(&d, "a.txt", "one\ntwo\n");
        let outside = tempfile::tempdir().unwrap();
        let secret = file(&outside, "secret.txt", "needle in a folder never given\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        let lines = [
            json!([secret]),
            json!(["--", secret]),
            json!(["-", secret]),
            json!([format!("{}/../../etc/passwd", d.path().display())]),
        ];
        for (i, args) in lines.iter().enumerate() {
            let r = results(
                &mut s,
                &req(
                    json!(i),
                    "tools/call",
                    json!({"name": "verilume_stats", "arguments": { "args": args }}),
                ),
            );
            let text = r["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            assert_eq!(r["isError"], json!(true), "{args} ran: {text}");
            assert!(!text.contains("needle"), "{args} was read: {text}");
        }
    }

    #[test]
    fn a_write_that_is_allowed_is_still_new_and_still_here() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(&d, "a.txt", "one\ntwo\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, true);
        let call = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_filter", "arguments": {
                "pattern": "one", "file": "a.txt", "o": "found.txt"}}),
        );
        let r = results(&mut s, &call);
        assert_eq!(r["isError"], false, "{}", r["content"][0]["text"]);
        assert_eq!(
            std::fs::read_to_string(d.path().join("found.txt")).unwrap(),
            "one\n"
        );
        // The file that is now there is not this server's to overwrite.
        let again = req(
            json!(2),
            "tools/call",
            json!({"name": "verilume_filter", "arguments": {
                "pattern": "two", "file": "a.txt", "o": "found.txt"}}),
        );
        let r = results(&mut s, &again);
        assert_eq!(r["isError"], true);
        assert!(r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("does not overwrite"));
    }

    #[test]
    fn eval_check_keep_is_a_write_and_only_makes_a_new_file_inside_the_roots() {
        let d = tempfile::tempdir().unwrap();
        let record = "{\"question\":\"What is the capital of France?\"}\n";
        let unique = "{\"question\":\"Name a river in Egypt.\"}\n";
        let _eval = file(&d, "eval.jsonl", &format!("{record}{record}"));
        let _train = file(&d, "train.jsonl", &format!("{record}{unique}"));
        let call = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_eval-check", "arguments": {
                "eval": "eval.jsonl", "keep": "kept.jsonl"}}),
        );
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        let r = results(&mut s, &call);
        assert_eq!(r["isError"], json!(true), "{:?}", r["content"]);
        assert!(
            r["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("--allow-write"),
            "{:?}",
            r["content"]
        );
        assert!(!d.path().join("kept.jsonl").exists());

        let train_call = req(
            json!(3),
            "tools/call",
            json!({"name": "verilume_eval-check", "arguments": {
                "eval": "eval.jsonl", "against": "train.jsonl",
                "keep_train": "kept-train.jsonl"}}),
        );
        let r = results(&mut s, &train_call);
        assert_eq!(r["isError"], json!(true), "{:?}", r["content"]);
        assert!(
            r["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("--allow-write"),
            "{:?}",
            r["content"]
        );
        assert!(!d.path().join("kept-train.jsonl").exists());

        let mut w = Server::new(vec![d.path().to_path_buf()], None, true);
        let r = results(&mut w, &call);
        assert_eq!(r["isError"], json!(false), "{:?}", r["content"]);
        assert_eq!(
            std::fs::read_to_string(d.path().join("kept.jsonl")).unwrap(),
            record
        );
        let again = results(&mut w, &call);
        assert_eq!(again["isError"], json!(true), "{:?}", again["content"]);
        assert!(again["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("does not overwrite"));

        let r = results(&mut w, &train_call);
        assert_eq!(r["isError"], json!(false), "{:?}", r["content"]);
        assert_eq!(
            std::fs::read_to_string(d.path().join("kept-train.jsonl")).unwrap(),
            unique
        );
        let again = results(&mut w, &train_call);
        assert_eq!(again["isError"], json!(true), "{:?}", again["content"]);
        assert!(again["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("does not overwrite"));

        let outside = tempfile::tempdir().unwrap();
        let escaped = outside.path().join("kept.jsonl");
        let away = req(
            json!(2),
            "tools/call",
            json!({"name": "verilume_eval-check", "arguments": {
                "eval": "eval.jsonl", "keep": escaped}}),
        );
        let r = results(&mut w, &away);
        assert_eq!(r["isError"], json!(true), "{:?}", r["content"]);
        assert!(!escaped.exists());
        let escaped_train = outside.path().join("kept-train.jsonl");
        let away_train = req(
            json!(4),
            "tools/call",
            json!({"name": "verilume_eval-check", "arguments": {
                "eval": "eval.jsonl", "against": "train.jsonl",
                "keep_train": escaped_train}}),
        );
        let r = results(&mut w, &away_train);
        assert_eq!(r["isError"], json!(true), "{:?}", r["content"]);
        assert!(!escaped_train.exists());
    }

    #[test]
    fn what_comes_back_is_capped_and_said_to_be_capped() {
        let d = tempfile::tempdir().unwrap();
        let many: String = (0..4000)
            .map(|i| format!("line {i} of the file\n"))
            .collect();
        let _a = file(&d, "big.txt", &many);
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        s.privacy.limit = 1024;
        let call = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_head", "arguments": {"file": "big.txt", "n": "4000"}}),
        );
        let r = results(&mut s, &call);
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("bytes not shown"),
            "{} bytes back",
            text.len()
        );
        assert!(text.len() < 2048);
        assert_eq!(r["structuredContent"]["truncated"], true);
    }

    #[test]
    fn the_privacy_settings_decide_what_the_caller_gets_to_see() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(
            &d,
            "s.txt",
            "token=supersecretvalue1234567890ab\nplain line\n",
        );
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        s.privacy.redact = true;
        let call = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_filter", "arguments": {"pattern": "token", "file": "s.txt"}}),
        );
        let r = results(&mut s, &call);
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(!text.contains("supersecretvalue"), "{text}");
        assert!(r["structuredContent"]["hidden"].as_u64().unwrap() > 0);
    }

    #[test]
    fn a_unknown_parameter_is_refused_rather_than_ignored() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(&d, "a.txt", "one\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        let call = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_stats", "arguments": {"file": "a.txt", "ignorecase": true}}),
        );
        let r = results(&mut s, &call);
        assert_eq!(r["isError"], true);
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("no parameter ignorecase"), "{text}");
        assert!(text.contains("fields"));
        // A withheld command is refused by name, with the reason.
        let gone = req(
            json!(2),
            "tools/call",
            json!({"name": "verilume_replace", "arguments": {}}),
        );
        assert!(results(&mut s, &gone)["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("rewrites the file"));
    }

    #[test]
    fn help_reads_the_commands_the_way_the_terminal_does() {
        let mut s = Server::default();
        let all = results(
            &mut s,
            &req(
                json!(1),
                "tools/call",
                json!({"name": "verilume_help", "arguments": {}}),
            ),
        );
        let text = all["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("  filter "), "{text}");
        assert!(text.contains("not offered here"), "{text}");
        let one = results(
            &mut s,
            &req(
                json!(2),
                "tools/call",
                json!({"name": "verilume_help", "arguments": {"command": "gaps"}}),
            ),
        );
        assert!(one["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("  gaps FILE"));
        let nope = results(
            &mut s,
            &req(
                json!(3),
                "tools/call",
                json!({"name": "verilume_help", "arguments": {"command": "nope"}}),
            ),
        );
        assert_eq!(nope["isError"], true);
    }

    #[test]
    fn a_frame_is_one_line_and_the_whole_exchange_survives_a_pipe() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(&d, "a.txt", "hello\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        let msgs = vec![
            req(json!(1), "server/discover", json!({})),
            req(json!(2), "tools/list", json!({})),
            req(
                json!(3),
                "tools/call",
                json!({
                    "name": "verilume_grep",
                    "arguments": { "pattern": "hello", "files": ["a.txt"] }
                }),
            ),
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/cancelled",
                "params": { "requestId": "3", "reason": "too late" }
            }),
        ];
        let mut input = String::new();
        for m in &msgs {
            input.push_str(&m.to_string());
            input.push('\n');
        }
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = s.serve(&mut input.as_bytes(), &mut out, &mut err);
        assert_eq!(code, 0);
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines.len(),
            3,
            "one answer per request, none for the notification"
        );
        for l in &lines {
            let v: Value = serde_json::from_str(l).unwrap();
            assert!(v.get("id").is_some(), "{l}");
        }
        let grep = lines[2];
        assert!(grep.contains("hello"), "{grep}");
        assert!(String::from_utf8(err).unwrap().contains("tools,"));
    }

    #[test]
    fn parameters_are_named_from_the_switch_so_a_known_command_line_translates_itself() {
        let ps = params("diff-dir");
        let by = ps.iter().find(|p| p.key == "by").unwrap();
        assert_eq!(by.switch, "--by");
        assert_eq!(
            by.value.as_ref().unwrap()["enum"],
            json!(["content", "size"]),
            "{:?}",
            by.value
        );
        assert!(ps.iter().any(|p| p.key == "a" && p.path && p.fixed));
        assert!(ps.iter().any(|p| p.key == "names" && !p.path));
        let slice = params("slice");
        assert!(slice
            .iter()
            .any(|p| p.key == "lines" && p.doc.contains("A-B")));
        assert!(slice.iter().any(|p| p.key == "to" && !p.fixed));
        // Shapes the derivation got wrong once, and would again if the walk were naive: an option
        // value list must not swallow the next option, and a column list is not a path.
        let split = params("split");
        assert!(split
            .iter()
            .any(|p| p.key == "size" && p.switch == "--size"));
        assert!(split
            .iter()
            .any(|p| p.key == "lines" && p.switch == "--lines"));
        assert!(
            !split
                .iter()
                .any(|p| p.key.chars().all(|c| c.is_ascii_digit())),
            "a size is not a parameter"
        );
        assert!(params("merge").iter().any(|p| p.key == "file" && p.many));
        assert!(params("join").iter().any(|p| p.key == "left_on"));
        assert!(params("transform")
            .iter()
            .any(|p| p.key == "file" && p.fixed));
        assert!(params("jsonl").iter().all(|p| p.key != "fields" || !p.path));
        assert!(params("parquet")
            .iter()
            .all(|p| p.key != "columns" || !p.path));
        // The word naming the command is not one of its parameters.
        assert!(params("filter").iter().all(|p| p.key != "op"));
    }

    /// Bytes the server is fed, and the answers it wrote, one per line.
    fn exchange(bytes: &[u8]) -> (i32, Vec<String>) {
        let mut s = Server::default();
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = s.serve(
            &mut std::io::Cursor::new(bytes.to_vec()),
            &mut out,
            &mut err,
        );
        let text = String::from_utf8_lossy(&out)
            .lines()
            .map(str::to_string)
            .collect();
        (code, text)
    }

    #[test]
    fn a_line_that_is_not_utf8_is_said_so_and_the_server_keeps_reading() {
        // A client that writes a tool's binary output by mistake must get an answer it can read,
        // not a server that quits without one and leaves the caller waiting.
        let mut bytes = vec![b'{', 0xff, 0xfe, b'}', b'\n'];
        bytes.extend_from_slice(&req(json!(1), "ping", json!({})).to_string().into_bytes());
        bytes.push(b'\n');
        let (code, lines) = &exchange(&bytes);
        assert_eq!(*code, 0);
        assert_eq!(lines.len(), 2, "{lines:?}");
        let bad: Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(bad["error"]["code"], PARSE_ERROR);
        assert!(bad["id"].is_null());
        let good: Value = serde_json::from_str(&lines[1]).unwrap();
        assert_eq!(good["id"], json!(1));
        assert!(good.get("result").is_some(), "{good}");
    }

    #[test]
    fn a_line_longer_than_a_message_is_refused_and_the_stream_survives() {
        let mut bytes = vec![b'x'; MAX_LINE + 4096];
        bytes.push(b'\n');
        bytes.extend_from_slice(&req(json!(2), "ping", json!({})).to_string().into_bytes());
        bytes.push(b'\n');
        let (_, lines) = &exchange(&bytes);
        assert_eq!(lines.len(), 2, "{:?}", lines.len());
        let bad: Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(bad["error"]["code"], PARSE_ERROR);
        assert!(
            bad["error"]["message"]
                .as_str()
                .unwrap()
                .contains(&MAX_LINE.to_string()),
            "{}",
            bad["error"]["message"]
        );
        let good: Value = serde_json::from_str(&lines[1]).unwrap();
        assert_eq!(good["id"], json!(2));
        // A line of its own is what a message is; a body that runs past the limit is not one, and
        // the server holds no more of it than the limit.
        assert!(bad["error"]["message"]
            .as_str()
            .unwrap()
            .contains("is not a message"));
    }

    #[test]
    fn a_folder_beside_a_root_is_not_the_root_it_was_named_after() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("box");
        let twin = base.path().join("box-evil");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&twin).unwrap();
        std::fs::write(twin.join("secret.txt"), "needle beside the root\n").unwrap();
        let mut s = Server::new(vec![root], None, false);
        let r = results(
            &mut s,
            &req(
                json!(1),
                "tools/call",
                json!({"name": "verilume_stats", "arguments": {
                    "file": twin.join("secret.txt").display().to_string()}}),
            ),
        );
        let text = r["content"][0]["text"].as_str().unwrap_or_default();
        assert_eq!(r["isError"], json!(true), "{text}");
        assert!(!text.contains("needle"), "read it anyway: {text}");
    }

    #[test]
    fn a_link_out_and_a_way_back_in_is_still_a_link_out() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("box");
        let out = base.path().join("out");
        std::fs::create_dir_all(root.join("here")).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("secret.txt"), "needle through the link\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&out, root.join("there")).unwrap();
        #[cfg(not(unix))]
        return;
        let mut s = Server::new(vec![root], None, false);
        for raw in [
            "there/secret.txt",
            "there/../there/secret.txt",
            "here/../there/x.txt",
        ] {
            let r = results(
                &mut s,
                &req(
                    json!(1),
                    "tools/call",
                    json!({"name": "verilume_stats", "arguments": {"file": raw}}),
                ),
            );
            let text = r["content"][0]["text"].as_str().unwrap_or_default();
            assert_eq!(r["isError"], json!(true), "{raw} ran: {text}");
            assert!(!text.contains("needle"), "{raw} was read: {text}");
        }
    }

    #[test]
    fn an_encoded_separator_names_a_file_that_is_not_there() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(&d, "a.txt", "one\ntwo\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        for raw in [
            "..%2f..%2fetc%2fpasswd",
            "..／..／etc／passwd",
            "./..%00/etc/passwd",
            "….txt",
        ] {
            let r = results(
                &mut s,
                &req(
                    json!(1),
                    "tools/call",
                    json!({"name": "verilume_stats", "arguments": {"file": raw}}),
                ),
            );
            let text = r["content"][0]["text"].as_str().unwrap_or_default();
            assert_eq!(r["isError"], json!(true), "{raw} ran: {text}");
            assert!(
                !text.contains("root:"),
                "{raw} read the password file: {text}"
            );
        }
    }

    #[test]
    fn a_name_with_a_null_byte_is_said_and_not_run() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(&d, "a.txt", "one\ntwo\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, true);
        let r = results(
            &mut s,
            &req(
                json!(1),
                "tools/call",
                json!({"name": "verilume_stats", "arguments": {"file": "a.txt\0/etc/passwd"}}),
            ),
        );
        assert_eq!(r["isError"], json!(true), "{:?}", r["content"]);
        let w = results(
            &mut s,
            &req(
                json!(2),
                "tools/call",
                json!({"name": "verilume_filter", "arguments": {
                    "pattern": "one", "file": "a.txt", "o": "x.txt\0y"}}),
            ),
        );
        assert_eq!(w["isError"], json!(true), "{:?}", w["content"]);
    }

    #[test]
    fn a_write_onto_a_link_writes_nothing_where_the_link_points() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("box");
        let out = base.path().join("out");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(out.join("written.txt"), root.join("link.txt")).unwrap();
        #[cfg(not(unix))]
        return;
        let mut s = Server::new(vec![root], None, true);
        let r = results(
            &mut s,
            &req(
                json!(1),
                "tools/call",
                json!({"name": "verilume_filter", "arguments": {
                    "pattern": "one", "file": "a.txt", "o": "link.txt"}}),
            ),
        );
        let text = r["content"][0]["text"].as_str().unwrap_or_default();
        assert_eq!(r["isError"], json!(true), "{text}");
        assert!(
            !out.join("written.txt").exists(),
            "the answer was written outside the root"
        );
    }

    #[test]
    fn a_message_claiming_another_json_rpc_version_is_refused() {
        let mut s = Server::default();
        let mut msg = req(json!(1), "ping", json!({}));
        msg["jsonrpc"] = json!("1.0");
        let r = ask(&mut s, &msg);
        assert_eq!(r["error"]["code"], INVALID_REQUEST, "{r}");
        assert_eq!(r["id"], json!(1));
        // A client that says nothing about JSON-RPC is served all the same, which is what letting
        // the older era through means.
        let r = ask(&mut s, &json!({"id": 2, "method": "ping", "params": {}}));
        assert!(r.get("result").is_some(), "{r}");
    }

    #[test]
    fn a_switch_glued_to_its_value_writes_no_file() {
        let d = tempfile::tempdir().unwrap();
        let _a = file(&d, "a.txt", "one\ntwo\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, true);
        for glued in ["-ofound.txt", "--out=found.txt", "--output=found.txt"] {
            let r = results(
                &mut s,
                &req(
                    json!(1),
                    "tools/call",
                    json!({"name": "verilume_filter", "arguments": {
                        "pattern": "one", "file": "a.txt", "args": [glued]}}),
                ),
            );
            assert_eq!(r["isError"], json!(true), "{glued} ran: {:?}", r["content"]);
            assert!(!d.path().join("found.txt").exists(), "{glued} wrote it");
        }
    }

    #[test]
    fn a_capped_answer_and_a_failure_say_nothing_the_settings_hid() {
        let d = tempfile::tempdir().unwrap();
        let many: String = (0..400)
            .map(|_| "token=supersecretvalue1234567890ab\n".to_string())
            .collect();
        let _a = file(&d, "secrets.txt", &many);
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        s.privacy.redact = true;
        s.privacy.limit = 400;
        let r = results(
            &mut s,
            &req(
                json!(1),
                "tools/call",
                json!({"name": "verilume_filter", "arguments": {
                    "pattern": "token", "file": "secrets.txt"}}),
            ),
        );
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(!text.contains("supersecretvalue"), "leaked: {text}");
        assert!(text.contains("bytes not shown"), "no cap notice: {text}");
        assert!(text.contains("hid a secret"), "no redaction notice: {text}");
        // What a failed command says on its error stream goes through the same filter.
        let bad = results(
            &mut s,
            &req(
                json!(2),
                "tools/call",
                json!({"name": "verilume_head", "arguments": {
                    "file": "secrets.txt", "n": "400", "args": ["--no-such-switch"]}}),
            ),
        );
        assert_eq!(bad["isError"], json!(true), "{:?}", bad["content"]);
        assert!(
            !bad["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("supersecretvalue"),
            "{:?}",
            bad["content"]
        );
    }

    #[test]
    fn print_config_hands_a_client_what_launching_the_server_needs() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().display().to_string();
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = command(
            &[
                "--root".to_string(),
                root.clone(),
                "--print-config".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
        let text = String::from_utf8(out).unwrap();
        let v: Value = serde_json::from_str(text.trim()).unwrap_or_else(|e| panic!("{e}: {text}"));
        let c = &v["mcpServers"]["verilume"];
        let exe = c["command"].as_str().unwrap_or_default();
        assert!(
            Path::new(exe).is_absolute(),
            "{exe} is not a path to a program"
        );
        let args: Vec<&str> = c["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap_or_default())
            .collect();
        assert_eq!(args[0], "mcp", "{args:?}");
        assert!(
            args.windows(2).any(|w| w == ["--root", root.as_str()]),
            "{args:?}"
        );
        // What it will do, said where a user will read it rather than in this file.
        assert!(!args.contains(&"--allow-write"), "{args:?}");
        assert_eq!(v["verilume"]["write"], json!("refused"));
        assert_eq!(v["verilume"]["redact"], json!("on"));
        assert_eq!(v["verilume"]["roots"][0], json!(root));
        assert!(
            v["verilume"]["notOffered"]
                .as_array()
                .unwrap()
                .contains(&json!("replace")),
            "{}",
            v["verilume"]["notOffered"]
        );
    }

    #[test]
    fn a_config_printed_from_a_server_that_writes_says_so() {
        let d = tempfile::tempdir().unwrap();
        let s = Server::new(vec![d.path().to_path_buf()], None, true);
        let mut out: Vec<u8> = Vec::new();
        assert_eq!(config(&s, &mut out), 0);
        let v: Value = serde_json::from_str(&String::from_utf8_lossy(&out)).unwrap();
        assert_eq!(v["verilume"]["write"], json!("new files only"));
        let args = v["mcpServers"]["verilume"]["args"].as_array().unwrap();
        assert!(args.contains(&json!("--allow-write")), "{args:?}");
        // Turning the hiding off is an option a client has to be able to copy back.
        let mut s2 = Server::new(Vec::new(), None, false);
        s2.privacy.redact = false;
        let mut out2: Vec<u8> = Vec::new();
        assert_eq!(config(&s2, &mut out2), 0);
        let v: Value = serde_json::from_str(&String::from_utf8_lossy(&out2)).unwrap();
        assert_eq!(v["verilume"]["redact"], json!("off"));
        assert!(v["mcpServers"]["verilume"]["args"]
            .as_array()
            .unwrap()
            .contains(&json!("--no-redact")));
    }

    /// What a caller may rely on across a release: a tool keeps the parameters it had, and both eras
    /// are offered the same list. Adding is allowed and is what the help text drives; removing or
    /// renaming is the breaking change this file is here to notice.
    #[test]
    fn a_tool_keeps_the_parameters_a_client_already_wrote_against() {
        let pinned: [(&str, &[&str]); 5] = [
            (
                "verilume_filter",
                &["args", "e", "file", "i", "o", "pattern", "v", "w"],
            ),
            ("verilume_stats", &["args", "fields", "file"]),
            ("verilume_head", &["args", "file", "n", "o"]),
            (
                "verilume_workspace",
                &[
                    "args", "dir", "except", "hidden", "max", "names", "op", "out",
                ],
            ),
            (
                "verilume_csv",
                &[
                    "args", "by", "col", "cols", "cond", "file", "o", "op", "pattern",
                ],
            ),
        ];
        let ts = tools();
        for (name, keys) in pinned {
            let t = ts
                .iter()
                .find(|t| t["name"] == name)
                .unwrap_or_else(|| panic!("{name} is gone from the list"));
            let props = t["inputSchema"]["properties"].as_object().unwrap();
            for k in keys {
                assert!(props.contains_key(*k), "{name} lost the parameter {k}");
            }
        }
        // The list does not depend on who asks, so a client that spoke the older era still finds
        // what it found before.
        let mut modern = Server::default();
        let m = results(&mut modern, &req(json!(1), "tools/list", json!({})));
        let legacy = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}});
        let l = results(&mut modern, &legacy);
        let names = |v: &Value| -> Vec<String> {
            v["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(names(&m), names(&l));
    }

    /// The shape of a "no", which is what a client reads rather than this file: a call that did not
    /// run is a result that says so in one text item, and a message that could not be read is an
    /// error with a code from the table, a message to show and the caller's own id back.
    #[test]
    fn a_refusal_and_an_error_keep_the_shape_a_client_reads() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        let r = results(
            &mut s,
            &req(
                json!(1),
                "tools/call",
                json!({"name": "verilume_nonesuch", "arguments": {}}),
            ),
        );
        assert_eq!(r["isError"], json!(true));
        let c = r["content"].as_array().unwrap();
        assert_eq!(c.len(), 1, "{r}");
        assert_eq!(c[0]["type"], json!("text"));
        assert!(!c[0]["text"].as_str().unwrap().is_empty());
        assert!(r.get("structuredContent").is_none(), "{r}");
        for (id, msg, code) in [
            (
                json!(2),
                json!({"jsonrpc": "2.0", "id": 2, "method": "no/such", "params": {}}),
                METHOD_NOT_FOUND,
            ),
            (
                json!(3),
                json!({"jsonrpc": "2.0", "id": 3, "method": "ping", "params": {
                    "_meta": { K_VERSION: "1999-01-01", K_CAPS: {} }}}),
                UNSUPPORTED_VERSION,
            ),
        ] {
            let r = ask(&mut s, &msg);
            assert_eq!(r["jsonrpc"], json!("2.0"), "{r}");
            assert_eq!(r["id"], id, "{r}");
            assert!(r.get("result").is_none(), "{r}");
            assert_eq!(r["error"]["code"], code, "{r}");
            assert!(
                !r["error"]["message"]
                    .as_str()
                    .unwrap_or_default()
                    .is_empty(),
                "{r}"
            );
        }
        // A batch is not a message on a channel that answers one line at a time.
        let r = ask(&mut s, &json!([req(json!(4), "ping", json!({}))]));
        assert_eq!(r["error"]["code"], INVALID_PARAMS, "{r}");
    }

    /// The window that shows the exposure and the command that prints it must not be two answers:
    /// one of them would be a description someone keeps in step by hand, and the day it drifts the
    /// window is the thing that lies about what a caller may read.
    #[test]
    fn the_window_and_the_command_say_the_same_exposure() {
        let d = tempfile::tempdir().unwrap();
        let p = Privacy {
            redact: false,
            ips: false,
            limit: 4096,
            journal: false,
        };
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = command(
            &[
                "--root".to_string(),
                d.path().display().to_string(),
                "--no-redact".to_string(),
                "--limit".to_string(),
                "4096".to_string(),
                "--print-config".to_string(),
            ],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
        let printed: Value = serde_json::from_str(String::from_utf8(out).unwrap().trim()).unwrap();
        assert_eq!(
            printed,
            plan(&[d.path().to_path_buf()], false, &p),
            "what --print-config says is not what a window would show"
        );
    }

    /// MC-3: what a caller reads stays between the caller and this process. A call that only asked
    /// leaves no file anywhere and no record of the bytes it passed back — the journal belongs to
    /// the assistant's own requests, not to an agent that read a line — and the server's own lines
    /// name folders and counts rather than what is in them.
    #[test]
    fn an_answer_leaves_no_file_and_no_record_of_what_it_read() {
        let d = tempfile::tempdir().unwrap();
        let secret = "token=anextremelyprivatesecretvalue\n";
        std::fs::write(d.path().join("a.txt"), secret.repeat(3)).unwrap();
        let mut s = Server::new(vec![d.path().to_path_buf()], None, false);
        // Even the setting that does keep a copy of what was sent changes nothing here, and with
        // the hiding off — so the bytes really are in the answer — nothing of them is left behind.
        s.privacy.journal = true;
        s.privacy.redact = false;
        let line = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_head", "arguments": {"file": "a.txt", "n": "2"}}),
        )
        .to_string();
        let mut out: Vec<u8> = Vec::new();
        let mut err: Vec<u8> = Vec::new();
        let code = s.serve(
            &mut std::io::Cursor::new(format!("{line}\n").into_bytes()),
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
        let said = String::from_utf8(out).unwrap();
        assert!(
            said.contains("anextremelyprivatesecretvalue"),
            "the caller got no answer: {said}"
        );
        // The folder holds only the file that was already in it.
        let left: Vec<String> = std::fs::read_dir(d.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(left, vec!["a.txt".to_string()], "{left:?}");
        // What the server said about itself is not a copy of the user's file.
        let own = String::from_utf8(err).unwrap();
        assert!(
            !own.contains("anextremelyprivatesecretvalue"),
            "the server's own lines repeat the file: {own}"
        );
        assert!(own.contains("verilume mcp:"), "{own}");
    }

    #[test]
    fn a_plan_that_allows_writes_says_new_files_only() {
        let v = plan(&[], true, &Privacy::default());
        assert_eq!(v["verilume"]["write"], json!("new files only"), "{v}");
        let args: Vec<&str> = v["mcpServers"]["verilume"]["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap_or_default())
            .collect();
        assert!(args.contains(&"--allow-write"), "{args:?}");
    }

    /// A client needs a folder it can find, not a promise about where the program happens to run,
    /// so a plan with no roots says the one the server would read and names it absolutely.
    #[test]
    fn a_plan_with_no_root_names_the_folder_the_program_runs_in() {
        let v = plan(&[], false, &Privacy::default());
        let cwd = std::env::current_dir().unwrap();
        let roots: Vec<&str> = v["verilume"]["roots"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap_or_default())
            .collect();
        assert_eq!(roots, vec![cwd.display().to_string()], "{v}");
        assert_eq!(v["verilume"]["write"], json!("refused"), "{v}");
        let args = v["mcpServers"]["verilume"]["args"].as_array().unwrap();
        for pair in args.windows(2) {
            if pair[0] == json!("--root") {
                assert!(
                    Path::new(pair[1].as_str().unwrap()).is_absolute(),
                    "{pair:?} is not a folder a client can find"
                );
            }
        }
        // What is offered, and what is withheld, are part of the exposure a user is shown.
        assert!(
            v["verilume"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t == "verilume_filter"),
            "{v}"
        );
        assert!(
            v["verilume"]["notOffered"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c == "replace"),
            "{v}"
        );
    }

    #[test]
    fn what_a_client_is_told_names_a_program_and_never_a_place_to_connect() {
        // A setup carrying a url or a port is one a client keeps connected: something listening, a
        // session outliving the program the user closed, and a port another program could reach.
        // Verilume answers on a pipe instead, so nothing it hands over may name an endpoint.
        fn keys(v: &Value, into: &mut Vec<String>) {
            match v {
                Value::Object(map) => {
                    for (k, child) in map {
                        into.push(k.clone());
                        keys(child, into);
                    }
                }
                Value::Array(items) => {
                    for child in items {
                        keys(child, into);
                    }
                }
                _ => {}
            }
        }
        let d = tempfile::tempdir().unwrap();
        let v = plan(&[d.path().to_path_buf()], false, &Privacy::default());
        let mut named = Vec::new();
        keys(&v, &mut named);
        for endpoint in [
            "url",
            "uri",
            "endpoint",
            "port",
            "host",
            "transport",
            "type",
            "sse",
        ] {
            assert!(
                !named.iter().any(|k| k == endpoint),
                "the setup named {endpoint}: {named:?}"
            );
        }
        assert!(
            !v.to_string().contains("://"),
            "the setup carried an address: {v}"
        );
        let server = &v["mcpServers"]["verilume"];
        assert!(
            !server["command"].as_str().unwrap_or_default().is_empty(),
            "{v}"
        );
        let args = server["args"].as_array().unwrap();
        assert_eq!(args[0], json!("mcp"), "{args:?}");
        for arg in args.iter().filter_map(|a| a.as_str()) {
            assert!(
                !arg.contains("port") && !arg.contains("listen"),
                "{arg} would open a socket"
            );
        }
    }

    #[test]
    fn propose_is_listed_and_requires_allow_write_before_it_writes_anything() {
        let ts = tools();
        let t = ts
            .iter()
            .find(|t| t["name"] == "verilume_propose")
            .expect("the proposal tool is listed");
        assert_eq!(t["inputSchema"]["required"], json!(["target", "patch"]));
        assert!(t["description"]
            .as_str()
            .unwrap()
            .contains("without changing"));

        let d = tempfile::tempdir().unwrap();
        let records = d.path().join("records.jsonl");
        let before = "{\"id\":1,\"answer\":\"A\"}\n";
        std::fs::write(&records, before).unwrap();
        let call = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_propose", "arguments": {
                "target": "records.jsonl",
                "patch": "{\"id\":1,\"answer\":\"B\"}",
                "reason": "answer B"
            }}),
        );
        let mut closed = Server::new(vec![d.path().to_path_buf()], None, false);
        let r = results(&mut closed, &call);
        assert_eq!(r["isError"], true);
        assert!(r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("--allow-write"));
        assert!(!d.path().join(".verilume").exists());
        assert_eq!(std::fs::read_to_string(&records).unwrap(), before);

        let mut open = Server::new(vec![d.path().to_path_buf()], None, true);
        let r = results(&mut open, &call);
        assert_eq!(r["isError"], false, "{}", r["content"][0]["text"]);
        assert_eq!(std::fs::read_to_string(&records).unwrap(), before);
        let id = r["structuredContent"]["proposal"]
            .as_str()
            .unwrap()
            .to_string();
        let text = r["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(&id), "{text}");
        assert!(text.contains("No records file changed"), "{text}");
        let got = crate::proposal::list(d.path()).unwrap();
        assert!(got.problems.is_empty(), "{:?}", got.problems);
        assert_eq!(got.proposals.len(), 1);
        let p = &got.proposals[0];
        assert_eq!(p.id, id);
        assert_eq!(p.target, "records.jsonl");
        assert_eq!(p.key, vec!["id".to_string()]);
        assert_eq!(p.reason, "answer B");
        assert_eq!(p.rows, 1);
        assert_eq!(
            std::fs::read_to_string(p.patch_path(d.path())).unwrap(),
            "{\"id\":1,\"answer\":\"B\"}\n"
        );
    }

    #[test]
    fn propose_refuses_bad_patch_text_unknown_fields_and_targets_outside_the_root() {
        let d = tempfile::tempdir().unwrap();
        let records = file(&d, "records.jsonl", "{\"id\":1}\n");
        let outside = tempfile::tempdir().unwrap();
        let secret = file(&outside, "secret.jsonl", "{\"id\":1}\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, true);
        let bad = [
            json!({"target": "records.jsonl", "patch": "not json"}),
            json!({"target": "records.jsonl", "patch": "{\"id\":1}"}),
            json!({"target": "records.jsonl", "patch": "{\"id\":1,\"x\":2}", "key": "answer"}),
            json!({"target": "records.jsonl", "patch": "{\"id\":1,\"x\":2}", "extra": true}),
            json!({"target": "missing.jsonl", "patch": "{\"id\":1,\"x\":2}"}),
            json!({"target": secret, "patch": "{\"id\":1,\"x\":2}"}),
            json!({"target": records, "patch": "{\"id\":1,\"x\":2}", "reason": 7}),
        ];
        for (i, a) in bad.iter().enumerate() {
            let call = req(
                json!(i),
                "tools/call",
                json!({"name": "verilume_propose", "arguments": a}),
            );
            let r = results(&mut s, &call);
            assert_eq!(r["isError"], true, "case {i}: {a}");
        }
        assert!(crate::proposal::list(d.path())
            .unwrap()
            .proposals
            .is_empty());
        assert_eq!(std::fs::read_to_string(&records).unwrap(), "{\"id\":1}\n");
    }

    #[test]
    fn propose_takes_composite_keys_as_text_or_a_list_and_reports_relative_paths() {
        let d = tempfile::tempdir().unwrap();
        file(&d, "records.jsonl", "{\"src\":\"a\",\"id\":1}\n");
        let mut s = Server::new(vec![d.path().to_path_buf()], None, true);
        let call = req(
            json!(1),
            "tools/call",
            json!({"name": "verilume_propose", "arguments": {
                "target": "records.jsonl",
                "patch": "{\"src\":\"a\",\"id\":1,\"note\":\"fixed\"}\n",
                "key": "src, id"
            }}),
        );
        let r = results(&mut s, &call);
        assert_eq!(r["isError"], false, "{}", r["content"][0]["text"]);
        let sc = &r["structuredContent"];
        assert_eq!(sc["target"], "records.jsonl");
        assert_eq!(sc["key"], json!(["src", "id"]));
        assert!(sc["patch"]
            .as_str()
            .unwrap()
            .starts_with(".verilume/proposals/"));
        assert!(
            !sc.to_string().contains(&d.path().display().to_string()),
            "{sc}"
        );
        let call = req(
            json!(2),
            "tools/call",
            json!({"name": "verilume_propose", "arguments": {
                "target": "records.jsonl",
                "patch": "{\"src\":\"a\",\"id\":1,\"note\":\"fixed again\"}",
                "key": ["src", "id"]
            }}),
        );
        let r = results(&mut s, &call);
        assert_eq!(r["isError"], false, "{}", r["content"][0]["text"]);
        assert_eq!(crate::proposal::list(d.path()).unwrap().proposals.len(), 2);
    }
}
