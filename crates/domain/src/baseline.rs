//! The baseline: the violations a project had when it froze them, kept in one file, `.config/rotproof-baseline.toml`,
//! which `rotproof baseline` writes once.
//!
//! - **An entry is keyed as an approval is,** by the file that imports and what it imports as `rotproof check` names it
//!   (the entry of Rotproof's table, for the I/O of the inner layers; the raw type, for the `protocol` layer), never by
//!   the line. A copy of a function is an entry for each file it stands in, with the key of the copy ([`copies`]). An
//!   entry has no reason and no name: nobody decided to keep it, it was there. While a second copy has the form of a
//!   frozen one, the entry names neither: both fail, and the entry stays for when one of them is joined.
//! - **A baselined violation passes, and nothing is printed for it** but one line with how many entries remain. A new
//!   violation fails.
//! - **The baseline only shrinks.** An entry that matches nothing fails, and `rotproof baseline --prune` removes
//!   it. The file records how many entries it was written with (`count`), and `rotproof check` fails on more. That is
//!   a count that detects an increase, not a barrier, as `approved_max` is for approvals: a file written again larger
//!   shows in the diff.
//!
//! A forbidden import an approval covers is the approval's: the baseline is looked at for what the approvals left, so
//! an entry for it matches nothing.

use std::collections::BTreeSet;

use serde::Deserialize;
use toml_edit::DocumentMut;

use crate::approvals::APPROVALS;
use crate::copies;
use crate::entries::{Key, empty_fields, two_entries};
use crate::forbidden::{Forbidden, Rule};
use crate::toml_text::{remove_entries, replace_value};

/// The baseline file, from the root.
pub const BASELINE: &str = ".config/rotproof-baseline.toml";

/// The heading the entries that match nothing are printed under.
pub const HEADING: &str = "every baseline entry matches a forbidden import or a copy";

/// The heading the count is printed under.
pub const COUNT_HEADING: &str = "the baseline stays within its count";

/// What the baseline file says at its top.
const HEADER: &str = "\
# The violations the project had when `rotproof baseline` froze them: forbidden imports, uses of the I/O the inner
# layers do none of, raw types of the protocol layer and copies of a function (an entry for each file one stands in),
# each as `rotproof check` names it. `rotproof check` passes them, and fails on any other, on an entry that matches
# nothing, and on more entries than `count`, which is the number written. The file only shrinks: fix a violation and
# run `rotproof baseline --prune`, which removes the entries that match nothing and lowers `count`. Never write this
# file again and never raise `count` to pass the check.
";

/// A violation the project froze.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The file that imports, from the root
    pub from: String,
    /// What it imports, as the check names it, as an approval's `import` is
    pub import: String,
}

/// What the baseline file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baseline {
    /// How many entries the file allows: the number it was written with, lowered by `rotproof baseline --prune`
    pub count: usize,
    pub entries: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    count: Option<u32>,
    #[serde(default)]
    entry: Vec<Entry>,
}

/// The baseline the file `text` holds, or why it cannot be read.
pub fn parse(text: &str) -> Result<Baseline, String> {
    let file = toml::from_str::<File>(text).map_err(|e| format!("{BASELINE}: {}", e.message()))?;
    let count = file.count.ok_or_else(|| {
        format!(
            "{BASELINE}: count is missing: it is the number of entries the file was written with"
        )
    })?;
    Ok(Baseline {
        count: usize::try_from(count).unwrap_or(usize::MAX),
        entries: file.entry,
    })
}

/// What is wrong with the entries, each said once: a field left empty and two entries for one import.
pub fn problems(entries: &[Entry]) -> Vec<String> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in entries {
        found.extend(empty_fields(BASELINE, entry.key()));
        found.extend(two_entries(BASELINE, &mut seen, entry.key()));
    }
    found
}

impl Entry {
    /// The key the entry is matched by: its file and its import.
    pub fn key(&self) -> Key<'_> {
        (&self.from, &self.import)
    }
}

/// The forbidden imports `found` against the baseline `entries`.
#[derive(Debug, PartialEq, Eq)]
pub struct Sorted<'a> {
    /// Each forbidden import an entry freezes
    pub baselined: Vec<&'a Forbidden>,
    /// Each forbidden import no entry freezes: a new violation
    pub forbidden: Vec<&'a Forbidden>,
    /// Each entry that freezes nothing found
    pub stale: Vec<&'a Entry>,
    /// Each entry of a copy whose form another copy has too, with the keys of those in its file: it freezes neither
    pub of_two: Vec<(&'a Entry, BTreeSet<&'a str>)>,
}

/// Sort `found`, what the approvals left forbidden, by the baseline `entries`: an entry freezes every forbidden import
/// of its import in its file, on any line.
pub fn sort<'a>(found: &[&'a Forbidden], entries: &'a [Entry]) -> Sorted<'a> {
    let mut sorted = Sorted {
        baselined: Vec::new(),
        forbidden: Vec::new(),
        stale: Vec::new(),
        of_two: Vec::new(),
    };
    let freezes = |entry: &Entry, f: &Forbidden| entry.from == f.file && f.is(&entry.import);
    for f in found {
        if entries.iter().any(|entry| freezes(entry, f)) {
            sorted.baselined.push(f);
        } else {
            sorted.forbidden.push(f);
        }
    }
    for entry in entries {
        if found.iter().any(|f| freezes(entry, f)) {
            continue;
        }
        let of_two: BTreeSet<&str> = found
            .iter()
            .filter(|f| f.file == entry.from)
            .filter(|f| matches!(&f.rule, Rule::Copy(named) if named.is_of_two(&entry.import)))
            .map(|f| f.import.as_str())
            .collect();
        if of_two.is_empty() {
            sorted.stale.push(entry);
        } else {
            sorted.of_two.push((entry, of_two));
        }
    }
    sorted
}

impl Sorted<'_> {
    /// Without the copies among the stale entries, for when a file of the code could not be read: a copy is two
    /// functions, and that nothing is found of one does not say that it is gone.
    pub fn but_copies(mut self) -> Self {
        self.stale
            .retain(|entry| !entry.import.starts_with(copies::KEY));
        self
    }
}

/// The finding for an entry that matches no forbidden import, or no copy.
pub fn stale(entry: &Entry) -> String {
    if entry.import.starts_with(copies::KEY) {
        return format!(
            "{BASELINE}: baselined, but no such copy: {} in {} (one of its functions was taken out, moved or changed, \
             or {APPROVALS} keeps it now). Run `rotproof baseline --prune`",
            entry.import, entry.from
        );
    }
    format!(
        "{BASELINE}: baselined, but no such forbidden import: {} in {} (it was fixed, moved, allowed or approved). Run \
         `rotproof baseline --prune`",
        entry.import, entry.from
    )
}

/// The finding for an entry of a copy whose form another copy has too, `copies` the keys of those in its file.
pub fn of_two(entry: &Entry, copies: &BTreeSet<&str>) -> String {
    format!(
        "{BASELINE}: {} in {} freezes nothing now, as another copy of its form came beside it: {} here. Join the one \
         that came, and the entry holds again; or, when the user says that both may stay, keep each by its own key \
         (`rotproof approve --apart`)",
        entry.import,
        entry.from,
        copies::listed(copies.iter().map(|key| key.to_string()).collect())
    )
}

/// What `rotproof check` finds when the baseline holds more entries than the `count` it was written with. Only a person
/// who asked for it raises it, and the baseline is written once: the file is not written again, nor an entry added.
pub fn over_count(entries: usize, count: usize) -> Option<String> {
    (entries > count).then(|| {
        format!(
            "{BASELINE}: {entries} entries, and count is {count}, the number it was written with: the baseline only \
             shrinks. Remove the entries that were added; never raise count or write the baseline again to pass the \
             check"
        )
    })
}

/// The one line `rotproof check` prints on every run when the project has a baseline: how many entries remain.
pub fn remaining(entries: usize) -> String {
    match entries {
        0 => format!("baseline: no entry remains in {BASELINE}: remove the file"),
        1 => format!("baseline: 1 entry remains in {BASELINE}"),
        n => format!("baseline: {n} entries remain in {BASELINE}"),
    }
}

/// The text of a new baseline file with `found` frozen, each pair of a file and an import once, in the byte order of
/// the two, and `count` the number of them. `None` when there is nothing to freeze.
pub fn written(found: &[&Forbidden]) -> Option<(String, usize)> {
    let keys: BTreeSet<(&str, &str)> = found
        .iter()
        .map(|f| (f.file.as_str(), f.import.as_str()))
        .collect();
    if keys.is_empty() {
        return None;
    }
    let mut text = format!("{HEADER}\ncount = {}\n", keys.len());
    for (from, import) in &keys {
        text.push_str(&format!(
            "\n[[entry]]\nfrom = {}\nimport = {}\n",
            toml_edit::Value::from(*from),
            toml_edit::Value::from(*import)
        ));
    }
    Some((text, keys.len()))
}

/// The baseline file `text` without the entries in `gone`, and with `count` the number of entries left. Every other
/// entry is kept, and every comment: the ones above a removed entry go above the next entry, or to the end of the file
/// when none is left.
pub fn without(text: &str, gone: &[&Entry]) -> Result<String, String> {
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|e| format!("{BASELINE}: {e}"))?;
    let keys: Vec<(&str, &str)> = gone
        .iter()
        .map(|g| (g.from.as_str(), g.import.as_str()))
        .collect();
    if !keys.is_empty() {
        remove_entries(&mut document, "entry", &keys)
            .map_err(|why| format!("{BASELINE}: {why}"))?;
    }
    let left = document
        .get("entry")
        .and_then(|item| item.as_array_of_tables())
        .map_or(0, |entries| entries.len());
    let count = i64::try_from(left).unwrap_or(i64::MAX);
    match document.get_mut("count") {
        Some(item) => replace_value(item, count),
        None => return Err(format!("{BASELINE}: count is missing")),
    }
    Ok(document.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bodies::{Body, Token};
    use crate::copies::{Function, Home};
    use crate::layers::Language;

    fn forbidden(file: &str, line: usize, import: &str) -> Forbidden {
        Forbidden {
            file: file.into(),
            import: import.into(),
            detail: format!("{file}:{line}: imports {import}"),
            rule: Rule::Direction,
        }
    }

    fn entry(from: &str, import: &str) -> Entry {
        Entry {
            from: from.into(),
            import: import.into(),
        }
    }

    #[test]
    fn a_baseline_written_reads_back_with_each_pair_once_in_order_and_its_count() {
        let found = [
            forbidden("domain/b.py", 3, "infrastructure.db"),
            forbidden("domain/a.py", 9, "infrastructure.db"),
            forbidden("domain/a.py", 1, "infrastructure.db"),
            forbidden("domain/a.py", 4, "application.play"),
        ];
        let found: Vec<&Forbidden> = found.iter().collect();
        let (text, count) = written(&found).unwrap();
        assert_eq!(count, 3);
        assert!(text.starts_with(HEADER), "{text}");
        let read = parse(&text).unwrap();
        assert_eq!(read.count, 3);
        assert_eq!(
            read.entries,
            [
                entry("domain/a.py", "application.play"),
                entry("domain/a.py", "infrastructure.db"),
                entry("domain/b.py", "infrastructure.db"),
            ]
        );
        assert!(problems(&read.entries).is_empty());
        assert_eq!(written(&[]), None);
    }

    #[test]
    fn an_entry_freezes_its_import_in_its_file_on_any_line_and_nothing_else() {
        let found = [
            forbidden("domain/model.py", 3, "infrastructure.db"),
            forbidden("domain/model.py", 9, "infrastructure.db"),
            forbidden("domain/model.py", 4, "application.play"),
            forbidden("domain/other.py", 1, "infrastructure.db"),
        ];
        let found: Vec<&Forbidden> = found.iter().collect();
        let entries = [
            entry("domain/model.py", "infrastructure.db"),
            entry("domain/gone.py", "infrastructure.db"),
        ];
        let sorted = sort(&found, &entries);
        assert_eq!(sorted.baselined.len(), 2);
        assert_eq!(
            sorted
                .forbidden
                .iter()
                .map(|f| f.detail.as_str())
                .collect::<Vec<_>>(),
            [
                "domain/model.py:4: imports application.play",
                "domain/other.py:1: imports infrastructure.db"
            ]
        );
        assert_eq!(sorted.stale, [&entries[1]]);
    }

    /// What the check finds of a copy of each of `names` in two units, all of one form and none of another.
    fn copied(names: &[&str]) -> Vec<Forbidden> {
        let function = |unit: &str, name: &str| Function {
            home: Home {
                part: None,
                unit: unit.to_string(),
                shared: false,
            },
            file: format!("{unit}/{name}.py"),
            line: 1,
            language: Language::Python,
            body: Body {
                names: vec![name.to_string()],
                start: 0,
                end: 9,
                tokens: [Token::Name(name.into()), Token::Literal(name.into())]
                    .into_iter()
                    .chain((0..30).map(|n| Token::Mark(n.to_string())))
                    .collect(),
            },
        };
        let functions: Vec<Function> = names
            .iter()
            .flat_map(|name| [function("mail", name), function("orders", name)])
            .collect();
        copies::findings(&functions, &copies::groups(&functions), &[])
    }

    #[test]
    fn an_entry_of_a_copy_names_neither_of_two_that_have_its_form_and_holds_when_one_is_left() {
        let (one, two) = (copied(&["save"]), copied(&["save", "drop"]));
        let frozen = |found: &[Forbidden]| -> Vec<Entry> {
            found.iter().map(|f| entry(&f.file, &f.import)).collect()
        };
        let sorted = |found: &[Forbidden], entries: &[Entry]| {
            let found: Vec<&Forbidden> = found.iter().collect();
            let sorted = sort(&found, entries);
            [
                sorted.baselined.len(),
                sorted.forbidden.len(),
                sorted.stale.len(),
                sorted.of_two.len(),
            ]
        };
        assert_eq!(sorted(&one, &frozen(&one)), [2, 0, 0, 0]);
        // Another copy of its form came: both fail, and no entry is one to prune
        assert_eq!(sorted(&two, &frozen(&one)), [0, 4, 0, 2]);
        // Two were frozen, and one of them is joined: the other is frozen still, and the entries of that one go
        assert_eq!(sorted(&two, &frozen(&two)), [4, 0, 0, 0]);
        assert_eq!(sorted(&one, &frozen(&two)), [2, 0, 2, 0]);
        let (found, entries): (Vec<&Forbidden>, _) = (two.iter().collect(), frozen(&one));
        let rest = sort(&found, &entries);
        let (entry, keys) = &rest.of_two[0];
        let said = of_two(entry, keys);
        assert!(
            said.starts_with(&format!(
                ".config/rotproof-baseline.toml: {} in mail/save.py freezes nothing now, as another copy of its form \
                 came beside it: {} here.",
                one[0].import, two[0].import
            )),
            "{said}"
        );
    }

    #[test]
    fn more_entries_than_the_count_is_a_finding_and_fewer_is_not() {
        assert_eq!(over_count(0, 0), None);
        assert_eq!(over_count(3, 3), None);
        assert_eq!(over_count(2, 3), None);
        let found = over_count(4, 3).unwrap();
        assert!(
            found.starts_with(".config/rotproof-baseline.toml: 4 entries, and count is 3,"),
            "{found}"
        );
    }

    #[test]
    fn the_line_says_how_many_remain_and_that_a_spent_file_is_removed() {
        assert_eq!(
            remaining(12),
            "baseline: 12 entries remain in .config/rotproof-baseline.toml"
        );
        assert_eq!(
            remaining(1),
            "baseline: 1 entry remains in .config/rotproof-baseline.toml"
        );
        assert!(remaining(0).ends_with("remove the file"));
    }

    #[test]
    fn pruning_removes_only_the_entries_named_and_lowers_the_count_to_what_is_left() {
        let found = [
            forbidden("a.py", 1, "x"),
            forbidden("b.py", 1, "y"),
            forbidden("c.py", 1, "z"),
        ];
        let found: Vec<&Forbidden> = found.iter().collect();
        let (text, _) = written(&found).unwrap();
        let left = without(&text, &[&entry("b.py", "y")]).unwrap();
        let read = parse(&left).unwrap();
        assert_eq!(read.count, 2);
        assert_eq!(read.entries, [entry("a.py", "x"), entry("c.py", "z")]);
        assert!(left.starts_with(HEADER));
        let none = without(&left, &[&entry("a.py", "x"), &entry("c.py", "z")]).unwrap();
        let read = parse(&none).unwrap();
        assert_eq!((read.count, read.entries.len()), (0, 0));
        assert!(none.starts_with(HEADER), "{none}");
        // An entry deleted by hand leaves the count above the entries, which pruning lowers though it removes none
        let by_hand = text.replace("\n[[entry]]\nfrom = \"b.py\"\nimport = \"y\"\n", "");
        assert_eq!(parse(&by_hand).unwrap().count, 3);
        assert_eq!(parse(&without(&by_hand, &[]).unwrap()).unwrap().count, 2);
    }

    #[test]
    fn a_broken_file_is_named() {
        assert!(
            parse("[[entry]]\nfrom = \"a\"\nimport = \"b\"\n")
                .unwrap_err()
                .contains("count is missing")
        );
        assert!(
            parse("count = 1\n[[entry]]\nfrom = \"a\"\nimport = \"b\"\nreason = \"c\"\n")
                .unwrap_err()
                .contains("reason")
        );
        assert!(parse("count = -1\n").is_err());
        let found = problems(&[entry(" ", "b"), entry("a", "b"), entry("a", "b")]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].ends_with("has no from") && found[1].contains("two entries"));
    }
}
