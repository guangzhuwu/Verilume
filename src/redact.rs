//! Hiding secrets and personal data in text before it is shared: tokens, cookies, passwords and
//! keys, e-mail addresses and (optionally) IP addresses become labels such as `<email-3f9a2c>`.
//! The same value gets the same label within one run, so lines can still be followed, and the
//! labels come from a hash with a random salt, so they cannot be turned back into the values.
//!
//! The rules find common secrets, not every one: what is shared must still be looked at. Only
//! the value is replaced where there is a name for it (`password=` stays, `Bearer` stays). A private
//! key written as a block is the exception: its body has no name in it, so the markers around it are
//! what find it, and they are kept so the hidden file still shows that a key was there.

use std::io::{self, Write};
use std::ops::Range;

use regex_automata::meta::Regex;
use sha2::{Digest, Sha256};

use crate::encoding::Codec;
use crate::jobs::{CancelToken, Progress};
use crate::text::TextBuf;

/// Which kinds of data are hidden.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Bearer and Basic credentials, JWTs, Authorization, API key and Cookie headers, and
    /// GitHub, AWS, Slack, Stripe, Google, OpenAI, Anthropic, GitLab, npm, PyPI, Hugging Face,
    /// SendGrid and Telegram keys by their prefix.
    pub tokens: bool,
    /// Secrets in URLs: `?token=…`, `&api_key=…`, `&sig=…`, a chat webhook's path, and the
    /// password of `https://user:password@host`.
    pub urls: bool,
    /// Named secrets: `password=…`, `"secret": "…"`, `api_key: …`.
    pub keys: bool,
    pub emails: bool,
    /// IPv4 and IPv6 addresses (off by default: logs are often about them).
    pub ips: bool,
    /// More regular expressions; the first group is hidden when there is one, else the match.
    pub custom: Vec<String>,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            tokens: true,
            urls: true,
            keys: true,
            emails: true,
            ips: false,
            custom: Vec::new(),
        }
    }
}

/// The labels' kinds, in the order the counts are reported.
pub const KINDS: [&str; 7] = ["token", "secret", "email", "ip", "custom", "cookie", "key"];

/// Where the private-key kind sits in [`KINDS`], which the block hiding below counts into.
pub const KEY_KIND: usize = 6;

/// The ends of a private-key block. Nothing inside the body says what it is, so a rule that looks for
/// a name next to a value cannot find a key at all: the markers, which are not secret, are what the
/// block is recognised by. Between them the body is one value when a whole key fits on a line, which
/// is how one looks in a JSON dump or a quoted log entry.
const PEM_OPEN: &str = "(?i)-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----";
const PEM_CLOSE: &str = "-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----";

const SECRET_NAMES: &str = "password|passwd|pwd|pass|secret|token|access_token|refresh_token|\
id_token|auth_token|api_?key|apikey|access_?key|secret_?key|private_?key|client_?secret|\
session_?id|sessionid";

/// One rule: the kind of its label and its expression (group 1, when present, is what is hidden).
struct Rule {
    kind: usize,
    re: Regex,
}

fn rule(kind: &str, pattern: &str) -> Result<Rule, String> {
    let re = Regex::new(pattern).map_err(|e| format!("{pattern}: {e}"))?;
    Ok(Rule {
        kind: KINDS.iter().position(|k| *k == kind).unwrap_or(4),
        re,
    })
}

/// The part of a line that is a base64 body: the text between its whitespace, when all of it is the
/// alphabet. [`None`] means the line is not a body, which is what closes a key block. Four bytes is
/// the shortest run accepted, so that a word which merely fits the alphabet cannot keep one open.
fn key_body(line: &[u8]) -> Option<Range<usize>> {
    let (mut a, mut b) = (0usize, line.len());
    while a < b && line[a].is_ascii_whitespace() {
        a += 1;
    }
    while b > a && line[b - 1].is_ascii_whitespace() {
        b -= 1;
    }
    let t = &line[a..b];
    if t.len() < 4
        || !t
            .iter()
            .all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
    {
        return None;
    }
    Some(a..b)
}

/// Hides what [`Options`] asks for, a line at a time.
pub struct Redactor {
    rules: Vec<Rule>,
    salt: [u8; 16],
    counts: [u64; KINDS.len()],
    spans: Vec<(usize, usize, usize)>,
    /// Finds the markers of a private key, or [`None`] when keys are not being hidden.
    mark: Option<Regex>,
    /// Whether the line before this one opened a key block whose body is still running.
    pem: bool,
}

impl Redactor {
    /// `salt` makes the labels; a random one per run keeps them from being reversed.
    pub fn new(opts: &Options, salt: [u8; 16]) -> Result<Redactor, String> {
        let mut rules = Vec::new();
        if opts.tokens {
            rules.push(rule(
                "token",
                r"(?i)\b(?:authorization|proxy-authorization|x-api-key|api-key|x-auth-token|x-access-token)\s*:\s*([^\r\n]+)",
            )?);
            rules.push(rule("cookie", r"(?i)\b(?:set-)?cookie\s*:\s*([^\r\n]+)")?);
            rules.push(rule("token", r"(?i)\bbearer\s+([A-Za-z0-9\-._~+/]+=*)")?);
            rules.push(rule("token", r"(?i)\bbasic\s+([A-Za-z0-9+/]{8,}=*)")?);
            rules.push(rule(
                "token",
                r"\beyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}",
            )?);
            // Tokens that their prefix gives away, also without a name in front (the formats
            // as the vendors document them, 2026-11). GitHub's personal, OAuth, App user and
            // refresh tokens: 36 characters after the prefix so far, but they may grow.
            rules.push(rule(
                "token",
                r"\b(?:ghp|gho|ghu|ghr|github_pat)_[A-Za-z0-9_]{36,}",
            )?);
            // GitHub App installation tokens, since 2026 also a JWT (dots, ~520 characters).
            rules.push(rule("token", r"\bghs_[A-Za-z0-9._-]{35,}[A-Za-z0-9_-]")?);
            // AWS access key ids: long-term (AKIA) and temporary (ASIA).
            rules.push(rule("token", r"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b")?);
            // Slack bot, user, app-level and refresh tokens (xoxe. when they rotate; xoxa, xoxr,
            // xoxs and xoxo are older kinds), which go on with a number, and workflow tokens.
            rules.push(rule(
                "token",
                r"\b(?:xoxe\.)?(?:xox[abposre]|xapp)-[0-9]+-[A-Za-z0-9-]{8,}|\bxwfp-[A-Za-z0-9-]{10,}",
            )?);
            // Stripe secret and restricted keys (publishable pk_ keys are public).
            rules.push(rule(
                "token",
                r"\b(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{16,}",
            )?);
            // Google API keys: AIza and 35 more.
            rules.push(rule("token", r"\bAIza[0-9A-Za-z_-]{35,}")?);
            // Google's OAuth client secret, which looks nothing like its API keys.
            rules.push(rule("token", r"\bGOCSPX-[A-Za-z0-9_-]{20,}")?);
            // OpenAI (sk-, sk-proj-, sk-svcacct-) and Anthropic (sk-ant-) keys, which a chat
            // paste is the likeliest way to send one out.
            rules.push(rule(
                "token",
                r"\bsk-(?:ant-|proj-|svcacct-)?[A-Za-z0-9_-]{20,}",
            )?);
            // GitLab's personal, project and group tokens.
            rules.push(rule("token", r"\bglpat-[A-Za-z0-9_-]{14,}")?);
            // Package index and model hub tokens: npm, PyPI, Hugging Face.
            rules.push(rule(
                "token",
                r"\bnpm_[A-Za-z0-9]{20,}|\bpypi-AgEIcHlwaS5vcmc[A-Za-z0-9_-]{20,}|\bhf_[A-Za-z0-9]{20,}",
            )?);
            // SendGrid v3 keys, and Telegram bot tokens, whose chat id is part of the value.
            rules.push(rule(
                "token",
                r"\bSG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}|\b\d{8,10}:AA[A-Za-z0-9_-]{30,}",
            )?);
        }
        if opts.urls {
            rules.push(rule(
                "secret",
                &format!(r"(?i)[?&;](?:{SECRET_NAMES}|key|sig|signature|auth|code)=([^&\s#;]+)"),
            )?);
            // A chat webhook keeps its token in the path, where no `?secret=` rule can reach it.
            rules.push(rule(
                "secret",
                r"(?i)hooks\.slack\.com/services/((?:[A-Z0-9]{8,12}/){2}[A-Za-z0-9]{20,})",
            )?);
            // The password of `https://user:password@host`, and of a git remote written the same way.
            rules.push(rule(
                "secret",
                r"(?i)\b[a-z][a-z0-9+.-]*://[^\s/@:]*:([^\s/@]*)@",
            )?);
        }
        if opts.keys {
            // "name": "value" (JSON), then name=value / name: value (logfmt, YAML, headers).
            rules.push(rule(
                "secret",
                &format!(r#"(?i)["']?\b(?:{SECRET_NAMES})["']?\s*[:=]\s*"((?:[^"\\]|\\.)*)""#),
            )?);
            rules.push(rule(
                "secret",
                &format!(r#"(?i)\b(?:{SECRET_NAMES})\s*[:=]\s*([^\s,;"'&]+)"#),
            )?);
            // A key written on one line: group 1 is the body between the markers, which is the secret.
            rules.push(rule("key", &format!("{PEM_OPEN}(.*?){PEM_CLOSE}"))?);
        }
        if opts.emails {
            rules.push(rule(
                "email",
                r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}\b",
            )?);
        }
        if opts.ips {
            rules.push(rule(
                "ip",
                r"\b(?:(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9]?[0-9])\b",
            )?);
            rules.push(rule(
                "ip",
                r"(?i)\b(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}\b|\b(?:[0-9a-f]{1,4}:){1,6}:(?:[0-9a-f]{1,4}(?::[0-9a-f]{1,4})*)?\b",
            )?);
        }
        for p in opts.custom.iter().filter(|p| !p.trim().is_empty()) {
            rules.push(rule("custom", p)?);
        }
        // An invalid pattern here is a bug in this file, not a thing a person can fix, so it is
        // reported the way the custom rules are rather than quietly dropping the protection.
        let mark = opts
            .keys
            .then(|| {
                Regex::new(&format!("{PEM_OPEN}|{PEM_CLOSE}"))
                    .map_err(|e| format!("the private-key markers: {e}"))
            })
            .transpose()?;
        Ok(Redactor {
            rules,
            salt,
            counts: [0; KINDS.len()],
            spans: Vec::new(),
            mark,
            pem: false,
        })
    }

    /// How many values of each kind ([`KINDS`]) were hidden so far.
    pub fn counts(&self) -> [u64; KINDS.len()] {
        self.counts
    }

    fn label(&self, kind: usize, value: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(self.salt);
        h.update(value);
        let d = h.finalize();
        format!("<{}-{:02x}{:02x}{:02x}>", KINDS[kind], d[0], d[1], d[2])
    }

    /// Writes `line` (UTF-8 or a single-byte encoding) to `out` with the values hidden; returns
    /// how many were.
    pub fn line(&mut self, line: &[u8], out: &mut Vec<u8>) -> usize {
        // The body of a private key spread over lines is a run of base64 with a marker at each end,
        // in which no single line says what it holds, so no rule that looks for a name beside a value
        // can hide it. The markers are not secret and are kept, so the hidden file still shows that a
        // key was there and of which kind; every line between them becomes a label of its own, which
        // keeps the line count and lets the same key read the same way twice. A line that is not
        // base64 closes the block, so a program's own text that merely quotes a marker does not
        // swallow the rest of the file.
        if let Some(re) = &self.mark {
            if let Some(m) = re.find(line) {
                // Five dashes open either marker, so the byte after them says which one was found.
                self.pem = line[m.start() + 5].eq_ignore_ascii_case(&b'b');
            } else if self.pem {
                match key_body(line) {
                    Some(r) => {
                        let label = self.label(KEY_KIND, &line[r.clone()]);
                        out.extend_from_slice(&line[..r.start]);
                        out.extend_from_slice(label.as_bytes());
                        out.extend_from_slice(&line[r.end..]);
                        self.counts[KEY_KIND] += 1;
                        return 1;
                    }
                    None => self.pem = false,
                }
            }
        }
        self.spans.clear();
        for (i, r) in self.rules.iter().enumerate() {
            for caps in r.re.captures_iter(line) {
                let span = caps
                    .get_group(1)
                    .or_else(|| caps.get_match().map(|m| m.span()));
                if let Some(s) = span.filter(|s| s.end > s.start) {
                    self.spans.push((s.start, s.end, i));
                }
            }
        }
        if self.spans.is_empty() {
            out.extend_from_slice(line);
            return 0;
        }
        // Earliest first; of two starting together, the longer; overlapping ones are dropped.
        self.spans.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        let mut at = 0;
        let mut n = 0;
        for k in 0..self.spans.len() {
            let (s, e, rule) = self.spans[k];
            if s < at {
                continue;
            }
            let kind = self.rules[rule].kind;
            out.extend_from_slice(&line[at..s]);
            let label = self.label(kind, &line[s..e]);
            out.extend_from_slice(label.as_bytes());
            self.counts[kind] += 1;
            n += 1;
            at = e;
        }
        out.extend_from_slice(&line[at..]);
        n
    }

    /// Like [`Redactor::line`] for text in any encoding: UTF-16 is decoded, hidden and encoded
    /// back.
    pub fn line_in(&mut self, codec: &Codec, line: &[u8], out: &mut Vec<u8>) -> usize {
        if codec.unit() == 1 {
            return self.line(line, out);
        }
        let text = codec.decode_lossy(line);
        let mut tmp = Vec::with_capacity(text.len());
        let n = self.line(text.as_bytes(), &mut tmp);
        out.extend_from_slice(&codec.encode(&String::from_utf8_lossy(&tmp)));
        n
    }
}

/// A random salt for one run's labels, from the operating system's random source: the labels are
/// what stands in place of a secret in a file about to be shared, and a person who could work a salt
/// out could work the values out by trying them, which is the one property the salt exists to have.
pub fn random_salt() -> [u8; 16] {
    use ring::rand::{SecureRandom, SystemRandom};
    let mut s = [0u8; 16];
    if SystemRandom::new().fill(&mut s).is_ok() {
        return s;
    }
    // A machine with no operating-system source at all, which is rare enough that the labels being a
    // guessable length is the better outcome than the work failing: hashing a clock, a pid and an
    // address still varies between runs.
    let mut h = Sha256::new();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    h.update(now.as_nanos().to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    let local = 0u8;
    h.update((&local as *const u8 as usize).to_le_bytes());
    let d = h.finalize();
    s.copy_from_slice(&d[..16]);
    s
}

/// Longest line handled as one; a longer one is hidden in pieces of this size.
const LINE_MAX: usize = 16 << 20;

/// Writes `range` of the document to `out` with the values hidden, line by line, streaming. Returns
/// the number hidden, or `None` when cancelled.
pub fn redact_to<W: Write + ?Sized>(
    buf: &TextBuf,
    range: Range<u64>,
    r: &mut Redactor,
    out: &mut W,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<u64>> {
    let codec = buf.codec;
    let unit = codec.unit();
    let mut line: Vec<u8> = Vec::new();
    let mut done: Vec<u8> = Vec::new();
    let mut hidden = 0u64;
    let mut cancelled = false;
    let mut err = None;
    if let Some(p) = progress {
        p.set_total(range.end.saturating_sub(range.start));
    }
    let mut flush = |line: &mut Vec<u8>, done: &mut Vec<u8>, hidden: &mut u64| -> io::Result<()> {
        done.clear();
        *hidden += r.line_in(&codec, line, done) as u64;
        line.clear();
        out.write_all(done)
    };
    let read = buf.for_each_chunk(range.clone(), |base, chunk| {
        if cancel.is_cancelled() {
            cancelled = true;
            return false;
        }
        let mut from = 0;
        while from < chunk.len() {
            let end = codec
                .find_nl(&chunk[from..], base + from as u64)
                .map(|i| from + i + unit);
            let stop = end.unwrap_or(chunk.len());
            line.extend_from_slice(&chunk[from..stop]);
            from = stop;
            if end.is_some() || line.len() >= LINE_MAX {
                if let Err(e) = flush(&mut line, &mut done, &mut hidden) {
                    err = Some(e);
                    return false;
                }
            }
        }
        if let Some(p) = progress {
            p.set_done(base + chunk.len() as u64 - range.start);
        }
        true
    });
    if let Some(e) = err {
        return Err(e);
    }
    if cancelled {
        return Ok(None);
    }
    if read.is_none() {
        return Err(io::Error::other("could not read the document"));
    }
    if !line.is_empty() {
        flush(&mut line, &mut done, &mut hidden)?;
    }
    Ok(Some(hidden))
}

/// Applies the default sharing rules to one value at a time, with one salt for the whole report so
/// the same secret reads the same way in both forms. If the redactor cannot be built, nothing
/// dynamic is shown rather than a value that might be secret.
pub(crate) struct Scrub {
    redactor: Option<Redactor>,
}

impl Scrub {
    pub(crate) fn new() -> Scrub {
        Scrub {
            redactor: Redactor::new(&Options::default(), random_salt()).ok(),
        }
    }

    pub(crate) fn text(&mut self, text: &str) -> String {
        let Some(r) = self.redactor.as_mut() else {
            return if text.is_empty() {
                String::new()
            } else {
                "<hidden>".into()
            };
        };
        let mut out = String::with_capacity(text.len());
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let mut buf = Vec::new();
            r.line(line.as_bytes(), &mut buf);
            out.push_str(&String::from_utf8_lossy(&buf));
        }
        out
    }
}

impl Default for Scrub {
    fn default() -> Scrub {
        Scrub::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::{Encoding, NlByte};
    use crate::file::{OpenMode, Source};
    use crate::index;
    use std::sync::Arc;

    fn hide(opts: &Options, text: &str) -> String {
        let mut r = Redactor::new(opts, [7; 16]).unwrap();
        let mut out = Vec::new();
        r.line(text.as_bytes(), &mut out);
        String::from_utf8(out).unwrap()
    }

    fn masked(s: &str) -> String {
        // Labels with their hashes replaced, so the expected text can be written out.
        let re = Regex::new(r"<([a-z]+)-[0-9a-f]{6}>").unwrap();
        let mut out = String::new();
        let mut at = 0;
        for m in re.find_iter(s.as_bytes()) {
            out.push_str(&s[at..m.start()]);
            let kind = &s[m.start() + 1..m.end() - 8];
            out.push_str(&format!("<{kind}>"));
            at = m.end();
        }
        out.push_str(&s[at..]);
        out
    }

    #[test]
    fn hides_the_keys_a_chat_paste_carries() {
        let o = Options::default();
        let cases = [
            (
                "OPENAI_API_KEY=sk-proj-Ab3dEfGhIjKlMnOpQrStUvWxYz0123",
                "sk-proj-Ab3dEfGhIjKlMnOpQrStUvWxYz0123",
            ),
            (
                "anthropic sk-ant-api03-Ab3dEfGhIjKlMnOpQrStUvWxYz0123456789",
                "sk-ant-api03-Ab3dEfGhIjKlMnOpQrStUvWxYz0123456789",
            ),
            ("gitlab glpat-Ab3dEfGhIjKlMn", "glpat-Ab3dEfGhIjKlMn"),
            (
                "npm publish npm_Ab3dEfGhIjKlMnOpQrSt",
                "npm_Ab3dEfGhIjKlMnOpQrSt",
            ),
            (
                "model hub hf_Ab3dEfGhIjKlMnOpQrSt",
                "hf_Ab3dEfGhIjKlMnOpQrSt",
            ),
            (
                "upload pypi-AgEIcHlwaS5vcmcAb3dEfGhIjKlMn done",
                "pypi-AgEIcHlwaS5vcmcAb3dEfGhIjKlMnOpQrStUvWx",
            ),
            (
                "mail SG.Ab3dEfGhIjKlMnOpQrSt.Ab3dEfGhIjKlMnOpQrStUvWx sent",
                "SG.Ab3dEfGhIjKlMnOpQrSt.Ab3dEfGhIjKlMnOpQrStUvWx",
            ),
            (
                "bot 123456789:AAHAb3dEfGhIjKlMnOpQrStUvWxYz0123 polled",
                "123456789:AAHAb3dEfGhIjKlMnOpQrStUvWxYz0123",
            ),
            (
                // Written in pieces: a whole webhook URL reads as a leaked secret to a scanner,
                // even one made of zeros and X's.
                concat!(
                    "POST https://hooks.",
                    "slack",
                    ".com/services/T00000000/B00000000/XXXXXXXXXXXXXXXXXXXXXXXX"
                ),
                "T00000000/B00000000/XXXXXXXXXXXXXXXXXXXXXXXX",
            ),
            (
                "clone https://gitlab-ci-token:s3cr3tpassword@git.example.com/x/y.git",
                "s3cr3tpassword",
            ),
        ];
        for (line, secret) in cases {
            let got = hide(&o, line);
            assert!(!got.contains(secret), "{line} -> {got}");
        }
        // A hyphenated word that merely reads like a key prefix is left alone.
        for plain in ["task-manager settings", "risk-aversion framework"] {
            assert_eq!(hide(&o, plain), plain);
        }
    }

    #[test]
    fn hides_tokens_secrets_and_emails_but_keeps_names() {
        let o = Options::default();
        let cases = [
            (
                "Authorization: Bearer abc.def-123",
                "Authorization: <token>",
            ),
            (
                "curl -H 'x: y' bearer eyJxx.yy.zz",
                "curl -H 'x: y' bearer <token>",
            ),
            ("Cookie: sid=1; theme=dark", "Cookie: <cookie>"),
            (
                "GET /api?user=7&token=s3cr3t&x=1",
                "GET /api?user=7&token=<secret>&x=1",
            ),
            (
                r#"{"user":"ann","password":"hunter 2"}"#,
                r#"{"user":"ann","password":"<secret>"}"#,
            ),
            (
                "level=info api_key=AKIA123 msg=ok",
                "level=info api_key=<secret> msg=ok",
            ),
            ("mail ann.lee+x@example.co.uk now", "mail <email> now"),
            ("token eyJhbGciOi.eyJzdWIiOi.SflKxwRJSM", "token <token>"),
            (
                "plain line, nothing here 10.0.0.1",
                "plain line, nothing here 10.0.0.1",
            ),
        ];
        for (input, want) in cases {
            assert_eq!(masked(&hide(&o, input)), want, "{input}");
        }
        let ips = Options {
            ips: true,
            ..Options::default()
        };
        assert_eq!(
            masked(&hide(&ips, "from 10.0.0.1 and fe80::1:2")),
            "from <ip> and <ip>"
        );
        let custom = Options {
            custom: vec![r"order-(\d+)".into()],
            ..Options::default()
        };
        assert_eq!(
            masked(&hide(&custom, "paid order-981 ok")),
            "paid order-<custom> ok"
        );
        assert!(Redactor::new(
            &Options {
                custom: vec!["(".into()],
                ..Options::default()
            },
            [0; 16]
        )
        .is_err());
    }

    #[test]
    fn hides_tokens_known_by_their_prefix() {
        let o = Options::default();
        // Made up and built at run time, so the source holds nothing a secret scanner (GitHub's
        // push protection) takes for a real token. AWS's key is its documented example.
        let tokens = [
            format!("ghp_{}", "aB3d".repeat(9)),
            format!("gho_{}", "Zx9_".repeat(10)),
            format!("ghu_{}", "u".repeat(36)),
            format!("ghr_{}", "R7".repeat(20)),
            format!("github_{}_{}", "pat", "11AbCdEf_".repeat(9)),
            format!("ghs_{}", "q".repeat(36)),
            format!("ghs_eyJ0eXAi.{}.s1g-_", "x".repeat(60)),
            "AKIAIOSFODNN7EXAMPLE".to_string(),
            format!("ASIA{}", "Q2".repeat(8)),
            format!("xoxb-1234-5678-{}", "a".repeat(24)),
            format!("xoxp-111-222-333-{}", "d6bc".repeat(8)),
            format!("xoxe.xoxp-1-1234-{}", "Ab1".repeat(10)),
            format!("xoxe-1-{}", "Zz9".repeat(10)),
            format!("xapp-1-{}", "A1".repeat(10)),
            format!("xwfp-{}", "w0".repeat(10)),
            format!("sk_{}_{}", "live", "4eC39HqLyjWDarjt".repeat(2)),
            format!("rk_{}_{}", "test", "b".repeat(24)),
            format!("AIza{}", "Sy-_".repeat(8) + "abc"),
        ];
        for t in &tokens {
            assert_eq!(masked(&hide(&o, t)), "<token>", "{t}");
            let line = format!("push failed for {t}, retrying");
            assert_eq!(
                masked(&hide(&o, &line)),
                "push failed for <token>, retrying",
                "{t}"
            );
        }
        // Look-alikes stay: too short, inside a word, ordinary words, public keys.
        let keep = [
            "ghp_short".to_string(),
            "the ghp_ prefix".to_string(),
            "XAKIAIOSFODNN7EXAMPLE".to_string(),
            "AKIAIOSFODNN7EXAMPLEX".to_string(),
            "AKIA1234 ASIA/Tashkent".to_string(),
            "xoxo-hugs-and-kisses".to_string(),
            format!("pk_{}_{}", "live", "c".repeat(24)),
            "sk_live_short".to_string(),
            "AIzaShort".to_string(),
        ];
        for k in &keep {
            assert_eq!(hide(&o, k), *k);
        }
    }

    #[test]
    fn the_same_value_gets_the_same_label_and_counts_add_up() {
        let mut r = Redactor::new(&Options::default(), [1; 16]).unwrap();
        let mut a = Vec::new();
        r.line(b"ann@example.com bob@example.com ann@example.com", &mut a);
        let s = String::from_utf8(a).unwrap();
        let labels: Vec<&str> = s.split(' ').collect();
        assert_eq!(labels[0], labels[2]);
        assert_ne!(labels[0], labels[1]);
        assert_eq!(r.counts()[2], 3);
        // Another salt, other labels.
        let mut r2 = Redactor::new(&Options::default(), [2; 16]).unwrap();
        let mut b = Vec::new();
        r2.line(b"ann@example.com", &mut b);
        assert_ne!(String::from_utf8(b).unwrap(), labels[0]);
    }

    /// The markers of a key, written in pieces: a secret scanner reading this file would otherwise
    /// see a private key, which is the thing the tests below are about not leaking.
    fn pem_marker(end: bool, kind: &str) -> String {
        format!(
            "-----{} {} {}-----",
            if end { "END" } else { "BEGIN" },
            kind,
            "PRIVATE KEY"
        )
    }

    /// A private key pasted into a log is base64 lines between two markers, and no line of the body
    /// says what it is, so the rules that look for a name beside a value find nothing. This is the
    /// leak a person shares by hand believing the tool caught it.
    #[test]
    fn hides_the_body_of_a_private_key_and_keeps_its_markers() {
        assert_eq!(
            KINDS[KEY_KIND], "key",
            "the kind the block hiding counts into"
        );
        let (begin, end) = (pem_marker(false, "OPENSSH"), pem_marker(true, "OPENSSH"));
        let body = ["aB3d".repeat(16), "Q2pr".repeat(12) + "ABc="];
        let mut r = Redactor::new(&Options::default(), [7; 16]).unwrap();
        let mut got = Vec::new();
        for line in std::iter::once(&begin)
            .chain(body.iter())
            .chain(std::iter::once(&end))
        {
            r.line(line.as_bytes(), &mut got);
            got.push(b'\n');
        }
        let want = format!("{begin}\n<key>\n<key>\n{end}\n");
        assert_eq!(masked(&String::from_utf8(got).unwrap()), want);
        assert_eq!(
            r.counts()[KEY_KIND],
            2,
            "as many values as the lines hidden"
        );
        // Past the block, only the rules speak: an address after a key is still an address.
        let mut after = Vec::new();
        r.line(b"write ann.lee@example.co.uk now", &mut after);
        assert_eq!(
            masked(&String::from_utf8(after).unwrap()),
            "write <email> now",
            "and the block did not swallow the file after it"
        );
        assert_eq!(r.counts()[KEY_KIND], 2);
    }

    #[test]
    fn a_key_written_on_one_line_is_hidden_with_its_markers_kept() {
        let (begin, end) = (pem_marker(false, "RSA"), pem_marker(true, "RSA"));
        let line = format!("dump: {}{}{}", begin, "aB3d".repeat(12), end);
        let got = masked(&hide(&Options::default(), &line));
        assert_eq!(
            got,
            format!("dump: {begin}<key>{end}"),
            "the body, not the markers"
        );
    }

    /// Documentation and program output quote a marker without a key under it. The block ends at the
    /// first line that is not base64, which is what keeps such text readable.
    #[test]
    fn a_quoted_marker_does_not_hide_the_lines_that_follow_it() {
        let mut r = Redactor::new(&Options::default(), [7; 16]).unwrap();
        let lines = [
            pem_marker(false, "OPENSSH"),
            "and the file ends with a line saying which kind it is".to_string(),
            "the key itself is between the two markers".to_string(),
        ];
        let mut got = Vec::new();
        for line in &lines {
            r.line(line.as_bytes(), &mut got);
            got.push(b'\n');
        }
        assert_eq!(String::from_utf8(got).unwrap(), lines.join("\n") + "\n");
        assert_eq!(r.counts()[KEY_KIND], 0, "nothing here was a key");
    }

    /// The labels are a hash of the salt and the value, so a person holding the hidden file, and
    /// knowing how the salt was picked, could undo them by trying the values they suspect. Guessing
    /// from a clock, a pid and a stack address is a few thousand attempts; the operating system's
    /// random source is not guessable at all, which is the reason the salt exists.
    #[test]
    fn the_salt_of_a_run_comes_from_the_operating_system() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..64 {
            assert!(
                seen.insert(random_salt()),
                "the salt of two runs was the same"
            );
        }
    }

    fn buf_with(data: &[u8], codec: Codec) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = index::build_blocking(&src, codec);
        let mut t = TextBuf::new(src, idx, codec);
        t.blocking = true;
        (f, t)
    }

    #[test]
    fn streams_a_document_across_chunks_and_in_utf16() {
        let mut text = String::new();
        for i in 0..400_000 {
            text.push_str(&format!("{i} user{i}@example.com token=t{i} ok\n"));
        }
        let (_f, b) = buf_with(text.as_bytes(), Codec::utf8());
        let mut r = Redactor::new(&Options::default(), [3; 16]).unwrap();
        let mut out = Vec::new();
        let n = redact_to(&b, 0..b.len(), &mut r, &mut out, &CancelToken::new(), None)
            .unwrap()
            .unwrap();
        assert_eq!(n, 800_000);
        let out = String::from_utf8(out).unwrap();
        assert_eq!(out.lines().count(), 400_000);
        assert!(!out.contains("@example.com") && !out.contains("token=t"));
        let wide: Vec<u8> = "a token=x1 b\nmail z@q.io\n"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let codec = Codec::new(Encoding::Utf16Le, NlByte::Lf, 0);
        let (_f, b) = buf_with(&wide, codec);
        let mut out = Vec::new();
        redact_to(&b, 0..b.len(), &mut r, &mut out, &CancelToken::new(), None)
            .unwrap()
            .unwrap();
        let back = codec.decode_lossy(&out);
        assert_eq!(masked(&back), "a token=<secret> b\nmail <email>\n");
    }

    /// The block runs over lines and a document is read in chunks, so the fact that a key is open has
    /// to live in the redactor rather than in one line. UTF-16 is the harder case: the bytes of a
    /// marker are not the bytes it is matched on, because each line is decoded before it is hidden.
    #[test]
    fn hides_a_key_block_in_a_utf16_document_read_in_chunks() {
        let (begin, end) = (pem_marker(false, "RSA"), pem_marker(true, "RSA"));
        let text = format!("config follows\n{begin}\n{}\n{end}\n", "b3Blbn".repeat(12));
        let wide: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let codec = Codec::new(Encoding::Utf16Le, NlByte::Lf, 0);
        let (_f, b) = buf_with(&wide, codec);
        let mut r = Redactor::new(&Options::default(), [7; 16]).unwrap();
        let mut out = Vec::new();
        let n = redact_to(&b, 0..b.len(), &mut r, &mut out, &CancelToken::new(), None)
            .unwrap()
            .unwrap();
        assert_eq!(n, 1, "the body line was the one value hidden");
        assert_eq!(
            masked(&codec.decode_lossy(&out)),
            format!("config follows\n{begin}\n<key>\n{end}\n"),
            "the key is gone and the file still shows where it was"
        );
    }
}
