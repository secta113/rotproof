//! The size of the code of a project, read from the tree: for each unit, how many files and lines of code each layer
//! and level holds, the entry files (with the package file of a unit, which is counted as one), and the code in the
//! paths `moving` and `unchecked` list, and the files of a layer with the most lines. `rotproof sizes` prints it, and
//! `rotproof check` sums it up in a line. Given what the direction check read, it also counts for each layer how many
//! of its files import another layer, or code that no check reads: `rotproof sizes` alone gives it, so that
//! `rotproof check` reads nothing more for it.
//!
//! A line of code is counted by `domain::sizes`. The files are the ones the checks of what the program does read
//! (`tree::program_files`): a test is none, and no file is counted twice. Nothing here fails: a file that cannot be
//! read as UTF-8 is left out, as the checks that read it say.
//!
//! The shares of the files of each layer that import another (`UnitSizes::imports`) come from
//! `domain::file_imports::shares`, counted by path on the files of the layer's own row that hold a line of code; in
//! Rust the facts of each file are read here from the code the row counts, its tests blanked
//! (`domain::file_imports::of_rust_file`). Without a `direction` they are `None`.

use std::collections::BTreeSet;
use std::io;

use crate::direction::{Direction, outside_the_layers, present_places, test_dirs};
use crate::tree::{entry_files, exactly, program_files, program_files_in, read_code};
use domain::declaration::{Declared, MOVING, UNCHECKED};
use domain::definitions::Kind;
use domain::direction::DOMAIN;
use domain::file_imports::{Layer, Site, of_rust_file, shares};
use domain::layers::{Language, Layout};
use domain::owners::owner;
use domain::paths::{file_name, within};
use domain::sizes::{lines_of_code, spans};
use protocol::inbound::{Defined, ImportShare, Longest, Part, Size, Sizes, UnitSizes};
use protocol::outbound::{Parsers, Tree};

/// How many of the longest files of a layer are said.
const LONGEST: usize = 3;

/// What `rotproof sizes` calls the code in the paths `moving` and `unchecked` list that is of no unit ([`belongs`]).
pub const OUTSIDE_THE_UNITS: &str = "outside the units";

/// What a read of a file is for, in the finding a file that is not UTF-8 would make, which this command drops.
const WHAT: &str = "lines of code";

/// A file of code and the lines of code it holds.
struct Counted {
    path: String,
    lines: usize,
}

/// The size of the code of `declared`: one entry for each unit, in the order it declares them, and one more, last, for
/// the code in `moving` and `unchecked` that is of no unit. Empty for a repository of records only. An error is a
/// directory that could not be walked, or a file that could not be read at all.
///
/// With the `direction` that was read, a unit says how many files of each layer import what (`UnitSizes::imports`):
/// in Python and TypeScript from what the direction check read of each file, in Rust from the code of each file counted
/// here, by the names its crate's manifest lets it write. With none it says `None`.
pub fn measure(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    direction: Option<&Direction>,
) -> io::Result<Sizes> {
    let Some(layout) = &declared.layout else {
        return Ok(Sizes::default());
    };
    let mut moving = outside(tree, parsers, declared, layout, Part::Moving)?;
    let mut unchecked = outside(tree, parsers, declared, layout, Part::Unchecked)?;
    let places = present_places(tree, declared);
    let entries = outside_the_layers(tree, declared, layout)?;
    let mut units = Vec::new();
    for (i, unit) in declared.units.iter().enumerate() {
        let mut parts = Vec::new();
        let mut domain_defines = None;
        let mut unread = Vec::new();
        let mut counted_layers = Vec::new();
        // What the Rust files of the unit's layers import, read here from the code counted, as the check reads none
        let (mut rust_imports, mut rust_outside) = (Vec::new(), Vec::new());
        for layer in places
            .iter()
            .filter(|p| p.is_layer() && p.unit.name == unit.name)
        {
            let files = program_files(tree, layout, layer, WHAT, &mut unread)?;
            if let Some(direction) = direction
                && layout.language == Language::Rust
            {
                // A level counts as its layer in a share, so a file is given its layer
                let from = Site::of(layer, &places);
                for (path, source) in &files {
                    let Some(of) = direction
                        .crates
                        .iter()
                        .filter(|of| within(path, &of.dir))
                        .max_by_key(|of| of.dir.len())
                    else {
                        continue;
                    };
                    let code = domain::rust::without_tests(&domain::rust::code(source));
                    let (imports, outside) = of_rust_file(path, &from, &code, &of.names);
                    rust_imports.extend(imports);
                    rust_outside.extend(outside);
                }
            }
            if layer.name == DOMAIN {
                domain_defines = Some(definitions(parsers, layout, &files));
            }
            let counts: Vec<Counted> = files
                .iter()
                .map(|(path, source)| count(parsers, declared, layout, path, source))
                .collect();
            counted_layers.push(Layer {
                name: layer.name.clone(),
                // A file with no line of code imports nothing, so a share is not of it; the layer still holds it
                files: counts
                    .iter()
                    .filter(|file| file.lines > 0)
                    .map(|file| file.path.clone())
                    .collect(),
                holds_file: !counts.is_empty(),
                imports: std::iter::once(*layer)
                    .chain(places.iter().copied().filter(|p| p.is_level_of(layer)))
                    .flat_map(|place| place.imports.iter().cloned())
                    .collect(),
            });
            parts.push(size(
                &layer.name,
                Part::Layer,
                &counts.iter().collect::<Vec<_>>(),
            ));
            for level in places.iter().filter(|p| p.is_level_of(layer)) {
                let inner: Vec<&Counted> = counts
                    .iter()
                    .filter(|file| within(&file.path, &level.path))
                    .collect();
                parts.push(size(&level.name, Part::Level, &inner));
            }
        }
        let mut counted_entries = Vec::new();
        for (path, _) in entry_files(tree, &entries)
            .into_iter()
            .filter(|(_, entry)| entry.unit.name == unit.name)
        {
            if let Some(source) = read_code(tree, &path, WHAT, &mut unread)? {
                counted_entries.push(count(parsers, declared, layout, &path, &source));
            }
        }
        if !counted_entries.is_empty() {
            parts.push(size(
                "entry",
                Part::Entry,
                &counted_entries.iter().collect::<Vec<_>>(),
            ));
        }
        let here = |file: &Counted| belongs(declared, &file.path) == Some(i);
        parts.extend(outside_parts(declared, &mut moving, &mut unchecked, here));
        let imports = direction.map(|direction| {
            let listed: Vec<&str> = [
                (MOVING, &declared.declaration.moving),
                (UNCHECKED, &declared.declaration.unchecked),
            ]
            .into_iter()
            .filter(|(_, paths)| !paths.is_empty())
            .map(|(field, _)| field)
            .collect();
            let (imports, outside) = match layout.language {
                Language::Rust => (&rust_imports, &rust_outside),
                Language::Python | Language::TypeScript => {
                    (&direction.file_imports, &direction.outside)
                }
            };
            shares(&unit.name, &counted_layers, &listed, imports, outside)
                .into_iter()
                .map(|row| ImportShare {
                    from: row.from,
                    to: row.to,
                    importing: row.importing,
                    of: row.of,
                })
                .collect()
        });
        units.push(UnitSizes {
            part: declared.part.clone().unwrap_or_default(),
            name: unit.name.clone(),
            parts,
            domain_defines,
            imports,
        });
    }
    // What is of no unit has an entry of its own, when there is any
    let loose = |file: &Counted| belongs(declared, &file.path).is_none();
    let parts = outside_parts(declared, &mut moving, &mut unchecked, loose);
    if parts.iter().any(|part| part.files > 0) {
        units.push(UnitSizes {
            part: declared.part.clone().unwrap_or_default(),
            name: OUTSIDE_THE_UNITS.to_string(),
            parts,
            domain_defines: None,
            // It holds no layer: what its files import is not said, as it is collected and has nothing to say
            imports: direction.map(|_| Vec::new()),
        });
    }
    Ok(Sizes { units })
}

/// The rows for `moving` and `unchecked` of the files `here` picks out of the two, which are taken from them: a row
/// for each field the declaration lists a path in, with no file when none of its code is `here`.
fn outside_parts(
    declared: &Declared,
    moving: &mut Vec<Counted>,
    unchecked: &mut Vec<Counted>,
    here: impl Fn(&Counted) -> bool,
) -> Vec<Size> {
    let mut parts = Vec::new();
    let listed = [
        (
            MOVING,
            Part::Moving,
            !declared.declaration.moving.is_empty(),
        ),
        (
            UNCHECKED,
            Part::Unchecked,
            !declared.declaration.unchecked.is_empty(),
        ),
    ];
    for (name, part, listed) in listed {
        let files = match part {
            Part::Moving => &mut *moving,
            _ => &mut *unchecked,
        };
        if !listed {
            continue;
        }
        let (mine, rest): (Vec<Counted>, Vec<Counted>) =
            std::mem::take(files).into_iter().partition(&here);
        *files = rest;
        parts.push(size(name, part, &mine.iter().collect::<Vec<_>>()));
    }
    parts
}

/// The unit the file at `path` is of ([`owner`]), by its place in the declaration: none for a file outside every unit's
/// path that is under no unit's root, or under a root that units share, whatever order declares them.
fn belongs(declared: &Declared, path: &str) -> Option<usize> {
    let unit = owner(&declared.units, path)?;
    declared
        .units
        .iter()
        .position(|other| other.name == unit.name)
}

/// The row of a part made of `files`. The longest files are said of a layer alone.
fn size(name: &str, part: Part, files: &[&Counted]) -> Size {
    let mut longest: Vec<&Counted> = files
        .iter()
        .copied()
        .filter(|file| file.lines > 0)
        .collect();
    longest.sort_by(|a, b| b.lines.cmp(&a.lines).then_with(|| a.path.cmp(&b.path)));
    Size {
        name: name.to_string(),
        part,
        files: files.len(),
        lines: files.iter().map(|file| file.lines).sum(),
        longest: if part == Part::Layer {
            longest
                .into_iter()
                .take(LONGEST)
                .map(|file| Longest {
                    path: file.path.clone(),
                    lines: file.lines,
                })
                .collect()
        } else {
            Vec::new()
        },
    }
}

/// The lines of code of one file: the reader of its language gives what is not code (comments, and docstrings in
/// Python), and a Rust file loses its tests.
fn count(
    parsers: &dyn Parsers,
    declared: &Declared,
    layout: &Layout,
    path: &str,
    source: &str,
) -> Counted {
    let skipped = match layout.language {
        Language::Python => {
            let read = parsers.python(source, declared.in_project(path));
            let mut skipped = spans(&read.comments);
            skipped.extend(read.docstrings);
            skipped
        }
        Language::TypeScript => spans(&parsers.typescript(source, path).comments),
        Language::Rust => {
            let mut skipped = spans(&domain::rust::comments(source));
            skipped.extend(domain::rust::test_spans(&domain::rust::code(source)));
            skipped
        }
    };
    Counted {
        path: path.to_string(),
        lines: lines_of_code(source, &skipped),
    }
}

/// How many functions and how many types the `files` define, by the outline of each: a file the reader gives up on
/// defines none, and in Rust what is under `#[cfg(test)]` is no definition of the program.
fn definitions(parsers: &dyn Parsers, layout: &Layout, files: &[(String, String)]) -> Defined {
    let mut found = Defined::default();
    for (path, source) in files {
        let Ok(outline) = parsers.outline(layout.language, source, path) else {
            continue;
        };
        let tests = match layout.language {
            Language::Rust => domain::rust::test_spans(&domain::rust::code(source)),
            Language::Python | Language::TypeScript => Vec::new(),
        };
        for definition in outline.iter().filter(|d| {
            !tests
                .iter()
                .any(|(from, to)| (*from..*to).contains(&d.start))
        }) {
            match definition.kind {
                Kind::Function => found.functions += 1,
                Kind::Type => found.types += 1,
                Kind::Other => {}
            }
        }
    }
    found
}

/// The code in the paths the declaration lists in `moving` or in `unchecked` (`part`), as the files `moving` and
/// `unchecked` hold: each code file once, a test none, and a file that is moving not `unchecked` too. A path that is
/// not there, or holds or sits in a layer, has none, as it is the structure check's to say.
fn outside(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    layout: &Layout,
    part: Part,
) -> io::Result<Vec<Counted>> {
    let paths: Vec<&str> = match part {
        Part::Moving => declared.moving().collect(),
        _ => declared.unchecked().collect(),
    };
    let tests = test_dirs(tree, layout, &declared.units);
    let mut unread = Vec::new();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for path in paths
        .into_iter()
        .filter(|path| declared.overlapped(path).is_none())
    {
        let Ok((path, is_dir)) = exactly(tree, path) else {
            continue;
        };
        let files = if is_dir {
            program_files_in(tree, layout, &path, WHAT, &mut unread)?
        } else if layout.has_comments(file_name(&path)) && !layout.is_test_file(&path) {
            read_code(tree, &path, WHAT, &mut unread)?
                .map(|source| vec![(path, source)])
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        for (file, source) in files {
            if tests.iter().any(|dir| within(&file, dir))
                || (part == Part::Unchecked && declared.is_moving(&file))
                || !seen.insert(file.clone())
            {
                continue;
            }
            found.push(count(parsers, declared, layout, &file, &source));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::declaration::parse_declaration;
    use infrastructure::outbound::readers::Readers;

    /// The size of the project of `declaration` that holds `files`.
    fn measured(declaration: &str, files: &[(&str, &str)]) -> Sizes {
        let declared = Declared::new(parse_declaration(declaration).unwrap()).unwrap();
        measure(&Fake::new(files), &Readers, &declared, None).unwrap()
    }

    /// The files and the lines of the part `name` of the unit at `unit`.
    fn part(sizes: &Sizes, unit: usize, name: &str) -> (usize, usize) {
        let found = sizes.units[unit]
            .parts
            .iter()
            .find(|part| part.name == name)
            .unwrap_or_else(|| panic!("no part {name}: {sizes:#?}"));
        (found.files, found.lines)
    }

    fn defined(functions: usize, types: usize) -> Option<Defined> {
        Some(Defined { functions, types })
    }

    const PYTHON: &str = "stack = \"python\"\nareas = []\nui_design = \"none\"\n";

    #[test]
    fn python_lines_of_code_leave_out_blank_lines_comments_and_docstrings_but_not_other_strings() {
        let rules = "\"\"\"Rules.\"\"\"\n\n# a comment\ndef total(a, b):\n    \"\"\"Add.\n\n    More.\n    \"\"\"\n    \
                     return a + b  # trailing\n\n\nclass Money:\n    \"\"\"Money.\"\"\"\n    x = \"\"\"not\nadocstring\"\"\"\n";
        let sizes = measured(
            PYTHON,
            &[
                ("domain/__init__.py", "\"\"\"The domain.\"\"\"\n"),
                ("domain/rules.py", rules),
                ("application/__init__.py", ""),
                ("application/use.py", "x = 1\n\n\ny = 2\n"),
            ],
        );
        // `def`, `return`, `class`, and the two lines of the string that is a value
        assert_eq!(part(&sizes, 0, "domain"), (2, 5));
        assert_eq!(part(&sizes, 0, "application"), (2, 2));
        assert_eq!(sizes.units[0].domain_defines, defined(1, 1));
        assert_eq!(sizes.units.len(), 1);
        assert_eq!(sizes.units[0].name, "");
    }

    #[test]
    fn typescript_lines_of_code_leave_out_comments_and_the_files_the_layout_names_as_tests() {
        let a = "// c\nexport const a = 1; // t\n\n/* block\n   more */\nexport function f() {\n  return a;\n}\n";
        let sizes = measured(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n",
            &[
                ("src/domain/index.ts", "/** The domain. */\nexport {};\n"),
                ("src/domain/a.ts", a),
                ("src/domain/a.test.ts", a),
                ("src/domain/a.spec.tsx", a),
                ("src/domain/__tests__/helper.ts", a),
                // The name is the whole of what makes a file a test
                ("src/domain/b.tests.ts", "export const b = 2;\n"),
                ("src/domain/notes.json", "{\"a\": 1}\n"),
            ],
        );
        assert_eq!(part(&sizes, 0, "domain"), (3, 6));
    }

    #[test]
    fn rust_lines_of_code_leave_out_comments_the_items_under_cfg_test_and_the_files_of_a_test_module()
     {
        let lib = "//! Doc.\n\npub mod a;\n\n#[cfg(test)]\nmod tests;\n\n/// doc\npub fn f() -> u32 {\n    // inside\n    1\n}\n\n\
                   #[cfg(test)]\nmod more {\n    fn t() {\n        let _ = \"multi\nline\";\n    }\n}\n";
        let sizes = measured(
            "stack = \"rust\"\nareas = []\nui_design = \"none\"\n",
            &[
                ("crates/domain/Cargo.toml", "[package]\nname = \"domain\"\n"),
                ("crates/domain/src/lib.rs", lib),
                ("crates/domain/src/a.rs", "pub struct A;\n"),
                ("crates/domain/src/tests.rs", "fn t() {}\nfn u() {}\n"),
                (
                    "crates/infrastructure/Cargo.toml",
                    "[package]\nname = \"infrastructure\"\n",
                ),
                ("crates/infrastructure/src/lib.rs", "pub mod inbound;\n"),
                (
                    "crates/infrastructure/src/inbound/mod.rs",
                    "pub fn i() {}\n",
                ),
                ("src/main.rs", "fn main() {}\n"),
            ],
        );
        // `pub mod a;`, the head of `f`, its `1` and its `}`, and the struct
        assert_eq!(part(&sizes, 0, "domain"), (2, 5));
        assert_eq!(sizes.units[0].domain_defines, defined(1, 1));
        // A level is counted in its layer too
        assert_eq!(part(&sizes, 0, "infrastructure"), (2, 2));
        assert_eq!(part(&sizes, 0, "infrastructure.inbound"), (1, 1));
        assert_eq!(part(&sizes, 0, "entry"), (1, 1));
    }

    #[test]
    fn the_longest_files_of_a_layer_are_the_three_with_the_most_lines_longest_first() {
        let long = |n: usize| "x = 1\n".repeat(n);
        let (a, b, c, d) = (long(4), long(9), long(2), long(9));
        let sizes = measured(
            PYTHON,
            &[
                ("domain/a.py", &a),
                ("domain/b.py", &b),
                ("domain/c.py", &c),
                ("domain/d.py", &d),
                ("domain/e.py", "\n# nothing\n"),
            ],
        );
        let domain = sizes.units[0]
            .parts
            .iter()
            .find(|part| part.name == "domain")
            .unwrap();
        let said: Vec<(&str, usize)> = domain
            .longest
            .iter()
            .map(|file| (file.path.as_str(), file.lines))
            .collect();
        // Equal files by their path, and none with no lines
        assert_eq!(
            said,
            [("domain/b.py", 9), ("domain/d.py", 9), ("domain/a.py", 4)]
        );
        assert_eq!(domain.files, 5);
    }

    #[test]
    fn moving_and_unchecked_are_a_row_each_and_a_file_in_both_is_moving_only() {
        let sizes = measured(
            &format!("{PYTHON}moving = [\"legacy\"]\nunchecked = [\"legacy/gen\", \"vendor\"]\n"),
            &[
                ("domain/__init__.py", ""),
                ("legacy/a.py", "a = 1\n# c\n\nb = 2\n"),
                ("legacy/gen/g.py", "g = 1\n"),
                ("vendor/v.py", "v = 1\nw = 2\nz = 3\n"),
                ("vendor/notes.txt", "not code\n"),
            ],
        );
        assert_eq!(part(&sizes, 0, "moving"), (2, 3));
        assert_eq!(part(&sizes, 0, "unchecked"), (1, 3));
        // The rows are there only when the declaration lists a path
        let none = measured(
            PYTHON,
            &[("domain/__init__.py", ""), ("legacy/a.py", "a = 1\n")],
        );
        assert!(
            none.units[0]
                .parts
                .iter()
                .all(|part| part.name != "moving" && part.name != "unchecked")
        );
    }

    #[test]
    fn code_that_is_moving_leaves_out_its_tests_in_typescript_and_rust() {
        let sizes = measured(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nmoving = [\"src/legacy\"]\n",
            &[
                ("src/domain/index.ts", ""),
                ("src/legacy/a.ts", "export const a = 1;\n"),
                ("src/legacy/a.test.ts", "export const t = 1;\n"),
                ("src/legacy/__tests__/b.ts", "export const t = 1;\n"),
            ],
        );
        assert_eq!(part(&sizes, 0, "moving"), (1, 1));
        let sizes = measured(
            "stack = \"rust\"\nareas = []\nui_design = \"none\"\nmoving = [\"old\"]\n",
            &[
                ("crates/domain/Cargo.toml", "[package]\nname = \"domain\"\n"),
                (
                    "old/lib.rs",
                    "mod a;\n#[cfg(test)]\nmod tests;\n#[cfg(test)]\nmod t {\n    fn x() {}\n}\n",
                ),
                ("old/a.rs", "fn a() {}\n"),
                ("old/tests.rs", "fn t() {}\n"),
            ],
        );
        assert_eq!(part(&sizes, 0, "moving"), (2, 2));
    }

    #[test]
    fn a_project_of_units_counts_each_unit_and_what_no_unit_holds_apart() {
        let declaration = format!(
            "{PYTHON}moving = [\"billing/old\", \"legacy\"]\nunchecked = [\"gen\"]\n\n[[unit]]\nname = \"core\"\npath = \"core\"\n\n\
             [[unit]]\nname = \"billing\"\npath = \"billing\"\n"
        );
        let sizes = measured(
            &declaration,
            &[
                ("core/domain/a.py", "a = 1\n"),
                ("billing/domain/a.py", "a = 1\nb = 2\n"),
                ("billing/old/x.py", "x = 1\ny = 2\nz = 3\n"),
                ("legacy/y.py", "y = 1\n"),
                ("gen/z.py", "z = 1\n"),
            ],
        );
        let names: Vec<&str> = sizes.units.iter().map(|unit| unit.name.as_str()).collect();
        assert_eq!(names, ["core", "billing", OUTSIDE_THE_UNITS]);
        assert_eq!(part(&sizes, 0, "domain"), (1, 1));
        assert_eq!(part(&sizes, 1, "domain"), (1, 2));
        assert_eq!(part(&sizes, 0, "moving"), (0, 0));
        assert_eq!(part(&sizes, 1, "moving"), (1, 3));
        assert_eq!(part(&sizes, 2, "moving"), (1, 1));
        assert_eq!(part(&sizes, 2, "unchecked"), (1, 1));
    }

    #[test]
    fn code_that_is_moving_is_counted_for_the_unit_it_is_of_whatever_order_declares_the_units() {
        let billing = "[[unit]]\nname = \"billing\"\npath = \"src/billing\"\nroot = \".\"\n";
        let shop = "[[unit]]\nname = \"shop\"\npath = \"src/shop\"\nroot = \".\"\n";
        let files = [
            ("src/billing/domain/a.py", "a = 1\n"),
            ("src/shop/domain/a.py", "a = 1\n"),
            // In the path of shop
            ("src/shop/old/x.py", "x = 1\ny = 2\n"),
            // Under the root both units share, in the path of neither: of no unit
            ("legacy/y.py", "y = 1\n"),
        ];
        for tables in [format!("{billing}\n{shop}"), format!("{shop}\n{billing}")] {
            let declaration =
                format!("{PYTHON}moving = [\"src/shop/old\", \"legacy\"]\n\n{tables}");
            let sizes = measured(&declaration, &files);
            let of = |name: &str| {
                sizes
                    .units
                    .iter()
                    .position(|unit| unit.name == name)
                    .unwrap_or_else(|| panic!("no unit {name}: {sizes:#?}"))
            };
            assert_eq!(part(&sizes, of("shop"), "moving"), (1, 2), "{declaration}");
            assert_eq!(
                part(&sizes, of("billing"), "moving"),
                (0, 0),
                "{declaration}"
            );
            assert_eq!(
                part(&sizes, of(OUTSIDE_THE_UNITS), "moving"),
                (1, 1),
                "{declaration}"
            );
        }
        // One unit, whose root is its path, holds no file outside it
        let alone = "[[unit]]\nname = \"shop\"\npath = \"src/shop\"\n";
        let sizes = measured(&format!("{PYTHON}moving = [\"legacy\"]\n\n{alone}"), &files);
        let names: Vec<&str> = sizes.units.iter().map(|unit| unit.name.as_str()).collect();
        assert_eq!(names, ["shop", OUTSIDE_THE_UNITS]);
        assert_eq!(part(&sizes, 1, "moving"), (1, 1));
        // One unit at the root of the project has every file under it
        let sizes = measured(&format!("{PYTHON}moving = [\"legacy\"]\n\n{shop}"), &files);
        assert_eq!(sizes.units.len(), 1, "{sizes:#?}");
        assert_eq!(part(&sizes, 0, "moving"), (1, 1));
    }

    #[test]
    fn the_package_file_of_a_unit_is_counted_with_its_entry_files() {
        let declaration = format!(
            "{PYTHON}\n[[unit]]\nname = \"app\"\npath = \"app\"\nentry = [\"app/__main__.py\"]\n"
        );
        let sizes = measured(
            &declaration,
            &[
                ("app/__init__.py", "a = 1\nb = 2\n"),
                ("app/__main__.py", "c = 3\n"),
                ("app/domain/__init__.py", "d = 4\n"),
            ],
        );
        assert_eq!(part(&sizes, 0, "entry"), (2, 3));
        // The package file of a layer is the layer's
        assert_eq!(part(&sizes, 0, "domain"), (1, 1));
        // With no entry file there, the package file is the row alone
        let sizes = measured(&declaration, &[("app/__init__.py", "a = 1\n")]);
        assert_eq!(part(&sizes, 0, "entry"), (1, 1));
    }

    #[test]
    fn a_repository_of_records_only_has_nothing_to_measure() {
        let sizes = measured("stack = \"none\"\nareas = []\n", &[("a.py", "a = 1\n")]);
        assert_eq!(sizes, Sizes::default());
    }

    /// The size of the project of `declaration` that holds `files`, with what its files import read.
    fn measured_with_imports(declaration: &str, files: &[(&str, &str)]) -> Sizes {
        let declared = Declared::new(parse_declaration(declaration).unwrap()).unwrap();
        let tree = Fake::new(files);
        let direction = crate::direction::read(&tree, &Readers, &declared).unwrap();
        measure(&tree, &Readers, &declared, Some(&direction)).unwrap()
    }

    /// The rows of the imports of the unit at `unit`, as `from -> to: importing of of`.
    fn rows(sizes: &Sizes, unit: usize) -> Vec<String> {
        sizes.units[unit]
            .imports
            .as_ref()
            .expect("the imports were read")
            .iter()
            .map(|row| {
                format!(
                    "{} -> {}: {} of {}",
                    row.from, row.to, row.importing, row.of
                )
            })
            .collect()
    }

    #[test]
    fn the_files_of_a_layer_that_import_another_are_counted_of_those_the_table_counts_that_hold_code()
     {
        let declaration = format!("{PYTHON}moving = [\"legacy\"]\nunchecked = [\"gen\"]\n");
        let sizes = measured_with_imports(
            &declaration,
            &[
                ("domain/a.py", ""),
                ("domain/b.py", ""),
                ("application/a.py", "import domain.a\nimport domain.b\n"),
                ("application/b.py", "import gen.g\nimport legacy.old\n"),
                ("application/c.py", "import application.a\n"),
                ("application/__init__.py", ""),
                ("legacy/old.py", ""),
                ("gen/g.py", ""),
                // A test is read by no table: its imports are no share
                ("tests/test_a.py", "import domain.a\n"),
                ("__main__.py", "import domain.a\n"),
            ],
        );
        assert_eq!(
            rows(&sizes, 0),
            [
                "application -> domain: 1 of 3",
                "application -> unchecked: 1 of 3",
                "application -> moving: 1 of 3",
            ]
        );
        // The table counts the empty package file, which is no file a share is of; `domain` holds only empty files,
        // and is a row of `application` all the same
        assert_eq!(part(&sizes, 0, "application").0, 4);
    }

    #[test]
    fn a_layer_whose_files_hold_no_code_has_no_row_of_its_own_and_is_still_a_row_of_another() {
        let sizes = measured_with_imports(
            PYTHON,
            &[
                ("domain/__init__.py", ""),
                ("application/__init__.py", ""),
                ("application/a.py", "import domain\n"),
                ("application/b.py", ""),
            ],
        );
        // No row from `domain`, whose only file is empty, and the row to it is of the one file with code
        assert_eq!(rows(&sizes, 0), ["application -> domain: 1 of 1"]);
        let sizes = measured_with_imports(
            PYTHON,
            &[
                ("domain/__init__.py", ""),
                ("application/a.py", "import os\n"),
                ("application/b.py", ""),
            ],
        );
        assert_eq!(rows(&sizes, 0), ["application -> domain: 0 of 1"]);
    }

    #[test]
    fn a_typescript_test_is_in_no_share_though_the_direction_check_reads_it() {
        let sizes = measured_with_imports(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n",
            &[
                ("src/domain/a.ts", ""),
                (
                    "src/application/a.ts",
                    "import { a } from \"../domain/a\";\n",
                ),
                (
                    "src/application/b.test.ts",
                    "import { a } from \"../domain/a\";\n",
                ),
            ],
        );
        assert_eq!(rows(&sizes, 0), ["application -> domain: 1 of 1"]);
    }

    #[test]
    fn the_imports_of_a_unit_are_those_of_its_own_layers_to_its_own_layers() {
        let declaration = format!(
            "{PYTHON}\n[[unit]]\nname = \"core\"\npath = \"core\"\n\n[[unit]]\nname = \"billing\"\npath = \"billing\"\n"
        );
        let sizes = measured_with_imports(
            &declaration,
            &[
                ("core/domain/a.py", ""),
                ("billing/domain/a.py", ""),
                ("billing/application/a.py", "import core.domain.a\n"),
                ("billing/application/b.py", "import billing.domain.a\n"),
                ("billing/application/c.py", "import billing\n"),
                ("billing/__init__.py", ""),
            ],
        );
        // An import of another unit and one of the unit's code outside its layers are no row
        assert_eq!(rows(&sizes, 0), Vec::<String>::new());
        assert_eq!(rows(&sizes, 1), ["application -> domain: 1 of 3"]);
    }

    #[test]
    fn a_rust_file_imports_the_crates_of_its_manifest_it_names_outside_its_tests() {
        let rust = "stack = \"rust\"\nareas = []\nui_design = \"none\"\nmoving = [\"old\"]\n";
        let files = [
            ("crates/domain/Cargo.toml", "[package]\nname = \"domain\"\n"),
            ("crates/domain/src/lib.rs", "pub struct A;\n"),
            (
                "crates/application/Cargo.toml",
                "[package]\nname = \"application\"\n[dependencies]\ndomain = { path = \"../domain\" }\n\
                 legacy-io = { path = \"../../old\" }\n",
            ),
            (
                "crates/application/src/lib.rs",
                "pub mod b;\npub mod c;\npub mod d;\npub mod e;\npub use domain::A;\n",
            ),
            // `extern crate`, and the name of the manifest with `-` written `_`
            (
                "crates/application/src/b.rs",
                "extern crate legacy_io;\npub fn b() { legacy_io::f(); }\n",
            ),
            // A name bound with `as`
            (
                "crates/application/src/c.rs",
                "use domain as d;\npub fn c() -> d::A { d::A }\n",
            ),
            // Named in a test alone, and named by no manifest
            (
                "crates/application/src/d.rs",
                "pub fn d() { other::x(); }\n#[cfg(test)]\nmod tests {\n    use domain::A;\n}\n",
            ),
            ("crates/application/src/e.rs", "pub fn e() {}\n"),
            ("old/Cargo.toml", "[package]\nname = \"legacy-io\"\n"),
            ("old/src/lib.rs", "pub fn f() {}\n"),
        ];
        let sizes = measured_with_imports(rust, &files);
        assert_eq!(
            rows(&sizes, 0),
            [
                "application -> domain: 2 of 5",
                "application -> moving: 1 of 5"
            ]
        );
    }

    #[test]
    fn the_imports_are_not_collected_when_none_was_read_and_are_empty_for_a_unit_with_none() {
        let python = measured_with_imports(PYTHON, &[("domain/a.py", "")]);
        assert_eq!(python.units[0].imports, Some(Vec::new()));
        assert_eq!(
            measured(PYTHON, &[("domain/a.py", "")]).units[0].imports,
            None
        );
        // What no unit holds has no layer to count
        let outside = format!("{PYTHON}moving = [\"legacy\"]\n");
        let sizes = measured_with_imports(&outside, &[("legacy/a.py", "")]);
        assert_eq!(sizes.units.last().unwrap().imports, Some(Vec::new()));
    }
}
