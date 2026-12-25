//! The copies of a function a project keeps, each with its reason, in the approvals file: what [`crate::copies`] finds
//! says that two functions are written alike, and only a person can say that they are two all the same.
//!
//! What tells one from two is what happens when one of them changes alone. If that is right, the two hold two pieces of
//! knowledge that look alike today; if it is an accident, they hold one.
//!
//! - **[`Apart`]: each may change alone.** The entry names the copy by its key and the units it stands in, never a
//!   place, so moving or renaming a function keeps it, and the copy in one more unit is not covered. When one of the
//!   two changes so that they are no copy any more, the entry goes; when both change alike the key is another, and the
//!   copy fails again: two that change together were one. While another copy has its form too, the entry names neither
//!   ([`crate::copies::CopyKey`]). Only a person decides it, so it is signed as an approval is.
//!   Two functions of one unit are covered only by an entry that names that unit alone: beside a copy in another unit,
//!   a second one in the unit is a function to call, and nobody said it of that one.
//! - **[`Together`]: they must change together,** and cannot be one: a part imports nothing of another, so two parts of
//!   one stack have no place for the one. The entry names the functions, and their bodies are compared on every run, to
//!   the last name and string, whatever their length: a change of one alone fails. The copy passes in exchange for that
//!   comparison, so nothing is left for a person to weigh: an agent writes it, and it is not signed.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use toml_edit::{Array, InlineTable, Table, value};

use crate::approvals::{APPROVALS, Approved};
use crate::bodies::Token;
use crate::copies::{Function, Group, Home, KEY, Pair, listed};

/// The heading what is wrong with an entry of [`Together`] is printed under.
pub const HEADING: &str = "two functions that change together are the same (one in each of two parts, which the \
                           approvals file names as one rule that cannot stand in one place: change the others as the \
                           one was, to the last name and string)";

/// A copy whose functions each may change alone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Apart {
    /// The key of the copy, as the check names it: `copy:ed67102f`
    pub copy: String,
    /// The units it stands in, as [`unit_of`] names them
    pub units: Vec<String>,
    pub reason: String,
    pub approved: Approved,
}

/// Functions of two parts or more that hold one rule.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Together {
    /// The functions, as [`places`] names them
    pub places: Vec<String>,
    pub reason: String,
}

/// Every copy the approvals file keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeptCopies {
    pub apart: Vec<Apart>,
    pub together: Vec<Together>,
}

/// How an entry names the unit `home`: by its name, which no two units of a repository share, and the one unit of a
/// project or a part that declares none by the directory it is of, which no name of a unit can be: `ui/`, `./`.
pub fn unit_of(home: &Home) -> String {
    match (&home.part, home.unit.as_str()) {
        (Some(part), "") => format!("{part}/"),
        (None, "") => "./".to_string(),
        (_, name) => name.to_string(),
    }
}

/// How an entry names each of `functions`, in their order: `ui/src/domain/a.ts::Cart.total`, the file from the root and
/// the names of the function from the outermost. A name a file defines again is told from the first by its place among
/// them, `Cart.total#2`, so that an entry names one function.
pub fn places(functions: &[Function]) -> Vec<String> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    functions
        .iter()
        .map(|function| {
            let name = format!("{}::{}", function.file, function.body.names.join("."));
            let nth = seen.entry(name.clone()).or_default();
            *nth += 1;
            if *nth == 1 {
                name
            } else {
                format!("{name}#{nth}")
            }
        })
        .collect()
}

/// What is wrong with the entries as they are written, each said once.
pub fn problems(kept: &KeptCopies) -> Vec<String> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in &kept.apart {
        let name = format!("the entry for {}", entry.copy);
        if !is_key(&entry.copy) {
            found.push(format!(
                "{APPROVALS}: {:?} is no copy: an entry of apart names it as `rotproof check` does ({KEY}ed67102f)",
                entry.copy
            ));
        } else if !seen.insert(&entry.copy) {
            found.push(format!("{APPROVALS}: two entries for {}", entry.copy));
        }
        if entry.units.is_empty() {
            found.push(format!("{APPROVALS}: {name} names no unit in units"));
        }
        found.extend(crate::approvals::unsigned(
            &name,
            &entry.reason,
            &entry.approved,
        ));
    }
    for entry in &kept.together {
        let name = format!("the entry for {}", listed(entry.places.clone()));
        let places: BTreeSet<&String> = entry.places.iter().collect();
        if places.len() < 2 || places.len() < entry.places.len() {
            found.push(format!(
                "{APPROVALS}: an entry of together names two functions or more in places, each once, and this one \
                 names {:?}",
                entry.places
            ));
        }
        if entry.reason.trim().is_empty() {
            found.push(format!("{APPROVALS}: {name} has no reason"));
        }
    }
    found
}

/// Whether `text` is the key of a copy.
fn is_key(text: &str) -> bool {
    text.strip_prefix(KEY).is_some_and(|form| {
        form.len() == 8
            && form
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// The copies found, against the entries that keep some.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// Each copy no entry covers the whole of, with the pairs left
    pub left: Vec<Group>,
    /// Each entry of [`Apart`] that names more than it covers, by its place in the list, with the units it does cover:
    /// none when it covers nothing
    pub loose: Vec<(usize, BTreeSet<String>)>,
    /// What is wrong with each entry of [`Apart`] whose form more than one copy has now, one of which nothing keeps: it
    /// names none of them, and holds again when one is left, so it is not one to take out
    pub of_two: Vec<String>,
    /// What is wrong with the entries of [`Together`] as the code is now
    pub differing: Vec<String>,
    /// How each entry that covers something is printed on every run
    pub shown: Vec<String>,
}

/// Judge `groups`, the copies among `functions`, by the entries `kept`.
///
/// A pair is covered by an entry of [`Apart`] for its copy that names the units of both functions, and by one of
/// [`Together`] that names both functions, in two parts: the pairs left are what fails, so a copy in one more unit is
/// found with all the places it is in. Of two functions of one unit, the entry names that unit and no other. An entry
/// under the key of the form covers nothing of a copy that is kept by a key of its own too: that one was written while
/// two copies had the form, and says which.
///
/// `unread` says that a file of the code could not be read: a function that is not found may be in it, so no entry is
/// said to name too much, or a function that is gone.
pub fn judge(functions: &[Function], groups: &[Group], kept: &KeptCopies, unread: bool) -> Judged {
    let mut judged = Judged::default();
    let units: Vec<String> = functions.iter().map(|f| unit_of(&f.home)).collect();
    let places = places(functions);
    let together = |pair: &Pair| {
        functions[pair.first].home.part != functions[pair.second].home.part
            && kept.together.iter().any(|entry| {
                entry.places.contains(&places[pair.first])
                    && entry.places.contains(&places[pair.second])
            })
    };
    for group in groups {
        let pairs: Vec<Pair> = group
            .pairs
            .iter()
            .filter(|pair| {
                !together(pair)
                    && !(kept.apart.iter()).any(|entry| covers(kept, &units, entry, group, pair))
            })
            .copied()
            .collect();
        if !pairs.is_empty() {
            judged.left.push(Group {
                named: group.named.clone(),
                pairs,
            });
        }
    }
    judge_apart(functions, groups, kept, &units, unread, &mut judged);
    judge_together(functions, &places, kept, unread, &mut judged);
    judged
}

/// Whether the copy `group` is kept apart by a key of its own.
fn kept_by_own(kept: &KeptCopies, group: &Group) -> bool {
    kept.apart.iter().any(|e| group.named.is_own(&e.copy))
}

/// Whether `entry`, one of `kept`, covers the two functions of `pair`, of the copy `group`, as [`judge`] says.
/// `units` names the unit of each function.
fn covers(kept: &KeptCopies, units: &[String], entry: &Apart, group: &Group, pair: &Pair) -> bool {
    let (one, other) = (&units[pair.first], &units[pair.second]);
    group.named.is(&entry.copy)
        && (group.named.is_own(&entry.copy) || !kept_by_own(kept, group))
        && entry.units.contains(one)
        && entry.units.contains(other)
        && (one != other || entry.units.iter().all(|unit| unit == one))
}

/// Each entry of [`Apart`] against the copies, once `judged` holds the pairs left: what it covers, to print, and
/// whether it names more than that, or none of two copies of its form.
fn judge_apart(
    functions: &[Function],
    groups: &[Group],
    kept: &KeptCopies,
    units: &[String],
    unread: bool,
    judged: &mut Judged,
) {
    for (n, entry) in kept.apart.iter().enumerate() {
        let covered: BTreeSet<usize> = groups
            .iter()
            .flat_map(|group| group.pairs.iter().map(move |pair| (group, pair)))
            .filter(|(group, pair)| covers(kept, units, entry, group, pair))
            .flat_map(|(_, pair)| [pair.first, pair.second])
            .collect();
        let used: BTreeSet<String> = covered.iter().map(|&at| units[at].clone()).collect();
        if !covered.is_empty() {
            judged.shown.push(format!(
                "{} apart in {}: {} ({}, {}); now {}",
                entry.copy,
                listed(used.iter().cloned().collect()),
                entry.reason,
                entry.approved.by,
                entry.approved.at,
                listed(covered.iter().map(|&at| functions[at].said()).collect())
            ));
        }
        let of_two = |group: &&Group| group.named.is_of_two(&entry.copy);
        let keyed: Vec<String> = (groups.iter().filter(of_two))
            .filter(|group| kept_by_own(kept, group))
            .map(Group::key)
            .collect();
        if judged
            .left
            .iter()
            .filter(of_two)
            .any(|group| !kept_by_own(kept, group))
        {
            let end = if keyed.is_empty() {
                "Join the one that came, and the entry holds again; or, when the user says that both may stay, keep each \
                 by its own key"
                    .to_string()
            } else {
                format!(
                    "An entry of its own is there for {} already: join what is left, or keep it by its own key too when \
                     the user says that it may stay, and `rotproof approve --prune` then takes this one out",
                    listed(keyed)
                )
            };
            judged.of_two.push(format!(
                "{APPROVALS}: {} is kept apart in {}, and names none now, as more than one copy has its form: {}. {end}",
                entry.copy,
                listed(entry.units.clone()),
                listed(of_form(groups, &entry.copy))
            ));
        } else if !unread && used != entry.units.iter().cloned().collect() {
            judged.loose.push((n, used));
        }
    }
}

/// Each entry of [`Together`] against the functions, named as `places` names them.
fn judge_together(
    functions: &[Function],
    places: &[String],
    kept: &KeptCopies,
    unread: bool,
    judged: &mut Judged,
) {
    let at: BTreeMap<&String, usize> = places.iter().zip(0..).collect();
    for entry in &kept.together {
        let held: Vec<&Function> = entry
            .places
            .iter()
            .filter_map(|place| at.get(place).map(|&at| &functions[at]))
            .collect();
        let gone: Vec<String> = entry
            .places
            .iter()
            .filter(|place| !at.contains_key(place))
            .cloned()
            .collect();
        let shown = format!(
            "{} change together: {}",
            listed(entry.places.clone()),
            entry.reason
        );
        if unread && !gone.is_empty() {
            judged.shown.push(format!(
                "{shown}; not compared now, as {} may be in a file that cannot be read",
                listed(gone)
            ));
            continue;
        }
        match differing(entry, &held, gone) {
            Some(why) => {
                let again = defined_again(functions, places, &entry.places);
                judged.differing.push(format!("{why}{again}"));
            }
            None => judged.shown.push(shown),
        }
    }
}

/// The key of each of `groups` whose form is the one that `key` is of, when more than one has it.
pub fn of_form(groups: &[Group], key: &str) -> Vec<String> {
    groups
        .iter()
        .filter(|group| group.named.is_of_two(key))
        .map(Group::key)
        .collect()
}

/// Of the functions `named` in an entry, those whose name their file defines more than once, each with its line: a
/// function that came above one of them takes the name it had. Nothing when there is none.
fn defined_again(functions: &[Function], places: &[String], named: &[String]) -> String {
    let name = |place: &str| match place.rsplit_once('#') {
        Some((name, nth)) if nth.parse::<usize>().is_ok() => name.to_string(),
        _ => place.to_string(),
    };
    let names: BTreeSet<String> = named.iter().map(|place| name(place)).collect();
    names
        .into_iter()
        .filter_map(|of| {
            let all: Vec<String> = places
                .iter()
                .zip(functions)
                .filter(|(place, _)| name(place) == of)
                .map(|(place, function)| format!("{place} (line {})", function.line))
                .collect();
            (all.len() > 1).then(|| {
                format!(
                    ". The file defines that name more than once, so see that places names the one meant: {}",
                    listed(all)
                )
            })
        })
        .collect()
}

/// What is wrong with the entry `entry` as the code is now, of whose functions `held` are there and `gone` are not, or
/// `None` when all are there, each in a part of its own, and the same.
fn differing(entry: &Together, held: &[&Function], gone: Vec<String>) -> Option<String> {
    let start = format!("{APPROVALS}: {}", listed(entry.places.clone()));
    if !gone.is_empty() {
        return Some(format!(
            "{start} change together ({}), and no check finds {} (it moved, was renamed or is gone): name it as it is \
             now in places, or, when it is gone, take the entry out",
            entry.reason,
            listed(gone)
        ));
    }
    let parts: BTreeSet<&Option<String>> = held.iter().map(|f| &f.home.part).collect();
    if parts.len() < held.len() {
        return Some(format!(
            "{start} are not each in a part of its own: within a part, keep one function and call it, in a shared unit \
             when units share it, and take the entry out"
        ));
    }
    difference(held).map(|how| {
        format!(
            "{start} change together ({}), and differ now {how}: change the others as the one was. When they hold one \
             rule no longer, say so to the user before the entry goes",
            entry.reason
        )
    })
}

/// In what the bodies of `functions` differ, or `None` when they are the same to the last name and string.
fn difference(functions: &[&Function]) -> Option<&'static str> {
    let (first, others) = functions.split_first()?;
    let (mut name, mut literal) = (false, false);
    for other in others {
        let (one, other) = (&first.body.tokens, &other.body.tokens);
        let mut more = one.len() != other.len();
        for (a, b) in one.iter().zip(other).filter(|(a, b)| a != b) {
            match (a, b) {
                (Token::Name(_), Token::Name(_)) => name = true,
                (Token::Literal(_), Token::Literal(_)) => literal = true,
                _ => more = true,
            }
        }
        if more {
            return Some("in what they do");
        }
    }
    match (name, literal) {
        (false, false) => None,
        (true, false) => Some("in a name"),
        (false, true) => Some("in a string or a number"),
        (true, true) => Some("in a name, and in a string or a number"),
    }
}

/// The finding for an entry of [`Apart`] that names more units than hold the copy: `covered` are the ones that do.
pub fn loose(entry: &Apart, covered: &BTreeSet<String>) -> String {
    let uncovered: Vec<String> = entry
        .units
        .iter()
        .filter(|unit| !covered.contains(*unit))
        .cloned()
        .collect();
    let what = if covered.is_empty() {
        "no two functions there are that copy (one was changed, joined or taken out, or it is kept by another key)"
            .to_string()
    } else {
        format!("no function of {} is that copy now", listed(uncovered))
    };
    format!(
        "{APPROVALS}: {} is kept apart in {}, but {what}. Run `rotproof approve --prune`",
        entry.copy,
        listed(entry.units.clone())
    )
}

/// The units the copy `group` stands in, for an entry of [`Apart`] over the one of `kept` that names it, or why it can
/// have none: two functions of one unit that stand in another too, of which no entry covers the two; or there is an
/// entry for it, and `unread` says, as in [`judge`], that the functions it was written of may be in a file that is not
/// read.
pub fn units_apart(
    functions: &[Function],
    group: &Group,
    kept: &[Apart],
    unread: bool,
) -> Result<Vec<String>, String> {
    if unread && let Some(entry) = kept.iter().find(|entry| group.named.is(&entry.copy)) {
        return Err(format!(
            "{} is kept apart in {} already, and a function of it may be in a file that cannot be read, which \
             `rotproof check` names: fix that file first",
            entry.copy,
            listed(entry.units.clone())
        ));
    }
    let unit = |at: usize| unit_of(&functions[at].home);
    let units: BTreeSet<String> = group.places().into_iter().map(unit).collect();
    let twice: BTreeSet<String> = group
        .pairs
        .iter()
        .filter(|pair| unit(pair.first) == unit(pair.second))
        .map(|pair| unit(pair.first))
        .collect();
    if units.len() > 1 && !twice.is_empty() {
        return Err(format!(
            "{} stands more than once in {}, and in another unit too: keep one function in each unit and call it there \
             first. Only what is left in two units is said to change apart",
            group.key(),
            listed(twice.into_iter().collect())
        ));
    }
    Ok(units.into_iter().collect())
}

/// Why the functions of the copy `group` cannot be said to change together: two of them are in one part, where they
/// are made one, or two are not the same.
pub fn may_change_together(functions: &[Function], group: &Group) -> Result<(), String> {
    let key = group.key();
    let of: Vec<&Function> = group
        .places()
        .into_iter()
        .map(|at| &functions[at])
        .collect();
    let parts: BTreeSet<&Option<String>> = of.iter().map(|f| &f.home.part).collect();
    if parts.len() < of.len() {
        return Err(format!(
            "{key} stands more than once in one part: keep one function there and call it. Only one function in each of \
             two parts or more is said to change together"
        ));
    }
    match difference(&of) {
        None => Ok(()),
        Some(how) => Err(format!(
            "the functions of {key} are not the same, they differ {how}: make them so, to the last name and string, \
             before they are said to change together, or ask the user whether each may change alone"
        )),
    }
}

/// The functions of the copy `group`, for an entry of [`Together`] in the place of those of `kept` that name one of
/// them, or why it can have none ([`may_change_together`]): or one of those entries names a function that is there
/// still and is not of the copy. It was changed alone, or left behind, and the entry is what says so. `unread` is as in
/// [`judge`].
pub fn places_together(
    functions: &[Function],
    group: &Group,
    kept: &[Together],
    unread: bool,
) -> Result<Vec<String>, String> {
    may_change_together(functions, group)?;
    let all = places(functions);
    let new: Vec<String> = group
        .places()
        .into_iter()
        .map(|at| all[at].clone())
        .collect();
    for entry in kept
        .iter()
        .filter(|entry| entry.places.iter().any(|place| new.contains(place)))
    {
        let (there, gone): (Vec<String>, Vec<String>) = entry
            .places
            .iter()
            .filter(|place| !new.contains(place))
            .cloned()
            .partition(|place| all.contains(place));
        if !there.is_empty() {
            let out = if entry.places.len() - there.len() < 2 {
                "the entry out"
            } else {
                "it out of places"
            };
            return Err(format!(
                "{} change together, as {APPROVALS} says, and {} is not as the others are: change it the same way \
                 first. When it holds another rule now, say so to the user, and take {out}{}",
                listed(entry.places.clone()),
                listed(there),
                defined_again(functions, &all, &entry.places)
            ));
        }
        if unread && !gone.is_empty() {
            return Err(format!(
                "{} may be in a file that cannot be read, which `rotproof check` names: fix that file first",
                listed(gone)
            ));
        }
    }
    Ok(new)
}

impl Apart {
    /// The entry as a table of the approvals file.
    pub fn table(&self) -> Table {
        let mut table = Table::new();
        table.insert("copy", value(&self.copy));
        table.insert("units", value(lines(&self.units)));
        table.insert("reason", value(&self.reason));
        let mut approved = InlineTable::new();
        approved.insert("by", self.approved.by.as_str().into());
        approved.insert("at", self.approved.at.as_str().into());
        table.insert("approved", value(approved));
        table
    }
}

impl Together {
    /// The entry as a table of the approvals file.
    pub fn table(&self) -> Table {
        let mut table = Table::new();
        table.insert("places", value(lines(&self.places)));
        table.insert("reason", value(&self.reason));
        table
    }
}

/// `texts` as an array: each on a line of its own when one is a path, as those are long.
pub fn lines(texts: &[String]) -> Array {
    let mut array: Array = texts.iter().map(String::as_str).collect();
    if texts.iter().any(|text| text.contains("::")) {
        for item in array.iter_mut() {
            item.decor_mut().set_prefix("\n    ");
        }
        array.set_trailing_comma(true);
        array.set_trailing("\n");
    }
    array
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bodies::{Body, Token};
    use crate::copies::groups;
    use crate::layers::Language;

    /// A function called `name` in the unit `unit` of `part`, whose body is 30 names after `text`, a string.
    fn function(part: Option<&str>, unit: &str, name: &str, text: &str) -> Function {
        let mut tokens = vec![Token::Literal(text.to_string())];
        tokens.extend((0..30).map(|n| Token::Name(format!("x{n}"))));
        Function {
            home: Home {
                part: part.map(str::to_string),
                unit: unit.to_string(),
                shared: false,
            },
            file: format!(
                "{}{unit}/a.ts",
                part.map(|p| format!("{p}/")).unwrap_or_default()
            ),
            line: 3,
            language: Language::TypeScript,
            body: Body {
                names: vec![name.to_string()],
                start: 0,
                end: 9,
                tokens,
            },
        }
    }

    fn apart(copy: &str, units: &[&str]) -> KeptCopies {
        KeptCopies {
            apart: vec![Apart {
                copy: copy.to_string(),
                units: units.iter().map(|unit| unit.to_string()).collect(),
                reason: "each asks another service".to_string(),
                approved: Approved {
                    by: "someone".to_string(),
                    at: "2026-12-25T09:00:00+09:00".to_string(),
                },
            }],
            together: Vec::new(),
        }
    }

    fn together(places: &[&str]) -> KeptCopies {
        KeptCopies {
            apart: Vec::new(),
            together: vec![Together {
                places: places.iter().map(|place| place.to_string()).collect(),
                reason: "one rule, two deploys".to_string(),
            }],
        }
    }

    /// The places of what is left.
    fn left(functions: &[Function], judged: &Judged) -> Vec<Vec<String>> {
        judged
            .left
            .iter()
            .map(|group| {
                group
                    .places()
                    .into_iter()
                    .map(|at| places(functions)[at].clone())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_copy_kept_apart_passes_in_the_units_it_names_and_fails_with_every_place_in_one_more() {
        let functions = [
            function(None, "mail", "f", "a"),
            function(None, "orders", "g", "b"),
        ];
        let found = groups(&functions);
        let key = found[0].key();
        let judged = judge(&functions, &found, &apart(&key, &["mail", "orders"]), false);
        assert_eq!(judged.left, []);
        assert_eq!(judged.loose, []);
        assert_eq!(
            judged.shown,
            [format!(
                "{key} apart in mail and orders: each asks another service (someone, 2026-12-25T09:00:00+09:00); now \
                 mail/a.ts:3 f and orders/a.ts:3 g"
            )]
        );
        // One more unit is a copy of each of the two, and the pair the entry covers is not among what fails
        let functions = [&functions[..], &[function(None, "invoice", "h", "c")]].concat();
        let judged = judge(
            &functions,
            &groups(&functions),
            &apart(&key, &["mail", "orders"]),
            false,
        );
        assert_eq!(judged.left[0].pairs.len(), 2);
        assert_eq!(left(&functions, &judged)[0].len(), 3);
        // Another copy is not covered, whatever its units
        let judged = judge(
            &functions,
            &groups(&functions),
            &apart("copy:00000000", &["mail", "orders", "invoice"]),
            false,
        );
        assert_eq!(judged.left[0].pairs.len(), 3);
        assert_eq!(judged.loose, [(0, BTreeSet::new())]);
        assert!(judged.shown.is_empty());
    }

    #[test]
    fn an_entry_names_none_of_two_copies_of_its_form_and_is_not_one_to_take_out_till_each_is_kept()
    {
        // A copy of another name and another string beside the first: of one form, and none of it
        let other = |unit: &str| {
            let mut drop = function(None, unit, "drop", "b");
            drop.body.tokens[4] = Token::Name("other".to_string());
            drop
        };
        let first = [
            function(None, "mail", "save", "a"),
            function(None, "orders", "save", "a"),
        ];
        let both = [&first[..], &[other("mail"), other("orders")]].concat();
        let (alone, two) = (groups(&first), groups(&both));
        let entry = |key: &str| apart(key, &["mail", "orders"]);
        let kept = entry(&alone[0].key());
        assert_eq!(judge(&first, &alone, &kept, false).left, []);
        let judged = judge(&both, &two, &kept, false);
        assert_eq!(
            (judged.left.len(), judged.loose.len()),
            (2, 0),
            "{judged:?}"
        );
        assert_eq!(
            judged.of_two,
            [format!(
                ".config/rotproof-approved.toml: {} is kept apart in mail and orders, and names none now, as more than \
                 one copy has its form: {} and {}. Join the one that came, and the entry holds again; or, when the user \
                 says that both may stay, keep each by its own key",
                alone[0].key(),
                two[0].key(),
                two[1].key()
            )]
        );
        // With one of them kept by its own key, it names none still: which of the two it was said of nobody knows
        let one = KeptCopies {
            apart: [kept.apart.clone(), entry(&two[0].key()).apart].concat(),
            together: Vec::new(),
        };
        let judged = judge(&both, &two, &one, false);
        assert_eq!(
            (judged.left.len(), judged.loose.len(), judged.of_two.len()),
            (1, 0, 1),
            "{judged:?}"
        );
        assert!(
            judged.of_two[0].ends_with(&format!(
                ". An entry of its own is there for {} already: join what is left, or keep it by its own key too when \
                 the user says that it may stay, and `rotproof approve --prune` then takes this one out",
                two[0].key()
            )),
            "{judged:?}"
        );
        // With both, there is nothing left that it could be of
        let each = KeptCopies {
            apart: [one.apart.clone(), entry(&two[1].key()).apart].concat(),
            together: Vec::new(),
        };
        let judged = judge(&both, &two, &each, false);
        assert_eq!(judged.left, []);
        assert_eq!(judged.loose, [(0, BTreeSet::new())]);
        // Nor when one of them comes into one more unit, and fails there
        let third = [&both[..], &[function(None, "invoice", "save", "a")]].concat();
        let judged = judge(&third, &groups(&third), &each, false);
        assert_eq!(
            (judged.left.len(), judged.of_two.len()),
            (1, 0),
            "{judged:?}"
        );
        assert_eq!(judged.loose, [(0, BTreeSet::new())]);
        // What was kept of one of two holds when the other is joined
        let judged = judge(&first, &alone, &entry(&two[0].key()), false);
        assert_eq!(
            (judged.left.len(), judged.loose.len()),
            (0, 0),
            "{judged:?}"
        );
        // Beside the entry it was kept by before, which is one too many then: a copy counts once
        let judged = judge(&first, &alone, &one, false);
        assert_eq!(
            (judged.left.len(), judged.shown.len()),
            (0, 1),
            "{judged:?}"
        );
        assert_eq!(judged.loose, [(0, BTreeSet::new())]);
    }

    #[test]
    fn an_entry_is_not_written_over_while_a_file_cannot_be_read() {
        // Of the copy the entry was written of, one function is in the file, and this is another copy of its form
        let functions = [
            function(None, "invoice", "f", "a"),
            function(None, "tax", "g", "b"),
        ];
        let found = groups(&functions);
        let kept = apart(&found[0].key(), &["mail", "orders"]).apart;
        let why = units_apart(&functions, &found[0], &kept, true).unwrap_err();
        assert!(
            why.contains("kept apart in mail and orders already")
                && why.contains("fix that file first"),
            "{why}"
        );
        for (kept, unread) in [(&kept[..], false), (&[], true)] {
            let units = units_apart(&functions, &found[0], kept, unread).unwrap();
            assert_eq!(units, ["invoice", "tax"]);
        }
    }

    #[test]
    fn an_entry_that_names_a_unit_with_no_such_function_is_loose_and_keeps_the_others() {
        let functions = [
            function(None, "mail", "f", "a"),
            function(None, "orders", "g", "b"),
        ];
        let found = groups(&functions);
        let kept = apart(&found[0].key(), &["invoice", "mail", "orders"]);
        let judged = judge(&functions, &found, &kept, false);
        assert_eq!(judged.left, []);
        assert_eq!(judged.loose.len(), 1);
        // The third function may be in a file that cannot be read
        assert_eq!(judge(&functions, &found, &kept, true).loose, []);
        assert_eq!(judge(&[], &[], &kept, true), Judged::default());
        let said = loose(&kept.apart[0], &judged.loose[0].1);
        assert!(
            said.contains(
                "but no function of invoice is that copy now. Run `rotproof approve --prune`"
            ),
            "{said}"
        );
        let said = loose(&kept.apart[0], &BTreeSet::new());
        assert!(
            said.contains("no two functions there are that copy"),
            "{said}"
        );
    }

    #[test]
    fn two_functions_that_change_together_pass_while_they_are_the_same_and_fail_when_one_changes() {
        let places = ["ui//a.ts::f", "api//a.ts::f"];
        let of = |text: &str| {
            [
                function(Some("ui"), "", "f", "a"),
                function(Some("api"), "", "f", text),
            ]
        };
        let same = of("a");
        let judged = judge(&same, &groups(&same), &together(&places), false);
        assert_eq!((judged.left.len(), judged.differing.len()), (0, 0));
        assert_eq!(
            judged.shown,
            ["ui//a.ts::f and api//a.ts::f change together: one rule, two deploys"]
        );
        // Another string in one of them is a copy still, which the entry covers, and a finding of its own
        let other = of("b");
        let judged = judge(&other, &groups(&other), &together(&places), false);
        assert!(judged.left.is_empty());
        assert!(
            judged.differing[0].contains("differ now in a string or a number"),
            "{judged:?}"
        );
        // Changed until it is no copy, and shorter than a body that is compared
        let mut changed = of("a");
        changed[1].body.tokens.truncate(5);
        assert!(groups(&changed).is_empty());
        let judged = judge(&changed, &[], &together(&places), false);
        assert!(
            judged.differing[0].contains("differ now in what they do"),
            "{judged:?}"
        );
        // A function that is not there
        let judged = judge(&same[..1], &[], &together(&places), false);
        assert!(
            judged.differing[0].contains("no check finds api//a.ts::f"),
            "{judged:?}"
        );
        let judged = judge(&same[..1], &[], &together(&places), true);
        assert_eq!(judged.differing, Vec::<String>::new());
        assert!(
            judged.shown[0].ends_with("as api//a.ts::f may be in a file that cannot be read"),
            "{judged:?}"
        );
    }

    #[test]
    fn two_functions_of_one_part_are_not_said_to_change_together() {
        let functions = [
            function(None, "mail", "f", "a"),
            function(None, "orders", "f", "a"),
        ];
        let found = groups(&functions);
        let judged = judge(
            &functions,
            &found,
            &together(&["mail/a.ts::f", "orders/a.ts::f"]),
            false,
        );
        assert_eq!(judged.left, found);
        assert!(
            judged.differing[0].contains("not each in a part of its own"),
            "{judged:?}"
        );
        assert!(
            places_together(&functions, &found[0], &[], false)
                .unwrap_err()
                .contains("more than once in one part")
        );
        let parted = [
            function(Some("ui"), "", "f", "a"),
            function(Some("api"), "", "f", "b"),
        ];
        assert!(
            places_together(&parted, &groups(&parted)[0], &[], false)
                .unwrap_err()
                .contains("are not the same, they differ in a string or a number")
        );
    }

    #[test]
    fn a_name_that_is_another_in_one_of_two_is_a_change_of_one_alone() {
        // Names renamed one for one are a copy, and so are two that change together only when they are not
        let renamed = |text: &str| {
            let mut other = function(Some("api"), "", "f", text);
            other.body.tokens[4] = Token::Name("other".to_string());
            [function(Some("ui"), "", "f", "a"), other]
        };
        let said = |functions: &[Function]| {
            let kept = together(&["ui//a.ts::f", "api//a.ts::f"]);
            judge(functions, &groups(functions), &kept, false).differing[0].clone()
        };
        let one = renamed("a");
        assert_eq!(groups(&one).len(), 1);
        assert!(
            said(&one).contains("differ now in a name: "),
            "{}",
            said(&one)
        );
        let why = places_together(&one, &groups(&one)[0], &[], false).unwrap_err();
        assert!(why.contains("they differ in a name: make them so"), "{why}");
        let both = renamed("b");
        assert!(
            said(&both).contains("differ now in a name, and in a string or a number: "),
            "{}",
            said(&both)
        );
    }

    #[test]
    fn a_name_a_file_has_twice_is_each_of_them_by_its_place() {
        let mut functions = [
            function(Some("ui"), "", "f", "a"),
            function(Some("ui"), "", "f", "b"),
            function(Some("ui"), "", "g", "b"),
            function(Some("api"), "", "f", "b"),
        ];
        functions[1].body.tokens.push(Token::Name("y".to_string()));
        functions[3].body.tokens.push(Token::Name("y".to_string()));
        assert_eq!(
            places(&functions),
            [
                "ui//a.ts::f",
                "ui//a.ts::f#2",
                "ui//a.ts::g",
                "api//a.ts::f"
            ]
        );
        let found = groups(&functions);
        let pair = found
            .iter()
            .find(|group| group.places() == BTreeSet::from([1, 3]))
            .unwrap();
        let named = places_together(&functions, pair, &[], false).unwrap();
        assert_eq!(named, ["ui//a.ts::f#2", "api//a.ts::f"]);
        let names: Vec<&str> = named.iter().map(String::as_str).collect();
        assert!(
            judge(&functions, &found, &together(&names), false)
                .differing
                .is_empty()
        );
        // The first is another function, whatever the second is like
        let judged = judge(
            &functions,
            &found,
            &together(&["ui//a.ts::f", "api//a.ts::f"]),
            false,
        );
        assert_eq!(judged.differing.len(), 1, "{judged:?}");
        let twice = ". The file defines that name more than once, so see that places names the one meant: ui//a.ts::f \
                     (line 3) and ui//a.ts::f#2 (line 3)";
        assert!(judged.differing[0].ends_with(twice), "{judged:?}");
        let kept = together(&["ui//a.ts::f", "api//a.ts::f"]).together;
        let why = places_together(&functions, pair, &kept, false).unwrap_err();
        assert!(why.ends_with(twice), "{why}");
        assert!(why.contains("and take the entry out."), "{why}");
    }

    #[test]
    fn an_entry_makes_way_only_when_what_it_loses_is_gone() {
        let all = [
            function(Some("ui"), "", "f", "a"),
            function(Some("api"), "", "f", "a"),
            function(Some("admin"), "", "f", "b"),
        ];
        let of = |functions: &[Function], kept: &[&str], unread: bool| {
            let two = &groups(&functions[..2])[0];
            places_together(functions, two, &together(kept).together, unread)
        };
        let three = ["ui/old.ts::f", "api//a.ts::f", "admin//a.ts::f"];
        // The one that moved makes way, and the one that was changed alone does not
        let why = of(&all, &three, false).unwrap_err();
        assert!(
            why.contains(
                "and admin//a.ts::f is not as the others are: change it the same way first"
            ),
            "{why}"
        );
        assert!(why.ends_with("and take it out of places"), "{why}");
        let named = ["ui//a.ts::f", "api//a.ts::f"];
        assert_eq!(of(&all[..2], &three, false).unwrap(), named);
        let why = of(&all[..2], &three, true).unwrap_err();
        assert!(
            why.contains("may be in a file that cannot be read"),
            "{why}"
        );
        // An entry of other functions is not in the way
        assert_eq!(
            of(&all, &["x/a.ts::f", "admin//a.ts::f"], true).unwrap(),
            named
        );
    }

    #[test]
    fn a_second_function_of_a_unit_is_kept_apart_by_an_entry_of_that_unit_alone() {
        let twice = [
            function(None, "mail", "f", "a"),
            function(None, "mail", "g", "a"),
        ];
        let found = groups(&twice);
        let key = found[0].key();
        assert_eq!(
            units_apart(&twice, &found[0], &[], false).unwrap(),
            ["mail"]
        );
        assert_eq!(
            judge(&twice, &found, &apart(&key, &["mail"]), false).left,
            []
        );
        // Beside a copy in another unit it is one more function, which nobody said a word of
        let functions = [&twice[..], &[function(None, "orders", "h", "b")]].concat();
        let found = groups(&functions);
        let judged = judge(&functions, &found, &apart(&key, &["mail", "orders"]), false);
        assert_eq!(judged.left.len(), 1);
        assert_eq!(judged.left[0].places(), BTreeSet::from([0, 1]));
        assert_eq!(judged.loose, []);
        let why = units_apart(&functions, &found[0], &[], false).unwrap_err();
        assert!(
            why.contains("more than once in mail, and in another unit too"),
            "{why}"
        );
    }

    #[test]
    fn the_unit_of_a_project_that_declares_none_is_named_by_its_directory() {
        let functions = [
            function(Some("ui"), "", "f", "a"),
            function(Some("api"), "billing", "f", "a"),
        ];
        assert_eq!(
            units_apart(&functions, &groups(&functions)[0], &[], true).unwrap(),
            ["billing", "ui/"]
        );
        assert_eq!(unit_of(&function(None, "", "f", "a").home), "./");
    }

    #[test]
    fn an_entry_written_wrong_is_named() {
        let mut kept = apart("mail", &[]);
        kept.apart[0].reason = " ".to_string();
        kept.apart[0].approved.at = "2026-12-25".to_string();
        let one = apart("copy:ed67102f", &["mail"]).apart.remove(0);
        kept.apart.extend([one.clone(), one]);
        kept.together = together(&["ui/a.ts::f"]).together;
        kept.together[0].reason = String::new();
        let found = problems(&kept);
        for why in [
            "\"mail\" is no copy",
            "names no unit in units",
            "the entry for mail has no reason",
            "the entry for ui/a.ts::f has no reason",
            "not a datetime with a time zone",
            "two entries for copy:ed67102f",
            "names two functions or more",
        ] {
            assert_eq!(
                found.iter().filter(|said| said.contains(why)).count(),
                1,
                "{why}: {found:?}"
            );
        }
        assert_eq!(found.len(), 7, "{found:?}");
    }
}
