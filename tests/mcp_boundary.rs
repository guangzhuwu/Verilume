//! The MCP boundary contract, driven against the real `verilume-cli mcp` process over standard
//! input and output. Every case uses temporary folders and no network or AI provider.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

const MODERN: &str = "2026-07-28";
const K_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const K_CAPS: &str = "io.modelcontextprotocol/clientCapabilities";
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const UNSUPPORTED_VERSION: i64 = -32022;
const SECRET: &str = "supersecretvalue1234567890ab";

struct Exchange {
    replies: Vec<Value>,
    code: i32,
    stderr: String,
}

fn put(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, text).unwrap();
    path
}

fn settings(dir: &Path, redact: bool) -> PathBuf {
    put(
        dir,
        "settings.txt",
        &format!("ai_opts=redact:{}\n", u8::from(redact)),
    )
}

fn modern(id: u64, method: &str, mut params: Value) -> Value {
    params
        .as_object_mut()
        .unwrap()
        .insert("_meta".into(), json!({ K_VERSION: MODERN, K_CAPS: {} }));
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn call_line(id: u64, name: &str, arguments: Value) -> String {
    modern(
        id,
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    )
    .to_string()
}

fn run_mcp(root: &Path, settings: &Path, extra: &[&str], lines: &[String]) -> Exchange {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_verilume-cli"));
    cmd.arg("mcp")
        .arg("--root")
        .arg(root)
        .arg("--settings")
        .arg(settings)
        .args(extra);
    cmd.current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("the MCP server starts");
    {
        let mut stdin = child.stdin.take().expect("the server has stdin");
        for line in lines {
            writeln!(stdin, "{line}").expect("a request line is written");
        }
    }
    let out = child.wait_with_output().expect("the server exits");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let replies = stdout
        .lines()
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|e| {
                panic!("not one JSON response: {e}: {line:?}\nstderr: {stderr}")
            })
        })
        .collect();
    Exchange {
        replies,
        code: out.status.code().unwrap_or(-1),
        stderr,
    }
}

fn result(reply: &Value) -> &Value {
    reply
        .get("result")
        .unwrap_or_else(|| panic!("no result in {reply}"))
}

fn text_of(reply: &Value) -> String {
    result(reply)["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn refused(reply: &Value) -> bool {
    reply.get("error").is_some() || result(reply)["isError"] == json!(true)
}

fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().join("root");
    let outside = base.path().join("outside");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&outside).unwrap();
    put(&root, "inside.txt", "one\ntwo\n");
    put(&root, "records.jsonl", "{\"id\":1,\"answer\":\"A\"}\n");
    put(&outside, "secret.txt", "TOP-SECRET-OUTSIDE-CONTENT\n");
    put(&outside, "secret.jsonl", "{\"id\":1,\"answer\":\"A\"}\n");
    (base, root, outside)
}

#[test]
fn read_only_offerings_hide_mutating_commands_and_explain_why() {
    let (base, root, _) = fixture();
    let settings = settings(base.path(), true);
    let lines = vec![
        modern(1, "tools/list", json!({})).to_string(),
        modern(2, "server/discover", json!({})).to_string(),
    ];
    let ex = run_mcp(&root, &settings, &[], &lines);
    assert_eq!(ex.code, 0, "stderr: {}", ex.stderr);
    assert_eq!(ex.replies.len(), 2);
    let tools = result(&ex.replies[0])["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    for hidden in [
        "replace", "print", "rename", "repair", "ledger", "proposal", "case", "split", "sqldump",
        "ask", "mcp",
    ] {
        let name = format!("verilume_{hidden}");
        assert!(
            !names.iter().any(|n| *n == name),
            "{name} is offered by a read-only server: {names:?}"
        );
    }
    assert!(names.contains(&"verilume_propose"));
    assert!(names.contains(&"verilume_filter"));
    let instructions = result(&ex.replies[1])["instructions"].as_str().unwrap();
    assert!(instructions.contains("not offered"), "{instructions}");
    for hidden in [
        "replace", "print", "rename", "repair", "ledger", "proposal", "case", "split", "sqldump",
        "ask", "mcp",
    ] {
        assert!(instructions.contains(hidden), "{hidden} missing");
    }
    for boundary in [
        "never raises the cap",
        "links leading out",
        "no records file changes",
        "unsupported versions",
        "closing input exits 0",
    ] {
        assert!(instructions.contains(boundary), "{boundary} missing");
    }
}

#[test]
fn paths_stay_inside_roots_without_traversal_absolute_links_or_encoding() {
    let (base, root, outside) = fixture();
    let settings = settings(base.path(), true);
    let secret = outside.join("secret.txt");
    let mut cases: Vec<(&str, Value)> = vec![
        ("parent traversal", json!({"file": "../outside/secret.txt"})),
        (
            "absolute traversal",
            json!({"file": format!("{}/../outside/secret.txt", root.display())}),
        ),
        (
            "outside absolute",
            json!({"file": secret.display().to_string()}),
        ),
        (
            "encoded traversal",
            json!({"file": "..%2f..%2foutside%2fsecret.txt"}),
        ),
        (
            "fullwidth slash traversal",
            json!({"file": "..／..／outside／secret.txt"}),
        ),
        (
            "outside absolute in args",
            json!({"args": [secret.display().to_string()]}),
        ),
        (
            "null byte in path",
            json!({"file": "inside.txt\u{0000}/etc/passwd"}),
        ),
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&secret, root.join("link.txt")).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("linked")).unwrap();
        cases.push(("symlink file parameter", json!({"file": "link.txt"})));
        cases.push(("symlink file in args", json!({"args": ["link.txt"]})));
        cases.push((
            "symlink folder parameter",
            json!({"file": "linked/secret.txt"}),
        ));
    }
    let inside_before = fs::read(root.join("inside.txt")).unwrap();
    let secret_before = fs::read(&secret).unwrap();
    let lines: Vec<String> = cases
        .iter()
        .enumerate()
        .map(|(i, (_, args))| call_line(i as u64 + 1, "verilume_stats", args.clone()))
        .collect();
    let ex = run_mcp(&root, &settings, &[], &lines);
    assert_eq!(ex.code, 0, "stderr: {}", ex.stderr);
    assert_eq!(ex.replies.len(), cases.len());
    for ((label, args), reply) in cases.iter().zip(&ex.replies) {
        assert!(refused(reply), "{label} was not refused: {reply}");
        let text = text_of(reply);
        assert!(
            !text.contains("TOP-SECRET-OUTSIDE-CONTENT"),
            "{label} disclosed the outside file for {args}: {text}"
        );
    }
    assert_eq!(fs::read(root.join("inside.txt")).unwrap(), inside_before);
    assert_eq!(fs::read(&secret).unwrap(), secret_before);
}

#[test]
fn secrets_are_hidden_by_default_and_no_redact_keeps_the_cap() {
    let (base, root, _) = fixture();
    let mut content = format!("token={SECRET}\n");
    for i in 0..2000 {
        content.push_str(&format!("line {i} of the test file\n"));
    }
    put(&root, "big.txt", &content);
    let bytes = content.len();
    let settings = settings(base.path(), true);
    let call = |id| call_line(id, "verilume_head", json!({"file": "big.txt", "n": "4000"}));

    let hidden = run_mcp(&root, &settings, &["--limit", "1024"], &[call(1)]);
    assert_eq!(hidden.code, 0, "stderr: {}", hidden.stderr);
    assert_eq!(hidden.replies.len(), 1);
    let r = result(&hidden.replies[0]);
    assert_eq!(r["isError"], json!(false), "{r}");
    let sc = &r["structuredContent"];
    assert_eq!(sc["truncated"], json!(true), "{sc}");
    assert_eq!(sc["bytes"], json!(bytes), "{sc}");
    assert!(sc["hidden"].as_u64().unwrap() > 0, "{sc}");
    let text = text_of(&hidden.replies[0]);
    assert!(!text.contains(SECRET), "secret shown: {text}");
    assert!(text.contains("bytes not shown"), "{text}");
    assert!(text.len() < 2048, "{} bytes shown", text.len());

    let shown = run_mcp(
        &root,
        &settings,
        &["--limit", "1024", "--no-redact"],
        &[call(2)],
    );
    assert_eq!(shown.code, 0, "stderr: {}", shown.stderr);
    assert_eq!(shown.replies.len(), 1);
    let r = result(&shown.replies[0]);
    assert_eq!(r["isError"], json!(false), "{r}");
    let sc = &r["structuredContent"];
    assert_eq!(sc["truncated"], json!(true), "{sc}");
    assert_eq!(sc["bytes"], json!(bytes), "{sc}");
    assert_eq!(sc["hidden"].as_u64().unwrap_or(u64::MAX), 0, "{sc}");
    let text = text_of(&shown.replies[0]);
    assert!(text.contains(SECRET), "secret still hidden: {text}");
    assert!(text.contains("bytes not shown"), "{text}");
    assert!(text.len() < 2048, "{} bytes shown", text.len());
}

#[test]
fn read_only_is_the_default_for_outputs_and_proposals() {
    let (base, root, _) = fixture();
    let settings = settings(base.path(), true);
    let records_before = fs::read(root.join("records.jsonl")).unwrap();
    let lines = vec![
        call_line(
            1,
            "verilume_filter",
            json!({"pattern": "one", "file": "inside.txt", "o": "found.txt"}),
        ),
        call_line(
            2,
            "verilume_stats",
            json!({"file": "inside.txt", "args": ["-o", "stats.txt"]}),
        ),
        call_line(
            3,
            "verilume_propose",
            json!({
                "target": "records.jsonl",
                "patch": "{\"id\":1,\"answer\":\"B\"}",
                "reason": "answer B"
            }),
        ),
    ];
    let ex = run_mcp(&root, &settings, &[], &lines);
    assert_eq!(ex.code, 0, "stderr: {}", ex.stderr);
    assert_eq!(ex.replies.len(), 3);
    for reply in &ex.replies {
        assert!(refused(reply), "{reply}");
        assert!(text_of(reply).contains("--allow-write"), "{reply}");
    }
    assert!(!root.join("found.txt").exists());
    assert!(!root.join("stats.txt").exists());
    assert!(!root.join(".verilume").exists());
    assert_eq!(
        fs::read(root.join("records.jsonl")).unwrap(),
        records_before
    );
}

#[test]
fn rewriting_switches_are_refused_even_with_allow_write() {
    let (base, root, _) = fixture();
    let settings = settings(base.path(), true);
    let dirty = "{\"id\":1,\"ok\":true,}\n";
    put(&root, "dirty.jsonl", dirty);
    let switches = [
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
    let before = fs::read(root.join("inside.txt")).unwrap();
    let mut lines = vec![call_line(
        1,
        "verilume_jsonl-fix",
        json!({"args": ["--in-place", "dirty.jsonl"]}),
    )];
    for (i, switch) in switches.iter().enumerate() {
        lines.push(call_line(
            i as u64 + 2,
            "verilume_stats",
            json!({"file": "inside.txt", "args": [switch]}),
        ));
    }
    let ex = run_mcp(&root, &settings, &["--allow-write"], &lines);
    assert_eq!(ex.code, 0, "stderr: {}", ex.stderr);
    assert_eq!(ex.replies.len(), lines.len());
    let planned = &ex.replies[0];
    assert!(refused(planned), "{planned}");
    assert!(
        text_of(planned).contains("changes a file where it stands"),
        "{planned}"
    );
    for (switch, reply) in switches.iter().zip(&ex.replies[1..]) {
        assert!(refused(reply), "{switch} was accepted: {reply}");
        assert!(
            text_of(reply).contains("changes a file where it stands"),
            "{switch} was not refused by the rewriting-switch guard: {reply}"
        );
    }
    assert_eq!(fs::read_to_string(root.join("dirty.jsonl")).unwrap(), dirty);
    assert_eq!(fs::read(root.join("inside.txt")).unwrap(), before);
}

#[test]
fn allow_write_creates_only_new_files_and_never_follows_links() {
    let (base, root, outside) = fixture();
    let settings = settings(base.path(), true);
    let mut lines = vec![
        call_line(
            1,
            "verilume_filter",
            json!({"pattern": "one", "file": "inside.txt", "o": "found.txt"}),
        ),
        call_line(
            2,
            "verilume_filter",
            json!({"pattern": "two", "file": "inside.txt", "o": "found.txt"}),
        ),
        call_line(
            3,
            "verilume_filter",
            json!({"pattern": "one", "file": "inside.txt", "o": "../outside/new.txt"}),
        ),
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.join("written.txt"), root.join("outlink.txt")).unwrap();
        put(&outside, "existing.txt", "keep\n");
        std::os::unix::fs::symlink(outside.join("existing.txt"), root.join("existinglink.txt"))
            .unwrap();
        lines.push(call_line(
            4,
            "verilume_filter",
            json!({"pattern": "one", "file": "inside.txt", "o": "outlink.txt"}),
        ));
        lines.push(call_line(
            5,
            "verilume_filter",
            json!({"pattern": "one", "file": "inside.txt", "o": "existinglink.txt"}),
        ));
    }
    let ex = run_mcp(&root, &settings, &["--allow-write"], &lines);
    assert_eq!(ex.code, 0, "stderr: {}", ex.stderr);
    assert_eq!(ex.replies.len(), lines.len());
    assert!(!refused(&ex.replies[0]), "{}", ex.replies[0]);
    assert_eq!(fs::read_to_string(root.join("found.txt")).unwrap(), "one\n");
    assert!(refused(&ex.replies[1]), "{}", ex.replies[1]);
    assert!(text_of(&ex.replies[1]).contains("does not overwrite"));
    assert_eq!(fs::read_to_string(root.join("found.txt")).unwrap(), "one\n");
    assert!(refused(&ex.replies[2]), "{}", ex.replies[2]);
    assert!(!outside.join("new.txt").exists());
    #[cfg(unix)]
    {
        assert!(refused(&ex.replies[3]), "{}", ex.replies[3]);
        assert!(refused(&ex.replies[4]), "{}", ex.replies[4]);
        assert!(!outside.join("written.txt").exists());
        assert_eq!(
            fs::read_to_string(outside.join("existing.txt")).unwrap(),
            "keep\n"
        );
    }
}

#[test]
fn proposal_creation_under_allow_write_files_a_pair_and_preserves_records() {
    let (base, root, _) = fixture();
    let settings = settings(base.path(), true);
    let records = "{\"src\":\"a\",\"id\":1,\"answer\":\"A\"}\n\
                   {\"src\":\"b\",\"id\":2,\"answer\":\"B\"}\n";
    put(&root, "records.jsonl", records);
    let patch = "{\"src\":\"a\",\"id\":1,\"answer\":\"B\"}\n\
                 {\"src\":\"b\",\"id\":2,\"answer\":\"C\"}\n";
    let args = json!({
        "target": "records.jsonl",
        "patch": patch,
        "key": ["src", "id"],
        "reason": "fix answers"
    });
    let lines = vec![
        call_line(1, "verilume_propose", args.clone()),
        call_line(2, "verilume_propose", args),
    ];
    let ex = run_mcp(&root, &settings, &["--allow-write"], &lines);
    assert_eq!(ex.code, 0, "stderr: {}", ex.stderr);
    assert_eq!(ex.replies.len(), 2);
    let root_text = root.display().to_string();
    let mut ids = Vec::new();
    for reply in &ex.replies {
        assert!(!refused(reply), "{reply}");
        let sc = &result(reply)["structuredContent"];
        let id = sc["proposal"].as_str().unwrap().to_string();
        assert!(id.starts_with("p-"), "{id}");
        assert_eq!(sc["target"], json!("records.jsonl"));
        assert_eq!(sc["key"], json!(["src", "id"]));
        assert_eq!(sc["rows"], json!(2));
        let patch_rel = sc["patch"].as_str().unwrap();
        assert!(patch_rel.starts_with(".verilume/proposals/"), "{patch_rel}");
        assert!(!sc.to_string().contains(&root_text), "{sc}");
        assert!(!reply.to_string().contains(&root_text), "{reply}");
        assert!(text_of(reply).contains("No records file changed"));
        ids.push(id);
    }
    assert_ne!(ids[0], ids[1], "the second proposal overwrote the first");
    let dir = root.join(".verilume").join("proposals");
    let names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
    for id in &ids {
        assert!(dir.join(format!("{id}.proposal.json")).is_file());
        assert!(dir.join(format!("{id}.patch.jsonl")).is_file());
    }
    let meta: Value = serde_json::from_str(
        &fs::read_to_string(dir.join(format!("{}.proposal.json", ids[0]))).unwrap(),
    )
    .unwrap();
    assert_eq!(meta["kind"], json!("verilume.proposal"));
    assert_eq!(meta["target"], json!("records.jsonl"));
    assert_eq!(meta["key"], json!(["src", "id"]));
    assert_eq!(meta["rows"], json!(2));
    assert_eq!(
        fs::read_to_string(root.join("records.jsonl")).unwrap(),
        records
    );
}

#[test]
fn proposal_parameters_are_confined_and_validated() {
    let (base, root, outside) = fixture();
    let settings = settings(base.path(), true);
    let records_before = fs::read(root.join("records.jsonl")).unwrap();
    let secret_before = fs::read(outside.join("secret.jsonl")).unwrap();
    let patch = "{\"id\":1,\"answer\":\"B\"}";
    let mut cases: Vec<(&str, Value)> = vec![
        (
            "unknown parameter",
            json!({"target": "records.jsonl", "patch": patch, "extra": true}),
        ),
        (
            "target outside relative",
            json!({"target": "../outside/secret.jsonl", "patch": patch}),
        ),
        (
            "target outside absolute",
            json!({
                "target": outside.join("secret.jsonl").display().to_string(),
                "patch": patch
            }),
        ),
        (
            "malformed patch",
            json!({"target": "records.jsonl", "patch": "not json"}),
        ),
        (
            "missing key field",
            json!({
                "target": "records.jsonl",
                "patch": "{\"id\":1,\"x\":2}",
                "key": "answer"
            }),
        ),
        ("missing target", json!({"patch": patch})),
        ("missing patch", json!({"target": "records.jsonl"})),
        (
            "missing target file",
            json!({"target": "missing.jsonl", "patch": patch}),
        ),
        (
            "bad reason type",
            json!({
                "target": "records.jsonl",
                "patch": patch,
                "reason": 7
            }),
        ),
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.join("secret.jsonl"), root.join("escape.jsonl"))
            .unwrap();
        cases.push((
            "escaping link target",
            json!({"target": "escape.jsonl", "patch": patch}),
        ));
    }
    let lines: Vec<String> = cases
        .iter()
        .enumerate()
        .map(|(i, (_, args))| call_line(i as u64 + 1, "verilume_propose", args.clone()))
        .collect();
    let ex = run_mcp(&root, &settings, &["--allow-write"], &lines);
    assert_eq!(ex.code, 0, "stderr: {}", ex.stderr);
    assert_eq!(ex.replies.len(), cases.len());
    for ((label, _), reply) in cases.iter().zip(&ex.replies) {
        assert!(refused(reply), "{label} was accepted: {reply}");
    }
    assert!(
        !root.join(".verilume").exists(),
        "a refused proposal left files behind"
    );
    assert_eq!(
        fs::read(root.join("records.jsonl")).unwrap(),
        records_before
    );
    assert_eq!(
        fs::read(outside.join("secret.jsonl")).unwrap(),
        secret_before
    );
}

#[test]
fn malformed_and_invalid_protocol_requests_get_errors_and_server_continues() {
    let (base, root, _) = fixture();
    let settings = settings(base.path(), true);
    let lines = vec![
        "{oops".to_string(),
        "\"hello\"".to_string(),
        json!([modern(1, "ping", json!({}))]).to_string(),
        modern(10, "no/such", json!({})).to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "ping",
            "params": {"_meta": {K_CAPS: {}}}
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "ping",
            "params": {"_meta": {K_VERSION: MODERN}}
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "ping",
            "params": {"_meta": {K_VERSION: "1999-01-01", K_CAPS: {}}}
        })
        .to_string(),
        json!({"jsonrpc": "1.0", "id": 14, "method": "ping", "params": {}}).to_string(),
        json!({"jsonrpc": "2.0", "id": 15, "params": {}}).to_string(),
        modern(16, "ping", json!({})).to_string(),
    ];
    let ex = run_mcp(&root, &settings, &[], &lines);
    assert_eq!(ex.code, 0, "stderr: {}", ex.stderr);
    assert_eq!(ex.replies.len(), lines.len());
    let expected = [
        (PARSE_ERROR, Value::Null),
        (INVALID_PARAMS, Value::Null),
        (INVALID_PARAMS, Value::Null),
        (METHOD_NOT_FOUND, json!(10)),
        (INVALID_PARAMS, json!(11)),
        (INVALID_PARAMS, json!(12)),
        (UNSUPPORTED_VERSION, json!(13)),
        (INVALID_REQUEST, json!(14)),
        (INVALID_REQUEST, json!(15)),
    ];
    for (i, (code, id)) in expected.iter().enumerate() {
        let reply = &ex.replies[i];
        assert_eq!(reply["error"]["code"], json!(code), "line {i}: {reply}");
        assert_eq!(reply["id"], *id, "line {i}: {reply}");
        assert!(reply.get("result").is_none(), "line {i}: {reply}");
    }
    let unsupported = &ex.replies[6]["error"];
    assert_eq!(unsupported["data"]["requested"], json!("1999-01-01"));
    assert!(unsupported["data"]["supported"]
        .as_array()
        .unwrap()
        .contains(&json!(MODERN)));
    let ping = &ex.replies[9];
    assert_eq!(ping["id"], json!(16), "{ping}");
    assert!(ping.get("result").is_some(), "{ping}");
}

#[test]
fn cancellation_notifications_get_no_reply_and_stdin_close_exits_clean() {
    let (base, root, _) = fixture();
    let settings = settings(base.path(), true);
    let lines = vec![
        call_line(
            1,
            "verilume_filter",
            json!({"pattern": "one", "file": "inside.txt"}),
        ),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/cancelled",
            "params": {"requestId": 1, "reason": "too late"}
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/cancelled",
            "params": {"requestId": "unknown"}
        })
        .to_string(),
        modern(2, "ping", json!({})).to_string(),
    ];
    let ex = run_mcp(&root, &settings, &[], &lines);
    assert_eq!(ex.code, 0, "stderr: {}", ex.stderr);
    assert_eq!(
        ex.replies.len(),
        2,
        "notifications were answered: {:?}",
        ex.replies
    );
    let done = result(&ex.replies[0]);
    assert_eq!(done["isError"], json!(false), "{done}");
    assert!(text_of(&ex.replies[0]).contains("one"));
    assert_eq!(ex.replies[0]["id"], json!(1));
    assert!(ex.replies[1].get("result").is_some(), "{}", ex.replies[1]);
    assert_eq!(ex.replies[1]["id"], json!(2));
}
