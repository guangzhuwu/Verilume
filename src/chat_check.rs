//! Checking JSON Lines records as chat datasets: the message roles, their content, tool calls and
//! the legacy prompt/completion and ShareGPT shapes that fine-tuning and evaluation sets use.
//!
//! The syntax is JSON's usual one; this asks whether each record can be read as a conversation.
//! Every line is checked on its own, and the findings name the record, the message and the field
//! so a row can be opened where it sits.

use serde_json::{Map, Value};

use crate::jobs::{CancelToken, Progress};
use crate::limits::Skips;
use crate::lines::LineReader;
use crate::text::TextBuf;

/// Most findings listed.
pub const PROBLEMS_MAX: usize = 10_000;

/// A record that cannot be read as chat data, and where the line starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatProblem {
    pub at: u64,
    /// 1-based record number among the non-empty lines.
    pub record: u64,
    pub message: String,
}

/// What a chat check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatChecked {
    pub problems: Vec<ChatProblem>,
    /// Non-empty lines read.
    pub records: u64,
    /// Records with no finding.
    pub valid: u64,
    /// Messages or turns read, for the summary a caller prints.
    pub messages: u64,
    pub capped: bool,
    /// Problems beyond [`PROBLEMS_MAX`] that were not listed.
    pub skipped_problems: u64,
}

impl ChatChecked {
    /// Problems left out under the problem limit, named with that limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "chat_check.problems",
            self.skipped_problems,
            "problems",
            "PROBLEMS_MAX",
            PROBLEMS_MAX as u64,
            "problems",
        );
        s
    }
}

struct Sink<'a> {
    at: u64,
    record: u64,
    out: &'a mut ChatChecked,
    on: &'a mut dyn FnMut(&ChatProblem),
    bad: bool,
}

impl Sink<'_> {
    fn say(&mut self, message: impl Into<String>) {
        self.bad = true;
        let p = ChatProblem {
            at: self.at,
            record: self.record,
            message: message.into(),
        };
        (self.on)(&p);
        if self.out.problems.len() < PROBLEMS_MAX {
            self.out.problems.push(p);
        } else {
            self.out.capped = true;
            self.out.skipped_problems += 1;
        }
    }
}

fn role_kind(s: &str) -> Option<&'static str> {
    match s {
        "system" | "developer" => Some("system"),
        "user" | "human" => Some("user"),
        "assistant" | "gpt" => Some("assistant"),
        "tool" | "function" => Some("tool"),
        _ => None,
    }
}

fn text_part(part: &Value, at: &str, sink: &mut Sink) {
    let Some(obj) = part.as_object() else {
        sink.say(format!("{at} is not an object"));
        return;
    };
    let Some(kind) = obj.get("type").and_then(Value::as_str) else {
        sink.say(format!("{at} has no type"));
        return;
    };
    if kind == "text" && !obj.get("text").is_some_and(Value::is_string) {
        sink.say(format!("{at} is a text part with no text"));
    }
}

fn content(msg: &Map<String, Value>, i: usize, role: &str, sink: &mut Sink) {
    let at = format!("messages[{i}].content");
    let calls = msg
        .get("tool_calls")
        .and_then(Value::as_array)
        .is_some_and(|calls| !calls.is_empty())
        || msg.get("function_call").is_some_and(Value::is_object);
    let allow_empty = role == "assistant" && calls;
    match msg.get("content") {
        None | Some(Value::Null) => {
            if !allow_empty {
                sink.say(format!("{at} is missing"));
            }
        }
        Some(Value::String(s)) => {
            if s.trim().is_empty() && !allow_empty {
                sink.say(format!("{at} is empty"));
            }
        }
        Some(Value::Array(parts)) => {
            if parts.is_empty() {
                sink.say(format!("{at} is an empty list"));
            }
            for (k, part) in parts.iter().enumerate() {
                text_part(part, &format!("{at}[{k}]"), sink);
            }
        }
        Some(_) => sink.say(format!("{at} is not text or a list of parts")),
    }
}

fn tool_calls(msg: &Map<String, Value>, i: usize, sink: &mut Sink) {
    let Some(calls) = msg.get("tool_calls") else {
        return;
    };
    if calls.is_null() {
        return;
    }
    let Some(list) = calls.as_array() else {
        sink.say(format!("messages[{i}].tool_calls is not an array"));
        return;
    };
    if list.is_empty() {
        sink.say(format!("messages[{i}].tool_calls is empty"));
        return;
    }
    for (k, call) in list.iter().enumerate() {
        let at = format!("messages[{i}].tool_calls[{k}]");
        let Some(obj) = call.as_object() else {
            sink.say(format!("{at} is not an object"));
            continue;
        };
        let Some(function) = obj.get("function").and_then(Value::as_object) else {
            sink.say(format!("{at}.function is not an object"));
            continue;
        };
        let named = function
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());
        if !named {
            sink.say(format!("{at}.function.name is missing"));
        }
        if !function.get("arguments").is_some_and(Value::is_string) {
            sink.say(format!("{at}.function.arguments is not a string"));
        }
    }
}

fn check_messages(list: &[Value], sink: &mut Sink) -> u64 {
    if list.is_empty() {
        sink.say("messages is empty");
        return 0;
    }
    let mut has_user = false;
    let mut has_assistant = false;
    let mut before_user = false;
    for (i, item) in list.iter().enumerate() {
        let at = format!("messages[{i}]");
        let Some(msg) = item.as_object() else {
            sink.say(format!("{at} is not an object"));
            continue;
        };
        let role = match msg.get("role") {
            None | Some(Value::Null) => {
                sink.say(format!("{at}.role is missing"));
                None
            }
            Some(Value::String(r)) => match role_kind(r) {
                Some(kind) => Some(kind),
                None => {
                    sink.say(format!("{at}.role has unknown role {r:?}"));
                    None
                }
            },
            Some(_) => {
                sink.say(format!("{at}.role is not a string"));
                None
            }
        };
        if let Some(kind) = role {
            content(msg, i, kind, sink);
            tool_calls(msg, i, sink);
            if kind == "user" {
                has_user = true;
            }
            if kind == "assistant" {
                has_assistant = true;
                if !has_user && !before_user {
                    before_user = true;
                    sink.say(format!(
                        "{at} is an assistant message before any user message"
                    ));
                }
            }
            if kind == "tool" && !msg.get("tool_call_id").is_some_and(Value::is_string) {
                sink.say(format!("{at} has no tool_call_id"));
            }
        }
    }
    if !has_user {
        sink.say("messages has no user message");
    }
    if !has_assistant {
        sink.say("messages has no assistant message");
    }
    list.len() as u64
}

fn check_conversations(list: &[Value], sink: &mut Sink) -> u64 {
    if list.is_empty() {
        sink.say("conversations is empty");
        return 0;
    }
    let mut has_user = false;
    let mut has_assistant = false;
    for (i, item) in list.iter().enumerate() {
        let at = format!("conversations[{i}]");
        let Some(turn) = item.as_object() else {
            sink.say(format!("{at} is not an object"));
            continue;
        };
        let from = match turn.get("from") {
            None | Some(Value::Null) => {
                sink.say(format!("{at}.from is missing"));
                None
            }
            Some(Value::String(s)) => match role_kind(s) {
                Some(kind) => Some(kind),
                None => {
                    sink.say(format!("{at}.from has unknown role {s:?}"));
                    None
                }
            },
            Some(_) => {
                sink.say(format!("{at}.from is not a string"));
                None
            }
        };
        match turn.get("value") {
            Some(Value::String(v)) if !v.trim().is_empty() => {}
            Some(Value::String(_)) => sink.say(format!("{at}.value is empty")),
            None | Some(Value::Null) => sink.say(format!("{at}.value is missing")),
            Some(_) => sink.say(format!("{at}.value is not a string")),
        }
        if let Some(kind) = from {
            if kind == "user" {
                has_user = true;
            }
            if kind == "assistant" {
                has_assistant = true;
            }
        }
    }
    if !has_user {
        sink.say("conversations has no human turn");
    }
    if !has_assistant {
        sink.say("conversations has no gpt turn");
    }
    list.len() as u64
}

fn check_text_field(obj: &Map<String, Value>, key: &str, sink: &mut Sink) {
    match obj.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => {}
        Some(Value::String(_)) => sink.say(format!("{key} is empty")),
        None | Some(Value::Null) => sink.say(format!("{key} is missing")),
        Some(_) => sink.say(format!("{key} is not a string")),
    }
}

fn check_record(value: &Value, sink: &mut Sink) -> u64 {
    let Some(obj) = value.as_object() else {
        sink.say("record is not a JSON object");
        return 0;
    };
    if let Some(messages) = obj.get("messages") {
        return match messages.as_array() {
            Some(list) => check_messages(list, sink),
            None => {
                sink.say("messages is not an array");
                0
            }
        };
    }
    if let Some(conversations) = obj.get("conversations") {
        return match conversations.as_array() {
            Some(list) => check_conversations(list, sink),
            None => {
                sink.say("conversations is not an array");
                0
            }
        };
    }
    if obj.contains_key("prompt") || obj.contains_key("completion") {
        check_text_field(obj, "prompt", sink);
        check_text_field(obj, "completion", sink);
        return 1;
    }
    sink.say("record has no messages, conversations, or prompt/completion");
    0
}

/// Checks every non-empty line as a chat record. Returns `None` when cancelled.
pub fn check_lines(
    buf: &TextBuf,
    cancel: &CancelToken,
    progress: Option<&Progress>,
    mut on_problem: impl FnMut(&ChatProblem),
) -> std::io::Result<Option<ChatChecked>> {
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let mut out = ChatChecked::default();
    let mut r = LineReader::new(buf);
    let mut seen = 0u32;
    loop {
        seen += 1;
        if seen.is_multiple_of(4096) {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            if let Some(p) = progress {
                p.set_done(r.taken());
            }
        }
        let Some((off, line)) = r.next()? else {
            break;
        };
        if line.trim_ascii().is_empty() {
            continue;
        }
        out.records += 1;
        let owned;
        let text = if buf.codec.unit() == 1 {
            match std::str::from_utf8(line) {
                Ok(s) => s,
                Err(_) => {
                    let mut sink = Sink {
                        at: off,
                        record: out.records,
                        out: &mut out,
                        on: &mut on_problem,
                        bad: false,
                    };
                    sink.say("not valid UTF-8");
                    continue;
                }
            }
        } else {
            owned = buf.codec.decode_lossy(line);
            &owned
        };
        let (bad, added) = {
            let mut sink = Sink {
                at: off,
                record: out.records,
                out: &mut out,
                on: &mut on_problem,
                bad: false,
            };
            let added = match serde_json::from_str::<Value>(text) {
                Ok(v) => check_record(&v, &mut sink),
                Err(e) => {
                    sink.say(format!("not valid JSON: {e}"));
                    0
                }
            };
            (sink.bad, added)
        };
        out.messages += added;
        if !bad {
            out.valid += 1;
        }
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::Codec;
    use crate::file::{OpenMode, Source};
    use std::io::Write;
    use std::sync::Arc;

    fn buf(data: &[u8]) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = crate::index::build_blocking(&src, Codec::utf8());
        let mut t = TextBuf::new(src, idx, Codec::utf8());
        t.blocking = true;
        (f, t)
    }

    fn checked(text: &str) -> ChatChecked {
        let (_f, t) = buf(text.as_bytes());
        check_lines(&t, &CancelToken::new(), None, |_| {})
            .unwrap()
            .unwrap()
    }

    fn messages(c: &ChatChecked) -> Vec<&str> {
        c.problems.iter().map(|p| p.message.as_str()).collect()
    }

    #[test]
    fn valid_shapes_pass() {
        let text = concat!(
            "\n",
            "{\"messages\":[{\"role\":\"system\",\"content\":\"be terse\"},",
            "{\"role\":\"user\",\"content\":\"hi\"},",
            "{\"role\":\"assistant\",\"content\":\"hello\"}]}\n",
            "{\"messages\":[{\"role\":\"user\",\"content\":\"weather?\"},",
            "{\"role\":\"assistant\",\"content\":null,\"tool_calls\":[{\"type\":\"function\",",
            "\"function\":{\"name\":\"weather\",\"arguments\":\"{}\"}}]},",
            "{\"role\":\"tool\",\"tool_call_id\":\"c1\",\"content\":\"sunny\"},",
            "{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"sunny\"}]}]}\n",
            "{\"prompt\":\"2+2\",\"completion\":\"4\"}\n",
            "{\"conversations\":[{\"from\":\"human\",\"value\":\"hi\"},",
            "{\"from\":\"gpt\",\"value\":\"hello\"}]}\n",
        );
        let c = checked(text);
        assert!(c.problems.is_empty(), "{:?}", messages(&c));
        assert_eq!(c.records, 4);
        assert_eq!(c.valid, 4);
    }

    #[test]
    fn message_findings_name_the_place() {
        let text = concat!(
            "{\"messages\":[{\"role\":\"wizard\",\"content\":\"x\"},",
            "{\"role\":\"user\",\"content\":\"\"}]}\n",
            "{\"messages\":[{\"role\":\"assistant\",\"content\":\"x\"}]}\n",
            "{\"messages\":[{\"role\":\"user\",\"content\":{\"a\":1}},",
            "{\"role\":\"assistant\",\"tool_calls\":[{\"function\":",
            "{\"arguments\":{}}}]}]}\n",
            "{\"messages\":[{\"role\":\"user\",\"content\":\"q\"},",
            "{\"role\":\"assistant\",\"content\":\"a\"},{\"role\":\"tool\",\"content\":\"x\"}]}\n",
        );
        let c = checked(text);
        assert_eq!(c.records, 4);
        assert_eq!(c.valid, 0);
        let got = messages(&c);
        for want in [
            "messages[0].role has unknown role",
            "messages[1].content is empty",
            "messages has no assistant message",
            "messages[0] is an assistant message before any user message",
            "messages[0].content is not text or a list of parts",
            "messages[1].tool_calls[0].function.name is missing",
            "messages[1].tool_calls[0].function.arguments is not a string",
            "messages[2] has no tool_call_id",
        ] {
            assert!(
                got.iter().any(|m| m.contains(want)),
                "missing {want:?}: {got:?}"
            );
        }
    }

    #[test]
    fn other_shapes_and_broken_lines() {
        let text = concat!(
            "not json\n",
            "[1,2]\n",
            "{\"prompt\":\"q\"}\n",
            "{\"prompt\":\"\",\"completion\":7}\n",
            "{\"conversations\":[{\"from\":\"human\",\"value\":\"hi\"},",
            "{\"from\":\"bot\",\"value\":\"x\"},3]}\n",
        );
        let c = checked(text);
        assert_eq!(c.records, 5);
        assert_eq!(c.valid, 0);
        let got = messages(&c);
        for want in [
            "not valid JSON",
            "record is not a JSON object",
            "completion is missing",
            "prompt is empty",
            "completion is not a string",
            "conversations[1].from has unknown role",
            "conversations[2] is not an object",
            "conversations has no gpt turn",
        ] {
            assert!(
                got.iter().any(|m| m.contains(want)),
                "missing {want:?}: {got:?}"
            );
        }
    }

    #[test]
    fn offsets_and_cancel() {
        let text = "{\"messages\":[]}\n\n{\"messages\":[]}\n";
        let (_f, t) = buf(text.as_bytes());
        let mut ats = Vec::new();
        let c = check_lines(&t, &CancelToken::new(), None, |p| ats.push(p.at))
            .unwrap()
            .unwrap();
        assert_eq!(c.problems.len(), 2);
        assert_eq!(ats, [0, 17]);
        let cancel = CancelToken::new();
        cancel.cancel();
        let (_g, t) = buf(&b"{\n".repeat(5000));
        let c = check_lines(&t, &cancel, None, |_| {}).unwrap();
        assert!(c.is_none());
    }
}
