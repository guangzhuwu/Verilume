//! Import-direction guard for the workspace layers.
//!
//! The application has three layers: the desktop interface (`presentation`), the command-line
//! and MCP boundary (`command_line`), and the libraries that do the work (`engine`). This test
//! reads Rust sources, extracts `use` trees and path references, and refuses an import that goes
//! against the declared directions. The complete graph is printed as JSON so a reviewer can see
//! what a new edge would add.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    Presentation,
    CommandLine,
    Engine,
}

impl Layer {
    fn name(self) -> &'static str {
        match self {
            Layer::Presentation => "presentation",
            Layer::CommandLine => "command_line",
            Layer::Engine => "engine",
        }
    }
}

/// Allowed directions; every pair is stated here, with the same layer allowed within itself.
const ALLOWED: &[(&str, &str)] = &[
    ("presentation", "presentation"),
    ("presentation", "command_line"),
    ("presentation", "engine"),
    ("command_line", "command_line"),
    ("command_line", "engine"),
    ("engine", "engine"),
];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Node {
    crate_name: &'static str,
    module: String,
    layer: Layer,
}

impl Node {
    fn json(&self) -> Value {
        json!({
            "crate": self.crate_name,
            "module": self.module,
            "layer": self.layer.name(),
        })
    }

    fn label(&self) -> String {
        format!(
            "crate {} module {} ({})",
            self.crate_name,
            self.module,
            self.layer.name()
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Edge {
    from: Node,
    to: Node,
    raw: String,
    file: String,
    line: usize,
}

struct Graph {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}

impl Graph {
    fn json(&self) -> Value {
        json!({
            "allowed": ALLOWED.iter().map(|(from, to)| json!({"from": from, "to": to}))
                .collect::<Vec<_>>(),
            "nodes": self.nodes.iter().map(Node::json).collect::<Vec<_>>(),
            "edges": self.edges.iter().map(|edge| json!({
                "from": edge.from.json(),
                "to": edge.to.json(),
                "import": edge.raw,
                "file": edge.file,
                "line": edge.line,
            })).collect::<Vec<_>>(),
        })
    }
}

fn root_src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn engine_src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/verilume-repair/src")
}

fn rust_files(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(listing) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = listing.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if path.is_dir() {
            rust_files(&path, &rel, out);
        } else if name.ends_with(".rs") {
            out.push(rel);
        }
    }
}

fn module_from_rel(rel: &str) -> String {
    let stem = rel.strip_suffix(".rs").unwrap_or(rel);
    let mut parts: Vec<&str> = stem.split('/').collect();
    if parts.last() == Some(&"mod") {
        parts.pop();
    }
    parts.join("::")
}

fn root_layer(rel: &str) -> Layer {
    let first = rel.split('/').next().unwrap_or("");
    match first {
        "main.rs" | "menus.rs" | "menus" | "app" | "view" | "self_test.rs" | "self_test"
        | "bench_ui.rs" | "cli.rs" | "instance.rs" | "open_docs.rs" | "startup_notify.rs" => {
            Layer::Presentation
        }
        "headless.rs" | "mcp.rs" | "bin" => Layer::CommandLine,
        _ => Layer::Engine,
    }
}

fn source_layer(crate_name: &str, rel: &str) -> Layer {
    if crate_name == "verilume-repair" {
        Layer::Engine
    } else {
        root_layer(rel)
    }
}

fn canonical_target_module(crate_name: &str, segment: &str) -> String {
    let base = if crate_name == "verilume-repair" {
        engine_src()
    } else {
        root_src()
    };
    let exists =
        base.join(format!("{segment}.rs")).is_file() || base.join(segment).join("mod.rs").is_file();
    if exists {
        segment.to_string()
    } else {
        "lib".to_string()
    }
}

fn target_node(crate_name: &'static str, segment: &str) -> Node {
    let module = canonical_target_module(crate_name, segment);
    let layer = match crate_name {
        "verilume-repair" => Layer::Engine,
        _ => root_layer(&module),
    };
    Node {
        crate_name,
        module,
        layer,
    }
}

fn strip_as(text: &str) -> &str {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i + 4 <= bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b' ' if depth == 0 && &text[i..i + 4] == " as " => return &text[..i],
            _ => {}
        }
        i += 1;
    }
    text
}

fn join_use(prefix: &str, part: &str) -> String {
    let part = part.trim();
    if prefix.is_empty() {
        return part.to_string();
    }
    if part.is_empty() {
        return prefix.to_string();
    }
    if prefix.ends_with("::") {
        format!("{prefix}{part}")
    } else {
        format!("{prefix}::{part}")
    }
}

fn split_top_level(text: &str, separator: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, ch) in text.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            c if c == separator && depth == 0 => {
                out.push(&text[start..index]);
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&text[start..]);
    out
}

fn parse_use_tree(prefix: &str, text: &str, out: &mut Vec<String>) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    if let Some(open) = text.find('{') {
        if text.ends_with('}') {
            let head = text[..open].trim().trim_end_matches(':');
            let inner = &text[open + 1..text.len() - 1];
            let new_prefix = join_use(prefix, head);
            for part in split_top_level(inner, ',') {
                parse_use_tree(&new_prefix, part, out);
            }
            return;
        }
    }
    let path = strip_as(text).trim();
    if path.is_empty() || path == "*" {
        return;
    }
    let mut joined = join_use(prefix, path);
    joined = joined.trim_end_matches("::").to_string();
    while joined.ends_with("::self") {
        let cut = joined.len() - "::self".len();
        joined.truncate(cut);
    }
    if !joined.is_empty() {
        out.push(joined);
    }
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn strip_code(text: &str) -> Vec<char> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![' '; chars.len()];
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '\n' {
            out[i] = '\n';
            i += 1;
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            let mut depth = 1usize;
            i += 2;
            while i < chars.len() && depth > 0 {
                if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if chars[i] == '\n' {
                        out[i] = '\n';
                    }
                    i += 1;
                }
            }
            continue;
        }
        if chars[i] == 'r' || chars[i] == 'b' || chars[i] == 'c' {
            let mut j = i;
            if matches!(chars[j], 'b' | 'c') {
                j += 1;
            }
            if j < chars.len() && chars[j] == 'r' {
                j += 1;
                let mut hashes = 0usize;
                while j < chars.len() && chars[j] == '#' {
                    hashes += 1;
                    j += 1;
                }
                if j < chars.len() && chars[j] == '"' {
                    j += 1;
                    while j < chars.len() {
                        if chars[j] == '\n' {
                            out[j] = '\n';
                            j += 1;
                            continue;
                        }
                        if chars[j] == '"' {
                            let mut k = j + 1;
                            let mut seen = 0usize;
                            while k < chars.len() && seen < hashes && chars[k] == '#' {
                                seen += 1;
                                k += 1;
                            }
                            if seen == hashes {
                                i = k;
                                break;
                            }
                        }
                        j += 1;
                    }
                    if j >= chars.len() {
                        i = j;
                    }
                    continue;
                }
            }
        }
        if chars[i] == '"' {
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' {
                    i += 2;
                    continue;
                }
                if chars[i] == '\n' {
                    out[i] = '\n';
                    i += 1;
                    continue;
                }
                if chars[i] == '"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if chars[i] == '\'' {
            if i + 2 < chars.len() && chars[i + 1] == '\\' {
                let mut j = i + 2;
                while j < chars.len() && j < i + 10 && chars[j] != '\'' {
                    j += 1;
                }
                if j < chars.len() && chars[j] == '\'' {
                    i = j + 1;
                    continue;
                }
            } else if i + 2 < chars.len() && chars[i + 2] == '\'' {
                i += 3;
                continue;
            }
        }
        out[i] = chars[i];
        i += 1;
    }
    out
}

fn collect_use_paths(chars: &[char]) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < chars.len() {
        if chars[i] == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        let word =
            (i + 3 <= chars.len() && chars[i] == 'u' && chars[i + 1] == 's' && chars[i + 2] == 'e')
                .then_some(())
                .filter(|_| {
                    (i == 0 || !is_ident_char(chars[i - 1]))
                        && (i + 3 == chars.len() || !is_ident_char(chars[i + 3]))
                });
        if word.is_none() {
            i += 1;
            continue;
        }
        let start_line = line;
        let mut j = i + 3;
        while j < chars.len() && chars[j] != ';' {
            if chars[j] == '\n' {
                line += 1;
            }
            j += 1;
        }
        let text: String = chars[i + 3..j.min(chars.len())].iter().collect();
        let mut paths = Vec::new();
        parse_use_tree("", &text, &mut paths);
        for path in paths {
            out.push((path, start_line));
        }
        i = (j + 1).min(chars.len());
    }
    out
}

fn path_at(chars: &[char], mut i: usize) -> Option<(String, usize)> {
    let start = i;
    if !is_ident_char(chars[i]) || chars[i].is_ascii_digit() {
        return None;
    }
    while i < chars.len() && is_ident_char(chars[i]) {
        i += 1;
    }
    let first: String = chars[start..i].iter().collect();
    if first != "crate" && first != "verilume" && first != "verilume_repair" {
        return None;
    }
    if i + 1 >= chars.len() || chars[i] != ':' || chars[i + 1] != ':' {
        return None;
    }
    let mut text = first;
    while i + 1 < chars.len() && chars[i] == ':' && chars[i + 1] == ':' {
        let mut j = i + 2;
        while j < chars.len() && is_ident_char(chars[j]) {
            j += 1;
        }
        if j == i + 2 {
            break;
        }
        let segment: String = chars[i + 2..j].iter().collect();
        if segment == "self" {
            break;
        }
        text.push_str("::");
        text.push_str(&segment);
        i = j;
    }
    Some((text, i))
}

fn collect_inline_paths(chars: &[char]) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < chars.len() {
        if chars[i] == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if is_ident_char(chars[i]) && chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        if let Some((path, end)) = path_at(chars, i) {
            out.push((path, line));
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

fn resolve_import(raw: &str, source_crate: &'static str, source_module: &str) -> Option<Node> {
    let (target_crate, rest) = if let Some(rest) = raw.strip_prefix("crate::") {
        (source_crate, rest.to_string())
    } else if let Some(rest) = raw.strip_prefix("verilume::") {
        ("verilume", rest.to_string())
    } else if let Some(rest) = raw.strip_prefix("verilume_repair::") {
        ("verilume-repair", rest.to_string())
    } else if let Some(rest) = raw.strip_prefix("self::") {
        let joined = format!("{source_module}::{rest}");
        (source_crate, joined)
    } else {
        let rest = raw.strip_prefix("super::")?;
        let mut parts: Vec<&str> = source_module.split("::").collect();
        parts.pop();
        let mut rest = rest;
        while let Some(next) = rest.strip_prefix("super::") {
            parts.pop();
            rest = next;
        }
        let joined = if parts.is_empty() {
            rest.to_string()
        } else {
            format!("{}::{rest}", parts.join("::"))
        };
        (source_crate, joined)
    };
    let rest = rest.trim_end_matches("::");
    let segment = rest.split("::").next().unwrap_or("");
    if segment.is_empty() {
        return None;
    }
    Some(target_node(target_crate, segment))
}

fn build_graph() -> Graph {
    let mut files: Vec<(&'static str, String)> = Vec::new();
    let mut engine_rels = Vec::new();
    rust_files(&engine_src(), "", &mut engine_rels);
    for rel in engine_rels {
        files.push(("verilume-repair", rel));
    }
    let mut root_rels = Vec::new();
    rust_files(&root_src(), "", &mut root_rels);
    for rel in root_rels {
        files.push(("verilume", rel));
    }

    let mut nodes = BTreeMap::new();
    let mut edges = BTreeMap::new();
    for (crate_name, rel) in &files {
        let module = module_from_rel(rel);
        let layer = source_layer(crate_name, rel);
        let from = Node {
            crate_name,
            module,
            layer,
        };
        nodes.insert(from.clone(), ());
        let base = if *crate_name == "verilume-repair" {
            engine_src()
        } else {
            root_src()
        };
        let path = base.join(rel);
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let chars = strip_code(&text);
        let mut imports = collect_use_paths(&chars);
        imports.extend(collect_inline_paths(&chars));
        let file = if *crate_name == "verilume-repair" {
            format!("crates/verilume-repair/src/{rel}")
        } else {
            format!("src/{rel}")
        };
        for (raw, line) in imports {
            let Some(to) = resolve_import(&raw, crate_name, &from.module) else {
                continue;
            };
            nodes.insert(to.clone(), ());
            edges
                .entry((from.clone(), to))
                .or_insert((file.clone(), line, raw));
        }
    }
    let edges = edges
        .into_iter()
        .map(|((from, to), (file, line, raw))| Edge {
            from,
            to,
            raw,
            file,
            line,
        })
        .collect();
    Graph {
        nodes: nodes.into_keys().collect(),
        edges,
    }
}

fn allowed(edge: &Edge) -> Result<(), String> {
    if edge.from.crate_name == "verilume-repair" && edge.to.crate_name != "verilume-repair" {
        return Err(
            "the engine crate may not depend on the application crate; it must build on its own"
                .to_string(),
        );
    }
    let pair = (edge.from.layer.name(), edge.to.layer.name());
    if ALLOWED.contains(&pair) {
        Ok(())
    } else {
        Err(format!(
            "direction {} -> {} is not in the allowlist",
            pair.0, pair.1
        ))
    }
}

#[test]
fn layering_edges_only_go_in_allowed_directions() {
    let graph = build_graph();
    let json = serde_json::to_string_pretty(&graph.json()).unwrap();
    println!("layering graph:\n{json}");
    let mut bad = Vec::new();
    for edge in &graph.edges {
        if let Err(reason) = allowed(edge) {
            bad.push(format!(
                "{reason}: {} -> {} via {} at {}:{}",
                edge.from.label(),
                edge.to.label(),
                edge.raw,
                edge.file,
                edge.line
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "forbidden import edges:\n{}\nfull graph:\n{json}",
        bad.join("\n")
    );
}

#[test]
fn layering_graph_is_machine_readable() {
    let graph = build_graph();
    let value = graph.json();
    assert!(value["allowed"].is_array());
    assert!(!value["edges"].as_array().unwrap().is_empty());
    assert!(value["edges"]
        .as_array()
        .unwrap()
        .iter()
        .all(|edge| edge["from"]["crate"].is_string()
            && edge["from"]["module"].is_string()
            && edge["from"]["layer"].is_string()
            && edge["to"]["crate"].is_string()
            && edge["to"]["module"].is_string()
            && edge["to"]["layer"].is_string()
            && edge["import"].is_string()));
}
