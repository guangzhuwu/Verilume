//! Patch proposals: corrections an agent suggests, kept as files beside the workspace until a
//! person previews and applies them through the ordinary repair window. A proposal never touches a
//! records file; it only adds two new files under the root's `.verilume/proposals` folder, and
//! dismissing one renames those files rather than deleting them.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

pub const KIND: &str = "verilume.proposal";
pub const VERSION: u32 = 1;
pub const APPLICATION_KIND: &str = "verilume.proposal-application";
pub const APPLICATION_VERSION: u32 = 1;
pub const DIR: &str = ".verilume/proposals";
pub const DEFAULT_KEY: &str = "id";
pub const MAX_PATCH_BYTES: usize = 1024 * 1024;
pub const MAX_REASON: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub version: u32,
    pub id: String,
    pub target: String,
    pub key: Vec<String>,
    #[serde(default)]
    pub reason: String,
    pub created: String,
    pub patch: String,
    pub rows: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Pending,
    Applied,
    Dismissed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub at: String,
    pub ledger: Option<String>,
    pub undone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(flatten)]
    pub proposal: Proposal,
    pub state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<Applied>,
}

impl std::ops::Deref for Entry {
    type Target = Proposal;

    fn deref(&self) -> &Proposal {
        &self.proposal
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub pending: usize,
    pub applied: usize,
    pub dismissed: usize,
    pub undone: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct Listing {
    pub proposals: Vec<Entry>,
    pub problems: Vec<String>,
    pub counts: Counts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplicationRecord {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub version: u32,
    pub id: String,
    pub target: String,
    pub rows: usize,
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ledger: Option<String>,
}

pub fn create(
    root: &Path,
    target: &str,
    key: &[String],
    patch: &str,
    reason: &str,
) -> Result<Proposal, String> {
    create_at(root, target, key, patch, reason, SystemTime::now())
}

pub fn create_at(
    root: &Path,
    target: &str,
    key: &[String],
    patch: &str,
    reason: &str,
    now: SystemTime,
) -> Result<Proposal, String> {
    let root_real = canonical_root(root)?;
    let target_rel = relative_target(&root_real, target)?;
    let key = normalize_key(key);
    let lines = patch_lines(patch, &key)?;
    let reason = reason.trim();
    if reason.chars().count() > MAX_REASON {
        return Err(format!("the reason has more than {MAX_REASON} characters"));
    }
    let dir = ensure_dir(&root_real)?;
    let created = crate::case::utc_text(now);
    let stamp: String = created
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let base = format!("p-{stamp}");
    let mut n = 0u32;
    let (id, patch_name, mut patch_file) = loop {
        let id = if n == 0 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        let patch_name = format!("{id}.patch.jsonl");
        let meta = dir.join(format!("{id}.proposal.json"));
        let patch_path = dir.join(&patch_name);
        if meta.exists()
            || patch_path.exists()
            || dir.join(format!("{id}.proposal.dismissed")).exists()
            || dir.join(format!("{id}.patch.dismissed")).exists()
            || dir.join(format!("{id}.applied.json")).exists()
        {
            n += 1;
            continue;
        }
        match crate::decompress::create_new_guarded(&patch_path, 8 << 20) {
            Ok(writer) => break (id, patch_name, writer),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                n += 1;
                continue;
            }
            Err(e) => {
                return Err(format!(
                    "“{}” could not be created: {e}",
                    patch_path.display()
                ))
            }
        }
    };
    let body = format!("{}\n", lines.join("\n"));
    if let Err(e) = patch_file
        .write_all(body.as_bytes())
        .and_then(|_| patch_file.flush())
    {
        drop(patch_file);
        let _ = fs::remove_file(dir.join(&patch_name));
        return Err(format!("the patch could not be written: {e}"));
    }
    drop(patch_file);
    let p = Proposal {
        kind: KIND.to_string(),
        version: VERSION,
        id,
        target: target_rel,
        key,
        reason: reason.to_string(),
        created,
        patch: patch_name,
        rows: lines.len(),
    };
    let meta_path = dir.join(format!("{}.proposal.json", p.id));
    let text = serde_json::to_string_pretty(&p)
        .map_err(|e| format!("the proposal could not be written: {e}"))?;
    let meta_file = crate::decompress::create_new_guarded(&meta_path, 8 << 10);
    let mut meta_file = match meta_file {
        Ok(f) => f,
        Err(e) => {
            let _ = fs::remove_file(dir.join(&p.patch));
            return Err(format!(
                "“{}” could not be created: {e}",
                meta_path.display()
            ));
        }
    };
    if let Err(e) = meta_file
        .write_all(text.as_bytes())
        .and_then(|_| meta_file.write_all(b"\n"))
        .and_then(|_| meta_file.flush())
    {
        drop(meta_file);
        let _ = fs::remove_file(&meta_path);
        let _ = fs::remove_file(dir.join(&p.patch));
        return Err(format!("the proposal could not be written: {e}"));
    }
    Ok(p)
}

pub fn list(root: &Path) -> Result<Listing, String> {
    let root_real = canonical_root(root)?;
    let Some(dir) = existing_dir(&root_real)? else {
        return Ok(Listing::default());
    };
    let mut names: Vec<String> = Vec::new();
    let read = fs::read_dir(&dir).map_err(|e| format!("“{}”: {e}", dir.display()))?;
    for e in read.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".proposal.json") || name.ends_with(".proposal.dismissed") {
            names.push(name);
        }
    }
    names.sort();
    let mut out = Listing::default();
    for name in names {
        let dismissed = name.ends_with(".proposal.dismissed");
        let path = dir.join(&name);
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_file() => m,
            Ok(_) => {
                out.problems.push(format!("{name}: not a regular file"));
                continue;
            }
            Err(e) => {
                out.problems.push(format!("{name}: {e}"));
                continue;
            }
        };
        if meta.len() > 64 * 1024 {
            out.problems
                .push(format!("{name}: the proposal is larger than 64 KiB"));
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                out.problems.push(format!("{name}: {e}"));
                continue;
            }
        };
        let p: Proposal = match serde_json::from_str(&text) {
            Ok(p) => p,
            Err(e) => {
                out.problems.push(format!("{name}: {e}"));
                continue;
            }
        };
        if let Err(e) = valid_meta(&root_real, &dir, &name, &p, dismissed) {
            out.problems.push(format!("{name}: {e}"));
            continue;
        }
        let patch = if dismissed {
            dir.join(format!("{}.patch.dismissed", p.id))
        } else {
            dir.join(&p.patch)
        };
        let applied = read_application(&dir, &p, &mut out.problems).map(|record| {
            let undone = !target_satisfies(&root_real, &p, &patch);
            Applied {
                at: record.at,
                ledger: record.ledger,
                undone,
            }
        });
        let state = if dismissed {
            State::Dismissed
        } else if applied.as_ref().is_some_and(|a| !a.undone) {
            State::Applied
        } else {
            State::Pending
        };
        out.proposals.push(Entry {
            proposal: p,
            state,
            applied,
        });
    }
    out.proposals.sort_by(|a, b| b.id.cmp(&a.id));
    for entry in &out.proposals {
        match entry.state {
            State::Pending => {
                out.counts.pending += 1;
                if entry.applied.as_ref().is_some_and(|a| a.undone) {
                    out.counts.undone += 1;
                }
            }
            State::Applied => out.counts.applied += 1,
            State::Dismissed => out.counts.dismissed += 1,
        }
    }
    Ok(out)
}

pub fn mark_applied(
    root: &Path,
    id: &str,
    target: &Path,
    ledger: &Path,
) -> Result<PathBuf, String> {
    mark_applied_at(root, id, target, ledger, SystemTime::now())
}

pub fn mark_applied_at(
    root: &Path,
    id: &str,
    target: &Path,
    ledger: &Path,
    now: SystemTime,
) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err(format!("no proposal {id}"));
    }
    let root_real = canonical_root(root)?;
    let Some(dir) = existing_dir(&root_real)? else {
        return Err(format!("no proposal {id}"));
    };
    let meta = dir.join(format!("{id}.proposal.json"));
    match fs::symlink_metadata(&meta) {
        Ok(m) if m.file_type().is_file() => {}
        _ => return Err(format!("no proposal {id}")),
    }
    let text = fs::read_to_string(&meta).map_err(|e| format!("{id}: {e}"))?;
    let p: Proposal = serde_json::from_str(&text).map_err(|e| format!("{id}: {e}"))?;
    if let Err(e) = valid_listed(&root_real, &dir, &format!("{id}.proposal.json"), &p) {
        return Err(format!("{id}: {e}"));
    }
    let want = fs::canonicalize(p.target_path(&root_real))
        .map_err(|e| format!("the target “{}” cannot be resolved: {e}", p.target))?;
    let got = fs::canonicalize(target)
        .map_err(|e| format!("the target “{}” cannot be resolved: {e}", target.display()))?;
    if want != got {
        return Err(format!(
            "the target “{}” is not the proposal's target",
            target.display()
        ));
    }
    let record = ApplicationRecord {
        kind: APPLICATION_KIND.to_string(),
        version: APPLICATION_VERSION,
        id: p.id.clone(),
        target: p.target.clone(),
        rows: p.rows,
        at: crate::case::utc_text(now),
        ledger: relative_ledger(&root_real, ledger),
    };
    let mut body = serde_json::to_string_pretty(&record)
        .map_err(|e| format!("the application record could not be written: {e}"))?;
    body.push('\n');
    let out = dir.join(format!("{}.applied.json", p.id));
    match fs::symlink_metadata(&out) {
        Ok(m) if m.file_type().is_file() => {}
        Ok(_) => {
            return Err(format!(
                "“{}” is not a regular file",
                out.file_name().unwrap_or_default().to_string_lossy()
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("“{}”: {e}", out.display())),
    }
    write_atomic(&out, body.as_bytes())
        .map_err(|e| format!("“{}” could not be written: {e}", out.display()))?;
    Ok(out)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let r = (|| {
        let mut f = crate::decompress::create_new_guarded(&tmp, 16 << 10)?;
        f.write_all(bytes)?;
        f.flush()?;
        f.inner().get_ref().sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

fn relative_ledger(root: &Path, ledger: &Path) -> Option<String> {
    if ledger.as_os_str().is_empty() {
        return None;
    }
    let real = fs::canonicalize(ledger).ok()?;
    let rel = real.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for c in rel.components() {
        match c {
            std::path::Component::Normal(s) => parts.push(s.to_str()?.to_string()),
            _ => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}

fn read_application(
    dir: &Path,
    p: &Proposal,
    problems: &mut Vec<String>,
) -> Option<ApplicationRecord> {
    let name = format!("{}.applied.json", p.id);
    let path = dir.join(&name);
    let meta = match fs::symlink_metadata(&path) {
        Ok(m) if m.file_type().is_file() => m,
        Ok(_) => {
            problems.push(format!("{name}: not a regular file"));
            return None;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            problems.push(format!("{name}: {e}"));
            return None;
        }
    };
    if meta.len() > 64 * 1024 {
        problems.push(format!(
            "{name}: the application record is larger than 64 KiB"
        ));
        return None;
    }
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            problems.push(format!("{name}: {e}"));
            return None;
        }
    };
    let record: ApplicationRecord = match serde_json::from_str(&text) {
        Ok(r) => r,
        Err(e) => {
            problems.push(format!("{name}: {e}"));
            return None;
        }
    };
    if let Err(e) = valid_application(p, &record) {
        problems.push(format!("{name}: {e}"));
        return None;
    }
    Some(record)
}

fn valid_application(p: &Proposal, r: &ApplicationRecord) -> Result<(), String> {
    if r.kind != APPLICATION_KIND {
        return Err("not a proposal application record".into());
    }
    if r.version != APPLICATION_VERSION {
        return Err(format!("version {} is not supported", r.version));
    }
    if r.id != p.id {
        return Err("the id does not match the proposal".into());
    }
    if r.target != p.target {
        return Err("the target does not match the proposal".into());
    }
    if r.rows != p.rows {
        return Err("the rows do not match the proposal".into());
    }
    if r.at.trim().is_empty() {
        return Err("the applied time is empty".into());
    }
    if let Some(ledger) = &r.ledger {
        if !relative_ok(ledger) || ledger.contains('\\') {
            return Err(format!("the ledger “{ledger}” is not a relative path"));
        }
    }
    Ok(())
}

fn target_satisfies(root: &Path, p: &Proposal, patch: &Path) -> bool {
    let Ok(fixes) = crate::repair::load(patch, &p.key) else {
        return false;
    };
    let target = p.target_path(root);
    match crate::repair::verify(&target, &fixes, &p.key, crate::repair::Rule::default()) {
        Ok(check) => check.is_ok(),
        Err(_) => false,
    }
}

pub fn dismiss(root: &Path, id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err(format!("no proposal {id}"));
    }
    let root_real = canonical_root(root)?;
    let Some(dir) = existing_dir(&root_real)? else {
        return Err(format!("no proposal {id}"));
    };
    let meta = dir.join(format!("{id}.proposal.json"));
    match fs::symlink_metadata(&meta) {
        Ok(m) if m.file_type().is_file() => {}
        _ => return Err(format!("no proposal {id}")),
    }
    let text = fs::read_to_string(&meta).map_err(|e| format!("{id}: {e}"))?;
    let p: Proposal = serde_json::from_str(&text).map_err(|e| format!("{id}: {e}"))?;
    if let Err(e) = valid_listed(&root_real, &dir, &format!("{id}.proposal.json"), &p) {
        return Err(format!("{id}: {e}"));
    }
    let patch = dir.join(&p.patch);
    let meta_gone = dir.join(format!("{id}.proposal.dismissed"));
    let patch_gone = dir.join(format!("{id}.patch.dismissed"));
    if meta_gone.exists() || patch_gone.exists() {
        return Err(format!("proposal {id} already has a dismissed copy"));
    }
    fs::rename(&meta, &meta_gone).map_err(|e| format!("dismissing {id}: {e}"))?;
    if let Err(e) = fs::rename(&patch, &patch_gone) {
        let _ = fs::rename(&meta_gone, &meta);
        return Err(format!("dismissing {id}: {e}"));
    }
    Ok(())
}

impl Proposal {
    pub fn target_path(&self, root: &Path) -> PathBuf {
        root.join(&self.target)
    }

    pub fn patch_path(&self, root: &Path) -> PathBuf {
        root.join(DIR).join(&self.patch)
    }
}

fn canonical_root(root: &Path) -> Result<PathBuf, String> {
    let real = fs::canonicalize(root).map_err(|e| format!("“{}”: {e}", root.display()))?;
    if !real.is_dir() {
        return Err(format!("“{}” is not a folder", root.display()));
    }
    Ok(real)
}

fn relative_target(root: &Path, target: &str) -> Result<String, String> {
    let raw = target.trim();
    if raw.is_empty() {
        return Err("the target file was not named".into());
    }
    let joined = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        root.join(raw)
    };
    let real = fs::canonicalize(&joined)
        .map_err(|e| format!("the target file “{raw}” is not under the root: {e}"))?;
    if !real.is_file() {
        return Err(format!("the target “{raw}” is not a file under the root"));
    }
    let rel = real
        .strip_prefix(root)
        .map_err(|_| format!("the target “{raw}” is outside the root"))?;
    let mut parts = Vec::new();
    for c in rel.components() {
        match c {
            std::path::Component::Normal(s) => {
                let s = s
                    .to_str()
                    .ok_or_else(|| format!("the target “{raw}” has a path that is not UTF-8"))?;
                parts.push(s.to_string());
            }
            _ => return Err(format!("the target “{raw}” is outside the root")),
        }
    }
    if parts.is_empty() {
        return Err(format!("the target “{raw}” is not a file under the root"));
    }
    Ok(parts.join("/"))
}

fn normalize_key(key: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for k in key {
        let k = k.trim();
        if !k.is_empty() && !out.iter().any(|x| x == k) {
            out.push(k.to_string());
        }
    }
    if out.is_empty() {
        out.push(DEFAULT_KEY.to_string());
    }
    out
}

fn patch_lines(patch: &str, key: &[String]) -> Result<Vec<String>, String> {
    if patch.len() > MAX_PATCH_BYTES {
        return Err(format!(
            "the patch is {} bytes, more than the {MAX_PATCH_BYTES} byte limit",
            patch.len()
        ));
    }
    let mut out: Vec<String> = Vec::new();
    for (i, raw) in patch.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let n = i + 1;
        let v: serde_json::Value = serde_json::from_str(line)
            .map_err(|e| format!("the patch line {n} is not JSON: {e}"))?;
        let Some(obj) = v.as_object() else {
            return Err(format!("the patch line {n} is not a JSON object"));
        };
        for k in key {
            match obj.get(k) {
                Some(v) if !v.is_null() => {}
                Some(_) => return Err(format!("the patch line {n} has a null key field {k}")),
                None => return Err(format!("the patch line {n} has no key field {k}")),
            }
        }
        if !obj.keys().any(|k| !key.iter().any(|want| want == k)) {
            return Err(format!(
                "the patch line {n} has no field to change besides its key"
            ));
        }
        out.push(line.to_string());
    }
    if out.is_empty() {
        return Err("the patch has no records".into());
    }
    Ok(out)
}

fn ensure_dir(root: &Path) -> Result<PathBuf, String> {
    let mut cur = root.to_path_buf();
    for part in [".verilume", "proposals"] {
        cur.push(part);
        match fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
                return Err(format!(
                    "“{}” is not a plain folder, so proposals were not written there",
                    cur.display()
                ))
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&cur).map_err(|e| format!("creating “{}”: {e}", cur.display()))?;
            }
            Err(e) => return Err(format!("“{}”: {e}", cur.display())),
        }
    }
    let real = fs::canonicalize(&cur).map_err(|e| format!("“{}”: {e}", cur.display()))?;
    if !real.starts_with(root) {
        return Err(format!(
            "“{}” leads outside the root, so proposals were not written there",
            cur.display()
        ));
    }
    Ok(real)
}

fn existing_dir(root: &Path) -> Result<Option<PathBuf>, String> {
    let mut cur = root.to_path_buf();
    for part in [".verilume", "proposals"] {
        cur.push(part);
        match fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
                return Err(format!("“{}” is not a plain folder", cur.display()))
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("“{}”: {e}", cur.display())),
        }
    }
    let real = fs::canonicalize(&cur).map_err(|e| format!("“{}”: {e}", cur.display()))?;
    if !real.starts_with(root) {
        return Err(format!("“{}” leads outside the root", cur.display()));
    }
    Ok(Some(real))
}

fn plain_name(s: &str) -> bool {
    if s.is_empty() || s == "." || s == ".." || s.contains('/') || s.contains('\\') {
        return false;
    }
    let mut it = Path::new(s).components();
    matches!(
        (it.next(), it.next()),
        (Some(std::path::Component::Normal(_)), None)
    )
}

fn relative_ok(s: &str) -> bool {
    if s.is_empty() || Path::new(s).is_absolute() {
        return false;
    }
    let mut any = false;
    for c in Path::new(s).components() {
        match c {
            std::path::Component::Normal(_) => any = true,
            _ => return false,
        }
    }
    any
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn valid_listed(root: &Path, dir: &Path, name: &str, p: &Proposal) -> Result<(), String> {
    valid_meta(root, dir, name, p, false)
}

fn valid_meta(
    root: &Path,
    dir: &Path,
    name: &str,
    p: &Proposal,
    dismissed: bool,
) -> Result<(), String> {
    if p.kind != KIND {
        return Err("not a verilume proposal".into());
    }
    if p.version != VERSION {
        return Err(format!("version {} is not supported", p.version));
    }
    let want_name = if dismissed {
        format!("{}.proposal.dismissed", p.id)
    } else {
        format!("{}.proposal.json", p.id)
    };
    if !valid_id(&p.id) || name != want_name {
        return Err("the id does not match the file name".into());
    }
    if !relative_ok(&p.target) {
        return Err(format!("the target “{}” is not a relative path", p.target));
    }
    let target = root.join(&p.target);
    match fs::symlink_metadata(&target) {
        Ok(_) => {
            let real = fs::canonicalize(&target)
                .map_err(|e| format!("the target “{}” cannot be resolved: {e}", p.target))?;
            if !real.starts_with(root) || real == root {
                return Err(format!("the target “{}” is outside the root", p.target));
            }
            if !real.is_file() {
                return Err(format!("the target “{}” is not a file", p.target));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("the target “{}”: {e}", p.target)),
    }
    if p.key.is_empty() || p.key.iter().any(|k| k.trim().is_empty()) {
        return Err("the key fields are empty".into());
    }
    if !plain_name(&p.patch) {
        return Err(format!(
            "the patch name “{}” is not a file beside it",
            p.patch
        ));
    }
    let (label, patch) = if dismissed {
        let label = format!("{}.patch.dismissed", p.id);
        (label.clone(), dir.join(label))
    } else {
        (p.patch.clone(), dir.join(&p.patch))
    };
    match fs::symlink_metadata(&patch) {
        Ok(m) if m.file_type().is_file() => {}
        Ok(_) => return Err(format!("the patch “{label}” is not a regular file")),
        Err(_) => return Err(format!("the patch “{label}” is missing")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn write(p: &Path, text: &str) {
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, text).unwrap();
    }

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn create_writes_a_relative_proposal_and_list_reads_it_back() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("data/records.jsonl"), "{\"id\":1}\n");
        let p = create_at(
            root,
            "data/records.jsonl",
            &["id".into()],
            "{\"id\": 1, \"answer\": \"B\"}\n{\"id\":2,\"answer\":\"C\"}\n",
            "fix answers",
            at(1_700_000_000),
        )
        .unwrap();
        assert_eq!(p.kind, KIND);
        assert_eq!(p.version, VERSION);
        assert_eq!(p.target, "data/records.jsonl");
        assert_eq!(p.key, vec!["id".to_string()]);
        assert_eq!(p.reason, "fix answers");
        assert_eq!(p.rows, 2);
        assert!(p.created.ends_with('Z'), "{}", p.created);
        let meta = root.join(DIR).join(format!("{}.proposal.json", p.id));
        assert!(meta.is_file(), "{meta:?}");
        let patch = p.patch_path(root);
        assert_eq!(fs::read_to_string(&patch).unwrap().lines().count(), 2);
        let got = list(root).unwrap();
        assert!(got.problems.is_empty(), "{:?}", got.problems);
        assert_eq!(got.proposals.len(), 1);
        assert_eq!(&got.proposals[0].proposal, &p);
        assert_eq!(got.proposals[0].state, State::Pending);
        assert_eq!(
            got.counts,
            Counts {
                pending: 1,
                applied: 0,
                dismissed: 0,
                undone: 0
            }
        );
        assert_eq!(p.target_path(root), root.join("data/records.jsonl"));
        let raw = fs::read_to_string(&meta).unwrap();
        assert!(!raw.contains(&root.display().to_string()), "{raw}");
    }

    #[test]
    fn an_empty_key_defaults_to_id_and_target_must_exist_inside_the_root() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1}\n");
        let p = create_at(
            root,
            "records.jsonl",
            &[],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_001),
        )
        .unwrap();
        assert_eq!(p.key, vec!["id".to_string()]);

        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.jsonl");
        write(&secret, "{\"id\":1}\n");
        let err = create_at(
            root,
            secret.to_str().unwrap(),
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_002),
        )
        .unwrap_err();
        assert!(err.contains("outside") || err.contains("root"), "{err}");

        let err = create_at(
            root,
            "missing.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_003),
        )
        .unwrap_err();
        assert!(!err.is_empty());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&secret, root.join("link.jsonl")).unwrap();
            let err = create_at(
                root,
                "link.jsonl",
                &["id".into()],
                "{\"id\":1,\"answer\":\"B\"}",
                "",
                at(1_700_000_004),
            )
            .unwrap_err();
            assert!(err.contains("outside") || err.contains("root"), "{err}");
        }
    }

    #[test]
    fn patch_lines_must_be_objects_with_every_key_field_and_a_change() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1}\n");
        for (i, bad) in [
            "not json\n",
            "[]\n",
            "{\"answer\":\"B\"}\n",
            "{\"id\":1}\n",
            "{\"id\":null,\"answer\":\"B\"}\n",
            "\n\n",
        ]
        .iter()
        .enumerate()
        {
            let err = create_at(
                root,
                "records.jsonl",
                &["id".into()],
                bad,
                "",
                at(1_700_000_010 + i as u64),
            )
            .unwrap_err();
            assert!(!err.is_empty(), "case {i}");
        }
        let composite = create_at(
            root,
            "records.jsonl",
            &["src".into(), "id".into()],
            "{\"src\":\"a\",\"id\":1,\"note\":\"x\"}",
            "",
            at(1_700_000_020),
        )
        .unwrap();
        assert_eq!(composite.key, vec!["src".to_string(), "id".to_string()]);
        let missing = create_at(
            root,
            "records.jsonl",
            &["src".into(), "id".into()],
            "{\"id\":1,\"note\":\"x\"}",
            "",
            at(1_700_000_025),
        )
        .unwrap_err();
        assert!(missing.contains("src"), "{missing}");

        let too_long = "x".repeat(MAX_PATCH_BYTES + 1);
        let err = create_at(
            root,
            "records.jsonl",
            &["id".into()],
            &too_long,
            "",
            at(1_700_000_021),
        )
        .unwrap_err();
        assert!(err.contains("large") || err.contains("bytes"), "{err}");
    }

    #[test]
    fn a_second_proposal_in_the_same_second_gets_its_own_name_and_keeps_the_first() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1}\n");
        let one = create_at(
            root,
            "records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "one",
            at(1_700_000_030),
        )
        .unwrap();
        let two = create_at(
            root,
            "records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"C\"}",
            "two",
            at(1_700_000_030),
        )
        .unwrap();
        assert_ne!(one.id, two.id);
        let got = list(root).unwrap();
        assert_eq!(got.proposals.len(), 2);
        assert_eq!(
            fs::read_to_string(one.patch_path(root)).unwrap(),
            "{\"id\":1,\"answer\":\"B\"}\n"
        );
    }

    #[test]
    fn a_symlinked_proposal_folder_is_refused_and_writes_nothing_outside() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1}\n");
        let outside = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), root.join(".verilume")).unwrap();
            let err = create_at(
                root,
                "records.jsonl",
                &["id".into()],
                "{\"id\":1,\"answer\":\"B\"}",
                "",
                at(1_700_000_040),
            )
            .unwrap_err();
            assert!(err.contains("link") || err.contains("folder"), "{err}");
            assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
            let err = list(root).unwrap_err();
            assert!(!err.is_empty());
        }
    }

    #[test]
    fn dismiss_renames_the_pair_and_keeps_it_as_dismissed_history() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1}\n");
        let p = create_at(
            root,
            "records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_050),
        )
        .unwrap();
        dismiss(root, &p.id).unwrap();
        let got = list(root).unwrap();
        assert_eq!(got.proposals.len(), 1);
        assert_eq!(got.proposals[0].id, p.id);
        assert_eq!(got.proposals[0].state, State::Dismissed);
        assert!(got.proposals[0].applied.is_none());
        assert_eq!(got.counts.dismissed, 1);
        assert_eq!(got.counts.pending, 0);
        let meta = root.join(DIR).join(format!("{}.proposal.json", p.id));
        let patch = p.patch_path(root);
        assert!(!meta.exists() && !patch.exists());
        let kept_meta = root.join(DIR).join(format!("{}.proposal.dismissed", p.id));
        let kept_patch = root.join(DIR).join(format!("{}.patch.dismissed", p.id));
        assert!(kept_meta.is_file(), "{kept_meta:?}");
        assert!(kept_patch.is_file(), "{kept_patch:?}");
        let err = dismiss(root, "no-such-id").unwrap_err();
        assert!(err.contains("no-such-id"), "{err}");
    }

    #[test]
    fn bad_metadata_is_reported_without_hiding_good_proposals() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1}\n");
        let good = create_at(
            root,
            "records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_060),
        )
        .unwrap();
        let dir = root.join(DIR);
        write(&dir.join("bad.proposal.json"), "{not json");
        write(
            &dir.join("escape.proposal.json"),
            concat!(
                "{\"kind\":\"verilume.proposal\",\"version\":1,\"id\":\"escape\",",
                "\"target\":\"../escape.jsonl\",\"key\":[\"id\"],",
                "\"created\":\"2026-01-01T00:00:00Z\",\"patch\":\"escape.patch.jsonl\",\"rows\":1}"
            ),
        );
        let got = list(root).unwrap();
        assert_eq!(got.proposals.len(), 1);
        assert_eq!(&got.proposals[0].proposal, &good);
        assert!(got.problems.len() >= 2, "{:?}", got.problems);
    }

    #[test]
    fn a_listing_refuses_an_id_with_other_characters() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1}\n");
        let dir = root.join(DIR);
        write(
            &dir.join("bad id.patch.jsonl"),
            "{\"id\":1,\"note\":\"x\"}\n",
        );
        write(
            &dir.join("bad id.proposal.json"),
            concat!(
                "{\"kind\":\"verilume.proposal\",\"version\":1,\"id\":\"bad id\",",
                "\"target\":\"records.jsonl\",\"key\":[\"id\"],",
                "\"created\":\"2026-01-01T00:00:00Z\",",
                "\"patch\":\"bad id.patch.jsonl\",\"rows\":1}"
            ),
        );
        let got = list(root).unwrap();
        assert!(got.proposals.is_empty(), "{:?}", got.proposals);
        assert!(
            got.problems.iter().any(|p| p.contains("id")),
            "{:?}",
            got.problems
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_listing_refuses_a_target_link_that_leaves_the_root() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.jsonl");
        write(&secret, "{\"id\":1}\n");
        std::os::unix::fs::symlink(&secret, root.join("link.jsonl")).unwrap();
        let dir = root.join(DIR);
        write(
            &dir.join("linked.patch.jsonl"),
            "{\"id\":1,\"note\":\"x\"}\n",
        );
        write(
            &dir.join("linked.proposal.json"),
            concat!(
                "{\"kind\":\"verilume.proposal\",\"version\":1,\"id\":\"linked\",",
                "\"target\":\"link.jsonl\",\"key\":[\"id\"],",
                "\"created\":\"2026-01-01T00:00:00Z\",",
                "\"patch\":\"linked.patch.jsonl\",\"rows\":1}"
            ),
        );
        let got = list(root).unwrap();
        assert!(got.proposals.is_empty(), "{:?}", got.proposals);
        assert!(
            got.problems.iter().any(|p| p.contains("outside")),
            "{:?}",
            got.problems
        );
    }

    #[test]
    fn an_active_proposal_without_a_record_is_pending_and_counts_once() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1,\"answer\":\"A\"}\n");
        let p = create_at(
            root,
            "records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_100),
        )
        .unwrap();
        let got = list(root).unwrap();
        assert_eq!(got.proposals.len(), 1);
        assert_eq!(got.proposals[0].id, p.id);
        assert_eq!(got.proposals[0].target, "records.jsonl");
        assert_eq!(got.proposals[0].state, State::Pending);
        assert!(got.proposals[0].applied.is_none());
        assert_eq!(
            got.counts,
            Counts {
                pending: 1,
                applied: 0,
                dismissed: 0,
                undone: 0
            }
        );
    }

    #[test]
    fn an_applied_proposal_stays_applied_until_the_target_changes_and_undo_is_visible() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let records = root.join("data/records.jsonl");
        write(&records, "{\"id\":1,\"answer\":\"A\"}\n");
        let p = create_at(
            root,
            "data/records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_110),
        )
        .unwrap();
        let meta = root.join(DIR).join(format!("{}.proposal.json", p.id));
        let meta_before = fs::read(&meta).unwrap();
        write(&records, "{\"id\":1,\"answer\":\"B\"}\n");
        let ledger = root.join("data/records.verilume-ledger.jsonl");
        write(&ledger, "{\"at\":1}\n");
        mark_applied_at(root, &p.id, &records, &ledger, at(1_700_000_120)).unwrap();
        assert_eq!(fs::read(&meta).unwrap(), meta_before);
        let sidecar = root.join(DIR).join(format!("{}.applied.json", p.id));
        let raw = fs::read_to_string(&sidecar).unwrap();
        assert!(!raw.contains(&root.display().to_string()), "{raw}");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&raw).unwrap()["rows"],
            1
        );

        let got = list(root).unwrap();
        assert_eq!(got.proposals[0].state, State::Applied);
        let applied = got.proposals[0].applied.as_ref().unwrap();
        assert_eq!(applied.at, crate::case::utc_text(at(1_700_000_120)));
        assert_eq!(
            applied.ledger.as_deref(),
            Some("data/records.verilume-ledger.jsonl")
        );
        assert!(!applied.undone);
        assert_eq!(got.counts.applied, 1);
        assert_eq!(got.counts.pending, 0);
        assert_eq!(got.counts.undone, 0);

        write(&records, "{\"id\":1,\"answer\":\"A\"}\n");
        let got = list(root).unwrap();
        assert_eq!(got.proposals[0].state, State::Pending);
        let applied = got.proposals[0].applied.as_ref().unwrap();
        assert_eq!(applied.at, crate::case::utc_text(at(1_700_000_120)));
        assert_eq!(
            applied.ledger.as_deref(),
            Some("data/records.verilume-ledger.jsonl")
        );
        assert!(applied.undone);
        assert_eq!(got.counts.pending, 1);
        assert_eq!(got.counts.applied, 0);
        assert_eq!(got.counts.undone, 1);

        write(&records, "{\"id\":1,\"answer\":\"B\"}\n");
        let got = list(root).unwrap();
        assert_eq!(got.proposals[0].state, State::Applied);
        assert!(!got.proposals[0].applied.as_ref().unwrap().undone);
        assert_eq!(got.counts.applied, 1);
        assert_eq!(got.counts.undone, 0);
    }

    #[test]
    fn a_missing_target_and_a_ledger_outside_the_root_do_not_embed_paths() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let records = root.join("records.jsonl");
        write(&records, "{\"id\":1,\"answer\":\"A\"}\n");
        let p = create_at(
            root,
            "records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_130),
        )
        .unwrap();
        write(&records, "{\"id\":1,\"answer\":\"B\"}\n");
        let outside = tempfile::tempdir().unwrap();
        let ledger = outside.path().join("outside.verilume-ledger.jsonl");
        write(&ledger, "{\"at\":1}\n");
        mark_applied_at(root, &p.id, &records, &ledger, at(1_700_000_131)).unwrap();
        let sidecar = root.join(DIR).join(format!("{}.applied.json", p.id));
        let raw = fs::read_to_string(&sidecar).unwrap();
        assert!(
            !raw.contains(&outside.path().display().to_string()),
            "{raw}"
        );
        assert!(!raw.contains(&root.display().to_string()), "{raw}");
        let got = list(root).unwrap();
        let applied = got.proposals[0].applied.as_ref().unwrap();
        assert!(applied.ledger.is_none(), "{applied:?}");
        assert_eq!(got.proposals[0].state, State::Applied);
        let json = serde_json::to_value(&got.proposals[0]).unwrap();
        assert!(json["applied"]["ledger"].is_null());
        assert_eq!(json["state"], "applied");

        fs::remove_file(&records).unwrap();
        let got = list(root).unwrap();
        assert_eq!(got.proposals[0].state, State::Pending);
        assert!(got.proposals[0].applied.as_ref().unwrap().undone);
        assert_eq!(got.counts.undone, 1);
    }

    #[test]
    fn malformed_application_records_are_problems_and_do_not_hide_the_proposal() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1,\"answer\":\"A\"}\n");
        let p = create_at(
            root,
            "records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_140),
        )
        .unwrap();
        let dir = root.join(DIR);
        let sidecar = dir.join(format!("{}.applied.json", p.id));
        write(&sidecar, "{not json");
        let got = list(root).unwrap();
        assert_eq!(got.proposals.len(), 1);
        assert_eq!(got.proposals[0].state, State::Pending);
        assert!(got.proposals[0].applied.is_none());
        assert!(
            got.problems.iter().any(|s| s.contains("applied.json")),
            "{:?}",
            got.problems
        );

        write(
            &sidecar,
            "{\"kind\":\"verilume.proposal-application\",\"version\":1,\"id\":\"other\",\
             \"target\":\"records.jsonl\",\"rows\":1,\"at\":\"2026-01-01T00:00:00Z\"}",
        );
        let got = list(root).unwrap();
        assert_eq!(got.proposals.len(), 1);
        assert_eq!(got.proposals[0].state, State::Pending);
        assert!(
            got.problems.iter().any(|s| s.contains("id")),
            "{:?}",
            got.problems
        );
    }

    #[test]
    fn mark_applied_refuses_another_target_and_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        write(&root.join("records.jsonl"), "{\"id\":1,\"answer\":\"A\"}\n");
        write(&root.join("other.jsonl"), "{\"id\":1,\"answer\":\"A\"}\n");
        let p = create_at(
            root,
            "records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            at(1_700_000_150),
        )
        .unwrap();
        let ledger = root.join("records.verilume-ledger.jsonl");
        write(&ledger, "{\"at\":1}\n");
        let err = mark_applied(root, &p.id, &root.join("other.jsonl"), &ledger).unwrap_err();
        assert!(err.contains("target") || err.contains("records"), "{err}");
        let sidecar = root.join(DIR).join(format!("{}.applied.json", p.id));
        assert!(!sidecar.exists());
    }
}
