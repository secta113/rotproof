//! The approvals: imports the layer table forbids that were approved with a reason, kept in one file,
//! `.config/rotproof-approved.toml`.
//!
//! - **An entry is keyed by the file that imports and what it imports,** never by the line, so moving an import does
//!   not undo its approval, and importing something else is not covered.
//! - **An approved import passes, and is printed on every run.** An approval never hides.
//! - **An entry that matches no forbidden import fails.** The import moved away, was fixed, or became allowed: the
//!   approval goes with it, through `rotproof approve --prune`, instead of waiting for the next import to cover.
//!
//! The file holds, too, the copies of a function that are kept ([`crate::kept_copies`]), which are no import: they are
//! read and written here, and judged there.
//!
//! `rotproof approve` adds an entry, with the reason it is given by `--reason`. The rules here take the file's text
//! and the forbidden imports `application` found, and give back what passes and what fails.

use std::collections::BTreeSet;

use chrono::DateTime;
use serde::Deserialize;
use toml_edit::{DocumentMut, InlineTable, Table, value};

use crate::copies::CopyKey;
use crate::declaration::DECLARATION;
use crate::entries::{Key, empty_fields, key_of, named, two_entries, unmatched};
use crate::forbidden::{Forbidden, Rule};
use crate::kept_copies::{Apart, KeptCopies, Together, lines};
use crate::toml_text::{entries_of, put_entry, remove_entries, remove_where, replace_list};

/// The approvals file, from the root.
pub const APPROVALS: &str = ".config/rotproof-approved.toml";

/// The heading an entry that is wrong or matches nothing is printed under.
pub const HEADING: &str = "every approval matches a forbidden import or a copy";

/// The heading more entries than `approved_max` of the declaration are printed under.
pub const MAX_HEADING: &str = "the approvals stay within approved_max";

/// What the approvals file says at its top, when `rotproof approve` starts it.
const HEADER: &str = "\
# Imports the layer table forbids, and the I/O and the raw types that are named as an import is, kept with a reason.
# `rotproof check` passes each one and prints it on every run, and fails on an entry that matches no forbidden import.
# `rotproof approve <file> <import>... --reason \"<why>\"` adds an entry for each, when the user asked for the exception;
# `rotproof approve --prune` removes the entries that match nothing. A copy of a function is kept here too: as `apart`,
# when the user says that each may change alone (`--apart`), or as `together`, when it is in two parts of one stack and
# all change as one (`--together`).
";

/// An import the project keeps for good.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// The file that imports, from the root: a `.py` or TypeScript file, or a crate's `Cargo.toml`
    pub from: String,
    /// What it imports, as the check names it: a Python dotted name (`from m import n` is `m.n`, whether `n` is a
    /// module or not), a TypeScript specifier, a crate's dependency
    pub import: String,
    pub reason: String,
    pub approved: Approved,
}

/// Who approved an entry and when, as OKF's `verified`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approved {
    pub by: String,
    /// A datetime with a time zone, as RFC 3339 writes it
    pub at: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    kept: Vec<Kept>,
    #[serde(default)]
    apart: Vec<Apart>,
    #[serde(default)]
    together: Vec<Together>,
}

/// The entries the approvals file `text` holds, the imports and the copies, or why it cannot be read.
pub fn parse(text: &str) -> Result<(Vec<Kept>, KeptCopies), String> {
    toml::from_str::<File>(text)
        .map(|file| {
            let copies = KeptCopies {
                apart: file.apart,
                together: file.together,
            };
            (file.kept, copies)
        })
        .map_err(|e| format!("{APPROVALS}: {}", e.message()))
}

/// What is wrong with the reason and the signature of the entry called `name`: one left empty, and a time that is not a
/// datetime with a time zone.
pub(crate) fn unsigned(name: &str, reason: &str, approved: &Approved) -> Vec<String> {
    let mut found: Vec<String> = [("reason", reason), ("approved.by", &approved.by)]
        .into_iter()
        .filter(|(_, text)| text.trim().is_empty())
        .map(|(field, _)| format!("{APPROVALS}: {name} has no {field}"))
        .collect();
    if DateTime::parse_from_rfc3339(&approved.at).is_err() {
        found.push(format!(
            "{APPROVALS}: {name} has approved.at {:?}, not a datetime with a time zone (2026-10-06T09:00:00+09:00)",
            approved.at
        ));
    }
    found
}

/// What is wrong with the entries, each said once: a field left empty, a time that is not a datetime with a time
/// zone, and two entries for one import.
pub fn problems(entries: &[Kept]) -> Vec<String> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in entries {
        let key = entry.key();
        found.extend(empty_fields(APPROVALS, key));
        found.extend(unsigned(
            &format!("the entry for {}", named(key)),
            &entry.reason,
            &entry.approved,
        ));
        found.extend(two_entries(APPROVALS, &mut seen, key));
    }
    found
}

/// The forbidden imports `found` against the approvals `entries`.
#[derive(Debug, PartialEq, Eq)]
pub struct Sorted<'a> {
    /// Each forbidden import an entry approves, with the entry
    pub approved: Vec<(&'a Forbidden, &'a Kept)>,
    /// Each forbidden import no entry approves
    pub forbidden: Vec<&'a Forbidden>,
    /// Each entry that approves nothing found
    pub stale: Vec<&'a Kept>,
}

/// Sort `found` by the approvals `entries`: an entry approves every forbidden import of its import in its file, on any
/// line. None approves a copy, which is no import: an entry written by hand for one matches nothing.
pub fn sort<'a>(found: &'a [Forbidden], entries: &'a [Kept]) -> Sorted<'a> {
    let approvable = |f: &&Forbidden| !matches!(f.rule, Rule::Copy(_));
    let entry_for = |f: &Forbidden| {
        entries
            .iter()
            .find(|entry| approvable(&f) && entry.key() == key_of(f))
    };
    let mut sorted = Sorted {
        approved: Vec::new(),
        forbidden: Vec::new(),
        stale: Vec::new(),
    };
    for f in found {
        match entry_for(f) {
            Some(entry) => sorted.approved.push((f, entry)),
            None => sorted.forbidden.push(f),
        }
    }
    let keys: Vec<Key> = entries.iter().map(Kept::key).collect();
    let found_keys: Vec<Key> = found.iter().filter(approvable).map(key_of).collect();
    sorted.stale = unmatched(&keys, &found_keys)
        .into_iter()
        .map(|at| &entries[at])
        .collect();
    sorted
}

/// What `rotproof check` finds when the project holds more approvals than `approved_max` of the declaration lets it
/// (`None`: no limit). Every entry counts, an entry that matches nothing too, which fails on its own as well. Only the
/// project raises the limit, in the declaration, where the diff shows it.
pub fn over_limit(count: usize, max: Option<u32>) -> Option<String> {
    let max = max?;
    (count > usize::try_from(max).unwrap_or(usize::MAX)).then(|| {
        format!(
            "{APPROVALS}: {count} approvals, and approved_max in {DECLARATION} is {max}: fix an approved import, or a \
             copy kept apart, and run `rotproof approve --prune`, or let the user decide to raise approved_max, which \
             is never raised to pass the check"
        )
    })
}

/// How an approved import is printed on every run.
pub fn shown(entry: &Kept) -> String {
    format!(
        "{} in {}: {} ({}, {})",
        entry.import, entry.from, entry.reason, entry.approved.by, entry.approved.at
    )
}

/// How each approval in `sorted` is printed on every run, one line for each entry in the order the entries first
/// approve something. An entry that approves an entry of the table of I/O the inner layers do none of also says the
/// names the file uses under it now, from every finding it approves, so that a reason that no longer fits is seen:
/// `shutil in domain/a.py: <reason> (<by>, <at>); now used: copyfile, rmtree`.
pub fn shown_all(sorted: &Sorted) -> Vec<String> {
    let mut lines: Vec<(&Kept, BTreeSet<&str>)> = Vec::new();
    for (found, entry) in &sorted.approved {
        let at = match lines
            .iter()
            .position(|(seen, _)| std::ptr::eq(*seen, *entry))
        {
            Some(at) => at,
            None => {
                lines.push((entry, BTreeSet::new()));
                lines.len() - 1
            }
        };
        if let Rule::InnerIo { names } = &found.rule {
            lines[at].1.extend(names.iter().map(String::as_str));
        }
    }
    lines
        .into_iter()
        .map(|(entry, names)| {
            let line = shown(entry);
            if names.is_empty() {
                line
            } else {
                format!(
                    "{line}; now used: {}",
                    names.into_iter().collect::<Vec<_>>().join(", ")
                )
            }
        })
        .collect()
}

/// The finding for an entry that matches no forbidden import.
pub fn stale(entry: &Kept) -> String {
    if entry.import.starts_with(crate::raw_html::KEY) {
        return crate::raw_html::stale(APPROVALS, &entry.from, &entry.import);
    }
    format!(
        "{APPROVALS}: approved, but no such forbidden import: {} in {} (it moved away, was fixed, or became allowed). \
         Run `rotproof approve --prune`",
        entry.import, entry.from
    )
}

/// The approvals file `text` (`None` when it does not exist yet) with `entry` added at its end. The comments and the
/// entries already there are kept.
pub fn with_kept(text: Option<&str>, entry: &Kept) -> Result<String, String> {
    let mut table = Table::new();
    table.insert("from", value(&entry.from));
    table.insert("import", value(&entry.import));
    table.insert("reason", value(&entry.reason));
    let mut approved = InlineTable::new();
    approved.insert("by", entry.approved.by.as_str().into());
    approved.insert("at", entry.approved.at.as_str().into());
    table.insert("approved", value(approved));
    with_entry(text, "kept", table, |_| false)
}

/// The approvals file `text` with the copy `entry` kept apart, over the entry for that copy when there is one, by
/// either key that `named` answers to.
pub fn with_apart(text: Option<&str>, entry: &Apart, named: &CopyKey) -> Result<String, String> {
    with_entry(text, "apart", entry.table(), |table| {
        let key = table.get("copy").and_then(|item| item.as_str());
        key.is_some_and(|key| named.is(key))
    })
}

/// The approvals file `text` with the functions of `entry` said to change together, in the place of every entry that
/// names one of them: what [`crate::kept_copies::places_together`] lets go.
pub fn with_together(text: Option<&str>, entry: &Together) -> Result<String, String> {
    with_entry(text, "together", entry.table(), |table| {
        let places = table.get("places").and_then(|item| item.as_array());
        places.is_some_and(|places| {
            places
                .iter()
                .filter_map(|place| place.as_str())
                .any(|place| entry.places.iter().any(|named| named == place))
        })
    })
}

/// The approvals file `text` with `table` in its list `array`, as [`put_entry`] puts it there.
fn with_entry(
    text: Option<&str>,
    array: &str,
    table: Table,
    is: impl Fn(&Table) -> bool,
) -> Result<String, String> {
    let mut document = text
        .unwrap_or(HEADER)
        .parse::<DocumentMut>()
        .map_err(|e| format!("{APPROVALS}: {e}"))?;
    put_entry(&mut document, array, table, is).map_err(|why| format!("{APPROVALS}: {why}"))?;
    Ok(document.to_string())
}

/// The approvals file `text` with each copy of `loose` kept apart in the units it is given with alone, and its entry
/// taken out when there are none.
pub fn tightened(text: &str, loose: &[(&Apart, &BTreeSet<String>)]) -> Result<String, String> {
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|e| format!("{APPROVALS}: {e}"))?;
    let is = |table: &Table, entry: &Apart| {
        table.get("copy").and_then(|item| item.as_str()) == Some(&entry.copy)
    };
    for (entry, units) in loose {
        if units.is_empty() {
            remove_where(&mut document, "apart", |table| is(table, entry))
                .map_err(|why| format!("{APPROVALS}: {why}"))?;
            continue;
        }
        let entries =
            entries_of(&mut document, "apart").map_err(|why| format!("{APPROVALS}: {why}"))?;
        for table in entries.iter_mut() {
            if is(table, entry)
                && let Some(item) = table.get_mut("units")
            {
                let units: Vec<String> = units.iter().cloned().collect();
                replace_list(item, lines(&units));
            }
        }
    }
    Ok(document.to_string())
}

/// The approvals file `text` without the entries in `gone`. Every other entry is kept, and every comment: the ones
/// above a removed entry go above the next entry, or to the end of the file when none is left.
pub fn without(text: &str, gone: &[&Kept]) -> Result<String, String> {
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|e| format!("{APPROVALS}: {e}"))?;
    let keys: Vec<(&str, &str)> = gone
        .iter()
        .map(|g| (g.from.as_str(), g.import.as_str()))
        .collect();
    if !keys.is_empty() {
        remove_entries(&mut document, "kept", &keys)
            .map_err(|why| format!("{APPROVALS}: {why}"))?;
    }
    Ok(document.to_string())
}

impl Kept {
    /// The key the entry is matched by: its file and its import.
    pub fn key(&self) -> Key<'_> {
        (&self.from, &self.import)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(from: &str, import: &str) -> Kept {
        Kept {
            from: from.into(),
            import: import.into(),
            reason: "the framework loads it".into(),
            approved: Approved {
                by: "someone".into(),
                at: "2026-10-06T09:00:00+09:00".into(),
            },
        }
    }

    fn forbidden(file: &str, line: usize, import: &str) -> Forbidden {
        Forbidden {
            file: file.into(),
            import: import.into(),
            detail: format!("{file}:{line}: imports {import}"),
            rule: Rule::Direction,
        }
    }

    #[test]
    fn an_entry_written_reads_back_and_keeps_what_was_there() {
        let one = with_kept(None, &kept("domain/model.py", "infrastructure.db")).unwrap();
        assert!(one.starts_with(HEADER));
        assert_eq!(
            parse(&one).unwrap().0,
            [kept("domain/model.py", "infrastructure.db")]
        );
        let two = with_kept(
            Some(&one.replace(HEADER, "# our own comment\n")),
            &kept("ui/atoms/x.py", "application"),
        )
        .unwrap();
        assert!(two.starts_with("# our own comment\n"), "{two}");
        assert_eq!(parse(&two).unwrap().0.len(), 2);
        assert!(problems(&parse(&two).unwrap().0).is_empty());
    }

    #[test]
    fn an_entry_approves_its_import_in_its_file_on_any_line_and_nothing_else() {
        let found = [
            forbidden("domain/model.py", 3, "infrastructure.db"),
            forbidden("domain/model.py", 9, "infrastructure.db"),
            forbidden("domain/model.py", 4, "application.play"),
            forbidden("domain/other.py", 1, "infrastructure.db"),
        ];
        let entries = [
            kept("domain/model.py", "infrastructure.db"),
            kept("domain/gone.py", "infrastructure.db"),
        ];
        let sorted = sort(&found, &entries);
        assert_eq!(sorted.approved.len(), 2);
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

    fn io(file: &str, line: usize, import: &str, names: &[&str]) -> Forbidden {
        Forbidden {
            rule: Rule::InnerIo {
                names: names.iter().map(|name| name.to_string()).collect(),
            },
            ..forbidden(file, line, import)
        }
    }

    #[test]
    fn an_entry_of_the_io_table_is_approved_as_an_import_is_and_prints_the_names_the_file_uses_now()
    {
        let found = [
            io("domain/a.py", 1, "shutil", &["rmtree"]),
            io("domain/a.py", 7, "shutil", &["copyfile", "rmtree"]),
            io("domain/a.py", 2, "socket", &[]),
            forbidden("domain/a.py", 3, "infrastructure.db"),
            io("domain/b.py", 1, "shutil", &["copy"]),
        ];
        let entries = [
            kept("domain/a.py", "shutil"),
            kept("domain/a.py", "infrastructure.db"),
            kept("domain/b.py", "socket"),
        ];
        let sorted = sort(&found, &entries);
        // The entry for `socket` in `b.py` approves nothing, and `socket` in `a.py` and `shutil` in `b.py` are not
        // approved
        assert_eq!(sorted.forbidden.len(), 2);
        assert_eq!(sorted.stale, [&entries[2]]);
        let said = shown_all(&sorted);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].starts_with(
            "shutil in domain/a.py: the framework loads it (someone, 2026-10-06T09:00:00+09:00)"
        ));
        assert!(
            said[0].ends_with("; now used: copyfile, rmtree"),
            "{}",
            said[0]
        );
        // An entry of the layer table says nothing of names, and neither does one that uses none by name
        assert_eq!(said[1], shown(&entries[1]));
    }

    #[test]
    fn a_broken_entry_is_named() {
        let mut empty = kept("domain/model.py", "infrastructure.db");
        empty.reason = " ".into();
        empty.approved.at = "2026-10-06".into();
        let found = problems(&[empty.clone(), empty]);
        assert_eq!(found.len(), 5, "{found:?}");
        assert!(found[0].ends_with("has no reason"));
        assert!(found[1].contains("not a datetime with a time zone"));
        assert!(found[4].contains("two entries"));
        // A field the file does not know fails, so a misspelled one is not dropped in silence
        assert!(
            parse("[[kept]]\nfrom = \"a\"\nimport = \"b\"\nreason = \"c\"\nbecause = \"d\"\n")
                .unwrap_err()
                .contains("because")
        );
    }

    #[test]
    fn more_approvals_than_the_limit_is_a_finding_and_no_limit_is_none() {
        assert_eq!(over_limit(1000, None), None);
        assert_eq!(over_limit(0, Some(0)), None);
        assert_eq!(over_limit(3, Some(3)), None);
        let found = over_limit(4, Some(3)).unwrap();
        assert!(
            found.starts_with(".config/rotproof-approved.toml: 4 approvals, and approved_max in .config/rotproof.toml is 3:"),
            "{found}"
        );
        assert!(over_limit(1, Some(0)).is_some());
    }

    #[test]
    fn pruning_removes_only_the_entries_named() {
        let text = with_kept(None, &kept("a.py", "x")).unwrap();
        let text = with_kept(Some(&text), &kept("b.py", "y")).unwrap();
        let gone = kept("a.py", "x");
        let left = without(&text, &[&gone]).unwrap();
        assert_eq!(parse(&left).unwrap().0, [kept("b.py", "y")]);
        assert!(left.starts_with(HEADER));
        let none = without(&left, &[&kept("b.py", "y")]).unwrap();
        assert_eq!(none, HEADER);
        assert_eq!(parse(&none).unwrap().0, []);
    }

    fn apart(copy: &str, units: &[&str], reason: &str) -> Apart {
        Apart {
            copy: copy.into(),
            units: units.iter().map(|unit| unit.to_string()).collect(),
            reason: reason.into(),
            approved: kept("", "").approved,
        }
    }

    /// The key of a copy that is the only one of its form
    fn alone(form: &str) -> CopyKey {
        CopyKey::alone(form.to_string(), vec![format!("{form}-own")])
    }

    fn together(places: &[&str], reason: &str) -> Together {
        Together {
            places: places.iter().map(|place| place.to_string()).collect(),
            reason: reason.into(),
        }
    }

    #[test]
    fn a_kept_copy_is_written_beside_the_imports_and_again_in_the_place_it_has() {
        let one = apart("copy:ed67102f", &["mail", "orders"], "each its own");
        let that = alone("copy:ed67102f");
        let text = with_kept(None, &kept("a.py", "x")).unwrap();
        let text = with_apart(Some(&text), &one, &that).unwrap();
        let two = together(&["ui/a.ts::f", "api/b.ts::f"], "one rule");
        let text = with_together(Some(&text), &two).unwrap();
        assert!(text.starts_with(HEADER), "{text}");
        assert!(
            text.ends_with(
                "\n[[apart]]\ncopy = \"copy:ed67102f\"\nunits = [\"mail\", \"orders\"]\nreason = \"each its own\"\n\
                 approved = { by = \"someone\", at = \"2026-10-06T09:00:00+09:00\" }\n\n[[together]]\nplaces = [\n    \
                 \"ui/a.ts::f\",\n    \"api/b.ts::f\",\n]\nreason = \"one rule\"\n"
            ),
            "{text}"
        );
        let (imports, copies) = parse(&text).unwrap();
        assert_eq!(imports, [kept("a.py", "x")]);
        assert_eq!(copies.apart, [one]);
        assert_eq!(copies.together, [two]);

        // Kept again, each is written over the entry it has, below the comment above that one
        let text = text
            .replace("[[apart]]", "# asked on Monday\n[[apart]]")
            .replace("[[together]]", "# see the issue\n[[together]]");
        let text = with_kept(Some(&text), &kept("b.py", "y")).unwrap();
        let wider = apart(
            "copy:ed67102f",
            &["invoice", "mail", "orders"],
            "asked again",
        );
        let text = with_apart(Some(&text), &wider, &that).unwrap();
        let moved = together(&["api/c.ts::f", "ui/a.ts::f"], "one rule");
        let text = with_together(Some(&text), &moved).unwrap();
        let (imports, copies) = parse(&text).unwrap();
        assert_eq!(imports.len(), 2);
        assert_eq!(copies.apart, [wider]);
        assert_eq!(copies.together, [moved]);
        for comment in [
            "# asked on Monday\n[[apart]]",
            "# see the issue\n[[together]]",
        ] {
            assert!(text.contains(comment), "{text}");
        }
        // The comments inside an entry stay with what they are beside
        let noted = text
            .replace("asked again\"", "asked again\" # by mail")
            .replace("[[apart]]\n", "[[apart]]\n# ticket 12\n");
        let again = apart("copy:ed67102f", &["invoice", "mail"], "asked once more");
        let written = with_apart(Some(&noted), &again, &that).unwrap();
        assert_eq!(parse(&written).unwrap().1.apart, [again]);
        for comment in ["# ticket 12\ncopy = ", "\"asked once more\" # by mail\n"] {
            assert!(written.contains(comment), "{written}");
        }
        // One that names functions of two entries takes the place of both
        let text =
            with_together(Some(&text), &together(&["ui/x.ts::g", "api/x.ts::g"], "r")).unwrap();
        let all = together(&["api/x.ts::g", "ui/a.ts::f"], "one after all");
        let text = with_together(Some(&text), &all).unwrap();
        assert_eq!(parse(&text).unwrap().1.together, [all]);
    }

    #[test]
    fn an_entry_that_names_more_units_than_hold_the_copy_keeps_the_ones_that_do() {
        let one = apart("copy:00000001", &["invoice", "mail", "orders"], "a");
        let two = apart("copy:00000002", &["mail", "orders"], "b");
        let text = with_apart(None, &one, &alone(&one.copy)).unwrap();
        let text = with_apart(Some(&text), &two, &alone(&two.copy)).unwrap();
        let units = BTreeSet::from(["mail".to_string(), "orders".to_string()]);
        let left = tightened(&text, &[(&one, &units), (&two, &BTreeSet::new())]).unwrap();
        assert_eq!(
            parse(&left).unwrap().1.apart,
            [apart("copy:00000001", &["mail", "orders"], "a")]
        );
        assert!(left.starts_with(HEADER), "{left}");
    }

    #[test]
    fn a_reason_and_a_signature_of_a_copy_are_read_as_those_of_an_import_are() {
        let text = "[[apart]]\ncopy = \"copy:ed67102f\"\nunits = [\"mail\"]\nreason = \"r\"\n";
        assert!(parse(text).unwrap_err().contains("approved"), "{text}");
        let text = "[[together]]\nplaces = [\"a.ts::f\"]\nreason = \"r\"\nhash = \"x\"\n";
        assert!(parse(text).unwrap_err().contains("hash"), "{text}");
    }
}
