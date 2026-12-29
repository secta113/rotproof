//! The direction check: every layer imports only what the table (`layers/table.toml`) allows, inside a unit and
//! between units.
//!
//! The rules here judge an import once it is resolved to a place; `application` reads the code and resolves it, by the
//! layout's `language`. [`verdict`] asks the table for an import inside one unit, and what each of the two units is
//! first for one between units; what a `protocol.inbound` takes of its own unit's `domain` the readers ask
//! `domain::vocabulary` before the table. [`cycles`] reads the imports among shared units as one graph.
//!
//! The rules: "The layers", "What the layers may import", "Imports of an entry file" and "What a unit may import" in
//! SPECIFICATION.md.

use std::collections::{BTreeMap, VecDeque};

use crate::declaration::{DECLARATION, Declared};
use crate::forbidden::{Forbidden, Rule};
use crate::layers::{Place, importable, is_or_holds, of_unit};
use crate::paths::within;
use crate::units::Unit;

/// The heading the findings are printed under.
pub const HEADING: &str =
    "the layers import only what the layer table in .rotproof/AGENTS.md allows";

/// The layer that wires, which only the app of a unit may use to reach another unit's `composition`.
const COMPOSITION: &str = "composition";
const INFRASTRUCTURE: &str = "infrastructure";
const UI: &str = "ui";
/// The layer of the use cases, which no other unit's use cases import.
const APPLICATION: &str = "application";
/// The layer of the contracts, both levels of which an app's `composition` reads in a unit that is not shared.
const PROTOCOL: &str = "protocol";
/// The level of the input ports, which reads a shared unit's `domain` and, of its own unit's, the vocabularies by name
/// (`domain::vocabulary`).
pub(crate) const PROTOCOL_INBOUND: &str = "protocol.inbound";
/// The layer of the concepts, which `protocol.inbound` and every `composition` read in a shared unit.
pub const DOMAIN: &str = "domain";
/// The places the example of a layer to import in a finding is taken from, the first that the unit holds: the input
/// ports first, since that is what another unit is read for, then the rest in the order of the table.
const EXAMPLES: [&str; 9] = [
    PROTOCOL_INBOUND,
    "protocol.outbound",
    DOMAIN,
    APPLICATION,
    COMPOSITION,
    "infrastructure.inbound",
    "infrastructure.outbound",
    "presentation.models",
    "ui.pages",
];

/// Where an import lands: in a place of a unit, or in a unit's code outside its layers.
#[derive(Debug, Clone, Copy)]
pub enum Landing<'a> {
    /// A layer, a level of one, or an entry file
    Place(&'a Place),
    /// In the directory of the unit, in none of its places
    InUnit(&'a Unit),
}

impl<'a> From<&'a Place> for Landing<'a> {
    fn from(place: &'a Place) -> Self {
        Landing::Place(place)
    }
}

impl Landing<'_> {
    /// The name of the unit it is in, "" for the implicit unit.
    pub fn unit_name(&self) -> &str {
        match self {
            Landing::Place(place) => &place.unit.name,
            Landing::InUnit(unit) => &unit.name,
        }
    }

    /// Whether the unit it is in is shared.
    fn shared(&self) -> bool {
        match self {
            Landing::Place(place) => place.unit.shared,
            Landing::InUnit(unit) => unit.shared,
        }
    }
}

/// How a stack writes the import of a layer of another unit, which the finding for rule 1 gives as an example: what
/// the verb and the example are depends on what the language imports (a module, a package's subpath, a path, a crate).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    /// Python: a module by its dotted name (`billing.protocol.inbound`). `bare` says that the import names a place by
    /// its own name alone (`domain.song`), which Python looks up from where the program starts, not from the unit
    Module { bare: bool },
    /// TypeScript, a unit that has a package: the specifier through it up to where its layers begin (`@acme/billing`),
    /// which the path of a layer follows (`@acme/billing/protocol/inbound`)
    Package(String),
    /// TypeScript, a unit that has none: the path from the importing file to where its layers begin (`../billing/src`),
    /// which the path of a layer follows (`../billing/src/protocol/inbound`)
    Path(String),
    /// Rust: a dependency on the crate of the layer (`billing_protocol`), since a Cargo dependency is no import of a
    /// module
    Crate,
}

impl Default for Way {
    /// Python's, with no bare name: what is said when an import lands in a place, where rule 1 is not in question
    fn default() -> Self {
        Way::Module { bare: false }
    }
}

impl Way {
    /// What rule 1 says to do instead, for an import that lands in the code of `unit` outside its layers. The example
    /// is a place the unit holds ([`example_of`]), not one it lacks.
    fn advice(&self, unit: &Unit) -> String {
        let name = &unit.name;
        let example = example_of(unit);
        let path = example.replace('.', "/");
        match self {
            Way::Module { .. } => {
                format!("import the module of a layer, such as {name}.{example}")
            }
            Way::Package(base) => {
                format!("import a layer through the package of the unit, such as {base}/{path}")
            }
            Way::Path(base) => format!("import a layer by its path, such as {base}/{path}"),
            Way::Crate => {
                let layer = example.split('.').next().unwrap_or(example);
                format!("depend on the crate of a layer, such as {name}_{layer}")
            }
        }
    }
}

/// The place of `unit` that a finding gives as the example of a layer to import: the first of [`EXAMPLES`] that its
/// `absent` does not take out, as the place or as the layer around it (a unit that lacks `protocol` has no
/// `protocol.inbound`). A unit that lacks them all is given the first.
pub fn example_of(unit: &Unit) -> &'static str {
    let lacks = |place: &str| unit.absent.iter().any(|absent| is_or_holds(absent, place));
    EXAMPLES
        .into_iter()
        .find(|place| !lacks(place))
        .unwrap_or(EXAMPLES[0])
}

/// What the rules say of an import from a place to where it lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    /// Where it lands as the finding says it (`in domain`, `in domain of unit core`), and why it fails
    Forbidden {
        described: String,
        reason: String,
    },
}

/// An import from a unit to another unit, both shared: what `cycles` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    /// The file that imports, the line, and what it imports as `Forbidden::import` names it
    pub file: String,
    pub line: usize,
    pub import: String,
    /// The names of the importing unit and of the unit imported
    pub from: String,
    pub to: String,
}

/// The import of `import` by `file`, on `line`, that lands in `to`, when the table forbids it from `from`. `what`
/// says what was imported, as "imports x" or "depends on x".
pub fn judged(
    file: &str,
    line: usize,
    import: &str,
    what: &str,
    from: &Place,
    to: &Place,
) -> Option<Forbidden> {
    judged_landing(file, line, import, what, from, to, &Way::default())
}

/// The finding for the import of `import` by `file`, on `line`, of a test, from code that is not a test. `what` says
/// what was imported, as "imports x", and `test` where it is: "a test file (*.test.*, __tests__/)" or "in tests/,
/// which holds tests".
pub fn imports_test(file: &str, line: usize, import: &str, what: &str, test: &str) -> Forbidden {
    Forbidden {
        file: file.to_string(),
        import: import.to_string(),
        detail: format!(
            "{file}:{line}: {what}, {test}; code that is not a test imports no test: move what it needs out of the \
             test into a layer"
        ),
        rule: Rule::Direction,
    }
}

/// The entry file of `entries` that an import by the file `importer` is of, `files` being the files it can be. None
/// for an import of the importing file itself, which reaches nothing the file does not.
pub fn entry_imported<'a>(
    files: &[String],
    importer: &str,
    entries: &'a [Place],
) -> Option<&'a str> {
    entries
        .iter()
        .map(|entry| entry.path.as_str())
        .find(|entry| *entry != importer && files.iter().any(|file| file == entry))
}

/// Whether `specifier` takes nothing of what is inside the module it names: its query makes Vite give a class that
/// starts it as a worker (`worker`, `sharedworker`), or its URL (`url`). A parameter is read as Vite reads it: whole,
/// and wherever it stands (`?worker&inline`, and not `?worker=1`). Of `raw` and `url` Vite takes `raw`, the text of the
/// file; a worker it makes before it looks at either.
pub fn takes_no_module(specifier: &str) -> bool {
    specifier.split_once('?').is_some_and(|(_, query)| {
        let has = |wanted: &str| query.split('&').any(|name| name == wanted);
        has("worker") || has("sharedworker") || (has("url") && !has("raw"))
    })
}

/// Whether the code of the place `from` may start an entry file as a worker, or take its URL: the layers outside the
/// inner ones, as `Worker` itself does I/O there. The place of an entry file is none of them: ask of the layer a file
/// sits in.
pub fn starts_entries(from: &Place) -> bool {
    [COMPOSITION, INFRASTRUCTURE, UI].contains(&from.layer_name())
}

/// Whether a Python import of `module` names `__main__` by itself, not by a path from the file (`relative`): Python
/// looks it up nowhere and gives the program that started, whatever file that is.
pub fn names_the_program(module: &[String], relative: bool) -> bool {
    !relative && module.first().is_some_and(|first| first == "__main__")
}

/// The finding for the import of `import` by `file`, on `line`, of an entry file. `what` says what was imported, as
/// "imports x", and `entry` which entry file that is: "the entry file src/main.tsx". `entries` say whether `file` is
/// an entry file itself, which the table lets import `composition` alone, so that its way out is another one.
pub fn imports_entry(
    file: &str,
    line: usize,
    import: &str,
    what: &str,
    entry: &str,
    entries: &[Place],
) -> Forbidden {
    let way_out = if entries.iter().any(|entry| entry.path == file) {
        "an entry file imports composition alone, so move what this one needs of it into composition, and import it \
         from there"
    } else {
        "move a type, a rule or a constant needed of it into the layer that owns it, and import it from there; what \
         composition builds is never imported: composition passes it to the code that needs it"
    };
    Forbidden {
        file: file.to_string(),
        import: import.to_string(),
        detail: format!(
            "{file}:{line}: {what}, {entry}; no code imports an entry file, which starts the program through \
             composition and so reaches every layer: {way_out}"
        ),
        rule: Rule::Direction,
    }
}

/// The finding for the import of `import` by `file`, on `line`, of code in another part. `what` says what was
/// imported, as "imports x (path)", and `part` is the part it lands in, as its `root` is written. Its caller asks this
/// before the place the import lands in, whatever that is: `unchecked` and `moving` are no way out.
pub fn imports_part(file: &str, line: usize, import: &str, what: &str, part: &str) -> Forbidden {
    Forbidden {
        file: file.to_string(),
        import: import.to_string(),
        detail: format!(
            "{file}:{line}: {what}, in part {part}: a part imports nothing of another part: make the two one part, \
             with units, and what they share a shared unit of it, or approve the import with a reason"
        ),
        rule: Rule::Direction,
    }
}

/// [`judged`] for an import that lands in a place or in a unit's code outside its layers. `way` says how the stack
/// writes an import of a layer, for the finding of the second; for a Python import that names a place by its own name
/// alone (`domain.song`), which Python looks up from where the program starts, not from the unit, a finding for another
/// unit says where the unit's own is.
pub fn judged_landing<'a>(
    file: &str,
    line: usize,
    import: &str,
    what: &str,
    from: &Place,
    to: impl Into<Landing<'a>>,
    way: &Way,
) -> Option<Forbidden> {
    let to = to.into();
    let Verdict::Forbidden { described, reason } = verdict(from, to, way) else {
        return None;
    };
    let hint = match to {
        Landing::Place(to)
            if matches!(way, Way::Module { bare: true }) && from.unit.name != to.unit.name =>
        {
            format!(
                " (Python finds {} from where the program starts; the unit's own layer is {}.{})",
                to.name, from.unit.name, to.name
            )
        }
        _ => String::new(),
    };
    Some(Forbidden {
        file: file.to_string(),
        import: import.to_string(),
        detail: format!("{file}:{line}: {what}, {described}; {reason}{hint}"),
        rule: Rule::Direction,
    })
}

/// The place declared absent that `path`, from the root, sits in: what an import that lands there names is not there to
/// be read, so no walk of the files of the places meets it.
pub fn absent_at<'a>(path: &str, declared: &'a Declared) -> Option<&'a Place> {
    let places: Vec<&Place> = declared.places.iter().collect();
    match landing_of(path, &places, &declared.units)? {
        Landing::Place(place) if declared.is_absent(place) => Some(place),
        _ => None,
    }
}

/// Where an import of `place`, declared absent, lands, and that it is declared so.
fn in_absent(place: &Place) -> String {
    format!(
        "in {}, which {DECLARATION} declares absent",
        of_unit(&place.name, &place.unit.name)
    )
}

/// The finding for the import of `import` by `file`, on `line`, of `to`, a place declared absent: the one the rules
/// give where they forbid it anyway, and else that it is declared absent.
#[allow(clippy::too_many_arguments)]
pub fn imports_absent(
    file: &str,
    line: usize,
    import: &str,
    what: &str,
    from: &Place,
    to: &Place,
    way: &Way,
) -> Forbidden {
    judged_landing(file, line, import, what, from, to, way).unwrap_or_else(|| Forbidden {
        file: file.to_string(),
        import: import.to_string(),
        detail: format!("{file}:{line}: {what}, {}", in_absent(to)),
        rule: Rule::Direction,
    })
}

/// The import of `import` by `file`, on `line`, as an edge between units, when both its sides are shared units and
/// they are two.
pub fn edge<'a>(
    file: &str,
    line: usize,
    import: &str,
    from: &Place,
    to: impl Into<Landing<'a>>,
) -> Option<Edge> {
    let to = to.into();
    (from.unit.shared && to.shared() && from.unit.name != to.unit_name()).then(|| Edge {
        file: file.to_string(),
        line,
        import: import.to_string(),
        from: from.unit.name.clone(),
        to: to.unit_name().to_string(),
    })
}

/// What the rules say of an import from `from` that lands in `to`, with the words of `way` for rule 1.
pub fn verdict(from: &Place, to: Landing, way: &Way) -> Verdict {
    if from.unit.name == to.unit_name() {
        // The same unit: the table's row, without the places the unit declares absent
        let own = from.in_its_unit();
        return match to {
            Landing::Place(to) if !allowed(&own, to) => Verdict::Forbidden {
                described: described(from, to),
                reason: format!("{}{}", what_it_may_import(&own), declared_absent(from, to)),
            },
            _ => Verdict::Allowed,
        };
    }
    let (f, t) = (&from.unit.name, to.unit_name());
    let to = match to {
        Landing::Place(to) => to,
        Landing::InUnit(unit) => {
            return Verdict::Forbidden {
                described: format!("in the unit {t} outside its layers"),
                reason: way.advice(unit),
            };
        }
    };
    let refuse = |reason: String| Verdict::Forbidden {
        described: format!("in {}", of_unit(&to.name, t)),
        reason,
    };
    let wires = from.name == COMPOSITION && from.unit.app;
    // Read as if it sat in the importer's own unit: the table decides
    let by_table = || {
        if allows(from, to, true) {
            Verdict::Allowed
        } else {
            refuse(what_it_may_import(from))
        }
    };
    if !to.unit.shared {
        if from.unit.shared {
            return refuse(format!(
                "the shared unit {f} imports only shared units, and {t} is not shared"
            ));
        }
        if to.unit.app {
            return refuse(format!(
                "{f} imports no unit that is not shared, and {t} is not: it has an entry, and no unit imports an app"
            ));
        }
        if !wires {
            return refuse(format!(
                "{f} imports no unit that is not shared, and {t} is not: an app's composition wires the two"
            ));
        }
        // Only an app's composition is left: the places it may read the table has to let it import too
        if to.name != COMPOSITION && to.layer_name() != PROTOCOL {
            return refuse(format!(
                "the composition of an app imports only the composition and protocol of a unit that is not shared: \
                 {t} builds its own insides in its own composition"
            ));
        }
        return by_table();
    }
    if from.name == PROTOCOL_INBOUND && to.name == DOMAIN {
        // Asked before the table, which lets `protocol.inbound` import nothing
        return Verdict::Allowed;
    }
    if from.layer_name() == APPLICATION && to.layer_name() == APPLICATION {
        return refuse(
            "application never imports another unit's application: composition passes a shared unit's use cases in"
                .to_string(),
        );
    }
    if to.name == COMPOSITION && !wires {
        return refuse(
            "only the composition of an app (a unit with entry) imports another unit's composition"
                .to_string(),
        );
    }
    // Another unit's composition is left to an app's alone by now; the places let through here the table has to let
    // the composition import too
    if from.name == COMPOSITION
        && to.name != COMPOSITION
        && to.name != DOMAIN
        && to.layer_name() != PROTOCOL
    {
        let (whose, only) = if wires {
            ("an app", "composition, protocol and domain")
        } else {
            ("a unit", "protocol and domain")
        };
        return refuse(format!(
            "the composition of {whose} imports only the {only} of a shared unit: {t} builds its own insides in its \
             own composition"
        ));
    }
    by_table()
}

/// The place or the unit a path from the root lands in: the longest place it is in, or else the unit whose directory
/// it is in, when it is in none of its places. A unit at the root of its project (of the repository, or of the part)
/// is landed in by its places alone.
pub fn landing_of<'a>(path: &str, places: &[&'a Place], units: &'a [Unit]) -> Option<Landing<'a>> {
    let place = place_of(path, places);
    let unit = units
        .iter()
        .filter(|unit| !unit.at_home() && within(path, &unit.path))
        .max_by_key(|unit| unit.path.len());
    match (place, unit) {
        (Some(place), Some(unit)) if place.path.len() < unit.path.len() => {
            Some(Landing::InUnit(unit))
        }
        (Some(place), _) => Some(Landing::Place(place)),
        (None, Some(unit)) => Some(Landing::InUnit(unit)),
        (None, None) => None,
    }
}

/// A finding for each cycle of shared units, one for each group that reaches itself: units that import each other
/// have no order of building them, and none can be taken apart.
pub fn cycles(edges: &[Edge]) -> Vec<String> {
    let mut next: BTreeMap<&str, BTreeMap<&str, &Edge>> = BTreeMap::new();
    for edge in edges {
        let known = next
            .entry(&edge.from)
            .or_default()
            .entry(&edge.to)
            .or_insert(edge);
        if (&edge.file, edge.line, &edge.import) < (&known.file, known.line, &known.import) {
            *known = edge;
        }
    }
    let reaches = |from: &str, to: &str| {
        let mut seen = Vec::new();
        let mut todo = vec![from];
        while let Some(at) = todo.pop() {
            for &step in next.get(at).into_iter().flat_map(BTreeMap::keys) {
                if !seen.contains(&step) {
                    seen.push(step);
                    todo.push(step);
                }
            }
        }
        seen.contains(&to)
    };
    let mut done: Vec<&str> = Vec::new();
    let mut found = Vec::new();
    for &start in next.keys() {
        if done.contains(&start) || !reaches(start, start) {
            continue;
        }
        // The group of units that reach each other with `start`
        done.extend(
            next.keys()
                .filter(|&&u| reaches(start, u) && reaches(u, start)),
        );
        // The shortest way back to `start`, breadth first, units in the order of their names
        let mut before: BTreeMap<&str, &str> = BTreeMap::new();
        let mut queue = VecDeque::from([start]);
        let last = loop {
            let at = queue
                .pop_front()
                .expect("start reaches itself, so a way back exists");
            let steps = next.get(at).into_iter().flat_map(BTreeMap::keys);
            if steps.clone().any(|&step| step == start) {
                break at;
            }
            for &step in steps {
                if step != start && !before.contains_key(step) {
                    before.insert(step, at);
                    queue.push_back(step);
                }
            }
        };
        let mut ring = vec![start];
        let mut at = last;
        let mut back = Vec::new();
        while at != start {
            back.push(at);
            at = before[at];
        }
        ring.extend(back.into_iter().rev());
        ring.push(start);
        let names = ring.join(" \u{2192} ");
        let imports: Vec<String> = ring
            .windows(2)
            .map(|pair| {
                let edge = next[pair[0]][pair[1]];
                format!("{}:{} imports {}", edge.file, edge.line, edge.import)
            })
            .collect();
        found.push(format!(
            "the shared units import each other in a cycle: {names} ({})",
            imports.join("; ")
        ));
    }
    found
}

/// The place a path from the root sits in: the longest place it is in, by whole names. A Python module is placed by
/// its parts joined with `/`, as the path of its package.
pub fn place_of<'a>(path: &str, places: &[&'a Place]) -> Option<&'a Place> {
    places
        .iter()
        .copied()
        .filter(|place| within(path, &place.path))
        .max_by_key(|place| place.path.len())
}

/// Whether an entry of a place's imports takes in the place `to`: a layer with its levels, or one level.
fn covers(import: &str, to: &Place) -> bool {
    import == to.name || import == to.layer_name()
}

/// Whether the place `from` may import the place `to`, both in the same unit or in the one implicit unit.
fn allowed(from: &Place, to: &Place) -> bool {
    allows(from, to, false)
}

/// What the table says of `from` and `to`. With `as_own`, `to` is read as the place of that name in the unit of
/// `from`, so what is asked is whether `from` may import its own unit's `to`.
fn allows(from: &Place, to: &Place, as_own: bool) -> bool {
    if from.name == to.name && (as_own || from.unit.name == to.unit.name) {
        return true;
    }
    let imported = |to: &Place| from.imports.iter().any(|i| covers(i, to));
    match &from.parent {
        None => to.layer_name() == from.name || imported(to),
        Some(parent) => {
            if to.layer_name() != parent {
                return imported(to);
            }
            from.below.contains(&to.name)
        }
    }
}

/// The place an import lands in, for the message. A level that imports its own layer imports what sits beside the
/// levels, which has no place in their order.
fn described(from: &Place, to: &Place) -> String {
    if to.is_layer() && from.is_level_of(to) {
        return format!("in {} outside its levels", to.name);
    }
    format!("in {}", to.name)
}

/// What a finding adds when the row of the table allows the import and only `absent` forbids it: that the place is
/// declared absent, by its own name or by its layer's. Empty otherwise.
fn declared_absent(from: &Place, to: &Place) -> String {
    if allowed(from, to) && from.lacks.iter().any(|lacked| covers(lacked, to)) {
        format!(" ({} is declared absent in {DECLARATION})", to.name)
    } else {
        String::new()
    }
}

/// What a place may import, for the message.
fn what_it_may_import(place: &Place) -> String {
    let importable = importable(place);
    if importable.is_empty() {
        format!("{} imports no other layer", place.name)
    } else {
        format!("{} may import {importable}", place.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration::parse_declaration;
    use crate::layers::{layout, table};

    fn python_places() -> Vec<Place> {
        layout("python", "atomic").unwrap().places(&table())
    }

    #[test]
    fn an_import_of_a_place_declared_absent_says_so_and_no_more_where_the_table_forbids_it() {
        let text = "stack = \"python\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n\
                    absent = [\"domain\", \"infrastructure.inbound\"]\n";
        let declared = Declared::new(parse_declaration(text).unwrap()).unwrap();
        let place = |name: &str| declared.places.iter().find(|p| p.name == name).unwrap();
        let said = |from: &str, path: &str| {
            let to = absent_at(path, &declared).unwrap();
            imports_absent(
                "a.py",
                3,
                "x",
                "imports x",
                place(from),
                to,
                &Way::default(),
            )
            .detail
        };
        // The row allows it, and only `absent` does not
        assert_eq!(
            said("application", "domain/x"),
            "a.py:3: imports x, in domain; application may import `protocol` (domain is declared absent in \
             .config/rotproof.toml)"
        );
        // A level the row of the layer above it allows all the same
        assert_eq!(
            said("composition", "infrastructure/inbound/x"),
            "a.py:3: imports x, in infrastructure.inbound, which .config/rotproof.toml declares absent"
        );
        // Forbidden whether it is there or not
        assert_eq!(
            said("protocol.outbound", "infrastructure/inbound/x"),
            "a.py:3: imports x, in infrastructure.inbound; protocol.outbound imports no other layer"
        );
        assert!(absent_at("application/x", &declared).is_none());
        assert!(absent_at("domainx", &declared).is_none());
    }

    #[test]
    fn an_import_of_another_part_is_a_forbidden_import_of_the_direction_rule_keyed_by_its_file_and_import()
     {
        let found = imports_part(
            "apps/web/src/domain/a.ts",
            3,
            "../../admin/src/x",
            "imports ../../admin/src/x (apps/admin/src/x)",
            "apps/admin",
        );
        assert_eq!(
            (found.file.as_str(), found.import.as_str(), found.rule),
            (
                "apps/web/src/domain/a.ts",
                "../../admin/src/x",
                Rule::Direction
            )
        );
        assert_eq!(
            found.detail,
            "apps/web/src/domain/a.ts:3: imports ../../admin/src/x (apps/admin/src/x), in part apps/admin: a part \
             imports nothing of another part: make the two one part, with units, and what they share a \
             shared unit of it, or approve the import with a reason"
        );
    }

    #[test]
    fn an_import_of_an_entry_file_says_what_moves_into_a_layer_and_what_composition_passes() {
        let layout = layout("typescript", "none").unwrap();
        let entries = [layout.entry_at(&table(), "src/main.tsx", &Default::default())];
        let found = |file: &str| {
            imports_entry(
                file,
                2,
                "../main",
                "imports ../main (src/main)",
                "the entry file src/main.tsx",
                &entries,
            )
        };
        let layer = found("src/domain/a.ts");
        assert_eq!(
            (layer.file.as_str(), layer.import.as_str(), layer.rule),
            ("src/domain/a.ts", "../main", Rule::Direction)
        );
        assert_eq!(
            layer.detail,
            "src/domain/a.ts:2: imports ../main (src/main), the entry file src/main.tsx; no code imports an entry \
             file, which starts the program through composition and so reaches every layer: move a type, a rule or \
             a constant needed of it into the layer that owns it, and import it from there; what composition builds \
             is never imported: composition passes it to the code that needs it"
        );
    }

    #[test]
    fn an_entry_file_that_imports_one_is_told_the_one_way_out_it_has() {
        let layout = layout("typescript", "none").unwrap();
        let entries = [layout.entry_at(&table(), "src/worker.ts", &Default::default())];
        let found = imports_entry(
            "src/worker.ts",
            1,
            "./main",
            "imports ./main (src/main)",
            "the entry file src/main.tsx",
            &entries,
        );
        assert_eq!(
            found.detail,
            "src/worker.ts:1: imports ./main (src/main), the entry file src/main.tsx; no code imports an entry file, \
             which starts the program through composition and so reaches every layer: an entry file imports \
             composition alone, so move what this one needs of it into composition, and import it from there"
        );
    }

    #[test]
    fn an_entry_file_is_imported_by_any_other_file_and_not_by_itself() {
        let layout = layout("python", "none").unwrap();
        let entries: Vec<Place> = ["__main__.py", "tool.py"]
            .iter()
            .map(|path| layout.entry_at(&table(), path, &Default::default()))
            .collect();
        let files = |file: &str| vec!["gone".to_string(), file.to_string()];
        assert_eq!(
            entry_imported(&files("tool.py"), "domain/a.py", &entries),
            Some("tool.py")
        );
        assert_eq!(
            entry_imported(&files("tool.py"), "__main__.py", &entries),
            Some("tool.py")
        );
        assert_eq!(entry_imported(&files("tool.py"), "tool.py", &entries), None);
        assert_eq!(
            entry_imported(&files("other.py"), "domain/a.py", &entries),
            None
        );
    }

    #[test]
    fn a_query_takes_no_module_by_a_whole_parameter_of_a_worker_or_a_url_that_is_no_raw_text() {
        for query in [
            "?worker",
            "?sharedworker",
            "?url",
            "?worker&inline",
            "?worker&url",
            "?inline&worker",
            "?worker&raw",
        ] {
            assert!(takes_no_module(&format!("../worker{query}")), "{query}");
        }
        for query in [
            "",
            "?raw",
            "?raw&url",
            "?url&raw",
            "?workers",
            "?worker=1",
            "?inline",
            "?my-url",
            "&worker",
        ] {
            assert!(!takes_no_module(&format!("../worker{query}")), "{query}");
        }
    }

    #[test]
    fn composition_infrastructure_and_ui_start_entry_files_and_the_inner_layers_and_entry_files_do_not()
     {
        let layout = layout("typescript", "atomic").unwrap();
        let places = layout.places(&table());
        let starting: std::collections::BTreeSet<&str> = places
            .iter()
            .filter(|place| starts_entries(place))
            .map(Place::layer_name)
            .collect();
        assert_eq!(starting, ["composition", "infrastructure", "ui"].into());
        let entry = layout.entry_at(&table(), "src/main.tsx", &Default::default());
        assert!(!starts_entries(&entry));
    }

    #[test]
    fn a_module_that_starts_with_main_and_is_not_relative_is_the_program_that_started() {
        let module = |dotted: &str| dotted.split('.').map(String::from).collect::<Vec<_>>();
        assert!(names_the_program(&module("__main__"), false));
        assert!(names_the_program(&module("__main__.run"), false));
        // Written from the file, it is the module beside it
        assert!(!names_the_program(&module("__main__"), true));
        assert!(!names_the_program(&module("domain.__main__"), false));
        assert!(!names_the_program(&module("main"), false));
    }

    #[test]
    fn what_the_table_allows_is_closed_under_chaining() {
        // Only direct imports are judged, so a chain of allowed imports must never reach what its first may not
        let places = python_places();
        let mut chains = 0;
        for a in &places {
            for b in &places {
                for c in &places {
                    if allowed(a, b) && allowed(b, c) {
                        chains += 1;
                        assert!(
                            allowed(a, c),
                            "{} may import {}, which may import {}, but {} may not import {}",
                            a.name,
                            b.name,
                            c.name,
                            a.name,
                            c.name
                        );
                    }
                }
            }
        }
        assert!(chains > places.len(), "{chains} chains");
    }

    #[test]
    fn what_the_table_and_the_vocabularies_allow_is_closed_under_chaining_but_through_the_input_port()
     {
        // With the import of a vocabulary of the own `domain` by `protocol.inbound`, a chain reaches the `domain` from
        // what may import `protocol.inbound` and not `domain`: the vocabularies it re-exports, the one exception.
        // The import of a vocabulary is an edge of a chain, and never lets the first import the last whole; a chain
        // through a place twice adds nothing
        let places = python_places();
        let may =
            |from: &Place, to: &Place| allowed(from, to) || crate::vocabulary::applies(from, to);
        let mut through = std::collections::BTreeSet::new();
        for a in &places {
            for b in &places {
                for c in &places {
                    let again = std::ptr::eq(a, b) || std::ptr::eq(b, c);
                    if again || !(may(a, b) && may(b, c)) || allowed(a, c) {
                        continue;
                    }
                    assert!(
                        crate::vocabulary::applies(b, c),
                        "{} may import {}, which may import {}, but {} may not import {}",
                        a.name,
                        b.name,
                        c.name,
                        a.name,
                        c.name
                    );
                    through.insert(a.name.as_str());
                }
            }
        }
        // The places that read the input ports and not the domain: the entry points, the screens' models and the pages
        // (the layer `ui` takes in its levels)
        assert_eq!(
            through.into_iter().collect::<Vec<_>>(),
            [
                "infrastructure.inbound",
                "presentation.models",
                "ui",
                "ui.pages"
            ]
        );
    }

    #[test]
    fn levels_beside_each_other_never_import_each_other_and_an_import_may_name_one_level() {
        let table: crate::layers::Table = toml::from_str(
            r#"
            [entry]
            imports = ["edge"]
            role = "x"

            [[layer]]
            name = "edge"
            imports = ["port"]
            role = "x"
            [[layer.level]]
            name = "in"
            imports = ["port.in"]
            role = "x"
            [[layer.level]]
            name = "out"
            imports = ["port.out", "core"]
            role = "x"

            [[layer]]
            name = "port"
            imports = ["core"]
            role = "x"
            [[layer.level]]
            name = "in"
            imports = []
            role = "x"
            [[layer.level]]
            name = "out"
            imports = ["core"]
            role = "x"

            [[layer]]
            name = "core"
            imports = []
            role = "x"
            "#,
        )
        .unwrap();
        let places = layout("python", "atomic").unwrap().places(&table);
        let place = |name: &str| places.iter().find(|p| p.name == name).unwrap();
        let may = |from: &str, to: &str| allowed(place(from), place(to));
        assert_eq!(place("port.out").path, "port/out");
        assert!(place("port.out").below.is_empty());
        // One level named takes in that level alone
        assert!(may("edge.in", "port.in"));
        assert!(!may("edge.in", "port.out") && !may("edge.in", "port") && !may("edge.in", "core"));
        // A layer named takes in its levels
        assert!(may("edge", "port.in") && may("edge", "port.out"));
        // Levels beside each other, in either direction, and the layer beside its levels
        assert!(!may("edge.in", "edge.out") && !may("edge.out", "edge.in"));
        assert!(!may("port.in", "port.out") && !may("port.out", "port"));
        assert!(may("edge.out", "port.out") && may("edge.out", "core"));
        assert!(may("port", "port.in"));
        assert_eq!(
            what_it_may_import(place("edge.in")),
            "edge.in may import `port.in`"
        );
    }

    #[test]
    fn a_module_sits_in_the_longest_place_it_starts_with() {
        let places = python_places();
        let places: Vec<&Place> = places.iter().collect();
        let name =
            |dotted: &str| place_of(&dotted.replace('.', "/"), &places).map(|p| p.name.clone());
        assert_eq!(name("ui.atoms.button"), Some("ui.atoms".into()));
        assert_eq!(name("ui.atoms"), Some("ui.atoms".into()));
        assert_eq!(name("ui.helpers"), Some("ui".into()));
        assert_eq!(name("ui"), Some("ui".into()));
        assert_eq!(name("domain.song"), Some("domain".into()));
        // Whole names only, and not the standard library
        assert_eq!(name("domains.song"), None);
        assert_eq!(name("ui_kit"), None);
        assert_eq!(name("os.path"), None);
    }

    #[test]
    fn a_path_sits_in_the_place_of_the_unit_it_is_in_and_a_place_is_itself_in_its_own_unit() {
        let layout = layout("python", "atomic").unwrap();
        let tag = |name: &str| crate::layers::UnitTag {
            name: name.into(),
            ..Default::default()
        };
        let a = layout.places_in(&table(), "a/a", &tag("a"));
        let b = layout.places_in(&table(), "b/b", &tag("b"));
        let places: Vec<&Place> = a.iter().chain(&b).collect();
        let at =
            |path: &str| place_of(path, &places).map(|p| (p.unit.name.clone(), p.name.clone()));
        assert_eq!(at("b/b/domain/song"), Some(("b".into(), "domain".into())));
        assert_eq!(at("a/a/ui/atoms/x"), Some(("a".into(), "ui.atoms".into())));
        assert_eq!(at("domain/song"), None);
        let domain = |places: &[Place]| places.iter().find(|p| p.name == "domain").unwrap().clone();
        assert!(allowed(&domain(&a), &domain(&a)));
        assert!(domain(&a).is_same(&domain(&a)) && !domain(&a).is_same(&domain(&b)));
    }

    #[test]
    fn the_message_says_what_a_place_may_import() {
        let places = python_places();
        let say = |name: &str| what_it_may_import(places.iter().find(|p| p.name == name).unwrap());
        assert_eq!(say("domain"), "domain imports no other layer");
        assert_eq!(
            say("protocol.outbound"),
            "protocol.outbound may import `domain`"
        );
        assert_eq!(
            say("infrastructure.inbound"),
            "infrastructure.inbound may import `protocol.inbound`"
        );
        assert_eq!(say("ui.atoms"), "ui.atoms imports no other layer");
        assert_eq!(
            say("ui.organisms"),
            "ui.organisms may import the levels below it, and `presentation.display`"
        );
    }

    #[test]
    fn within_a_unit_a_place_the_unit_declares_absent_is_neither_imported_nor_named() {
        let layout = layout("python", "atomic").unwrap();
        let place = |absent: &[&str], name: &str| {
            let absent: Vec<String> = absent.iter().map(|a| a.to_string()).collect();
            Unit::implicit(&layout, &absent)
                .places(&layout, &table())
                .into_iter()
                .find(|p| p.name == name)
                .unwrap()
        };
        let reason =
            |from: &Place, to: &Place| match verdict(from, Landing::Place(to), &Way::default()) {
                Verdict::Forbidden { reason, .. } => reason,
                Verdict::Allowed => panic!("{} may import {}", from.name, to.name),
            };
        for absent in [&["presentation"][..], &["presentation.display"]] {
            let organisms = place(absent, "ui.organisms");
            // The row of the table allows it; the unit's absent does not, and the finding says which name
            let display = place(absent, "presentation.display");
            assert!(allowed(&organisms, &display));
            assert_eq!(
                reason(&organisms, &display),
                "ui.organisms may import the levels below it (presentation.display is declared absent in \
                 .config/rotproof.toml)"
            );
            assert_eq!(
                reason(&organisms, &place(absent, "application")),
                "ui.organisms may import the levels below it"
            );
            assert_eq!(
                reason(&place(absent, "ui.pages"), &place(absent, "application")),
                if absent == ["presentation"] {
                    "ui.pages may import the levels below it, and `protocol.inbound`"
                } else {
                    "ui.pages may import the levels below it, and `presentation.models` and `protocol.inbound`"
                }
            );
        }
        // A level below that the unit declares absent is not imported either
        let pages = place(&["ui.templates"], "ui.pages");
        assert_eq!(
            reason(&pages, &place(&["ui.templates"], "ui.templates")),
            "ui.pages may import the levels below it, and `presentation.models`, `presentation.display` and \
             `protocol.inbound` (ui.templates is declared absent in .config/rotproof.toml)"
        );
        let organisms_there = place(&["ui.templates"], "ui.organisms");
        assert!(
            verdict(&pages, Landing::Place(&organisms_there), &Way::default()) == Verdict::Allowed
        );
        // Nothing absent: the row of the table, and what it allows is allowed
        let organisms = place(&[], "ui.organisms");
        let display = place(&[], "presentation.display");
        assert!(verdict(&organisms, Landing::Place(&display), &Way::default()) == Verdict::Allowed);
        assert_eq!(
            reason(&organisms, &place(&[], "application")),
            "ui.organisms may import the levels below it, and `presentation.display`"
        );
    }

    /// Units made in code, in a Python layout: `core` and `steps` are shared, `billing` and `shipping` are neither
    /// shared nor apps, `cli` and `web` are apps.
    struct World {
        units: Vec<Unit>,
        places: Vec<Place>,
    }

    fn unit(name: &str, path: &str, shared: bool, entry: Option<&str>) -> Unit {
        Unit {
            name: name.into(),
            path: path.into(),
            root: path.into(),
            home: String::new(),
            shared,
            entries: entry.map(str::to_string).into_iter().collect(),
            absent: Vec::new(),
            declared: true,
        }
    }

    impl World {
        fn new() -> World {
            let layout = layout("python", "atomic").unwrap();
            let table = table();
            let units = vec![
                unit("core", "core", true, None),
                unit("steps", "steps", true, None),
                unit("billing", "billing", false, None),
                unit("shipping", "shipping", false, None),
                unit("cli", "cli", false, Some("cli/__main__.py")),
                unit("web", "web", false, Some("web/__main__.py")),
            ];
            let mut places = Vec::new();
            for unit in &units {
                places.extend(unit.places(&layout, &table));
                places.extend(unit.entry_places(&layout, &table));
            }
            World { units, places }
        }

        /// `billing.domain`, or `cli.entry` for the entry file of `cli`.
        fn place(&self, dotted: &str) -> &Place {
            let (unit, name) = dotted.split_once('.').unwrap();
            let name = if name == "entry" {
                format!("{unit}/__main__.py")
            } else {
                name.to_string()
            };
            self.places
                .iter()
                .find(|p| p.unit.name == unit && p.name == name)
                .unwrap_or_else(|| panic!("no place {dotted}"))
        }

        fn unit(&self, name: &str) -> &Unit {
            self.units.iter().find(|u| u.name == name).unwrap()
        }

        /// What the rules say of an import from `from` to `to` (`core.domain`, or `core.(outside)` for the code of a
        /// unit outside its layers): `Ok`, or the finding.
        fn says(&self, from: &str, to: &str) -> Result<(), String> {
            let from = self.place(from);
            let landing = match to.strip_suffix(".(outside)") {
                Some(unit) => Landing::InUnit(self.unit(unit)),
                None => Landing::Place(self.place(to)),
            };
            match judged_landing("f.py", 3, "x", "imports x", from, landing, &Way::default()) {
                Some(forbidden) => Err(forbidden.detail),
                None => Ok(()),
            }
        }
    }

    const APPS_ONLY: &str =
        "only the composition of an app (a unit with entry) imports another unit's composition";
    const NO_APPLICATION: &str = "application never imports another unit's application: composition passes a \
                                  shared unit's use cases in";

    #[test]
    fn an_import_between_units_is_judged_by_the_kind_of_each_unit_and_its_places() {
        let world = World::new();
        let shared = |from: &str, to: &str| {
            format!("the shared unit {from} imports only shared units, and {to} is not shared")
        };
        let wires = |from: &str, to: &str| {
            format!(
                "{from} imports no unit that is not shared, and {to} is not: an app's composition wires the two"
            )
        };
        let app = |from: &str, to: &str| {
            format!(
                "{from} imports no unit that is not shared, and {to} is not: it has an entry, and no unit imports an app"
            )
        };
        let outside = |unit: &str| {
            format!(
                "in the unit {unit} outside its layers; import the module of a layer, such as {unit}.protocol.inbound"
            )
        };
        let insides = |to: &str| {
            format!(
                "the composition of an app imports only the composition and protocol of a unit that is not shared: \
                 {to} builds its own insides in its own composition"
            )
        };
        let shared_insides = |whose: &str, to: &str| {
            let only = if whose == "an app" {
                "composition, protocol and domain"
            } else {
                "protocol and domain"
            };
            format!(
                "the composition of {whose} imports only the {only} of a shared unit: {to} builds its own insides in \
                 its own composition"
            )
        };
        // (from, to, the finding after `imports x, `, or None when it is allowed)
        let rows: Vec<(&str, &str, Option<String>)> = vec![
            // The same unit: the table, as in a project of one unit, and its code outside the layers is not judged
            ("billing.application", "billing.domain", None),
            ("billing.domain", "billing.domain", None),
            ("billing.application", "billing.(outside)", None),
            ("cli.entry", "cli.composition", None),
            (
                "billing.domain",
                "billing.application",
                Some("in application; domain imports no other layer".into()),
            ),
            (
                "cli.entry",
                "cli.domain",
                Some("in domain; cli/__main__.py may import `composition`".into()),
            ),
            // Rule 1: the code of another unit outside its layers
            ("billing.application", "shipping.(outside)", Some(outside("shipping"))),
            ("billing.application", "core.(outside)", Some(outside("core"))),
            ("cli.composition", "billing.(outside)", Some(outside("billing"))),
            // Rule 3: a shared unit imports only shared units
            (
                "core.application",
                "billing.domain",
                Some(format!("in domain of unit billing; {}", shared("core", "billing"))),
            ),
            (
                "core.composition",
                "billing.composition",
                Some(format!("in composition of unit billing; {}", shared("core", "billing"))),
            ),
            (
                "steps.domain",
                "cli.domain",
                Some(format!("in domain of unit cli; {}", shared("steps", "cli"))),
            ),
            // Rule 2: a unit that is not shared is imported by the composition of an app, and no other app, and
            // through that unit's composition and protocol alone
            ("cli.composition", "billing.composition", None),
            ("cli.composition", "billing.protocol", None),
            ("cli.composition", "billing.protocol.inbound", None),
            ("cli.composition", "billing.protocol.outbound", None),
            (
                "cli.composition",
                "billing.domain",
                Some(format!("in domain of unit billing; {}", insides("billing"))),
            ),
            (
                "cli.composition",
                "billing.application",
                Some(format!("in application of unit billing; {}", insides("billing"))),
            ),
            (
                "cli.composition",
                "billing.infrastructure.outbound",
                Some(format!(
                    "in infrastructure.outbound of unit billing; {}",
                    insides("billing")
                )),
            ),
            (
                "cli.composition",
                "shipping.ui.atoms",
                Some(format!("in ui.atoms of unit shipping; {}", insides("shipping"))),
            ),
            (
                "billing.composition",
                "shipping.composition",
                Some(format!("in composition of unit shipping; {}", wires("billing", "shipping"))),
            ),
            (
                "billing.application",
                "shipping.protocol.inbound",
                Some(format!("in protocol.inbound of unit shipping; {}", wires("billing", "shipping"))),
            ),
            (
                "cli.application",
                "billing.domain",
                Some(format!("in domain of unit billing; {}", wires("cli", "billing"))),
            ),
            (
                "cli.infrastructure.inbound",
                "billing.protocol.inbound",
                Some(format!("in protocol.inbound of unit billing; {}", wires("cli", "billing"))),
            ),
            (
                "cli.entry",
                "billing.composition",
                Some(format!("in composition of unit billing; {}", wires("cli", "billing"))),
            ),
            (
                "cli.composition",
                "web.composition",
                Some(format!("in composition of unit web; {}", app("cli", "web"))),
            ),
            (
                "cli.composition",
                "web.domain",
                Some(format!("in domain of unit web; {}", app("cli", "web"))),
            ),
            (
                "billing.composition",
                "cli.composition",
                Some(format!("in composition of unit cli; {}", app("billing", "cli"))),
            ),
            // Rule 4: a shared unit, read as the importer's own
            ("billing.application", "core.protocol.inbound", None),
            ("billing.application", "core.protocol.outbound", None),
            ("billing.application", "core.domain", None),
            ("billing.domain", "core.domain", None),
            ("billing.infrastructure.outbound", "core.protocol.outbound", None),
            ("billing.infrastructure.outbound", "core.domain", None),
            ("billing.infrastructure.inbound", "core.protocol.inbound", None),
            ("billing.ui.pages", "core.protocol.inbound", None),
            ("billing.ui.atoms", "core.ui.atoms", None),
            ("billing.ui.organisms", "core.ui.molecules", None),
            ("steps.domain", "core.domain", None),
            ("steps.application", "core.protocol.inbound", None),
            ("steps.application", "core.domain", None),
            (
                "billing.domain",
                "core.protocol.inbound",
                Some("in protocol.inbound of unit core; domain imports no other layer".into()),
            ),
            (
                "billing.infrastructure.inbound",
                "core.protocol.outbound",
                Some(
                    "in protocol.outbound of unit core; infrastructure.inbound may import `protocol.inbound`"
                        .into(),
                ),
            ),
            (
                "billing.infrastructure.inbound",
                "core.domain",
                Some("in domain of unit core; infrastructure.inbound may import `protocol.inbound`".into()),
            ),
            (
                "billing.infrastructure.inbound",
                "core.infrastructure.outbound",
                Some(
                    "in infrastructure.outbound of unit core; infrastructure.inbound may import \
                     `protocol.inbound`"
                        .into(),
                ),
            ),
            (
                "billing.ui.atoms",
                "core.ui.molecules",
                Some("in ui.molecules of unit core; ui.atoms imports no other layer".into()),
            ),
            // Rule 4a: no unit's application imports another's
            (
                "billing.application",
                "core.application",
                Some(format!("in application of unit core; {NO_APPLICATION}")),
            ),
            (
                "steps.application",
                "core.application",
                Some(format!("in application of unit core; {NO_APPLICATION}")),
            ),
            (
                "cli.application",
                "core.application",
                Some(format!("in application of unit core; {NO_APPLICATION}")),
            ),
            // Rule 4b: the composition of a shared unit is imported by the composition of an app
            ("cli.composition", "core.composition", None),
            ("web.composition", "steps.composition", None),
            // ... which reads of a shared unit its protocol and its domain (the value types the ports take), whoever
            // the composition is, and no other place: a unit builds its own insides, a shared one included
            ("cli.composition", "core.protocol.inbound", None),
            ("cli.composition", "core.protocol.outbound", None),
            ("cli.composition", "core.domain", None),
            ("steps.composition", "core.protocol.inbound", None),
            ("steps.composition", "core.protocol.outbound", None),
            ("steps.composition", "core.domain", None),
            ("core.composition", "steps.domain", None),
            ("billing.composition", "core.domain", None),
            (
                "cli.composition",
                "core.application",
                Some(format!("in application of unit core; {}", shared_insides("an app", "core"))),
            ),
            (
                "cli.composition",
                "core.infrastructure.outbound",
                Some(format!(
                    "in infrastructure.outbound of unit core; {}",
                    shared_insides("an app", "core")
                )),
            ),
            (
                "cli.composition",
                "core.infrastructure.inbound",
                Some(format!(
                    "in infrastructure.inbound of unit core; {}",
                    shared_insides("an app", "core")
                )),
            ),
            (
                "cli.composition",
                "core.ui.pages",
                Some(format!("in ui.pages of unit core; {}", shared_insides("an app", "core"))),
            ),
            (
                "cli.composition",
                "core.presentation.models",
                Some(format!(
                    "in presentation.models of unit core; {}",
                    shared_insides("an app", "core")
                )),
            ),
            (
                "steps.composition",
                "core.application",
                Some(format!("in application of unit core; {}", shared_insides("a unit", "core"))),
            ),
            (
                "steps.composition",
                "core.infrastructure.outbound",
                Some(format!(
                    "in infrastructure.outbound of unit core; {}",
                    shared_insides("a unit", "core")
                )),
            ),
            (
                "billing.composition",
                "core.application",
                Some(format!("in application of unit core; {}", shared_insides("a unit", "core"))),
            ),
            (
                "billing.composition",
                "core.infrastructure.outbound",
                Some(format!(
                    "in infrastructure.outbound of unit core; {}",
                    shared_insides("a unit", "core")
                )),
            ),
            // ... and of a unit that is not shared, an app's reads its composition and protocol alone, and no domain
            (
                "cli.composition",
                "shipping.domain",
                Some(format!("in domain of unit shipping; {}", insides("shipping"))),
            ),
            // Rule 4: the input ports of any unit read the domain of a shared unit, and nothing else of any other
            ("billing.protocol.inbound", "core.domain", None),
            ("steps.protocol.inbound", "core.domain", None),
            ("cli.protocol.inbound", "core.domain", None),
            ("billing.protocol", "core.domain", None),
            (
                "core.protocol.inbound",
                "core.domain",
                Some("in domain; protocol.inbound imports no other layer".into()),
            ),
            (
                "billing.protocol.inbound",
                "billing.domain",
                Some("in domain; protocol.inbound imports no other layer".into()),
            ),
            (
                "billing.protocol.inbound",
                "shipping.domain",
                Some(format!("in domain of unit shipping; {}", wires("billing", "shipping"))),
            ),
            (
                "core.protocol.inbound",
                "billing.domain",
                Some(format!("in domain of unit billing; {}", shared("core", "billing"))),
            ),
            (
                "billing.protocol.inbound",
                "core.application",
                Some("in application of unit core; protocol.inbound imports no other layer".into()),
            ),
            (
                "billing.protocol.inbound",
                "core.protocol.outbound",
                Some("in protocol.outbound of unit core; protocol.inbound imports no other layer".into()),
            ),
            (
                "billing.composition",
                "core.composition",
                Some(format!("in composition of unit core; {APPS_ONLY}")),
            ),
            (
                "core.composition",
                "steps.composition",
                Some(format!("in composition of unit steps; {APPS_ONLY}")),
            ),
            (
                "cli.application",
                "core.composition",
                Some(format!("in composition of unit core; {APPS_ONLY}")),
            ),
            // Rule 5: the entry file reads the composition of its own unit and nothing of another
            (
                "cli.entry",
                "core.composition",
                Some(format!("in composition of unit core; {APPS_ONLY}")),
            ),
            (
                "cli.entry",
                "core.domain",
                Some("in domain of unit core; cli/__main__.py may import `composition`".into()),
            ),
            (
                "cli.entry",
                "core.protocol.inbound",
                Some("in protocol.inbound of unit core; cli/__main__.py may import `composition`".into()),
            ),
            (
                "cli.entry",
                "web.composition",
                Some(format!("in composition of unit web; {}", app("cli", "web"))),
            ),
        ];
        for (from, to, ends) in rows {
            let said = world.says(from, to);
            match ends {
                None => assert_eq!(said, Ok(()), "{from} -> {to}"),
                Some(ends) => assert_eq!(
                    said,
                    Err(format!("f.py:3: imports x, {ends}")),
                    "{from} -> {to}"
                ),
            }
        }
    }

    #[test]
    fn the_same_unit_is_judged_as_before_and_only_a_composition_or_a_shared_unit_is_crossed() {
        let world = World::new();
        let (mut crossing, mut same, mut ports_read) = (0, 0, 0);
        for from in &world.places {
            for to in &world.places {
                let landing = Landing::Place(to);
                if from.unit.name == to.unit.name {
                    same += 1;
                    // As it was before there were units: the table, with the same words
                    let was = judged("f.py", 1, "x", "imports x", from, to);
                    assert_eq!(was.is_none(), allowed(from, to));
                    assert_eq!(
                        verdict(from, landing, &Way::default()) == Verdict::Allowed,
                        allowed(from, to)
                    );
                    if let Some(was) = was {
                        assert_eq!(
                            was.detail,
                            format!(
                                "f.py:1: imports x, {}; {}",
                                described(from, to),
                                what_it_may_import(&from.in_its_unit())
                            )
                        );
                    }
                    continue;
                }
                if verdict(from, landing, &Way::default()) != Verdict::Allowed {
                    continue;
                }
                crossing += 1;
                let name = format!(
                    "{}.{} -> {}.{}",
                    from.unit.name, from.name, to.unit.name, to.name
                );
                let wires = from.name == "composition" && from.unit.app;
                // A unit that is not shared is imported by the composition of an app alone, and no app is imported
                assert!(to.unit.shared || (wires && !to.unit.app), "{name}");
                // A composition reads another unit through its protocol, and an app's through its composition too, and
                // the domain of a shared unit
                assert!(
                    from.name != "composition"
                        || to.layer_name() == "protocol"
                        || (wires && to.name == "composition")
                        || (to.unit.shared && to.name == "domain"),
                    "{name}"
                );
                // A shared unit imports only shared ones
                assert!(!from.unit.shared || to.unit.shared, "{name}");
                // What is imported is what the table lets the importer import in its own unit, but for the domain of a
                // shared unit, which an input port reads and the table does not let it
                let ports =
                    from.name == "protocol.inbound" && to.name == "domain" && to.unit.shared;
                ports_read += usize::from(ports);
                assert!(allows(from, to, true) != ports, "{name}");
                // The application of a unit never reads the application of another
                assert!(
                    from.layer_name() != "application" || to.layer_name() != "application",
                    "{name}"
                );
                // The composition of a unit is read by the composition of an app alone
                assert!(to.name != "composition" || wires, "{name}");
            }
            // The code of another unit outside its layers is judged allowed in the unit's own alone
            for unit in &world.units {
                assert_eq!(
                    verdict(from, Landing::InUnit(unit), &Way::default()) == Verdict::Allowed,
                    unit.name == from.unit.name,
                    "{} -> {}",
                    from.name,
                    unit.name
                );
            }
        }
        assert!(same > 0 && crossing > 0, "{same} {crossing}");
        // Every input port of a unit reads the domain of each shared unit but its own
        assert_eq!(ports_read, 6 * 2 - 2, "{ports_read}");
    }

    #[test]
    fn what_the_rules_allow_between_units_is_closed_under_chaining_but_in_five_places() {
        // Only direct imports are judged, so a chain of allowed imports must never reach what its first may not. Across
        // units this holds because a place asks no more of a place of another unit than the table asks of the same
        // place of its own, but in the places below, each named by what it is for (a test counts each, so that none is
        // there for nothing):
        // - the entry file of an app, here as in a project of one unit (the table is not closed over it either): it
        //   imports its composition and, through it, what that composition wires, which is what an entry file is for;
        // - a composition, which builds its own unit and so reaches, through the places it imports there, what they
        //   read in other units and it may not: only the protocol of another unit is its to read (and its `domain`, in
        //   a shared one), and an app's its composition too, each unit builds its own insides; and through those, what
        //   the composition builds there and what the ports of the protocol carry of that unit's own `domain`, as in
        //   any unit;
        // - what reads a `protocol.inbound`, which reaches the shared `domain` it reads by the type of its data, in no
        //   import: the one thing that imports that `domain` is the `protocol.inbound`;
        // - and, in that, the `protocol.inbound` of a shared unit that reads the `domain` of another, which reads its
        //   own: the shared units import each other in a cycle, which `cycles` fails and no approval covers;
        // - what reads a `protocol.inbound`, which reaches the vocabularies of that unit's own `domain` that it
        //   re-exports, the one import of its own `domain` it may make (`vocabulary::applies`)
        let world = World::new();
        // The import of a vocabulary is an edge of a chain, and never lets the first import the last whole; a chain
        // through a place twice adds nothing
        let whole = |from: &Place, to: &Place| {
            verdict(from, Landing::Place(to), &Way::default()) == Verdict::Allowed
        };
        let may =
            |from: &Place, to: &Place| whole(from, to) || crate::vocabulary::applies(from, to);
        let entry = |p: &Place| p.name.ends_with("__main__.py");
        let mut chains = 0;
        let mut through = [0; 6];
        for a in &world.places {
            for b in &world.places {
                for c in &world.places {
                    if std::ptr::eq(a, b) || std::ptr::eq(b, c) || !(may(a, b) && may(b, c)) {
                        continue;
                    }
                    chains += 1;
                    if whole(a, c) {
                        continue;
                    }
                    let other = |p: &Place, q: &Place| p.unit.name != q.unit.name;
                    let known = [
                        entry(a) && b.name == "composition" && !other(a, b),
                        a.name == "composition"
                            && other(a, b)
                            && (b.name == "composition" || b.layer_name() == "protocol"),
                        a.name == "composition" && !other(a, b) && other(a, c),
                        b.name == "protocol.inbound"
                            && c.name == "domain"
                            && c.unit.shared
                            && other(b, c),
                        a.name == "protocol.inbound"
                            && b.name == "domain"
                            && c.name == "domain"
                            && !other(a, c),
                        crate::vocabulary::applies(b, c),
                    ];
                    let at = known.iter().position(|&known| known);
                    let name = |p: &Place| format!("{}.{}", p.unit.name, p.name);
                    assert!(
                        at.is_some(),
                        "{} may import {}, which may import {}, but {} may not import {}",
                        name(a),
                        name(b),
                        name(c),
                        name(a),
                        name(c)
                    );
                    through[at.unwrap()] += 1;
                }
            }
        }
        assert!(chains > world.places.len(), "{chains} chains");
        assert!(through.iter().all(|&n| n > 0), "{through:?}");
    }

    #[test]
    fn a_bare_name_that_lands_in_another_unit_says_where_python_finds_it_and_where_the_unit_has_its_own()
     {
        let layout = layout("python", "atomic").unwrap();
        let world = World::new();
        // A unit at the root, whose `domain` is the one Python finds from where the program starts
        let main = unit("main", "", false, None);
        let domain = main
            .places(&layout, &table())
            .into_iter()
            .find(|p| p.name == "domain")
            .unwrap();
        assert_eq!(domain.path, "domain");
        let from = world.place("billing.application");
        let say = |import: &str, to: &Place, bare: bool| {
            judged_landing(
                "b.py",
                4,
                import,
                &format!("imports {import}"),
                from,
                Landing::Place(to),
                &Way::Module { bare },
            )
        };
        let found = say("domain.song", &domain, true).unwrap();
        assert_eq!(
            found.detail,
            "b.py:4: imports domain.song, in domain of unit main; billing imports no unit that is not shared, and \
             main is not: an app's composition wires the two (Python finds domain from where the program starts; \
             the unit's own layer is billing.domain)"
        );
        assert_eq!(found.import, "domain.song");
        // Not said when the import is not a bare name, when it is allowed, or when the unit is the same
        assert!(
            !say("domain.song", &domain, false)
                .unwrap()
                .detail
                .contains("Python finds")
        );
        assert!(say("domain.song", world.place("core.domain"), true).is_none());
        let inside = judged_landing(
            "b.py",
            1,
            "domain.song",
            "imports domain.song",
            world.place("billing.domain"),
            Landing::Place(world.place("billing.application")),
            &Way::Module { bare: true },
        )
        .unwrap();
        assert!(!inside.detail.contains("Python finds"));
    }

    #[test]
    fn the_finding_for_the_code_outside_the_layers_says_how_the_stack_imports_a_layer() {
        let world = World::new();
        let from = world.place("billing.application");
        let words = |way: Way| {
            judged_landing(
                "f",
                2,
                "core",
                "imports core",
                from,
                Landing::InUnit(world.unit("core")),
                &way,
            )
            .unwrap()
            .detail
        };
        let said = |reason: &str| {
            format!("f:2: imports core, in the unit core outside its layers; {reason}")
        };
        assert_eq!(
            words(Way::Module { bare: false }),
            said("import the module of a layer, such as core.protocol.inbound")
        );
        assert_eq!(words(Way::Module { bare: true }), words(Way::default()));
        assert_eq!(
            words(Way::Package("@acme/core".into())),
            said(
                "import a layer through the package of the unit, such as @acme/core/protocol/inbound"
            )
        );
        assert_eq!(
            words(Way::Path("../core/src".into())),
            said("import a layer by its path, such as ../core/src/protocol/inbound")
        );
        assert_eq!(
            words(Way::Crate),
            said("depend on the crate of a layer, such as core_protocol")
        );
        // The words are those of rule 1 alone: a place of another unit fails by its own rule, whatever the stack
        let place = judged_landing(
            "f",
            2,
            "x",
            "imports x",
            world.place("core.application"),
            Landing::Place(world.place("billing.domain")),
            &Way::Crate,
        )
        .unwrap();
        assert!(!place.detail.contains("such as"), "{}", place.detail);
    }

    #[test]
    fn the_example_of_a_layer_is_a_place_the_unit_holds_whatever_the_stack_says() {
        // (what the unit lacks, the example it is given: its place, then the layer of it for Rust)
        let rows: [(&[&str], &str, &str); 8] = [
            (&[], "protocol.inbound", "protocol"),
            (&["domain"], "protocol.inbound", "protocol"),
            // A level that is out, and a layer that is out with the levels it holds
            (&["protocol.inbound"], "protocol.outbound", "protocol"),
            (&["protocol"], "domain", "domain"),
            (&["protocol", "domain"], "application", "application"),
            // An app, which holds only its composition and infrastructure
            (
                &["domain", "application", "protocol"],
                "composition",
                "composition",
            ),
            (
                &["domain", "application", "protocol", "composition"],
                "infrastructure.inbound",
                "infrastructure",
            ),
            // A unit that holds none of what is listed has the first, which the structure check has failed already
            (
                &[
                    "protocol",
                    "domain",
                    "application",
                    "composition",
                    "infrastructure",
                    "presentation",
                    "ui",
                ],
                "protocol.inbound",
                "protocol",
            ),
        ];
        for (lacks, example, layer) in rows {
            let mut unit = unit("kernel", "kernel", true, None);
            unit.absent = lacks.iter().map(|name| name.to_string()).collect();
            assert_eq!(example_of(&unit), example, "{lacks:?}");
            let from = World::new();
            let from = from.place("billing.application");
            let said = |way: Way| {
                judged_landing(
                    "f",
                    1,
                    "kernel",
                    "imports kernel",
                    from,
                    Landing::InUnit(&unit),
                    &way,
                )
                .unwrap()
                .detail
            };
            assert!(
                said(Way::Module { bare: false }).ends_with(&format!("such as kernel.{example}")),
                "{lacks:?}"
            );
            assert!(
                said(Way::Package("@acme/kernel/src".into())).ends_with(&format!(
                    "such as @acme/kernel/src/{}",
                    example.replace('.', "/")
                )),
                "{lacks:?}"
            );
            assert!(
                said(Way::Path("../kernel".into()))
                    .ends_with(&format!("such as ../kernel/{}", example.replace('.', "/"))),
                "{lacks:?}"
            );
            assert!(
                said(Way::Crate).ends_with(&format!("such as kernel_{layer}")),
                "{lacks:?}"
            );
        }
    }

    #[test]
    fn a_path_lands_in_a_place_or_in_the_code_of_a_unit_outside_its_places() {
        let layout = layout("python", "atomic").unwrap();
        let table = table();
        let units = vec![
            unit("a", "a", false, None),
            unit("inner", "a/inner", false, None),
            unit("main", "", false, None),
        ];
        let places: Vec<Place> = units
            .iter()
            .flat_map(|u| u.places(&layout, &table))
            .collect();
        let places: Vec<&Place> = places.iter().collect();
        let at = |path: &str| match landing_of(path, &places, &units) {
            Some(Landing::Place(p)) => Some(format!("place {} of {}", p.name, p.unit.name)),
            Some(Landing::InUnit(u)) => Some(format!("unit {}", u.name)),
            None => None,
        };
        assert_eq!(at("a/domain/song"), Some("place domain of a".into()));
        assert_eq!(at("a/ui/atoms/x"), Some("place ui.atoms of a".into()));
        // The unit's package, and a module of it that is in no layer
        assert_eq!(at("a"), Some("unit a".into()));
        assert_eq!(at("a/helpers"), Some("unit a".into()));
        // A unit inside the directory of another is its own, from its directory down
        assert_eq!(at("a/inner"), Some("unit inner".into()));
        assert_eq!(at("a/inner/helpers"), Some("unit inner".into()));
        assert_eq!(at("a/inner/domain/x"), Some("place domain of inner".into()));
        // At the root, the places are the unit's, and nothing else lands in it
        assert_eq!(at("domain/song"), Some("place domain of main".into()));
        assert_eq!(at("os/path"), None);
        assert_eq!(at("domains/song"), None);
    }

    #[test]
    fn shared_units_that_import_each_other_are_one_finding_by_cycle() {
        let edge = |from: &str, to: &str, file: &str, line: usize, import: &str| Edge {
            file: file.into(),
            line,
            import: import.into(),
            from: from.into(),
            to: to.into(),
        };
        assert!(cycles(&[]).is_empty());
        // One way only is no cycle
        assert!(cycles(&[edge("steps", "core", "steps/a.py", 1, "core.domain.a")]).is_empty());
        // Two units, each step shown by its first import by file, line and import
        let two = [
            edge("steps", "core", "steps/domain/b.py", 1, "core.domain.c"),
            edge(
                "core",
                "steps",
                "core/application/y.py",
                9,
                "steps.domain.z",
            ),
            edge(
                "core",
                "steps",
                "core/application/x.py",
                3,
                "steps.domain.a",
            ),
            edge(
                "core",
                "steps",
                "core/application/x.py",
                3,
                "steps.domain.0",
            ),
        ];
        assert_eq!(
            cycles(&two),
            [
                "the shared units import each other in a cycle: core \u{2192} steps \u{2192} core \
                 (core/application/x.py:3 imports steps.domain.0; steps/domain/b.py:1 imports core.domain.c)"
            ]
        );
        // Units that all reach each other are one cycle, shown by the shortest way round from the first by name
        let three = [
            edge("a", "b", "a/1.py", 1, "b.x"),
            edge("b", "c", "b/1.py", 1, "c.x"),
            edge("c", "a", "c/1.py", 1, "a.x"),
            edge("a", "c", "a/2.py", 2, "c.y"),
            edge("c", "b", "c/2.py", 2, "b.y"),
        ];
        assert_eq!(
            cycles(&three),
            [
                "the shared units import each other in a cycle: a \u{2192} c \u{2192} a \
                 (a/2.py:2 imports c.y; c/1.py:1 imports a.x)"
            ]
        );
        // Two cycles that share no unit are two findings, in the order of the names, though one unit imports the other
        let apart = [
            edge("p", "q", "p/1.py", 1, "q.x"),
            edge("q", "p", "q/1.py", 1, "p.x"),
            edge("m", "n", "m/1.py", 1, "n.x"),
            edge("n", "m", "n/1.py", 1, "m.x"),
            edge("m", "p", "m/2.py", 1, "p.x"),
        ];
        let found = cycles(&apart);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains(": m \u{2192} n \u{2192} m "), "{found:?}");
        assert!(found[1].contains(": p \u{2192} q \u{2192} p "), "{found:?}");
    }

    #[test]
    fn only_an_import_from_a_shared_unit_to_another_shared_unit_is_an_edge() {
        let world = World::new();
        let edge = |from: &str, to: Landing| edge("f.py", 2, "x", world.place(from), to);
        let to = |name: &str| Landing::Place(world.place(name));
        let found = edge("core.application", to("steps.domain")).unwrap();
        assert_eq!(
            (found.from.as_str(), found.to.as_str(), found.line),
            ("core", "steps", 2)
        );
        // The code of a shared unit outside its layers is the unit's too
        assert!(edge("core.application", Landing::InUnit(world.unit("steps"))).is_some());
        assert!(edge("core.application", to("core.domain")).is_none());
        assert!(edge("core.application", to("billing.domain")).is_none());
        assert!(edge("billing.application", to("core.domain")).is_none());
        assert!(edge("cli.composition", to("core.composition")).is_none());
    }
}
