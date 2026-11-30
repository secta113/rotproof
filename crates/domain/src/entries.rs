//! What an entry of the approvals file and an entry of the baseline have in common: both are keyed by the file that
//! imports and what it imports, never by the line, and an entry covers every forbidden import of its import in its
//! file, on any line. The rules on the keys of the entries of one file (a field left empty, two entries for one key,
//! the entries that cover nothing) are written here once; what only one of the files holds (a reason, who approved) is
//! its own.

use std::collections::BTreeSet;

use crate::direction::Forbidden;

/// The key of an entry, or of a forbidden import: the file that imports, from the root, and what it imports as the
/// check names it.
pub type Key<'a> = (&'a str, &'a str);

/// The key of the forbidden import `found`.
pub fn key_of(found: &Forbidden) -> Key<'_> {
    (&found.file, &found.import)
}

/// How a finding names the entry of `key`: `<import> in <file>`.
pub fn named((file, import): Key) -> String {
    format!("{import} in {file}")
}

/// A finding of `file`, the approvals file or the baseline, for each of the two fields of the entry of `key` that is
/// left empty.
pub fn empty_fields(file: &str, key: Key) -> Vec<String> {
    let name = named(key);
    [("from", key.0), ("import", key.1)]
        .into_iter()
        .filter(|(_, text)| text.trim().is_empty())
        .map(|(field, _)| format!("{file}: the entry for {name} has no {field}"))
        .collect()
}

/// A finding of `file` for the entry of `key` when `seen` holds the key already, which it then holds.
pub fn two_entries<'a>(file: &str, seen: &mut BTreeSet<Key<'a>>, key: Key<'a>) -> Option<String> {
    (!seen.insert(key)).then(|| format!("{file}: two entries for {}", named(key)))
}

/// The places in `entries` of the keys that none of `found` has: the entries that cover nothing found.
pub fn unmatched(entries: &[Key], found: &[Key]) -> Vec<usize> {
    (0..entries.len())
        .filter(|&at| !found.contains(&entries[at]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_left_empty_and_a_key_seen_twice_are_said_once_each() {
        assert!(empty_fields("f.toml", ("a.py", "x")).is_empty());
        assert_eq!(
            empty_fields("f.toml", (" ", "")),
            [
                "f.toml: the entry for  in   has no from",
                "f.toml: the entry for  in   has no import"
            ]
        );
        let mut seen = BTreeSet::new();
        assert_eq!(two_entries("f.toml", &mut seen, ("a.py", "x")), None);
        assert_eq!(
            two_entries("f.toml", &mut seen, ("a.py", "x")).as_deref(),
            Some("f.toml: two entries for x in a.py")
        );
        assert_eq!(two_entries("f.toml", &mut seen, ("b.py", "x")), None);
    }

    #[test]
    fn the_entries_that_cover_nothing_found_are_told_by_their_place() {
        let entries = [("a.py", "x"), ("a.py", "y"), ("b.py", "x")];
        assert_eq!(unmatched(&entries, &[("b.py", "x")]), [0, 1]);
        assert_eq!(unmatched(&entries, &entries), Vec::<usize>::new());
    }
}
