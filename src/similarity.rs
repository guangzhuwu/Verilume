//! How close two names are, which is how a run says that one of them is the other misspelled.

/// The number of single-character edits between two short names, which is what a field name is.
pub fn distance(a: &str, b: &str) -> usize {
    let (an, bn): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=bn.len()).collect();
    for (i, ca) in an.iter().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, cb) in bn.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diag + usize::from(ca != cb))
                .min(row[j] + 1)
                .min(above + 1);
            diag = above;
        }
    }
    row[bn.len()]
}

/// The edits that turn `a` into `b`, when the two read as one name written twice. Two at most,
/// because three is a different word; no more than a third of the longer name, so a short pair is
/// not called a misspelling of nothing; and names of at least three characters, because one edit
/// in a two-character name is the whole of it.
pub fn looks_like(a: &str, b: &str) -> Option<usize> {
    let (an, bn) = (a.chars().count(), b.chars().count());
    if a == b || an < 3 || bn < 3 {
        return None;
    }
    let d = distance(a, b);
    (d <= 2 && d * 3 <= an.max(bn)).then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edits_between_two_names() {
        assert_eq!(distance("explanation", "explanation"), 0);
        assert_eq!(distance("explaintion", "explanation"), 2);
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("", "abc"), 3);
        // One character in the middle, and one at the end, are each a single edit.
        // A swapped pair of letters is the classic typing mistake, and two edits here: the rule
        // allows two, so it is still named.
        assert_eq!(distance("answer", "anwser"), 2);
        assert_eq!(distance("answer", "answers"), 1);
    }

    /// A name is judged against its own length: two edits say nothing about a short one, and the
    /// rule reads the same whatever the file's encoding is, so it counts characters.
    #[test]
    fn a_name_only_reads_as_another_when_the_difference_is_small_enough() {
        assert_eq!(looks_like("explaintion", "explanation"), Some(2));
        assert_eq!(looks_like("answer", "anwser"), Some(2));
        assert_eq!(looks_like("answer", "answers"), Some(1));
        assert_eq!(looks_like("q", "qn"), None);
        assert_eq!(looks_like("ab", "abc"), None);
        assert_eq!(looks_like("id", "id"), None);
        assert_eq!(looks_like("score", "status"), None);
        assert_eq!(looks_like("选项", "选项名"), None);
        assert_eq!(looks_like("题目解析", "题目解晰"), Some(1));
    }
}
