//! The check of copies, read from the tree: the functions of every part, read one part at a time, each through the tree
//! as that part reads it, and judged at once by `domain::copies`, then by what the project keeps
//! (`domain::kept_copies`), which takes every function: the copies left are the forbidden ones, each a [`Forbidden`]
//! for each file it stands in. A file reached two ways is judged once; a file left unread stops an entry being said to
//! match nothing ([`Copies::unread`]).
//!
//! The rules: "Copies of a function" and "Keeping a copy of a function" in SPECIFICATION.md.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use crate::tree::{judged_files, per_view, resolved};
use domain::copies::{Function, Group, Home, findings, groups, near};
use domain::declaration::Declared;
use domain::forbidden::Forbidden;
use domain::kept_copies::{Judged, KeptCopies, judge};
use domain::layers::{Language, table};
use domain::text::line_of;
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// What the check cannot read is named as, in the finding of a file that is no UTF-8.
const WHAT: &str = "copies";

/// What the check found.
#[derive(Debug, Default)]
pub struct Copies {
    pub(crate) functions: Vec<Function>,
    /// Every copy, those the project keeps too
    pub(crate) groups: Vec<Group>,
    /// What the entries of the approvals file that keep a copy leave, and what is wrong with them
    pub judged: Judged,
    /// A copy that no entry keeps, for each file it stands in, to be frozen by the baseline or to fail
    pub forbidden: Vec<Forbidden>,
    /// A file that is not UTF-8, or one of Rust that leaves something open, which cannot be read
    pub problems: Vec<String>,
    /// Whether a file could not be read, so that a copy one of whose functions is in it is not found
    pub unread: bool,
}

impl Copies {
    /// What to print of `left`, the findings that nothing keeps: each copy once, whatever files it stands in, and then
    /// what is like a copy between the units of those.
    pub fn said(&self, left: &[&Forbidden]) -> Vec<String> {
        let keys: BTreeSet<&str> = left.iter().map(|f| f.import.as_str()).collect();
        let groups: Vec<Group> = self
            .judged
            .left
            .iter()
            .filter(|group| keys.contains(group.key().as_str()))
            .cloned()
            .collect();
        let mut lines: Vec<String> = Vec::new();
        for f in left {
            if !lines.contains(&f.detail) {
                lines.push(f.detail.clone());
            }
        }
        lines.extend(near(&self.functions, &self.groups, &groups));
        lines
    }
}

/// Every copy in the project of `declared`, all its parts together, against the ones it keeps, `kept`. An error is a
/// directory that could not be walked.
pub fn problems(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    kept: &KeptCopies,
) -> io::Result<Copies> {
    let mut found = Copies::default();
    let mut shared = Vec::new();
    for (view, ((functions, unread), problems)) in per_view(tree, declared, |tree, view| {
        let mut problems = Vec::new();
        Ok((functions(tree, parsers, view, &mut problems)?, problems))
    })? {
        found.functions.extend(functions);
        found.unread |= unread || !problems.is_empty();
        let part = view.said_of();
        found
            .problems
            .extend(problems.into_iter().map(|why| format!("{part}{why}")));
        shared.extend(
            view.units
                .iter()
                .filter(|unit| unit.shared)
                .map(|unit| Home {
                    part: view.part.clone(),
                    unit: unit.name.clone(),
                    shared: true,
                }),
        );
    }
    found.groups = groups(&found.functions);
    // One file that links bring to two places is one function, and no copy of itself. Most projects hold no copy, so
    // where a file is is asked only of the ones that seem to
    if without_links(tree, &mut found.functions, &found.groups) {
        found.groups = groups(&found.functions);
    }
    found.judged = judge(&found.functions, &found.groups, kept, found.unread);
    found.forbidden = findings(&found.functions, &found.judged.left, &shared);
    Ok(found)
}

/// Every function of the code of the project, or the part, `view` is of, and whether a reader gave up on a file.
fn functions(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    view: &Declared,
    problems: &mut Vec<String>,
) -> io::Result<(Vec<Function>, bool)> {
    let Some(layout) = &view.layout else {
        // A repository of records only has no code to read
        return Ok((Vec::new(), false));
    };
    let entries = view.entries(&table());
    let mut files = judged_files(tree, layout, view.layers(), &entries, WHAT, problems)?;
    // An entry file inside a layer comes as both
    files.dedup_by(|again, first| again.0 == first.0);
    let (mut found, mut unread) = (Vec::new(), false);
    for (path, source, place) in files {
        let bodies = match parsers.bodies(layout.language, &source, &path) {
            Ok(bodies) => bodies,
            Err((line, why)) => {
                unread = true;
                if layout.language == Language::Rust {
                    problems.push(format!(
                        "{path}:{line}: {why}, so its {WHAT} cannot be read: fix that first"
                    ));
                }
                continue;
            }
        };
        found.extend(bodies.into_iter().map(|body| Function {
            home: Home {
                part: view.part.clone(),
                unit: place.unit.name.clone(),
                shared: place.unit.shared,
            },
            file: path.clone(),
            line: line_of(&source, body.start),
            language: layout.language,
            body,
        }));
    }
    Ok((found, unread))
}

/// Take out of `functions` those of a file of `groups` that a link brings to a second place, and say whether there were
/// any. The file stays where it is, or where the first link to it is when it is read there by links alone: kept by a
/// link, it would be of the unit that has the link.
fn without_links(tree: &dyn Tree, functions: &mut Vec<Function>, groups: &[Group]) -> bool {
    let files: BTreeSet<&str> = groups
        .iter()
        .flat_map(Group::places)
        .map(|at| functions[at].file.as_str())
        .collect();
    let mut places: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for file in files {
        places.entry(resolved(tree, file)).or_default().push(file);
    }
    let again: BTreeSet<String> = places
        .iter()
        .flat_map(|(real, files)| {
            let kept = files.iter().find(|file| *file == real).unwrap_or(&files[0]);
            files.iter().filter(move |file| *file != kept)
        })
        .map(|file| file.to_string())
        .collect();
    functions.retain(|f| !again.contains(&f.file));
    !again.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use infrastructure::outbound::readers::Readers;

    /// A function of 30 tokens or more called `name`, which says `text`.
    fn python(name: &str, text: &str) -> String {
        format!(
            "def {name}(items, limit):\n    total = 0\n    for item in items:\n        if item.price > limit:\n            \
             raise ValueError(\"{text}\")\n        total += item.price * item.count\n    return round(total, 2)\n"
        )
    }

    fn typescript(name: &str, text: &str) -> String {
        format!(
            "export function {name}(items, limit) {{\n  let total = 0;\n  for (const item of items) {{\n    if (item.price > \
             limit) throw new Error('{text}');\n    total += item.price * item.count;\n  }}\n  return total;\n}}\n"
        )
    }

    fn rust(name: &str) -> String {
        format!(
            "pub fn {name}(items: &[Item], limit: u32) -> u32 {{\n    let mut total = 0;\n    for item in items {{\n        \
             if item.price > limit {{ return 0; }}\n        total += item.price * item.count;\n    }}\n    total\n}}\n"
        )
    }

    /// What the check says of the project that `declaration` declares and that holds `files`: each copy as the files
    /// and lines of its functions.
    fn checked(declaration: &str, files: &[(&str, &str)]) -> Vec<String> {
        let mut all = vec![(".config/rotproof.toml", declaration)];
        all.extend_from_slice(files);
        let tree = Fake::new(&all);
        let declared = crate::structure::problems(&tree)
            .unwrap()
            .declared
            .expect("the declaration is read");
        let found = problems(&tree, &Readers, &declared, &KeptCopies::default()).unwrap();
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        found
            .groups
            .iter()
            .map(|group| {
                let places: Vec<String> = group
                    .places()
                    .into_iter()
                    .map(|at| {
                        let f = &found.functions[at];
                        format!("{}:{}", f.file, f.line)
                    })
                    .collect();
                places.join(" ")
            })
            .collect()
    }

    const UNITS: &str = "stack = \"python\"\nareas = []\nui_design = \"none\"\n\n[[unit]]\nname = \"core\"\npath = \
                         \"core\"\nshared = true\n\n[[unit]]\nname = \"mail\"\npath = \"mail\"\nentry = \
                         [\"mail/__main__.py\"]\n\n[[unit]]\nname = \"orders\"\npath = \"orders\"\n";

    #[test]
    fn a_copy_between_two_units_is_found_in_every_layer_and_in_an_entry_file() {
        let (one, other) = (python("total", "a"), python("sum_of", "b"));
        for (at, beside) in [
            ("mail/domain/a.py", "orders/domain/b.py"),
            ("mail/composition/a.py", "orders/composition/b.py"),
            ("mail/infrastructure/outbound/a.py", "core/application/b.py"),
            ("mail/__main__.py", "orders/domain/b.py"),
        ] {
            let found = checked(UNITS, &[(at, &one), (beside, &other)]);
            assert_eq!(found.len(), 1, "{at} {beside}: {found:?}");
            assert!(
                found[0].contains(at) && found[0].contains(beside),
                "{found:?}"
            );
        }
        // In one unit, another string is another function, and the same is a copy
        assert_eq!(
            checked(
                UNITS,
                &[("mail/domain/a.py", &one), ("mail/domain/b.py", &other)]
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            checked(
                UNITS,
                &[("mail/domain/a.py", &one), ("mail/domain/b.py", &one)]
            ),
            ["mail/domain/a.py:1 mail/domain/b.py:1"]
        );
    }

    #[test]
    fn an_entry_file_inside_a_layer_is_no_copy_of_itself() {
        let one = python("total", "a");
        let inside = UNITS.replace("mail/__main__.py", "mail/composition/main.py");
        let main = ("mail/composition/main.py", one.as_str());
        assert_eq!(checked(&inside, &[main]), Vec::<String>::new());
        assert_eq!(
            checked(&inside, &[main, ("orders/domain/b.py", &one)]),
            ["mail/composition/main.py:1 orders/domain/b.py:1"]
        );
    }

    #[test]
    fn a_test_and_code_no_check_reads_hold_no_copy() {
        let one = python("total", "a");
        let listed = UNITS.replace(
            "areas = []",
            "areas = []\nmoving = [\"old\"]\nunchecked = [\"gen\"]",
        );
        assert_eq!(
            checked(
                &listed,
                &[
                    ("mail/domain/a.py", &one),
                    ("orders/tests/test_b.py", &one),
                    ("old/d.py", &one),
                    ("gen/e.py", &one),
                ]
            ),
            Vec::<String>::new()
        );
        // A TypeScript test sits in a layer, and only its name tells it
        let one = typescript("total", "a");
        let beside_ts = |other: &str| {
            checked(
                "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n",
                &[("src/domain/a.ts", &one), (other, &one)],
            )
        };
        assert_eq!(
            beside_ts("src/domain/b.ts"),
            ["src/domain/a.ts:1 src/domain/b.ts:1"]
        );
        assert_eq!(beside_ts("src/domain/b.test.ts"), Vec::<String>::new());
        // In Rust an attribute makes a test, of a whole file where the module is declared or of an item in it
        let one = rust("total");
        let beside_rs = |lib: &str, text: &str| {
            checked(
                "stack = \"rust\"\nareas = []\nui_design = \"none\"\n",
                &[
                    ("crates/domain/src/a.rs", &one),
                    ("crates/domain/src/lib.rs", lib),
                    ("crates/domain/src/b.rs", text),
                ],
            )
        };
        assert_eq!(
            beside_rs("mod b;\n", &one),
            ["crates/domain/src/a.rs:1 crates/domain/src/b.rs:1"]
        );
        for (lib, text) in [
            ("#[cfg(test)]\nmod b;\n", one.clone()),
            ("mod b;\n", format!("#[test]\n{one}")),
        ] {
            assert_eq!(beside_rs(lib, &text), Vec::<String>::new(), "{lib}{text}");
        }
    }

    #[test]
    fn a_file_of_rust_that_leaves_a_bracket_open_is_named_and_read_by_no_guess() {
        let open = format!("fn open() {{\n{}", rust("total"));
        let read = |file: &str| {
            let tree = Fake::new(&[
                (
                    ".config/rotproof.toml",
                    "stack = \"rust\"\nareas = []\nui_design = \"none\"\n",
                ),
                ("crates/domain/src/a.rs", &rust("sum_of")),
                ("crates/domain/src/b.rs", file),
            ]);
            let declared = crate::structure::problems(&tree).unwrap().declared.unwrap();
            let found = problems(&tree, &Readers, &declared, &KeptCopies::default()).unwrap();
            (found.groups.len(), found.unread, found.problems)
        };
        assert_eq!(read(&rust("total")), (1, false, Vec::new()));
        assert_eq!(
            read(&open),
            (
                0,
                true,
                vec![
                    "crates/domain/src/b.rs:1: a bracket opened here is never closed, so its copies cannot be read: fix \
                     that first"
                        .to_string()
                ]
            )
        );
    }

    #[test]
    fn a_project_that_declares_no_unit_is_one() {
        let one = python("total", "a");
        let declaration = "stack = \"python\"\nareas = []\nui_design = \"none\"\n";
        assert_eq!(
            checked(
                declaration,
                &[("domain/a.py", &one), ("application/b.py", &one)]
            ),
            ["application/b.py:1 domain/a.py:1"]
        );
        assert_eq!(
            checked(
                declaration,
                &[
                    ("domain/a.py", &one),
                    ("application/b.py", &python("total", "b"))
                ]
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn two_parts_of_one_language_are_compared_as_two_units_and_two_of_two_languages_are_not() {
        let declaration = "areas = []\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\nui_design = \"none\"\n\n[[part]]\n\
                           root = \"api\"\nstack = \"typescript\"\nui_design = \"none\"\n\n[[part]]\nroot = \"solver\"\n\
                           stack = \"python\"\nui_design = \"none\"\n";
        assert_eq!(
            checked(
                declaration,
                &[
                    ("ui/src/domain/a.ts", &typescript("total", "a")),
                    ("api/src/domain/b.ts", &typescript("sumOf", "b")),
                    ("solver/domain/c.py", &python("total", "a")),
                ]
            ),
            ["ui/src/domain/a.ts:1 api/src/domain/b.ts:1"]
        );
    }

    #[test]
    fn what_is_said_is_each_copy_once_and_what_is_like_one() {
        // Beside the copy, a function of 60 tokens or more that was copied and then changed in one place
        let rows: String = (0..12)
            .map(|n| format!("    row{n} = items[{n}].price\n"))
            .collect();
        let long = |last: &str| format!("\n\ndef rows(items):\n{rows}    return {last}\n");
        let one = python("total", "a");
        let tree = Fake::new(&[
            (".config/rotproof.toml", UNITS),
            ("mail/domain/a.py", &format!("{one}{}", long("row1"))),
            (
                "orders/domain/b.py",
                &format!("{one}{}", long("row2, row1")),
            ),
        ]);
        let declared = crate::structure::problems(&tree).unwrap().declared.unwrap();
        let found = problems(&tree, &Readers, &declared, &KeptCopies::default()).unwrap();
        assert_eq!(found.forbidden.len(), 2);
        let all: Vec<&Forbidden> = found.forbidden.iter().collect();
        let said = found.said(&all);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said[1].starts_with("no copy by the rule, but ")
                && said[1].contains(": mail/domain/a.py:10 rows and orders/domain/b.py:10 rows: "),
            "{said:?}"
        );
        assert!(
            said[0].ends_with(
                "in mail/domain/a.py:1 total and orders/domain/b.py:1 total: move it into a shared unit (core), and \
                 call it from mail and orders"
            ),
            "{said:?}"
        );
        assert!(found.said(&[]).is_empty());
    }
}
