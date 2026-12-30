//! Limits that leave work out say so: what was skipped, under which limit, and how much.

use serde_json::{json, Value};

/// One stage's count of records left out because they exceeded a limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitHit {
    /// The stage's own name, so two stages in one run do not merge into one number.
    pub stage: &'static str,
    pub skipped: u64,
    pub skipped_unit: &'static str,
    pub limit_name: &'static str,
    pub limit: u64,
    pub limit_unit: &'static str,
}

impl LimitHit {
    /// The line a person reads: what was skipped, under which limit and how large that limit is.
    pub fn describe(&self) -> String {
        format!(
            "{}: {} {} skipped over {} = {} {}",
            self.stage,
            self.skipped,
            self.skipped_unit,
            self.limit_name,
            self.limit,
            self.limit_unit
        )
    }

    pub fn json(&self) -> Value {
        json!({
            "stage": self.stage,
            "skipped": self.skipped,
            "skipped_unit": self.skipped_unit,
            "limit_name": self.limit_name,
            "limit": self.limit,
            "limit_unit": self.limit_unit,
        })
    }
}

/// The skips one run or one stage reports, each under its own stage name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Skips {
    hits: Vec<LimitHit>,
}

impl Skips {
    pub fn new() -> Skips {
        Skips::default()
    }

    /// Records a skip when there was one; zero skips leave no entry.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        stage: &'static str,
        skipped: u64,
        skipped_unit: &'static str,
        limit_name: &'static str,
        limit: u64,
        limit_unit: &'static str,
    ) {
        if skipped == 0 {
            return;
        }
        self.hits.push(LimitHit {
            stage,
            skipped,
            skipped_unit,
            limit_name,
            limit,
            limit_unit,
        });
    }

    pub fn extend(&mut self, other: &Skips) {
        self.hits.extend(other.hits.iter().cloned());
    }

    pub fn hits(&self) -> &[LimitHit] {
        &self.hits
    }

    pub fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }

    /// Every skipped record, summed over the stages.
    pub fn total(&self) -> u64 {
        self.hits.iter().map(|h| h.skipped).sum()
    }

    /// The largest byte limit that skipped work, or 0 when no byte limit applied.
    pub fn limit_bytes(&self) -> u64 {
        self.hits
            .iter()
            .filter(|h| h.limit_unit == "bytes")
            .map(|h| h.limit)
            .max()
            .unwrap_or(0)
    }

    pub fn lines(&self) -> Vec<String> {
        self.hits.iter().map(LimitHit::describe).collect()
    }

    /// One sentence naming every stage's skip, or `None` when nothing was skipped.
    pub fn notice(&self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        Some(format!("skipped over limit: {}", self.lines().join("; ")))
    }

    pub fn json(&self) -> Value {
        Value::Array(self.hits.iter().map(LimitHit::json).collect())
    }
}

/// Adds the skip total, largest byte limit and per-stage list to a JSON record, always present so
/// a caller can refuse a short result without guessing whether the keys were omitted.
pub fn attach_json(record: &mut Value, skips: &Skips) {
    if let Some(obj) = record.as_object_mut() {
        obj.insert("skipped_over_limit".into(), json!(skips.total()));
        obj.insert("limit_bytes".into(), json!(skips.limit_bytes()));
        obj.insert("skips".into(), skips.json());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skip_names_its_stage_count_and_limit() {
        let mut s = Skips::new();
        s.record(
            "filter.field",
            2,
            "lines",
            "FIELD_LINE_MAX",
            4 << 20,
            "bytes",
        );
        s.record(
            "filter.term",
            0,
            "lines",
            "TERM_LINE_MAX",
            16 << 20,
            "bytes",
        );
        assert_eq!(s.hits().len(), 1, "zero skips are not an entry");
        assert_eq!(s.total(), 2);
        assert_eq!(s.limit_bytes(), 4 << 20);
        let notice = s.notice().unwrap();
        assert!(notice.contains("filter.field"), "{notice}");
        assert!(notice.contains("2 lines"), "{notice}");
        assert!(
            notice.contains("FIELD_LINE_MAX = 4194304 bytes"),
            "{notice}"
        );
        let j = s.json();
        assert_eq!(j[0]["stage"], "filter.field");
        assert_eq!(j[0]["skipped"], 2);
        assert_eq!(j[0]["limit"], 4 << 20);
        assert_eq!(j[0]["limit_name"], "FIELD_LINE_MAX");
    }

    #[test]
    fn two_stages_keep_their_own_names() {
        let mut a = Skips::new();
        a.record("filter.field", 1, "lines", "FIELD_LINE_MAX", 10, "bytes");
        let mut b = Skips::new();
        b.record("filter.term", 3, "lines", "TERM_LINE_MAX", 20, "bytes");
        a.extend(&b);
        let lines = a.lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("filter.field:"), "{lines:?}");
        assert!(lines[1].starts_with("filter.term:"), "{lines:?}");
        assert_eq!(a.limit_bytes(), 20);
    }
}
