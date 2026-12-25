//! Copies: one function written in two places. A copy is a repetition nobody sees: when the rule it holds changes in
//! one place, the other keeps the old one, and nothing says so. Between units it is the way around the rule that no
//! unit imports another: the code goes there with no import.
//!
//! **What is compared is the body of a function** ([`crate::bodies`]), of [`FLOOR`] tokens or more, and never its name
//! or its signature. A shorter one is alike by chance as often as not, and types, constants and what a module runs as
//! it is loaded are not compared.
//!
//! - **Between two units, two bodies are one** when they are written alike but for the strings and the numbers, or but
//!   for names renamed one for one (`config` for `cfg` wherever it stands); and when the whole body of one stands in
//!   the body of the other, with the same names. Two that differ in names and in strings both are not: a save and a
//!   delete of another table have the form of each other, and no knowledge in common.
//! - **Within one unit, two bodies are one** only when they are the same to the last string: in one unit, functions
//!   beside each other that differ in a word are as often meant to.
//! - **Two languages are never compared.** Two parts of one language are, as two units are.
//!
//! Every pair is judged on its own, and the pairs that share a function make a [`Group`]: one copy, however many
//! functions hold it. A longer function in which two copies stand whole is of each, and does not make them one. Its
//! form names a copy: a hash of the language and of the body, with each name written as its place in the order they
//! appear, and with no string and no number. Renaming the function, moving it or changing a string keeps the form;
//! changing what the body does gives it another. Functions of one form need not be copies of each other (they may
//! differ in names and in strings both), so one form can have two copies that have nothing to do with each other: while
//! it has, each goes by a key of its own ([`CopyKey`]), and neither passes under what was kept of the other.
//!
//! Two that are written alike and are two all the same are kept by the project ([`crate::kept_copies`]): no rule can
//! tell.
//!
//! What ends a copy is said in the finding ([`findings`]), and functions that were copied and then changed are named
//! beside it ([`near`]), as no rule can tell them from two that were never one.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::bodies::{Body, Token};
use crate::follows::content_hash;
use crate::forbidden::{Forbidden, Rule};
use crate::kept_copies::may_change_together;
use crate::layers::Language;

/// What the key of a copy starts with, before the hash: `copy:ed67102f`.
pub const KEY: &str = "copy:";

/// What a copy goes by in a finding, in the baseline and in the approvals file: the hash of its form, and while another
/// copy has that form too, one of its own, the hash of the form and of what its functions share beside it: their names
/// or their literals, or both in one unit ([`Shared`]).
///
/// It answers to a key of its own for all that two of its functions share, so what was kept under one holds when a
/// function comes to the copy, leaves it, or changes in what the others never shared with it; and when the copy is
/// alone in its form as well. The key of the form names no copy while two have it: which of them was meant cannot be
/// told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyKey {
    form: String,
    /// One for each thing two of its functions share. The first is the one it is written by, which no other copy of the
    /// form answers to
    own: Vec<String>,
    /// Whether another copy has the form
    beside: bool,
}

impl CopyKey {
    /// The key of a copy that is the only one of its form.
    pub fn alone(form: String, own: Vec<String>) -> Self {
        let beside = false;
        Self { form, own, beside }
    }

    /// The key as it is written.
    pub fn text(&self) -> &str {
        match self.own.first() {
            Some(own) if self.beside => own,
            _ => &self.form,
        }
    }

    /// Whether `key` names this copy.
    pub fn is(&self, key: &str) -> bool {
        self.is_own(key) || (!self.beside && key == self.form)
    }

    /// Whether `key` is one of this copy's own, and not that of its form.
    pub fn is_own(&self, key: &str) -> bool {
        self.own.iter().any(|own| own == key)
    }

    /// Whether `key` is that of the form, and another copy has it too: it was kept of one of them.
    pub fn is_of_two(&self, key: &str) -> bool {
        self.beside && key == self.form
    }
}

/// The heading a copy is printed under.
pub const HEADING: &str = "no function is a copy of another, in two units or in one (when the rule a function holds \
                           changes in one place, its copy keeps the old one, and nothing says so. The body is \
                           compared, of 30 tokens or more: between two units but for the strings and numbers, or but \
                           for names renamed, and within one to the last string. Keep one and call it, with what \
                           differs as an argument: writing the copy in other words hides it and ends nothing)";

const GUIDE_TEXT: &str = include_str!("../../../project/rotproof/copies.md.in");

/// What the guide says of copies, the same in every language.
pub fn guide() -> &'static str {
    GUIDE_TEXT
}

/// The fewest tokens a body has that is compared. Measured on the copies one project had before it took them out and on
/// projects that have nothing in common: the smallest real copy has 30, and no two bodies of 30 are alike by chance.
pub const FLOOR: usize = 30;

/// The unit a function is of, as the check of copies tells one from another.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Home {
    /// The root of the part, as the declaration writes it: `None` for a project that declares no part
    pub part: Option<String>,
    /// The name of the unit: "" for the one unit of a project, or of a part, that declares none
    pub unit: String,
    /// Whether any unit may import it
    pub shared: bool,
}

/// A function that was read, with where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub home: Home,
    /// From the root
    pub file: String,
    pub line: usize,
    pub language: Language,
    pub body: Body,
}

impl Function {
    /// How a finding names it: `shop/price.py:12 Cart.total`.
    pub(crate) fn said(&self) -> String {
        format!("{}:{} {}", self.file, self.line, self.body.names.join("."))
    }
}

/// How the two functions of a pair are one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Alike {
    /// To the last string
    Same,
    /// But for strings or numbers
    Literals,
    /// But for names, each renamed one for one
    Names,
    /// The whole body of one stands in the other's
    Held,
}

/// Two functions that are copies of each other, as their places in what was judged, the first before the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pair {
    pub first: usize,
    pub second: usize,
    pub alike: Alike,
}

/// One copy: the functions that hold one body, each in a pair with another of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub named: CopyKey,
    pub pairs: Vec<Pair>,
}

impl Group {
    /// Every function of a pair, once, in the order they were judged in.
    pub fn places(&self) -> BTreeSet<usize> {
        self.pairs
            .iter()
            .flat_map(|pair| [pair.first, pair.second])
            .collect()
    }

    /// The key a finding names the copy by.
    pub fn key(&self) -> String {
        self.named.text().to_string()
    }
}

/// A body as it is compared.
struct Compared<'f> {
    /// Each token as a number, the same for the same token: a name as it is written, every literal as one
    named: Vec<u32>,
    /// The body with each name as its place in the order they appear, and every literal as one
    form: String,
    literals: Vec<&'f str>,
}

/// Every copy among `functions`, in the order of its first function.
pub fn groups(functions: &[Function]) -> Vec<Group> {
    let mut numbers = HashMap::new();
    let bodies: Vec<Option<Compared>> = functions
        .iter()
        .map(|f| (f.body.size() >= FLOOR).then(|| compared(&f.body, &mut numbers)))
        .collect();
    let mut alike: BTreeMap<(&str, &str), Vec<usize>> = BTreeMap::new();
    for (at, body) in bodies.iter().enumerate() {
        if let Some(body) = body {
            alike
                .entry((name_of(functions[at].language), &body.form))
                .or_default()
                .push(at);
        }
    }
    let holders = holders(functions, &bodies);
    // Each group, with how long the body it holds is
    let mut found: Vec<(Group, usize)> = Vec::new();
    for ((language, form), members) in &alike {
        let (pairs, sets) = pairs_of(functions, &bodies, &holders, members);
        let size = bodies[members[0]].as_ref().map_or(0, |of| of.named.len());
        let copies = copies_of(functions, &format!("{language}\n{form}"), pairs, &sets);
        found.extend(copies.into_iter().map(|group| (group, size)));
    }
    if found.is_empty() {
        return Vec::new();
    }
    let mut groups = outermost(functions, &found);
    groups.sort_by(|a, b| a.pairs.cmp(&b.pairs));
    keyed_apart(&mut groups);
    groups
}

/// The pairs among `members`, the functions of one form, and with those that hold one of them, each with the function
/// of the form that it is of: the one held, and not what holds it. The sets say which of those are of one copy.
fn pairs_of(
    functions: &[Function],
    bodies: &[Option<Compared>],
    holders: &BTreeMap<usize, Vec<usize>>,
    members: &[usize],
) -> (BTreeSet<(Pair, usize)>, Sets) {
    let mut pairs = BTreeSet::new();
    let mut sets = Sets::default();
    // The first function held of those with the same names: what is held of one is held of all
    let mut held: HashMap<&[u32], usize> = HashMap::new();
    for (n, &first) in members.iter().enumerate() {
        for &second in &members[n + 1..] {
            if let (Some(one), Some(other)) = (&bodies[first], &bodies[second])
                && let Some(alike) = as_one(&functions[first], one, &functions[second], other)
            {
                sets.join(first, second);
                let pair = Pair {
                    first,
                    second,
                    alike,
                };
                pairs.insert((pair, first));
            }
        }
        for &holder in holders.get(&first).into_iter().flatten() {
            // A function that defines a copy of this one in its body holds that, and is no copy for it
            let defines = |member: usize| {
                is_in(&functions[member], &functions[holder])
                    && bodies[first]
                        .as_ref()
                        .zip(bodies[member].as_ref())
                        .and_then(|(one, other)| {
                            as_one(&functions[first], one, &functions[member], other)
                        })
                        .is_some()
            };
            if !members.iter().any(|&member| defines(member)) {
                let pair = Pair {
                    first: first.min(holder),
                    second: first.max(holder),
                    alike: Alike::Held,
                };
                pairs.insert((pair, first));
                if let Some(body) = &bodies[first] {
                    sets.join(*held.entry(&body.named).or_insert(first), first);
                }
            }
        }
    }
    (pairs, sets)
}

/// The copies `pairs` make, one for each of the `sets`, each named by `form` and by what its functions share.
fn copies_of(
    functions: &[Function],
    form: &str,
    pairs: BTreeSet<(Pair, usize)>,
    sets: &Sets,
) -> Vec<Group> {
    // The pairs of each copy, with the function of this form that each is of: the one held, and not what holds it
    let mut copies: BTreeMap<usize, Vec<(Pair, usize)>> = BTreeMap::new();
    for (pair, of) in pairs {
        let copy = copies.entry(sets.first_of(of)).or_default();
        copy.push((pair, of));
    }
    copies
        .into_values()
        .map(|pairs| {
            let key = |of: &str| format!("{KEY}{}", content_hash(of));
            let own = shared(functions, &pairs).into_iter();
            let own = own.map(|of| key(&format!("{form}{of}"))).collect();
            let named = CopyKey::alone(key(form), own);
            let pairs = pairs.into_iter().map(|(pair, _)| pair).collect();
            Group { named, pairs }
        })
        .collect()
}

/// The groups of `found`, each with how long the body it holds is, that are not said by a longer one.
///
/// A copy of a function takes the functions in it along, and saying so of each says one copy many times: a group
/// each pair of which stands in a pair of a longer body is left out. Two functions that hold the same third one, and
/// are no copies of each other, do not take along what else they have alike.
fn outermost(functions: &[Function], found: &[(Group, usize)]) -> Vec<Group> {
    let around = around(functions);
    let of: HashMap<(usize, usize), usize> = found
        .iter()
        .flat_map(|(group, size)| {
            group
                .pairs
                .iter()
                .map(|pair| ((pair.first, pair.second), *size))
        })
        .collect();
    found
        .iter()
        .filter(|(group, size)| {
            !group.pairs.iter().all(|pair| {
                around_both(&around, pair.first, pair.second)
                    .any(|outer| of.get(&outer).is_some_and(|larger| larger > size))
            })
        })
        .map(|(group, _)| group.clone())
        .collect()
}

/// Gives each of `groups` that has the form of another a key of its own.
fn keyed_apart(groups: &mut [Group]) {
    let mut having: HashMap<String, usize> = HashMap::new();
    for group in groups.iter() {
        *having.entry(group.named.form.clone()).or_default() += 1;
    }
    // A function that holds one of two of the same names, and defines a copy of the other in its body, makes them two
    // copies whose functions share those names: their key names the copy that is written by it
    let written: HashSet<String> = (groups.iter())
        .filter_map(|group| group.named.own.first().cloned())
        .collect();
    for group in groups {
        group.named.beside = having[&group.named.form] > 1;
        let own = std::mem::take(&mut group.named.own).into_iter().enumerate();
        let own = own.filter(|(n, key)| *n == 0 || !written.contains(key));
        group.named.own = own.map(|(_, key)| key).collect();
    }
}

/// What two functions of a copy can share beside their form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Shared {
    Names,
    Literals,
    Both,
}

impl Shared {
    const ALL: [Self; 3] = [Self::Names, Self::Literals, Self::Both];

    /// It, as `body` has it, each name and literal with its length, so that two bodies never read the same. A key is a
    /// hash of this text, so another text is another key in every file that holds one.
    fn of(self, body: &Body) -> String {
        let what = match self {
            Self::Names => "names",
            Self::Literals => "literals",
            Self::Both => "names and literals",
        };
        let said = body.tokens.iter().filter_map(|token| match token {
            Token::Name(text) if self != Self::Literals => Some(text),
            Token::Literal(text) if self != Self::Names => Some(text),
            _ => None,
        });
        let said: String = said
            .map(|text| format!("{}:{text}\n", text.len()))
            .collect();
        format!("{what}\n{said}")
    }
}

/// All that two functions of a copy share, given its pairs, each with the function of its form that it is of. What it
/// is written by comes first, and no other copy of the form has two functions that share that.
///
/// It is shared by two of two units: any other function with these names is a copy of one of the two, as one of them is
/// in another unit than it, and so is any with these literals. Of all that is, it is what the most functions share, so
/// that two are left that do when one goes; and the names before the literals, as a copy is changed in its strings more
/// often than its variables are renamed. In a copy within one unit it is the names and the literals together: another
/// there may have the one alone.
fn shared(functions: &[Function], pairs: &[(Pair, usize)]) -> Vec<String> {
    let mut said: BTreeMap<usize, [String; 3]> = BTreeMap::new();
    for (pair, of) in pairs {
        let others = (pair.alike != Alike::Held).then_some([pair.first, pair.second]);
        for at in others.into_iter().flatten().chain([*of]) {
            let body = &functions[at].body;
            said.entry(at)
                .or_insert_with(|| Shared::ALL.map(|by| by.of(body)));
        }
    }
    let mut having: BTreeMap<(Shared, &str), BTreeSet<usize>> = BTreeMap::new();
    for (&at, texts) in &said {
        for (by, text) in Shared::ALL.into_iter().zip(texts) {
            having.entry((by, text)).or_default().insert(at);
        }
    }
    // What holds a body whole has its names, and any literals in their places
    for (pair, of) in pairs.iter().filter(|(pair, _)| pair.alike == Alike::Held) {
        let names = having.entry((Shared::Names, &said[of][0])).or_default();
        names.extend([pair.first, pair.second]);
    }
    let mut shared: Vec<_> = having
        .into_iter()
        .filter(|(_, by)| by.len() > 1)
        .map(|((what, text), by)| {
            let units: BTreeSet<&Home> = by.iter().map(|&at| &functions[at].home).collect();
            let one = units.len() == 1;
            (
                (one, Reverse(by.len()), one != (what == Shared::Both), what),
                text,
            )
        })
        .collect();
    shared.sort_unstable();
    shared
        .into_iter()
        .map(|(_, text)| text.to_string())
        .collect()
}

/// Functions as sets that share none: each one that is not the first of its set, with one before it that is in it too.
#[derive(Default)]
struct Sets(HashMap<usize, usize>);

impl Sets {
    fn first_of(&self, mut at: usize) -> usize {
        while let Some(&before) = self.0.get(&at) {
            at = before;
        }
        at
    }

    fn join(&mut self, one: usize, other: usize) {
        let (one, other) = (self.first_of(one), self.first_of(other));
        if one != other {
            self.0.insert(one.max(other), one.min(other));
        }
    }
}

/// For each function, itself and those it is defined in.
fn around(functions: &[Function]) -> Vec<Vec<usize>> {
    let mut files: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, function) in functions.iter().enumerate() {
        files.entry(&function.file).or_default().push(at);
    }
    functions
        .iter()
        .enumerate()
        .map(|(at, function)| {
            files[function.file.as_str()]
                .iter()
                .copied()
                .filter(|&other| other == at || is_in(function, &functions[other]))
                .collect()
        })
        .collect()
}

/// Every two functions of which `one` stands in the first and `other` in the second, as a [`Pair`] has its places.
fn around_both(
    around: &[Vec<usize>],
    one: usize,
    other: usize,
) -> impl Iterator<Item = (usize, usize)> {
    around[one]
        .iter()
        .flat_map(move |&a| around[other].iter().map(move |&b| (a.min(b), a.max(b))))
}

/// Whether `inner` is defined in `outer`.
fn is_in(inner: &Function, outer: &Function) -> bool {
    inner.file == outer.file
        && outer.body.start <= inner.body.start
        && inner.body.end <= outer.body.end
        && (outer.body.start, outer.body.end) != (inner.body.start, inner.body.end)
}

/// How two functions whose bodies have one form are copies of each other, or `None` when they are not.
fn as_one(a: &Function, one: &Compared, b: &Function, other: &Compared) -> Option<Alike> {
    match (one.named == other.named, one.literals == other.literals) {
        (true, true) => Some(Alike::Same),
        _ if a.home == b.home => None,
        (true, false) => Some(Alike::Literals),
        (false, true) => Some(Alike::Names),
        (false, false) => None,
    }
}

/// For each function, those of another unit whose body holds the whole of its body and more.
fn holders(functions: &[Function], bodies: &[Option<Compared>]) -> BTreeMap<usize, Vec<usize>> {
    let mut starts: HashMap<&[u32], Vec<usize>> = HashMap::new();
    for (at, body) in bodies.iter().enumerate() {
        if let Some(body) = body {
            starts.entry(&body.named[..FLOOR]).or_default().push(at);
        }
    }
    let mut found: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (holder, body) in bodies.iter().enumerate() {
        let Some(body) = body else { continue };
        for (from, window) in body.named.windows(FLOOR).enumerate() {
            for &held in starts.get(window).into_iter().flatten() {
                let Some(inner) = &bodies[held] else {
                    continue;
                };
                if functions[held].home != functions[holder].home
                    && functions[held].language == functions[holder].language
                    && inner.named.len() < body.named.len()
                    && body.named[from..].starts_with(&inner.named)
                {
                    let holders = found.entry(held).or_default();
                    if !holders.contains(&holder) {
                        holders.push(holder);
                    }
                }
            }
        }
    }
    found
}

/// `body` as it is compared, its tokens numbered by `numbers`.
fn compared<'f>(body: &'f Body, numbers: &mut HashMap<(u8, &'f str), u32>) -> Compared<'f> {
    let mut named = Vec::with_capacity(body.tokens.len());
    let mut form = String::new();
    let mut literals = Vec::new();
    let mut names: HashMap<&str, usize> = HashMap::new();
    for token in &body.tokens {
        // What a token is goes before its text, so that a name is never taken for a mark
        let key = match token {
            Token::Name(text) => {
                let next = names.len();
                let place = *names.entry(text).or_insert(next);
                form.push_str(&format!("name {place}\n"));
                (0, text.as_str())
            }
            Token::Literal(text) => {
                literals.push(text.as_str());
                form.push_str("literal\n");
                (1, "")
            }
            Token::Mark(text) => {
                form.push_str(&format!("mark {text}\n"));
                (2, text.as_str())
            }
            Token::In => {
                form.push_str("in\n");
                (3, "in")
            }
            Token::Out => {
                form.push_str("out\n");
                (3, "out")
            }
        };
        let next = u32::try_from(numbers.len()).unwrap_or(u32::MAX);
        named.push(*numbers.entry(key).or_insert(next));
    }
    Compared {
        named,
        form,
        literals,
    }
}

/// A language as a key puts it in order.
fn name_of(language: Language) -> &'static str {
    match language {
        Language::Python => "python",
        Language::TypeScript => "typescript",
        Language::Rust => "rust",
    }
}

/// What the baseline keeps of the copies of `groups`: a finding for each file a copy stands in, keyed by the file and
/// the copy, so that a copy in one more file is a new one. Every finding of a group says the same, the whole of it.
/// `shared` is every shared unit of the project.
pub fn findings(functions: &[Function], groups: &[Group], shared: &[Home]) -> Vec<Forbidden> {
    groups
        .iter()
        .flat_map(|group| {
            let detail = detail(functions, group, shared);
            let files: BTreeSet<&str> = group
                .places()
                .into_iter()
                .map(|place| functions[place].file.as_str())
                .collect();
            files.into_iter().map(move |file| Forbidden {
                file: file.to_string(),
                import: group.key(),
                detail: detail.clone(),
                rule: Rule::Copy(group.named.clone()),
            })
        })
        .collect()
}

/// Why `rotproof approve <file> <import>` keeps no copy, whose key it was given as an import.
pub fn not_approved(key: &str) -> String {
    format!(
        "{key} is a copy, not an import: keep one function and call it, as `rotproof check` says where. When the user \
         says that each of the functions may change alone, `rotproof approve --apart {key} --reason \"<why>\"` keeps them"
    )
}

/// What a finding says of a group: where each copy is, how they are alike, and what ends it.
fn detail(functions: &[Function], group: &Group, shared: &[Home]) -> String {
    // Of two bodies one of which stands in the other, the longer is the one that holds it
    let holding: BTreeSet<usize> = group
        .pairs
        .iter()
        .filter(|pair| pair.alike == Alike::Held)
        .map(|pair| {
            let long = |at: usize| functions[at].body.tokens.len();
            if long(pair.first) > long(pair.second) {
                pair.first
            } else {
                pair.second
            }
        })
        .collect();
    let named = |places: &mut dyn Iterator<Item = usize>| {
        listed(places.map(|at| functions[at].said()).collect())
    };
    let one = named(&mut group.places().difference(&holding).copied());
    let alike: BTreeSet<Alike> = group.pairs.iter().map(|pair| pair.alike).collect();
    let but = match (
        alike.contains(&Alike::Literals),
        alike.contains(&Alike::Names),
    ) {
        (false, false) => "",
        (true, false) => " but for strings or numbers",
        (false, true) => " but for names",
        (true, true) => " but for names, or for strings or numbers",
    };
    let held = if holding.is_empty() {
        String::new()
    } else {
        format!(
            ", which stands whole in {}",
            named(&mut holding.iter().copied())
        )
    };
    // Where the function can be called as it is: neither what holds it among other things nor what is defined in one
    let callable: BTreeSet<&Home> = group
        .places()
        .difference(&holding)
        .map(|&at| &functions[at])
        .filter(|function| !functions.iter().any(|outer| is_in(function, outer)))
        .map(|function| &function.home)
        .collect();
    format!(
        "{}: one body{but} in {one}{held}: {}",
        group.key(),
        advice(functions, group, &callable, shared)
    )
}

/// What ends the copy `group`, which is a function of its own in the units `callable`.
fn advice(
    functions: &[Function],
    group: &Group,
    callable: &BTreeSet<&Home>,
    shared: &[Home],
) -> String {
    let homes: BTreeSet<&Home> = group
        .places()
        .into_iter()
        .map(|at| &functions[at].home)
        .collect();
    let parts: BTreeSet<&Option<String>> = homes.iter().map(|home| &home.part).collect();
    if homes.len() == 1 {
        return "keep one, and call it from the others".to_string();
    }
    if parts.len() > 1 {
        let together = match may_change_together(functions, group) {
            Ok(()) => "say",
            Err(_) => {
                "make the functions the same to the last name and string, one in each part, and say"
            }
        };
        return format!(
            "a part imports nothing of another: make them one part, with units, and keep the function in a shared one; \
             or, when they stay two parts, {together} that the functions change together, with `rotproof approve \
             --together {} --reason \"<why they cannot be one>\"`",
            group.key()
        );
    }
    let named = |homes: &[&Home]| listed(homes.iter().map(|home| home.unit.clone()).collect());
    let (having, others): (Vec<&Home>, Vec<&Home>) = homes
        .iter()
        .copied()
        .partition(|home| home.shared && callable.contains(home));
    match having.as_slice() {
        [] => {
            let open: Vec<&Home> = shared
                .iter()
                .filter(|home| home.part == others[0].part)
                .collect();
            let into = if open.is_empty() {
                "a shared unit (declare one, with shared = true)".to_string()
            } else {
                format!("a shared unit ({})", named(&open))
            };
            format!("move it into {into}, and call it from {}", named(&others))
        }
        [one] => format!(
            "{} is shared and has it: keep that one, and call it from {}, passed in by composition where no import may \
             reach it",
            one.unit,
            named(&others)
        ),
        _ => format!(
            "{} are shared and have it: keep it in one of them, and call it from the others",
            named(&having)
        ),
    }
}

/// `names` as a sentence lists them: `a`, `a and b`, `a, b and c`.
pub(crate) fn listed(mut names: Vec<String>) -> String {
    let last = names.pop().unwrap_or_default();
    if names.is_empty() {
        last
    } else {
        format!("{} and {last}", names.join(", "))
    }
}

/// The fewest tokens a body has that is said to be like another when it is no copy: a shorter one is like many.
const NEAR_FLOOR: usize = 60;

/// How much alike two bodies are that are said to be, in hundredths of the runs of [`RUN`] tokens the two have.
/// Measured as [`FLOOR`] was: functions that were copied and then changed share 85 and more, and no two others more
/// than 82.
const NEAR: usize = 85;

/// The tokens in a run.
const RUN: usize = 4;

/// What is like a copy between the units that hold the copies of `failing`, and is none by the rule: functions of
/// [`NEAR_FLOOR`] tokens or more that were copied and then changed. A line for each set of them, for whoever reads the
/// findings: it fails nothing by itself, and is said only where a copy between those units is found. `groups` is every
/// copy, those that pass too: two functions of one, or in two of one, are not said again, and a function that is like a
/// copy is said of one of its places.
pub fn near(functions: &[Function], groups: &[Group], failing: &[Group]) -> Vec<String> {
    let mut beside: BTreeSet<(&Home, &Home)> = BTreeSet::new();
    for pair in failing.iter().flat_map(|group| &group.pairs) {
        let (one, other) = (&functions[pair.first].home, &functions[pair.second].home);
        if one != other {
            beside.insert((one, other));
            beside.insert((other, one));
        }
    }
    if beside.is_empty() {
        return Vec::new();
    }
    let pairs: HashSet<(usize, usize)> = groups
        .iter()
        .flat_map(|group| &group.pairs)
        .map(|pair| (pair.first, pair.second))
        .collect();
    let around = around(functions);
    let runs = Runs::of(
        functions
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                f.body.size() >= NEAR_FLOOR && beside.iter().any(|(home, _)| **home == f.home)
            })
            .map(|(at, f)| (at, &f.body)),
    );
    // What holds a copy whole is longer, and what is like the one need not be like the other
    let mut copies = Sets::default();
    for pair in groups.iter().flat_map(|group| &group.pairs) {
        if pair.alike != Alike::Held {
            copies.join(pair.first, pair.second);
        }
    }
    // Each copy, or function that is none, that is like another, with the first of its functions that is
    let mut said: BTreeMap<usize, usize> = BTreeMap::new();
    let mut alike = Vec::new();
    let mut sets = Sets::default();
    for (a, b, share) in runs.alike(|a, b| {
        functions[a].language == functions[b].language
            && beside.contains(&(&functions[a].home, &functions[b].home))
    }) {
        if around_both(&around, a, b).any(|pair| pairs.contains(&pair)) {
            continue;
        }
        for at in [a, b] {
            let place = said.entry(copies.first_of(at)).or_insert(at);
            *place = at.min(*place);
        }
        let (one, other) = (copies.first_of(a), copies.first_of(b));
        sets.join(one, other);
        alike.push((one, share));
    }
    // Each set of them, with how much alike the two least alike that made it are
    let mut found: BTreeMap<usize, (BTreeSet<usize>, usize)> = BTreeMap::new();
    for (&one, &place) in &said {
        let (places, least) = found.entry(sets.first_of(one)).or_default();
        places.insert(place);
        *least = 100;
    }
    for (one, share) in alike {
        if let Some((_, least)) = found.get_mut(&sets.first_of(one)) {
            *least = share.min(*least);
        }
    }
    found
        .into_values()
        .filter(|(places, _)| places.len() > 1)
        .map(|(places, least)| {
            format!(
                "no copy by the rule, but each {least}% alike or more to another, or to a copy of it: {}: see whether \
                 it was copied too",
                listed(places.into_iter().map(|at| functions[at].said()).collect())
            )
        })
        .collect()
}

/// The runs of tokens of the bodies that may be alike, each run as a number: the fewer bodies have it, the smaller.
struct Runs {
    /// Each body as its place in what was judged, with its runs in order, each once
    bodies: Vec<(usize, Vec<u32>)>,
}

impl Runs {
    fn of<'f>(bodies: impl Iterator<Item = (usize, &'f Body)>) -> Self {
        let mut numbers = HashMap::new();
        let read: Vec<(usize, HashSet<[u32; RUN]>)> = bodies
            .map(|(at, body)| {
                let named = compared(body, &mut numbers).named;
                (at, named.array_windows::<RUN>().copied().collect())
            })
            .collect();
        let mut counts: HashMap<[u32; RUN], usize> = HashMap::new();
        for run in read.iter().flat_map(|(_, runs)| runs) {
            *counts.entry(*run).or_default() += 1;
        }
        let mut order: Vec<([u32; RUN], usize)> = counts.into_iter().collect();
        order.sort_unstable_by_key(|(run, count)| (*count, *run));
        let places: HashMap<[u32; RUN], u32> =
            (0..).zip(order).map(|(n, (run, _))| (run, n)).collect();
        Self {
            bodies: read
                .into_iter()
                .map(|(at, runs)| {
                    let mut runs: Vec<u32> = runs.iter().map(|run| places[run]).collect();
                    runs.sort_unstable();
                    (at, runs)
                })
                .collect(),
        }
    }

    /// Every two bodies of which `may` holds that share [`NEAR`] of 100 of their runs or more, with how many.
    ///
    /// Two bodies share so many only when they have one of their rarest runs in common: a body of `n` runs shares
    /// `n * NEAR / (200 - NEAR)` or more with one like it, whatever the size of that one, so of any `n` less that many
    /// and one more, one is shared. Only bodies that meet so are compared, or two units of thousands of functions would
    /// be compared each with each.
    fn alike(&self, may: impl Fn(usize, usize) -> bool) -> Vec<(usize, usize, usize)> {
        let mut found = Vec::new();
        let mut having: HashMap<u32, Vec<usize>> = HashMap::new();
        for (n, (at, runs)) in self.bodies.iter().enumerate() {
            let shared = (runs.len() * NEAR).div_ceil(200 - NEAR);
            let rarest = &runs[..(runs.len() + 1).saturating_sub(shared).min(runs.len())];
            let met: BTreeSet<usize> = rarest
                .iter()
                .flat_map(|run| having.get(run).into_iter().flatten().copied())
                .collect();
            for (other, theirs) in met.into_iter().map(|m| &self.bodies[m]) {
                let share = 200 * in_both(runs, theirs) / (runs.len() + theirs.len());
                if share >= NEAR && may(*other, *at) {
                    found.push((*other, *at, share));
                }
            }
            for run in rarest {
                having.entry(*run).or_default().push(n);
            }
        }
        found
    }
}

/// How many numbers are in both of two lists in order.
fn in_both(one: &[u32], other: &[u32]) -> usize {
    let (mut a, mut b, mut both) = (0, 0, 0);
    while let (Some(x), Some(y)) = (one.get(a), other.get(b)) {
        match x.cmp(y) {
            std::cmp::Ordering::Less => a += 1,
            std::cmp::Ordering::Greater => b += 1,
            std::cmp::Ordering::Equal => {
                a += 1;
                b += 1;
                both += 1;
            }
        }
    }
    both
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body written as words: `'x` a mark, `"x"` or a number a literal, `>` and `<` a block, any other word a name.
    fn tokens(text: &str) -> Vec<Token> {
        text.split_whitespace()
            .map(|word| match word {
                ">" => Token::In,
                "<" => Token::Out,
                _ if word.starts_with('"') || word.starts_with(|c: char| c.is_ascii_digit()) => {
                    Token::Literal(word.to_string())
                }
                _ => match word.strip_prefix('\'') {
                    Some(mark) => Token::Mark(mark.to_string()),
                    None => Token::Name(word.to_string()),
                },
            })
            .collect()
    }

    /// `n` tokens no other body has, each a mark: what makes a body long enough.
    fn long(n: usize) -> String {
        (0..n).map(|i| format!(" 'm{i}")).collect()
    }

    fn home(unit: &str) -> Home {
        Home {
            part: None,
            unit: unit.to_string(),
            shared: unit == "core",
        }
    }

    fn function(unit: &str, name: &str, body: &str) -> Function {
        Function {
            home: home(unit),
            file: format!("{unit}/a.py"),
            line: 1,
            language: Language::Python,
            body: Body {
                names: vec![name.to_string()],
                start: 0,
                end: 100,
                tokens: tokens(body),
            },
        }
    }

    /// Each group as its functions, named `unit.name`, and how they are alike.
    fn found(functions: &[Function]) -> Vec<(Vec<String>, Vec<Alike>)> {
        groups(functions)
            .into_iter()
            .map(|group| {
                let names = group
                    .places()
                    .into_iter()
                    .map(|at| {
                        let f = &functions[at];
                        format!("{}.{}", f.home.unit, f.body.names.join("."))
                    })
                    .collect();
                let mut alike: Vec<Alike> = group.pairs.iter().map(|pair| pair.alike).collect();
                alike.dedup();
                (names, alike)
            })
            .collect()
    }

    /// What two functions with these bodies are to each other, in two units and in one.
    fn two(one: &str, other: &str) -> (Option<Alike>, Option<Alike>) {
        let alike = |unit: &str| {
            let functions = [function("mail", "f", one), function(unit, "g", other)];
            found(&functions).first().map(|(_, alike)| alike[0])
        };
        (alike("orders"), alike("mail"))
    }

    #[test]
    fn two_bodies_are_one_between_units_but_for_literals_or_but_for_names_and_in_a_unit_to_the_last_string()
     {
        let rest = long(30);
        let body = format!("a '= \"x\" b '( a ')  {rest}");
        assert_eq!(two(&body, &body), (Some(Alike::Same), Some(Alike::Same)));
        let strings = format!("a '= \"y\" b '( a ')  {rest}");
        assert_eq!(two(&body, &strings), (Some(Alike::Literals), None));
        let names = format!("c '= \"x\" b '( c ')  {rest}");
        assert_eq!(two(&body, &names), (Some(Alike::Names), None));
        // A save and a delete of another table: the names and the strings both
        let both = format!("c '= \"y\" b '( c ')  {rest}");
        assert_eq!(two(&body, &both), (None, None));
        // A name that stands for two, or two that stand for one, is no rename
        let merged = format!("a '= \"x\" a '( a ')  {rest}");
        assert_eq!(two(&body, &merged), (None, None));
        // A keyword, an operator and where a block ends are what the body does
        let mark = format!("a '= \"x\" b '[ a ')  {rest}");
        assert_eq!(two(&body, &mark), (None, None));
        assert_eq!(
            two(&format!("a > b < c {rest}"), &format!("a > b c < {rest}")),
            (None, None)
        );
    }

    #[test]
    fn a_body_of_less_than_the_floor_is_not_compared_and_where_a_block_starts_is_no_token_of_it() {
        let at = long(30);
        assert_eq!(two(&at, &at), (Some(Alike::Same), Some(Alike::Same)));
        let under = format!("{} > <", long(29));
        assert_eq!(two(&under, &under), (None, None));
    }

    #[test]
    fn a_body_that_stands_whole_in_a_longer_one_is_a_copy_between_units_and_none_in_one() {
        let inner = format!("a b {} \"x\"", long(30));
        let outer = format!("'if c {inner} 'return d");
        assert_eq!(two(&inner, &outer), (Some(Alike::Held), None));
        assert_eq!(two(&outer, &inner), (Some(Alike::Held), None));
        // With another string in it, and not with another name
        let string = format!("'if c a b {} \"y\" 'return d", long(30));
        assert_eq!(two(&inner, &string), (Some(Alike::Held), None));
        let name = format!("'if c a z {} \"x\" 'return d", long(30));
        assert_eq!(two(&inner, &name), (None, None));
        // A function in the longer one is what it holds only when that is the copy
        let defines = |nested: &str| {
            let functions = [
                function("mail", "f", &inner),
                function("orders", "f", &outer),
                Function {
                    body: Body {
                        names: vec!["f".into(), "g".into()],
                        start: 10,
                        end: 50,
                        tokens: tokens(nested),
                    },
                    ..function("orders", "f", "")
                },
            ];
            found(&functions)
        };
        let names = |names: [&str; 2]| names.map(String::from).to_vec();
        assert_eq!(
            defines(&format!("p q {} \"y\"", long(30))),
            [(names(["mail.f", "orders.f"]), vec![Alike::Held])]
        );
        assert_eq!(
            defines(&format!("p q {} \"x\"", long(30))),
            [(names(["mail.f", "orders.f.g"]), vec![Alike::Names])]
        );
    }

    #[test]
    fn two_languages_are_never_compared() {
        let body = long(40);
        let one = function("mail", "f", &body);
        let other = Function {
            language: Language::TypeScript,
            ..function("orders", "g", &format!("a {body}"))
        };
        assert_eq!(found(&[one.clone(), other.clone()]), []);
        let same = Function {
            body: one.body.clone(),
            ..other
        };
        assert_eq!(found(&[one.clone(), same.clone()]), []);
        // Nor do the copies of two languages pass under one key
        let of = |function: &Function| Function {
            home: home("invoice"),
            ..function.clone()
        };
        let all = groups(&[one.clone(), same.clone(), of(&one), of(&same)]);
        assert_eq!(all.len(), 2, "{all:?}");
        assert_ne!(all[0].key(), all[1].key());
    }

    #[test]
    fn a_form_is_kept_by_a_rename_a_move_and_another_string_and_changed_by_what_the_body_does() {
        let rest = long(30);
        let form = |one: &str, other: &str| {
            groups(&[function("mail", "f", one), function("orders", "g", other)])[0].key()
        };
        let body = format!("a b \"x\" {rest}");
        let first = form(&body, &body);
        assert_eq!(first.len(), "copy:".len() + 8, "{first}");
        let changed = format!("c b \"x\" {rest}");
        assert_eq!(form(&changed, &changed), first);
        let changed = format!("a b \"y\" {rest}");
        assert_eq!(form(&changed, &changed), first);
        let changed = format!("a a \"x\" {rest}");
        assert_ne!(form(&changed, &changed), first);
    }

    #[test]
    fn two_copies_of_one_form_that_are_none_of_each_other_are_two_and_have_a_key_each() {
        let save = format!("a \"save\" {}", long(30));
        let drop = format!("b \"drop\" {}", long(30));
        let saves = [
            function("mail", "save", &save),
            function("orders", "save", &save),
        ];
        let alone = groups(&saves)[0].key();
        let both = [
            saves[0].clone(),
            function("mail", "drop", &drop),
            saves[1].clone(),
            function("orders", "drop", &drop),
        ];
        let named = |names: [&str; 2]| (names.map(String::from).to_vec(), vec![Alike::Same]);
        assert_eq!(
            found(&both),
            [
                named(["mail.save", "orders.save"]),
                named(["mail.drop", "orders.drop"]),
            ]
        );
        // Neither passes under what was kept of the other, or of the one there was
        let keys: BTreeSet<String> = groups(&both).iter().map(Group::key).collect();
        assert_eq!(keys.len(), 2, "{keys:?}");
        assert!(!keys.contains(&alone), "{keys:?} {alone}");
        // In one unit too, where two that differ in names alone are no copy of each other
        let unit = [
            function("mail", "save", &save),
            function("mail", "again", &save),
            function("mail", "drop", &drop),
            function("mail", "once_more", &drop),
        ];
        assert_eq!(found(&unit).len(), 2, "{:?}", found(&unit));
        // A third function that is a copy of both makes them one
        let joining = function("invoice", "f", &format!("a \"drop\" {}", long(30)));
        let joined = [both.as_slice(), &[joining]].concat();
        assert_eq!(found(&joined).len(), 1, "{:?}", found(&joined));
        assert_eq!(groups(&joined)[0].key(), alone);
        // What was kept of the form names neither of two, and holds again when one of them is joined; and what was kept
        // of one of the two holds for it alone, also when the other is gone
        let two = groups(&both);
        assert!(two.iter().all(|group| !group.named.is(&alone)));
        assert!(two.iter().all(|group| group.named.is_of_two(&alone)));
        let one = groups(&saves);
        assert!(one[0].named.is(&alone) && !one[0].named.is_of_two(&alone));
        assert!(one[0].named.is(&two[0].key()) && !one[0].named.is(&two[1].key()));
    }

    /// The key of its own that the copy of `functions` goes by which `name` is of, beside another of the same form.
    fn own_key(functions: &[Function], name: &str) -> String {
        let beside = [
            function("tax", "beside", &format!("other \"beside\" {}", long(30))),
            function("bill", "beside", &format!("other \"beside\" {}", long(30))),
        ];
        let functions = [functions, &beside].concat();
        let mut of = groups(&functions).into_iter().filter(|group| {
            let mut places = group.places().into_iter();
            places.any(|at| functions[at].body.names == [name.to_string()])
        });
        let (group, none) = (of.next().unwrap(), of.next());
        assert!(group.named.beside && none.is_none(), "{group:?} {none:?}");
        group.key()
    }

    #[test]
    fn a_key_of_its_own_holds_while_two_functions_share_what_it_was_made_of() {
        let body = |name: &str, text: &str| format!("{name} \"{text}\" {}", long(30));
        let is = |functions: &[Function], key: &str| {
            groups(functions).iter().any(|group| group.named.is(key))
        };
        // One in each of three units, and any one of them taken out, changed in what the others do not share with it,
        // or joined by a fourth
        for bodies in [
            [body("a", "1"), body("a", "2"), body("a", "3")],
            [body("a", "1"), body("b", "1"), body("c", "1")],
            [body("a", "1"), body("a", "1"), body("a", "1")],
        ] {
            let units = ["mail", "orders", "invoice"];
            let all: Vec<Function> = (units.iter().zip(&bodies))
                .map(|(unit, body)| function(unit, "f", body))
                .collect();
            let key = own_key(&all, "f");
            for out in 0..3 {
                let mut left = all.clone();
                left.remove(out);
                assert_eq!(own_key(&left, "f"), key, "{bodies:?} without {out}");
            }
            let fourth = function("post", "f", &bodies[0]);
            assert!(is(&[all.as_slice(), &[fourth]].concat(), &key));
            // Another copy of the form is not named by it
            let other = ["mail", "orders"].map(|unit| function(unit, "g", &body("d", "4")));
            assert!(!is(&other, &key), "{bodies:?}");
        }
        // Whichever goes: of two in one unit and one in another, however that one is like them, and of one that is like
        // the others in its names alone, where the others are three
        let of = |unit: &str, name: &str, text: &str| function(unit, "f", &body(name, text));
        let two = [of("mail", "a", "1"), of("mail", "a", "1")];
        for all in [
            [&two[..], &[of("orders", "a", "1")]].concat(),
            [&two[..], &[of("orders", "a", "2")]].concat(),
            [&two[..], &[of("orders", "b", "1")]].concat(),
            vec![
                of("mail", "a", "1"),
                of("orders", "a", "2"),
                of("mail", "b", "2"),
                of("post", "c", "2"),
            ],
        ] {
            let key = own_key(&all, "f");
            for out in 0..all.len() {
                let mut left = all.clone();
                left.remove(out);
                assert!(is(&left, &key), "{all:?} without {out}");
            }
        }
        // Within one unit it is the names and the literals that are shared
        let two = |text: &str| [0, 1].map(|_| function("mail", "f", &body("a", text)));
        let key = own_key(&two("1"), "f");
        assert!(is(&two("1"), &key) && !is(&two("2"), &key));
        let more = [
            two("1").as_slice(),
            &[function("orders", "f", &body("b", "1"))],
        ]
        .concat();
        assert!(
            is(&more, &key),
            "a third in another unit is of the same copy"
        );
    }

    /// Every four functions of two units, two names and two literals, with copies among them that have nothing to do
    /// with each other: whichever one goes, what a copy was written by names those left that share it, and no others.
    #[test]
    fn what_a_copy_is_written_by_is_its_own_and_holds_whichever_function_goes() {
        let kinds: Vec<Function> = (0..8)
            .map(|n| {
                let (unit, name, text) = (["mail", "orders"][n & 1], n >> 1 & 1, n >> 2);
                function(unit, "f", &format!("n{name} \"{text}\" {}", long(30)))
            })
            .collect();
        let twin = |f: &Function| Function {
            home: function("a third", "f", "").home,
            ..f.clone()
        };
        // Two that are the same in two units answer to all that a function has
        let has =
            |f: &Function, key: &String| groups(&[f.clone(), twin(f)])[0].named.own.contains(key);
        let mut held = 0;
        for four in 0..8usize.pow(4) {
            let four: Vec<usize> = (0..4).map(|n| four >> (3 * n) & 7).collect();
            if !four.is_sorted() {
                continue;
            }
            let all: Vec<Function> = four.iter().map(|&n| kinds[n].clone()).collect();
            let found = groups(&all);
            for (n, group) in found.iter().enumerate() {
                let key = &group.named.own[0];
                for (other, group) in found.iter().enumerate() {
                    assert_eq!(group.named.own.contains(key), n == other, "{four:?}");
                }
                for out in 0..4 {
                    let mut left = all.clone();
                    left.remove(out);
                    for group in groups(&left) {
                        let places = group.places();
                        let having = places.iter().filter(|&&at| has(&left[at], key)).count();
                        assert_eq!(group.named.own.contains(key), having > 1, "{four:?} {out}");
                        held += usize::from(having > 1);
                    }
                }
            }
        }
        assert!(held > 100, "{held}");
    }

    #[test]
    fn a_function_that_holds_two_copies_is_of_each_and_makes_them_no_one() {
        let save = format!("a \"save\" {}", long(30));
        let drop = format!("b \"drop\" {}", long(30));
        let functions = [
            function("mail", "save", &save),
            function("mail", "drop", &drop),
            function("orders", "save", &save),
            function("orders", "drop", &drop),
            function("invoice", "sync", &format!("{save} {drop}")),
        ];
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let both = vec![Alike::Same, Alike::Held];
        assert_eq!(
            found(&functions),
            [
                (
                    names(&["mail.save", "orders.save", "invoice.sync"]),
                    both.clone()
                ),
                (names(&["mail.drop", "orders.drop", "invoice.sync"]), both),
            ]
        );
        // One that is held, beside two of the same names whose copy is defined in what holds it: two copies, and the
        // key of the one names it alone
        let body = |name: &str, text: &str| format!("{name} \"{text}\" {}", long(30));
        let holder = function(
            "orders",
            "f",
            &format!("'x {} 'y {}", body("a", "1"), body("b", "2")),
        );
        let mut inner = function("orders", "g", &body("b", "2"));
        (inner.body.start, inner.body.end) = (holder.body.start + 1, holder.body.end - 1);
        let functions = [
            function("mail", "one", &body("a", "1")),
            function("mail", "two", &body("a", "2")),
            function("mail", "three", &body("a", "2")),
            holder,
            inner,
        ];
        let both = groups(&functions);
        assert_eq!(both.len(), 2, "{both:?}");
        assert_eq!(
            both.iter().filter(|g| g.named.is(&both[0].key())).count(),
            1
        );
        assert_eq!(
            both.iter().filter(|g| g.named.is(&both[1].key())).count(),
            1
        );
        // Two of one unit that a third holds are one copy when it holds both by the same names
        let functions = [
            function("mail", "one", &format!("a \"1\" {}", long(30))),
            function("mail", "two", &format!("a \"2\" {}", long(30))),
            function("orders", "f", &format!("'x a \"3\" {}", long(30))),
        ];
        assert_eq!(found(&functions).len(), 1, "{:?}", found(&functions));
    }

    #[test]
    fn copies_come_in_the_order_of_the_first_function_of_each() {
        let (one, two) = (long(30), format!("'x {}", long(30).replace('m', "n")));
        for bodies in [[&one, &two], [&two, &one]] {
            let functions = [
                function("mail", "first", bodies[0]),
                function("mail", "second", bodies[1]),
                function("orders", "second", bodies[1]),
                function("orders", "first", bodies[0]),
            ];
            let names: Vec<String> = found(&functions)
                .into_iter()
                .map(|(names, _)| names[0].clone())
                .collect();
            assert_eq!(names, ["mail.first", "mail.second"]);
        }
    }

    #[test]
    fn the_functions_in_two_functions_that_hold_one_body_and_are_no_copies_are_said() {
        let (held, helper) = (long(30), long(40).replace('m', "h"));
        let holding = |unit: &str, end: &str| {
            [
                function(unit, "f", &format!("'def g {helper} {held} 'return {end}")),
                Function {
                    body: Body {
                        names: vec!["f".into(), "g".into()],
                        start: 10,
                        end: 50,
                        tokens: tokens(&helper),
                    },
                    ..function(unit, "f", "")
                },
            ]
        };
        let functions = [
            &[function("invoice", "s", &held)][..],
            &holding("mail", "a b"),
            &holding("orders", "c"),
        ]
        .concat();
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(
            found(&functions),
            [
                (
                    names(&["invoice.s", "mail.f", "orders.f"]),
                    vec![Alike::Held]
                ),
                (names(&["mail.f.g", "orders.f.g"]), vec![Alike::Same]),
            ]
        );
    }

    #[test]
    fn the_functions_in_a_copied_function_are_said_with_it_and_one_copied_alone_is_said_alone() {
        let inner = long(30);
        let outer = format!("'def g {inner} 'return g");
        let within = |unit: &str| Function {
            body: Body {
                names: vec!["f".into(), "g".into()],
                start: 10,
                end: 90,
                tokens: tokens(&inner),
            },
            ..function(unit, "f", &inner)
        };
        let copied = [
            function("mail", "f", &outer),
            within("mail"),
            function("orders", "f", &outer),
            within("orders"),
        ];
        assert_eq!(
            found(&copied),
            [(
                vec!["mail.f".to_string(), "orders.f".to_string()],
                vec![Alike::Same]
            )]
        );
        // The function around it is another: only the one in it was copied
        let other = format!("'x 'y {outer}");
        let alone = [
            function("mail", "f", &format!("'z {outer}")),
            within("mail"),
            function("orders", "f", &other),
            within("orders"),
        ];
        assert_eq!(
            found(&alone),
            [(
                vec!["mail.f.g".to_string(), "orders.f.g".to_string()],
                vec![Alike::Same]
            )]
        );
    }

    fn said(functions: &[Function], shared: &[Home]) -> Vec<String> {
        let mut said: Vec<String> = findings(functions, &groups(functions), shared)
            .into_iter()
            .map(|f| f.detail)
            .collect();
        said.dedup();
        said
    }

    #[test]
    fn a_finding_says_where_each_copy_is_how_they_are_alike_and_where_to_keep_the_one() {
        let body = format!("a \"x\" {}", long(30));
        let string = format!("a \"y\" {}", long(30));
        let name = format!("b \"x\" {}", long(30));
        let functions = [
            function("invoice", "f", &body),
            function("mail", "f", &string),
            function("orders", "f", &name),
        ];
        let key = groups(&functions)[0].key();
        let start = format!(
            "{key}: one body but for names, or for strings or numbers in invoice/a.py:1 f, mail/a.py:1 f and \
             orders/a.py:1 f: "
        );
        assert_eq!(
            said(&functions, &[]),
            [format!(
                "{start}move it into a shared unit (declare one, with shared = true), and call it from invoice, mail \
                 and orders"
            )]
        );
        assert_eq!(
            said(&functions, &[home("core")]),
            [format!(
                "{start}move it into a shared unit (core), and call it from invoice, mail and orders"
            )]
        );
        // A shared unit that has it is where it stays
        let functions = [function("core", "f", &body), function("mail", "f", &body)];
        let kept = ": core is shared and has it: keep that one, and call it from mail, passed in by composition where \
                    no import may reach it";
        assert!(said(&functions, &[home("core")])[0].ends_with(kept));
        // What holds it among other things, or defines it in another function, has nothing to call
        let holding = [
            function("core", "f", &format!("{body} b")),
            function("mail", "f", &body),
        ];
        let nested = [
            function("core", "f", &format!("'def g {body} 'return g")),
            Function {
                body: Body {
                    names: vec!["f".into(), "g".into()],
                    start: 10,
                    end: 90,
                    tokens: tokens(&body),
                },
                ..function("core", "f", "")
            },
            function("mail", "f", &body),
        ];
        for functions in [&holding[..], &nested] {
            let said = said(functions, &[home("core")]);
            assert!(
                said[0].ends_with(
                    ": move it into a shared unit (core), and call it from core and mail"
                ),
                "{said:?}"
            );
        }
        let functions = [function("mail", "f", &body), function("mail", "g", &body)];
        assert!(said(&functions, &[])[0].ends_with(": keep one, and call it from the others"));
        // Of a body that stands in longer ones, which is which is said
        let functions = [
            function("invoice", "f", &format!("{body} b")),
            function("mail", "f", &body),
            function("orders", "f", &format!("b {body}")),
        ];
        assert!(
            said(&functions, &[])[0].contains(
                ": one body in mail/a.py:1 f, which stands whole in invoice/a.py:1 f and orders/a.py:1 f: "
            ),
            "{:?}",
            said(&functions, &[])
        );
    }

    #[test]
    fn a_copy_between_parts_has_no_shared_unit_to_go_to() {
        let body = long(30);
        let of = |part: &str| Function {
            home: Home {
                part: Some(part.to_string()),
                unit: String::new(),
                shared: false,
            },
            file: format!("{part}/a.ts"),
            ..function("", "f", &body)
        };
        let said = |shared: &[Home]| said(&[of("ui"), of("api")], shared)[0].clone();
        let end = "in ui/a.ts:1 f and api/a.ts:1 f: a part imports nothing of another";
        let way = "two parts, say that the functions change together, with `rotproof approve --together copy:";
        assert!(said(&[]).contains(end) && said(&[]).contains(way));
        // A shared unit of one of them is none of the other's
        let shared = |part: &str| Home {
            shared: true,
            ..of(part).home
        };
        assert!(said(&[shared("ui"), shared("api")]).contains(end));
        // Nor is it where two units of the other move what they both have
        let unit = |part: &str, unit: &str, shared: bool| Function {
            home: Home {
                part: Some(part.to_string()),
                unit: unit.to_string(),
                shared,
            },
            file: format!("{part}/{unit}/a.ts"),
            ..function("", "f", &body)
        };
        let functions = [unit("ui", "mail", false), unit("ui", "orders", false)];
        let shared = [
            unit("api", "base", true).home,
            unit("ui", "core", true).home,
        ];
        let said = findings(&functions, &groups(&functions), &shared);
        assert!(
            said[0]
                .detail
                .ends_with(": move it into a shared unit (core), and call it from mail and orders"),
            "{said:?}"
        );
        // Two that differ in a string are made the same first
        let saying = |part: &str, text: &str| Function {
            body: Body {
                tokens: tokens(&format!("{text} {body}")),
                ..of(part).body
            },
            ..of(part)
        };
        let functions = [saying("ui", "\"x\""), saying("api", "\"y\"")];
        let said = findings(&functions, &groups(&functions), &[]);
        assert!(
            said[0]
                .detail
                .contains("make the functions the same to the last name and string"),
            "{said:?}"
        );
    }

    #[test]
    fn a_finding_is_kept_for_each_file_the_copy_is_in() {
        let body = long(30);
        let functions = [
            function("invoice", "f", &body),
            function("mail", "f", &body),
            function("mail", "g", &body),
        ];
        let groups = groups(&functions);
        let found = findings(&functions, &groups, &[]);
        let files: Vec<&str> = found.iter().map(|f| f.file.as_str()).collect();
        assert_eq!(files, ["invoice/a.py", "mail/a.py"]);
        assert!(
            found
                .iter()
                .all(|f| f.rule == Rule::Copy(groups[0].named.clone())
                    && f.import == groups[0].key())
        );
    }

    #[test]
    fn what_was_copied_and_then_changed_is_named_beside_a_copy_of_the_same_units_alone() {
        let copied = long(30);
        // 100 tokens, of which one is another: 8 of the 97 runs of each are not the other's
        let run = |changed: &str| {
            (0..100)
                .map(|i| {
                    if i == 50 {
                        format!(" '{changed}")
                    } else {
                        format!(" 'r{i}")
                    }
                })
                .collect::<String>()
        };
        let functions = [
            function("mail", "f", &copied),
            function("mail", "run", &run("a")),
            function("orders", "f", &copied),
            function("orders", "run", &run("b")),
            function("other", "run", &run("c")),
        ];
        assert_eq!(
            near(&functions, &groups(&functions), &groups(&functions)),
            [
                "no copy by the rule, but each 95% alike or more to another, or to a copy of it: mail/a.py:1 run \
                 and orders/a.py:1 run: see whether it was copied too"
            ]
        );
        // A copy that a third is like is said of one of its places: the finding names the others
        let functions = [
            function("mail", "run", &run("a")),
            function("orders", "run", &run("a")),
            function("orders", "other", &run("b")),
            function("mail", "other", &run("c")),
        ];
        assert_eq!(
            near(&functions, &groups(&functions), &groups(&functions)),
            [
                "no copy by the rule, but each 95% alike or more to another, or to a copy of it: mail/a.py:1 run, \
                 orders/a.py:1 other and mail/a.py:1 other: see whether it was copied too"
            ]
        );
        // What holds a copy whole is another function: one like it is said with it, and not with the copy
        let more: String = (0..100).map(|i| format!(" 's{i}")).collect();
        let functions = [
            function("mail", "short", &run("a")),
            function("orders", "long", &format!("{} {more}", run("a"))),
            function(
                "mail",
                "like_long",
                &format!("{} {}", run("a"), more.replace("'s50 ", "'t ")),
            ),
            function("orders", "like_short", &run("b")),
        ];
        assert_eq!(
            near(&functions, &groups(&functions), &groups(&functions))
                .iter()
                .map(|said| said.matches(".py:1 ").count())
                .collect::<Vec<_>>(),
            [2, 2]
        );
        // With no copy between the units, nothing is said
        assert_eq!(
            near(
                &functions[3..],
                &groups(&functions[3..]),
                &groups(&functions[3..])
            ),
            Vec::<String>::new()
        );
    }

    /// What [`near`] says of two functions with these bodies beside a copy between their units.
    fn beside_a_copy(one: &str, other: &str) -> Vec<String> {
        let functions = [
            function("mail", "f", &long(30)),
            function("mail", "run", one),
            function("orders", "f", &long(30)),
            function("orders", "run", other),
        ];
        let all = groups(&functions);
        near(&functions, &all, &all)
    }

    #[test]
    fn a_body_is_like_another_from_60_tokens_and_from_85_runs_of_100() {
        // Each token that is another takes the 4 runs it is in, and one at the end takes the 1
        let run = |n: usize, changed: &[usize]| {
            (0..n)
                .map(|i| {
                    let mark = if changed.contains(&i) { "c" } else { "r" };
                    format!(" '{mark}{i}")
                })
                .collect::<String>()
        };
        let like =
            |n: usize, changed: &[usize]| beside_a_copy(&run(n, &[]), &run(n, changed)).len();
        assert_eq!(like(60, &[59]), 1);
        assert_eq!(like(59, &[58]), 0);
        // 103 tokens are 100 runs: 15 of them others, and 16
        assert_eq!(like(103, &[20, 40, 60, 100, 101, 102]), 1);
        assert_eq!(like(103, &[20, 40, 60, 80]), 0);
    }

    #[test]
    fn the_runs_that_two_bodies_must_share_find_every_two_that_are_alike() {
        // Bodies drawn by a fixed rule of few tokens, each like the one before it but for some tokens and its length
        let mut seed = 7_u32;
        let mut next = |under: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % under
        };
        let mut bodies: Vec<Vec<u32>> = Vec::new();
        for n in 0..60 {
            let mut body: Vec<u32> = match bodies.last() {
                Some(before) if n % 10 != 0 => before.clone(),
                _ => (0..90).map(|_| next(40)).collect(),
            };
            for _ in 0..next(4) {
                let at = next(60) as usize;
                body[at] = next(40);
            }
            body.truncate(90 - next(12) as usize);
            let long = body.len() + next(8) as usize;
            body.resize(long, 1);
            bodies.push(body);
        }
        let bodies: Vec<Body> = bodies
            .iter()
            .map(|body| Body {
                names: Vec::new(),
                start: 0,
                end: 0,
                tokens: body.iter().map(|n| Token::Mark(n.to_string())).collect(),
            })
            .collect();
        let runs = Runs::of(bodies.iter().enumerate());
        let mut each = Vec::new();
        for (n, (at, one)) in runs.bodies.iter().enumerate() {
            for (before, other) in &runs.bodies[..n] {
                let share = 200 * in_both(one, other) / (one.len() + other.len());
                if share >= NEAR {
                    each.push((*before, *at, share));
                }
            }
        }
        assert!(
            each.len() > 40 && each.iter().any(|(.., share)| *share < 88),
            "{each:?}"
        );
        assert_eq!(runs.alike(|_, _| true), each);
    }

    #[test]
    fn a_copy_that_passes_is_not_said_to_be_nearly_one_beside_another_that_fails() {
        let (one, two) = (long(30), format!("'def g {} 'return g", long(70)));
        let within = |unit: &str| Function {
            body: Body {
                names: vec!["two".into(), "g".into()],
                start: 10,
                end: 90,
                tokens: tokens(&long(70)),
            },
            ..function(unit, "two", &two)
        };
        let functions = [
            function("mail", "one", &one),
            function("mail", "two", &two),
            within("mail"),
            function("orders", "one", &one),
            function("orders", "two", &two),
            within("orders"),
        ];
        let all = groups(&functions);
        assert_eq!(all.len(), 2, "{all:?}");
        // The baseline froze one of the two, with the function in it
        for failing in [&all[..1], &all[1..]] {
            assert_eq!(near(&functions, &all, failing), Vec::<String>::new());
        }
    }
}
