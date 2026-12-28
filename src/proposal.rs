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

#[derive(Debug, Default)]
pub struct Listing {
    pub proposals: Vec<Proposal>,
    pub problems: Vec<String>,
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
        if meta.exists() || patch_path.exists() {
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
        if name.ends_with(".proposal.json") {
            names.push(name);
        }
    }
    names.sort();
    let mut out = Listing::default();
    for name in names {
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
        if let Err(e) = valid_listed(&root_real, &dir, &name, &p) {
            out.problems.push(format!("{name}: {e}"));
            continue;
        }
        out.proposals.push(p);
    }
    out.proposals.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(out)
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
    if p.kind != KIND {
        return Err("not a verilume proposal".into());
    }
    if p.version != VERSION {
        return Err(format!("version {} is not supported", p.version));
    }
    if !valid_id(&p.id) || name != format!("{}.proposal.json", p.id) {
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
    let patch = dir.join(&p.patch);
    match fs::symlink_metadata(&patch) {
        Ok(m) if m.file_type().is_file() => {}
        Ok(_) => return Err(format!("the patch “{}” is not a regular file", p.patch)),
        Err(_) => return Err(format!("the patch “{}” is missing", p.patch)),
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
        assert_eq!(got.proposals, vec![p.clone()]);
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
    fn dismiss_renames_the_pair_and_hides_it_from_the_list() {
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
        assert!(list(root).unwrap().proposals.is_empty());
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
        assert_eq!(got.proposals, vec![good]);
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
}
