//! The check that the inner layers do no I/O, read from the tree: the code of `domain`, `protocol`, `application` and
//! `presentation`, read by the reader of its language, and judged by the rules in `domain::inner_io`. What it finds is
//! a [`Forbidden`] of its own rule, kept as an import is: `rotproof approve` approves it, and an approval that matches
//! nothing fails.
//!
//! In Python and in Rust the net of method names leaves out the methods the project defines itself, which are read from
//! every file of the project (a test, a file in `unchecked` too), not from the inner layers alone.
//!
//! A test is not judged: the files are those `tree::program_files` gives, which the environment check reads too (in
//! Rust a crate's `src/` alone, the crates inside a layer's directory included, less the files of a `#[cfg(test)] mod
//! x;`), listed in the order of the paths. In Python and TypeScript the packages each file imports are classified as
//! the dependencies check classifies them (`dependencies::packages`: not a unit, the standard library or a module of
//! the project) and judged by the allowlist of the file's layer or level and unit; what the list keeps that is gone is
//! a problem. `of_files` asks the same functions of the files that are moving, to narrow the layers `rotproof check`
//! offers a file to move to.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use crate::code::{lands, stands_for};
use crate::dependencies::Packages;
use crate::direction::python::at_the_root;
use crate::tree::{code_files, judged_files, read_code};
use domain::code::{
    Aliases, Defined, Import, Reach, Source, Use, split_typescript_name, typescript_name,
};
use domain::declaration::Declared;
use domain::forbidden::Forbidden;
use domain::inner_io::{
    Excluded, Found, Imported, Placed, findings, in_python, in_rust, in_typescript, is_judged,
    python_excluded, rust_defined, rust_excluded, unread,
};
use domain::layers::{Language, Layout, Place};
use domain::moving::Does;
use domain::paths::within;
use domain::units::package_roots;
use protocol::outbound::{Parsers, Tree};

/// What the check found: the I/O of the inner layers, and every file that could not be read.
#[derive(Debug, Default)]
pub struct Judged {
    pub forbidden: Vec<Forbidden>,
    /// A file that is not UTF-8, which cannot be read
    pub problems: Vec<String>,
    /// The methods of the project that the net of method names leaves out, which `check` prints on every run
    pub excluded: Excluded,
}

/// A file of an inner layer, read.
struct LayerFile {
    path: String,
    source: String,
    layer: String,
    /// The unit the layer is of: "" for the implicit one
    unit: String,
    /// The level the file is in, or the layer when it is in no level: what a key of `allowed` covers
    place: String,
    parsed: Parsed,
}

/// The level of `layer` that the file at `path` is in, or the layer when it is in none (a layer holds only its levels,
/// but a file that sits beside them is still judged as the layer's).
fn place_of(declared: &Declared, layer: &Place, path: &str) -> String {
    declared
        .places
        .iter()
        .find(|place| {
            place.is_level_of(layer) && !declared.is_absent(place) && within(path, &place.path)
        })
        .map_or_else(|| layer.name.clone(), |level| level.name.clone())
}

/// What the reader of the language gave of a file.
enum Parsed {
    Python(Source<Vec<String>>),
    TypeScript(Source<Import>),
    Rust,
}

/// The file at `path`, whose text is `source`, read by the reader of `language`.
fn parsed(
    parsers: &dyn Parsers,
    declared: &Declared,
    language: Language,
    path: &str,
    source: &str,
) -> Parsed {
    match language {
        Language::Python => Parsed::Python(parsers.python(source, declared.in_project(path))),
        Language::TypeScript => Parsed::TypeScript(parsers.typescript(source, path)),
        Language::Rust => Parsed::Rust,
    }
}

/// The aliases of a TypeScript project, which say where a specifier lands: `None` in another language.
fn aliases_of(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    layout: &Layout,
) -> io::Result<Option<Aliases>> {
    match layout.language {
        Language::TypeScript => parsers
            .typescript_aliases(tree, &declared.home, &package_roots(&declared.units))
            .map(Some),
        Language::Python | Language::Rust => Ok(None),
    }
}

/// What the file at `path` uses of Rotproof's table, from its imports and uses (`in_typescript`), with each `#name`
/// that the `imports` of a `package.json` map to a package judged as that package, by its name, both where it is
/// imported and in the names of its uses: `"#fs": "fs"` is `fs`. One they map to a path is the project's own code, and
/// one they do not map is the direction check's problem.
fn typescript_found(
    tree: &dyn Tree,
    aliases: Option<&Aliases>,
    path: &str,
    read: &Source<Import>,
) -> Vec<Found> {
    let own = own(tree, aliases, path, &read.imports);
    let renamed: BTreeMap<&str, String> = aliases
        .map(|aliases| {
            read.imports
                .iter()
                .filter_map(|(_, import)| {
                    let package = stands_for(tree, aliases, path, &import.specifier)?;
                    Some((import.specifier.as_str(), package))
                })
                .collect()
        })
        .unwrap_or_default();
    if renamed.is_empty() {
        return in_typescript(&read.imports, &read.uses, &own);
    }
    let imports: Vec<(usize, Import)> = read
        .imports
        .iter()
        .map(|(line, import)| {
            let specifier = renamed
                .get(import.specifier.as_str())
                .cloned()
                .unwrap_or_else(|| import.specifier.clone());
            (
                *line,
                Import {
                    specifier,
                    ..import.clone()
                },
            )
        })
        .collect();
    let uses: Vec<Use> = read
        .uses
        .iter()
        .map(|used| match split_typescript_name(&used.name) {
            (Some(module), parts) if renamed.contains_key(module.as_str()) => Use {
                name: typescript_name(renamed.get(module.as_str()).map(String::as_str), &parts),
                ..used.clone()
            },
            _ => used.clone(),
        })
        .collect();
    in_typescript(&imports, &uses, &own)
}

/// The specifiers among `imports`, of the file at `path`, that land in the project as the direction check places
/// them: through an alias, a `baseUrl`, the `imports` of a `package.json` or the package of a unit; and a `#name` those
/// `imports` do not map, which the direction check fails. One that starts with a scheme is then the project's own name
/// for a file (`"app:*"` in `paths`), which the direction check judges, and no scheme to this check.
fn own(
    tree: &dyn Tree,
    aliases: Option<&Aliases>,
    path: &str,
    imports: &[(usize, Import)],
) -> BTreeSet<String> {
    let Some(aliases) = aliases else {
        return BTreeSet::new();
    };
    imports
        .iter()
        .map(|(_, import)| &import.specifier)
        .filter(|specifier| !matches!(lands(tree, aliases, path, specifier), Reach::At(None)))
        .cloned()
        .collect()
}

/// Every use of I/O in the inner layers of the project of `declared`. An error is a directory that could not be walked.
pub fn problems(tree: &dyn Tree, parsers: &dyn Parsers, declared: &Declared) -> io::Result<Judged> {
    let mut judged = Judged::default();
    let Some(layout) = &declared.layout else {
        // A repository of records only has no code to read
        return Ok(judged);
    };
    let aliases = aliases_of(tree, parsers, declared, layout)?;
    let files = read_layers(tree, parsers, declared, layout, &mut judged.problems)?;
    match layout.language {
        Language::Python => {
            judged.excluded =
                python_excluded(&defined_in(tree, parsers, declared, layout, &files)?);
        }
        Language::Rust => {
            judged.excluded = rust_excluded(&defined_in(tree, parsers, declared, layout, &files)?);
        }
        Language::TypeScript => {}
    }
    // A Rust crate lists its own packages, which Cargo and the dependencies check hold to what its code names
    let packages = match layout.language {
        Language::Python | Language::TypeScript => {
            Some(crate::dependencies::packages(tree, parsers, declared)?)
        }
        Language::Rust => None,
    };
    let imported = packages.as_ref().map_or_else(BTreeMap::new, |packages| {
        imports_by_file(tree, declared, layout.language, packages, &files)
    });
    for file in &files {
        let found = found_in(
            tree,
            aliases.as_ref(),
            &judged.excluded,
            &file.path,
            &file.source,
            &file.parsed,
        );
        judged.forbidden.extend(findings(
            &file.path,
            &file.source,
            &file.layer,
            layout.language,
            &found,
        ));
        // A package no list allows for the place the file is in follows the I/O the file does
        if let Some(imports) = imported.get(file.path.as_str()) {
            judged.forbidden.extend(declared.allowed.findings(
                &file.path,
                &file.source,
                &file.unit,
                &file.place,
                imports,
            ));
        }
    }
    if let Some(packages) = &packages {
        judged
            .problems
            .extend(stale(declared, &files, &imported, packages));
    }
    judged.problems.sort();
    Ok(judged)
}

/// The files of the inner layers that are not tests, each read by the reader of its language. A file that cannot be
/// read is a problem in `problems`.
fn read_layers(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    layout: &Layout,
    problems: &mut Vec<String>,
) -> io::Result<Vec<LayerFile>> {
    let layers = declared
        .places
        .iter()
        .filter(|p| p.is_layer() && !declared.is_absent(p) && is_judged(p));
    // The files of the layers that are not tests, with their text, in the byte order of their paths: the findings are
    // made file by file, so they come in that order with no sort. No entry file is judged
    let mut files = Vec::new();
    for (path, source, layer) in judged_files(tree, layout, layers, &[], "I/O", problems)? {
        let parsed = parsed(parsers, declared, layout.language, &path, &source);
        files.push(LayerFile {
            place: place_of(declared, layer, &path),
            path,
            source,
            layer: layer.name.clone(),
            unit: layer.unit.name.clone(),
            parsed,
        });
    }
    Ok(files)
}

/// The packages the files of `files` import, by file: what the allowlist of each layer and level is judged by.
fn imports_by_file<'a>(
    tree: &dyn Tree,
    declared: &Declared,
    language: Language,
    packages: &'a Packages,
    files: &[LayerFile],
) -> BTreeMap<&'a str, Vec<Imported>> {
    let mut imported: BTreeMap<&str, Vec<Imported>> = BTreeMap::new();
    let judged_files: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect();
    for used in packages
        .uses
        .iter()
        .filter(|used| judged_files.contains(used.file.as_str()))
    {
        imported.entry(&used.file).or_default().push(Imported {
            line: used.line,
            shown: used.shown.clone(),
            package: used.package.clone(),
            at_root: at_root(tree, declared, language, &used.shown),
        });
    }
    imported
}

/// What the file at `path` does that the check fails, by the reader of its language: the one question asked of a file
/// of a layer and of a file that is moving. `source` is the text of the file, which Rust is judged from.
fn found_in(
    tree: &dyn Tree,
    aliases: Option<&Aliases>,
    excluded: &Excluded,
    path: &str,
    source: &str,
    parsed: &Parsed,
) -> Vec<Found> {
    match parsed {
        Parsed::Python(read) => {
            let mut found = in_python(&read.imports, &read.uses, &read.methods, excluded);
            found.extend(unread(&read.unread));
            found
        }
        Parsed::TypeScript(read) => {
            let mut found = typescript_found(tree, aliases, path, read);
            found.extend(unread(&read.unread));
            found
        }
        Parsed::Rust => in_rust(source, excluded),
    }
}

/// What the declaration allows that is gone: no manifest lists it, or no file of its place imports it.
fn stale(
    declared: &Declared,
    files: &[LayerFile],
    imported: &BTreeMap<&str, Vec<Imported>>,
    packages: &Packages,
) -> Vec<String> {
    let placed: Vec<Placed> = files
        .iter()
        .flat_map(|file| {
            imported
                .get(file.path.as_str())
                .into_iter()
                .flatten()
                .map(|used| Placed {
                    unit: &file.unit,
                    place: &file.place,
                    package: &used.package,
                })
        })
        .collect();
    declared
        .allowed
        .stale(&placed, packages.manifests.then_some(&packages.listed))
}

/// What each of `files` does that this check fails in an inner layer, for the code that is moving into the layers: the
/// same functions that judge a file of a layer, asked of a file that is in none, so that the layers it could go in are
/// those that would pass it. Whether it does I/O is the one verdict of the three (the table, the names, what cannot be
/// read) that no layer changes; the packages it imports are told apart, since a list allows them by place. Python and
/// TypeScript only: a Rust file that is moving is counted and nothing is read of it. A file that cannot be read is left
/// out, and so says nothing.
pub(crate) fn of_files(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    files: &[String],
) -> io::Result<BTreeMap<String, Does>> {
    let mut found = BTreeMap::new();
    let Some(layout) = &declared.layout else {
        return Ok(found);
    };
    if files.is_empty() || !layout.language.reads_moving_imports() {
        return Ok(found);
    }
    // The methods the project defines are those of every file of it, the code that is moving included
    let excluded = match layout.language {
        Language::Python => python_excluded(&defined_in(tree, parsers, declared, layout, &[])?),
        Language::TypeScript | Language::Rust => Excluded::default(),
    };
    let aliases = aliases_of(tree, parsers, declared, layout)?;
    let mut packages: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for used in crate::dependencies::packages_of(tree, parsers, declared, files)? {
        packages.entry(used.file).or_default().insert(used.package);
    }
    for path in files {
        let Some(source) = read_code(tree, path, "I/O", &mut Vec::new())? else {
            continue;
        };
        let read = parsed(parsers, declared, layout.language, path, &source);
        let does = !found_in(tree, aliases.as_ref(), &excluded, path, &source, &read).is_empty();
        found.insert(
            path.clone(),
            Does {
                io: does,
                packages: packages.remove(path).unwrap_or_default(),
            },
        );
    }
    Ok(found)
}

/// Every method a class of the project defines in a Python project, or an `impl` block or a trait in a Rust one: the
/// judged files as they were read, and every other code file of the project (a test, a file of another layer, one in
/// `unchecked`) read here, so that a method the project defines is left out of the net wherever it is. A file that
/// cannot be read as UTF-8 is not read here: the check of the code that is judged says so.
fn defined_in(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    layout: &Layout,
    read: &[LayerFile],
) -> io::Result<Vec<Defined>> {
    let mut defined: Vec<Defined> = read
        .iter()
        .filter_map(|file| match &file.parsed {
            Parsed::Python(source) => Some(source.defined.clone()),
            Parsed::Rust => Some(rust_defined(&file.source)),
            Parsed::TypeScript(_) => None,
        })
        .flatten()
        .collect();
    let known: BTreeSet<&str> = read.iter().map(|file| file.path.as_str()).collect();
    for scope in declared.scopes() {
        for path in code_files(tree, &scope, |name| layout.has_comments(name))? {
            if known.contains(path.as_str()) {
                continue;
            }
            if let Some(source) = read_code(tree, &path, "I/O", &mut Vec::new())? {
                defined.extend(match layout.language {
                    Language::Rust => rust_defined(&source),
                    Language::Python => parsers.python(&source, declared.in_project(&path)).defined,
                    Language::TypeScript => Vec::new(),
                });
            }
        }
    }
    Ok(defined)
}

/// The name a part's Python import `shown` is imported by, when a directory that holds Python or a `.py` file of that
/// name sits at the root of the repository, in no part and holding none (`at_the_root`): what the finding on its
/// package says may be code of the repository.
fn at_root(
    tree: &dyn Tree,
    declared: &Declared,
    language: Language,
    shown: &str,
) -> Option<String> {
    if language != Language::Python {
        return None;
    }
    let name = shown.split('.').next()?;
    at_the_root(tree, declared, name).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::forbidden::Rule;
    use infrastructure::outbound::readers::Readers;

    fn declared(stack: &str, ui: &str) -> Declared {
        Declared::new(
            domain::declaration::parse_declaration(&format!(
                "stack = \"{stack}\"\nareas = []\nui_design = \"{ui}\"\n"
            ))
            .unwrap(),
        )
        .unwrap()
    }

    /// The lines a finding says: the one it starts with, or all of them, as `3,5,9`, when it says more than one
    fn lines_of(detail: &str) -> String {
        let first = detail.lines().next().unwrap_or_default();
        match first.rsplit_once(", on lines ") {
            Some((_, lines)) => lines.replace(", ", ","),
            None => detail.split(':').nth(1).unwrap_or_default().to_string(),
        }
    }

    /// The findings of a tree, as `file:lines (names) entry`: one for each entry in a file, with every line it is on
    fn judged(files: &[(&str, &str)], stack: &str, ui: &str) -> Vec<String> {
        let tree = Fake::new(files);
        let found = problems(&tree, &Readers, &declared(stack, ui)).unwrap();
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        found
            .forbidden
            .iter()
            .map(|f| {
                let names = match &f.rule {
                    Rule::InnerIo { names } if !names.is_empty() => {
                        format!(" ({})", names.join(", "))
                    }
                    _ => String::new(),
                };
                format!("{}:{}{names}", f.file, lines_of(&f.detail)) + &format!(" {}", f.import)
            })
            .collect()
    }

    #[test]
    fn a_python_project_is_judged_in_its_four_layers_and_not_in_the_others() {
        let io = "import shutil\nshutil.rmtree('x')\n";
        let found = judged(
            &[
                ("domain/a.py", io),
                ("protocol/inbound/b.py", "from socket import socket\n"),
                ("protocol/outbound/c.py", "import sqlite3\n"),
                ("application/d.py", "import subprocess\n"),
                ("infrastructure/inbound/e.py", io),
                ("infrastructure/outbound/f.py", io),
                ("composition/g.py", io),
                ("__main__.py", io),
                ("tests/test_a.py", io),
            ],
            "python",
            "none",
        );
        assert_eq!(
            found,
            [
                "application/d.py:1 subprocess",
                "domain/a.py:1,2 (rmtree) shutil",
                "protocol/inbound/b.py:1 (socket) socket",
                "protocol/outbound/c.py:1 sqlite3",
            ]
        );
    }

    #[test]
    fn the_screens_of_a_project_with_a_ui_are_judged_in_presentation_and_not_in_ui() {
        let found = problems(
            &Fake::new(&[
                ("ui/pages/home.py", "import webbrowser\n"),
                ("presentation/models/m.py", "import shutil\n"),
                ("presentation/display/d.py", "import tempfile\n"),
            ]),
            &Readers,
            &declared("python", "atomic"),
        )
        .unwrap();
        let said: Vec<(&str, bool)> = found
            .forbidden
            .iter()
            .map(|f| {
                (
                    f.file.as_str(),
                    f.detail.contains("a screen's model does no I/O"),
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                ("presentation/display/d.py", true),
                ("presentation/models/m.py", true)
            ]
        );
    }

    #[test]
    fn a_typescript_test_beside_the_code_is_free_and_the_code_is_not() {
        let found = judged(
            &[
                ("src/domain/index.ts", ""),
                ("src/domain/a.ts", "import { readFile } from 'node:fs';\n"),
                (
                    "src/domain/a.test.ts",
                    "import { readFile } from 'node:fs';\n",
                ),
                ("src/domain/__tests__/helper.ts", "import fs from 'fs';\n"),
                ("src/domain/b.ts", "import sqlite from 'bun:sqlite';\n"),
                ("src/infrastructure/outbound/c.ts", "import fs from 'fs';\n"),
                ("src/main.ts", "import fs from 'fs';\n"),
            ],
            "typescript",
            "none",
        );
        assert_eq!(
            found,
            ["src/domain/a.ts:1 (readFile) fs", "src/domain/b.ts:1 bun:"]
        );
    }

    #[test]
    fn a_typescript_name_of_a_module_as_the_operand_of_typeof_is_not_judged_and_the_import_is() {
        let found = judged(
            &[(
                "src/domain/a.ts",
                "import * as fs from 'node:fs';\nlet a: typeof fs.readFile;\nconst b = typeof fs.readFile;\n\
                 const c = fs.readFile;\n",
            )],
            "typescript",
            "none",
        );
        assert_eq!(found, ["src/domain/a.ts:1,4 (readFile) fs"]);
    }

    #[test]
    fn a_specifier_an_alias_lands_in_the_project_is_no_scheme_and_any_other_is() {
        let found = judged(
            &[
                (
                    "tsconfig.json",
                    "{\"compilerOptions\":{\"paths\":{\"app:*\":[\"./src/domain/*\"]}}}\n",
                ),
                ("src/domain/other.ts", "export const load = 1;\n"),
                (
                    "src/domain/a.ts",
                    "import { load } from 'app:other';\nimport x from 'apq:other';\nexport const v = [load, x];\n",
                ),
            ],
            "typescript",
            "none",
        );
        assert_eq!(found, ["src/domain/a.ts:2,3 apq:"]);
    }

    #[test]
    fn a_package_that_the_manifest_lists_does_not_make_fs_another_module() {
        let tree = Fake::new(&[
            (
                "package.json",
                "{\"name\":\"x\",\"dependencies\":{\"fs\":\"1.0.0\"}}\n",
            ),
            ("src/domain/a.ts", "import fs from 'fs';\n"),
        ]);
        let found = problems(&tree, &Readers, &declared("typescript", "none")).unwrap();
        // The table decides for Node's `fs`, and the package the manifest lists is a package no list allows: two
        // findings, kept under the one key `fs`, the I/O first
        assert_eq!(found.forbidden.len(), 2);
        assert!(found.forbidden.iter().all(|f| f.import == "fs"));
        assert!(
            found.forbidden[0]
                .detail
                .contains("uses `fs`, which does I/O")
        );
        assert!(found.forbidden[1].detail.contains("of the package fs"));
    }

    #[test]
    fn a_rust_crate_is_judged_in_its_src_and_not_in_its_tests_or_what_cfg_test_marks() {
        let found = judged(
            &[
                ("crates/domain/Cargo.toml", "[package]\nname = \"domain\"\n"),
                (
                    "crates/domain/src/lib.rs",
                    "pub mod a;\n#[cfg(test)]\nmod tests;\n#[cfg(test)]\nmod helpers {\n    pub fn f() { std::fs::read(\"x\"); }\n}\npub fn g() { std::fs::read(\"y\"); }\n",
                ),
                (
                    "crates/domain/src/a.rs",
                    "pub fn a() { println!(\"a\"); }\n#[cfg(test)]\nmod tests;\n",
                ),
                ("crates/domain/src/tests.rs", "use std::process::Command;\n"),
                (
                    "crates/domain/src/a/tests.rs",
                    "use std::process::Command;\n",
                ),
                (
                    "crates/domain/src/a/tests/more.rs",
                    "use std::process::Command;\n",
                ),
                ("crates/domain/src/other.rs", "use std::process::Command;\n"),
                ("crates/domain/tests/it.rs", "use std::fs;\n"),
                ("crates/domain/benches/b.rs", "use std::fs;\n"),
                (
                    "crates/domain/build.rs",
                    "fn main() { std::fs::write(\"a\", \"b\"); }\n",
                ),
                (
                    "crates/infrastructure/Cargo.toml",
                    "[package]\nname = \"infrastructure\"\n",
                ),
                (
                    "crates/infrastructure/src/lib.rs",
                    "pub fn i() { std::fs::read(\"x\"); }\n",
                ),
                ("src/main.rs", "fn main() { println!(\"x\"); }\n"),
            ],
            "rust",
            "none",
        );
        assert_eq!(
            found,
            [
                "crates/domain/src/a.rs:1 (println!) std::io",
                "crates/domain/src/lib.rs:8 (read) std::fs",
                "crates/domain/src/other.rs:1 (Command) std::process",
            ]
        );
    }

    #[test]
    fn a_layer_declared_absent_and_a_repository_of_records_are_not_read() {
        let tree = Fake::new(&[("domain/a.py", "import shutil\n")]);
        let declared = Declared::new(
            domain::declaration::parse_declaration(
                "stack = \"python\"\nareas = []\nui_design = \"none\"\nabsent = [\"domain\"]\n",
            )
            .unwrap(),
        )
        .unwrap();
        assert!(
            problems(&tree, &Readers, &declared)
                .unwrap()
                .forbidden
                .is_empty()
        );
        let records = Declared::new(
            domain::declaration::parse_declaration("stack = \"none\"\nareas = [\"a\"]\n").unwrap(),
        )
        .unwrap();
        assert!(
            problems(&tree, &Readers, &records)
                .unwrap()
                .forbidden
                .is_empty()
        );
    }

    /// What a Python file in `domain/` is found to do, as `lines (names) entry`: one for each entry, with every line
    /// of the file that does it.
    fn says(source: &str) -> Vec<String> {
        judged(&[("domain/a.py", source)], "python", "none")
            .iter()
            .map(|found| found.strip_prefix("domain/a.py:").unwrap().to_string())
            .collect()
    }

    /// What a Python file in `domain/` is found to do, as `line (names) entry`, line by line as the check finds it
    /// before it groups the lines of an entry: what a test of the names a rule judges asks, since which name is on
    /// which line is what it checks.
    fn says_each(source: &str) -> Vec<String> {
        let read = Readers.python(source, "domain/a.py");
        let mut found = in_python(
            &read.imports,
            &read.uses,
            &read.methods,
            &python_excluded(&read.defined),
        );
        found.extend(unread(&read.unread));
        let mut lines: BTreeMap<(usize, String), BTreeSet<String>> = BTreeMap::new();
        for one in found {
            let names = lines.entry((one.line, one.entry)).or_default();
            names.extend(one.name);
        }
        lines
            .into_iter()
            .map(|((line, entry), names)| {
                let names = if names.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", names.into_iter().collect::<Vec<_>>().join(", "))
                };
                format!("{line}{names} {entry}")
            })
            .collect()
    }

    fn nothing() -> Vec<String> {
        Vec::new()
    }

    #[test]
    fn the_pure_names_of_an_allowlist_pass_and_every_other_name_of_the_module_fails() {
        let pure = "\
import os
import os.path
import sys
import time
import logging
from os import PathLike
a = os.fspath('x')
b = os.path.join('a', 'b')
c = sys.version_info >= (3, 11)
d = time.strptime('1', '%S')
e = logging.getLogger('x')
time.sleep(1)
f = logging.INFO
g = sys.getsizeof(a)
h = os.path.splitext(b)
i = os.error
";
        assert_eq!(says(pure), nothing());
        let source = "\
import os
import os.path
import sys
import time
import logging
a = os.getcwd()
b = os.sep
c = os.path.exists('x')
d = sys.platform
e = sys.exit
f = logging.basicConfig()
g = logging.info('x')
h = time.mktime(t)
i = time.timezone
j = os.listdir('.')
k = logging.StreamHandler()
";
        assert_eq!(
            says(source),
            [
                "6 os.getcwd",
                "7 os.sep",
                "8 os.path.exists",
                "9 sys.platform",
                "10 sys.exit",
                "11 logging.basicConfig",
                "12 logging.info",
                "13 time.mktime",
                "14 time.timezone",
                "15 os.listdir",
                "16 logging.StreamHandler",
            ]
        );
    }

    #[test]
    fn a_name_taken_from_a_module_or_reached_through_an_alias_is_judged_as_the_module_names_it() {
        let source = "\
import os as o
from os import getcwd as cwd, path
from os.path import exists
import posixpath as pp
from time import time as now
o.listdir('.')
cwd()
path.exists('x')
path.join('a', 'b')
exists('y')
pp.getsize('z')
now()
";
        assert_eq!(
            says_each(source),
            [
                "2 os.getcwd",
                "3 os.path.exists",
                "5 (time.time) clock",
                "6 os.listdir",
                "7 os.getcwd",
                "8 os.path.exists",
                "10 os.path.exists",
                "11 posixpath.getsize",
                "12 (time.time) clock",
            ]
        );
    }

    #[test]
    fn what_the_environment_check_owns_is_not_reported_twice() {
        let source = "\
import os
from pathlib import Path
from os import *
from pathlib import *
a = os.environ['A']
b = os.getenv('B')
c = os.path.expanduser('~')
d = Path.home()
e = os.getcwd()
";
        // The import of `pathlib.Path` is a finding of its own; the names and the star imports are the environment's
        assert_eq!(says(source), ["2 pathlib.Path", "9 os.getcwd"]);
        let tree = Fake::new(&[("domain/a.py", source)]);
        let declared = declared("python", "none");
        let environment = crate::environment::problems(&tree, &Readers, &declared).unwrap();
        assert_eq!(environment.len(), 6, "{environment:?}");
    }

    #[test]
    fn the_clock_is_one_entry_as_a_call_and_as_a_reference() {
        let source = "\
import time
import uuid
import datetime as dt
from datetime import datetime, date
from dataclasses import field
from typing import Annotated
from domain.fields import Field
class M:
    id: Annotated[str, Field(default_factory=uuid.uuid4)]
    at: datetime = field(default_factory=datetime.now)
a = datetime.now()
d = dt.datetime.utcnow()
e = date.today()
f = time.time()
g = time.gmtime()
h = time.gmtime(0)
i = time.strftime('%Y')
j = time.strftime('%Y', h)
k = time.monotonic
l = datetime.fromtimestamp(0)
";
        assert_eq!(
            says_each(source),
            [
                "9 (uuid.uuid4) random",
                "10 (datetime.datetime.now) clock",
                "11 (datetime.datetime.now) clock",
                "12 (datetime.datetime.utcnow) clock",
                "13 (datetime.date.today) clock",
                "14 (time.time) clock",
                "15 (time.gmtime) clock",
                "17 (time.strftime) clock",
                "19 (time.monotonic) clock",
            ]
        );
    }

    #[test]
    fn a_function_is_pure_with_its_argument_given_and_a_generator_with_its_seed() {
        let source = "\
import random
import time
a = random.Random()
b = random.Random(1)
c = random.Random(None)
d = random.Random(seed)
e = random.choice([1, 2])
f = random.SystemRandom()
g = time.localtime(None)
h = time.localtime(t)
i = time.ctime()
j = time.asctime(t)
";
        assert_eq!(
            says_each(source),
            [
                "3 (random.Random) random",
                "5 (random.Random) random",
                "7 (random.choice) random",
                "8 (random.SystemRandom) random",
                "9 (time.localtime) clock",
                "11 (time.ctime) clock",
            ]
        );
    }

    #[test]
    fn a_builtin_no_scope_binds_is_the_terminal_and_one_it_binds_is_not() {
        let shadowed = "\
def a(input):
    return input()
def b():
    print = log
    print('x')
class C:
    def open(self):
        pass
from domain.app import open as app_open
app_open()
";
        assert_eq!(says(shadowed), nothing());
        let source = "\
x = open('f')
print('x')
y = input()
log = print
import io, codecs, sys, builtins
io.open('f')
codecs.open('f')
sys.stdout.write('x')
builtins.print('y')
breakpoint()
";
        assert_eq!(
            says_each(source),
            [
                "1 (open) terminal",
                "2 (print) terminal",
                "3 (input) terminal",
                "4 (print) terminal",
                "6 (io.open) terminal",
                "7 (codecs.open) terminal",
                "8 (sys.stdout) terminal",
                "9 (print) terminal",
                "10 (breakpoint) terminal",
            ]
        );
    }

    #[test]
    fn a_path_is_io_by_name_and_a_pure_path_is_not() {
        let source = "\
from pathlib import Path, PurePath, PurePosixPath
import pathlib
a = Path('x')
b = PurePath('x')
c = pathlib.PosixPath('x')
d = pathlib.PurePosixPath('x')
e = PurePosixPath('x').name
";
        assert_eq!(
            says_each(source),
            ["1 pathlib.Path", "3 pathlib.Path", "5 pathlib.PosixPath"]
        );
    }

    #[test]
    fn a_path_in_a_type_position_alone_is_free_with_its_import_and_a_use_that_runs_is_not() {
        // The import and the annotation, with an alias and under `TYPE_CHECKING`, and an import nothing uses
        for source in [
            "from pathlib import Path\n\n\ndef load_config(path: str | Path = 'config.yaml') -> list[Path]:\n    return []\n",
            "from pathlib import Path as P\n\n\ndef load(path: P) -> P:\n    return path\n",
            "import pathlib\n\n\ndef load(path: pathlib.Path) -> pathlib.PosixPath:\n    return path\n",
            "from pathlib import Path\n",
            "from typing import TYPE_CHECKING\n\nif TYPE_CHECKING:\n    from pathlib import Path\n\n\ndef f(p: Path) -> None:\n    return None\n",
            "from pathlib import Path, PurePath\n\n\ndef f(p: Path, q: PurePath) -> bool:\n    return isinstance(q, PurePath)\n",
        ] {
            assert_eq!(says(source), nothing(), "{source}");
        }
        // Any other use of the name fails at the import and at the use
        let both = |line: &str| {
            says_each(&format!(
                "from pathlib import Path\n\n\ndef f(p: Path, x):\n    {line}\n"
            ))
        };
        assert_eq!(
            both("return Path('x')"),
            ["1 pathlib.Path", "5 pathlib.Path"]
        );
        assert_eq!(
            both("return isinstance(x, Path)"),
            ["1 pathlib.Path", "5 pathlib.Path"]
        );
        assert_eq!(both("return Path"), ["1 pathlib.Path", "5 pathlib.Path"]);
        assert_eq!(
            both("return Path.cwd()"),
            ["1 pathlib.Path", "5 (cwd) pathlib.Path"]
        );
        // `Path.home` is the environment check's: the import fails for the use that runs, and the call is not reported
        assert_eq!(both("return Path.home()"), ["1 pathlib.Path"]);
        // An alias: the uses of the alias count
        assert_eq!(
            says_each("from pathlib import Path as P\nx = P('a')\n"),
            ["1 pathlib.Path", "2 pathlib.Path"]
        );
        // A module of the table is not freed by a type position
        assert_eq!(
            says("import argparse\n\n\ndef f(a: argparse.Namespace) -> None:\n    pass\n"),
            ["1 argparse"]
        );
        assert_eq!(
            says(
                "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from shutil import copyfile\n\n\ndef f(a: 'copyfile') -> None:\n    pass\n"
            ),
            ["3 (copyfile) shutil"]
        );
    }

    #[test]
    fn open_with_no_argument_is_judged_unless_the_project_defines_one() {
        let source =
            "def f(x, name):\n    a = x.open()\n    b = x.open(name)\n    c = x.open(*name)\n";
        assert_eq!(says(source), ["2 open"]);
        let tree = Fake::new(&[
            ("domain/a.py", source),
            (
                "tests/test_store.py",
                "class Store:\n    def open(self): ...\n",
            ),
        ]);
        let found = problems(&tree, &Readers, &declared("python", "none")).unwrap();
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        assert_eq!(
            found.excluded.line().as_deref(),
            Some(
                "I/O net: left out, as the project defines a method of the same name and number of parameters: open(0)"
            )
        );
    }

    #[test]
    fn a_name_in_a_type_position_is_not_judged_and_a_call_in_an_annotation_is() {
        let source = "\
import os
import sys
import datetime
from pathlib import PurePath
x: sys.stdout = None
def f(a: os.PathLike, b: datetime.datetime, c: os.sep) -> sys.argv:
    pass
";
        assert_eq!(says(source), nothing());
        assert_eq!(
            says("import os\nx: list[os.getcwd()] = []\n"),
            ["2 os.getcwd"]
        );
    }

    #[test]
    fn a_name_of_the_table_in_a_type_position_is_not_judged_and_the_import_is() {
        // The annotations of a project that measured it: the import line fails, each annotation does not
        let source = "\
import argparse
from typing import Any, Callable, Optional


class Command:
    describe: Callable[[Any, argparse.Namespace], list[int]]

    def build(
        self,
        add_arguments: Optional[Callable[[argparse.ArgumentParser], None]] = None,
    ) -> None:
        pass
";
        assert_eq!(says(source), ["1 argparse"]);
        // An import under `TYPE_CHECKING` still fails, its annotations do not
        let source = "\
from typing import TYPE_CHECKING
if TYPE_CHECKING:
    import argparse
    from shutil import copyfile


def f(a: argparse.Namespace, b: 'argparse.ArgumentParser') -> None:
    pass


def g(c: copyfile) -> None:
    pass
";
        assert_eq!(says(source), ["3 argparse", "4 (copyfile) shutil"]);
        // A use that runs is judged beside the import, in a type position or not
        let source = "\
import argparse
def f(a: argparse.Namespace) -> None:
    parser = argparse.ArgumentParser()
    x: list[argparse.Namespace] = []
";
        assert_eq!(
            says_each(source),
            ["1 argparse", "3 (ArgumentParser) argparse"]
        );
    }

    #[test]
    fn a_name_in_a_type_position_does_not_narrow_the_layers_of_code_that_is_moving() {
        let does = |source: &str| {
            let tree = Fake::new(&[("moving/a.py", source)]);
            let files = ["moving/a.py".to_string()];
            of_files(&tree, &Readers, &declared("python", "none"), &files)
                .unwrap()
                .remove("moving/a.py")
                .unwrap()
                .io
        };
        // The import line of a module of the table is what narrows the layers; an annotation adds nothing
        assert!(does(
            "import argparse\ndef f(a: argparse.Namespace) -> None:\n    pass\n"
        ));
        assert!(!does(
            "import os\ndef f(a: os.PathLike, b: os.sep) -> None:\n    pass\n"
        ));
        assert!(does("import os\nx = os.sep\n"));
    }

    #[test]
    fn the_command_line_arguments_are_one_entry_and_free_where_the_program_starts() {
        let found = judged(
            &[
                (
                    "domain/a.py",
                    "import sys\nx = sys.argv\ny = sys.orig_argv\n",
                ),
                ("application/b.py", "from sys import argv\nprint(argv)\n"),
                ("infrastructure/inbound/c.py", "import sys\nx = sys.argv\n"),
                ("composition/d.py", "import sys\nx = sys.argv\n"),
                ("__main__.py", "import sys\nx = sys.argv\n"),
                ("tests/test_a.py", "import sys\nx = sys.argv\n"),
            ],
            "python",
            "none",
        );
        assert_eq!(
            found,
            [
                "application/b.py:1,2 (sys.argv) argv",
                "application/b.py:2 (print) terminal",
                "domain/a.py:2,3 (sys.argv, sys.orig_argv) argv",
            ]
        );
    }

    #[test]
    fn a_module_used_as_a_value_a_star_import_and_what_runs_unread_code_fail() {
        let source = "\
import os
import importlib
a = getattr(os, 'system')
b = os
c = vars(os)
d = eval('1')
exec('x')
importlib.import_module(name)
__import__(x)
from time import *
from datetime import *
from random import *
from typing import *
from os import *
";
        assert_eq!(
            says_each(source),
            [
                "3 os",
                "4 os",
                "5 os",
                "6 eval",
                "7 exec",
                "8 importlib.import_module",
                "9 __import__",
                "10 time",
                "11 datetime",
                "12 random",
            ]
        );
        // What is called by its name is judged by it, and a module the file binds is not the module
        assert_eq!(
            says("import os\ndef f(os):\n    return check(os)\nx = os.fspath('a')\n"),
            nothing()
        );
    }

    #[test]
    fn a_finding_of_a_group_says_what_to_do_and_names_the_entry() {
        let tree = Fake::new(&[
            ("domain/a.py", "import time\nx = time.time()\n"),
            (
                "presentation/models/m.py",
                "import uuid\nx = uuid.uuid4()\n",
            ),
        ]);
        let found = problems(&tree, &Readers, &declared("python", "atomic")).unwrap();
        let details: Vec<&str> = found.forbidden.iter().map(|f| f.detail.as_str()).collect();
        assert_eq!(
            details,
            [
                "domain/a.py:2: pass the time now in as an argument, or take it from a port in protocol.outbound that \
                 the use case is given (a port may be a callable alias, `Clock = Callable[[], datetime]`): reads the \
                 clock (time.time), which does I/O (entry `clock`)\nx = time.time()",
                "presentation/models/m.py:2: a screen's model does no I/O: it gets the id or the random value from its \
                 page, or through a use case of protocol.inbound it is given: draws on randomness (uuid.uuid4), which \
                 does I/O (entry `random`)\nx = uuid.uuid4()",
            ]
        );
    }

    #[test]
    fn a_method_of_a_path_is_judged_on_any_receiver_unless_the_project_defines_one() {
        let files = [
            (
                "domain/a.py",
                "\
def f(p, repo):
    p.read_text()
    p.exists()
    p.exists(1)
    repo.mkdir('x')
    p.open('w')
    p.open()
    p.stat()
    p.mkdir()
",
            ),
            (
                "infrastructure/store.py",
                "class Store:\n    def mkdir(self, name): ...\n    def stat(self): ...\n    def close(self): ...\n",
            ),
        ];
        let found = judged(&files, "python", "none");
        assert_eq!(
            found,
            [
                "domain/a.py:2 read_text",
                "domain/a.py:3 exists",
                // `open('w')` and `open()` with no argument: one entry, both lines
                "domain/a.py:6,7 open",
                "domain/a.py:9 mkdir",
            ]
        );
        let tree = Fake::new(&files);
        let judged = problems(&tree, &Readers, &declared("python", "none")).unwrap();
        assert_eq!(
            judged.excluded.line().as_deref(),
            Some(
                "I/O net: left out, as the project defines a method of the same name and number of parameters: \
                 mkdir(1), stat(0)"
            )
        );
        // Another file of the project defines it too: a test, a file in `unchecked`, a class in a layer
        for place in ["tests/helpers.py", "domain/b.py", "composition/c.py"] {
            let found = judged_with(
                place,
                "class Fake:\n    def exists(self): ...\n    def read_text(self, a, b): ...\n",
            );
            assert_eq!(
                found,
                [
                    "domain/a.py:2 read_text",
                    "domain/a.py:5,9 mkdir",
                    "domain/a.py:6,7 open",
                    "domain/a.py:8 stat",
                ],
                "{place}"
            );
        }
    }

    /// The findings of the method net's file with one file more that defines a method.
    fn judged_with(place: &str, source: &str) -> Vec<String> {
        judged(
            &[
                (
                    "domain/a.py",
                    "def f(p, repo):\n    p.read_text()\n    p.exists()\n    p.exists(1)\n    repo.mkdir('x')\n    \
                     p.open('w')\n    p.open()\n    p.stat()\n    p.mkdir()\n",
                ),
                (place, source),
            ],
            "python",
            "none",
        )
    }

    #[test]
    fn a_method_a_module_judges_is_not_judged_again_by_its_name() {
        let source = "import os\nimport shutil\nos.mkdir('x')\nshutil.rmtree('y')\n";
        assert_eq!(
            says_each(source),
            ["2 shutil", "3 os.mkdir", "4 (rmtree) shutil"]
        );
    }

    #[test]
    fn the_free_layers_and_the_tests_do_all_of_it() {
        let source = "\
import os, sys, time, random, uuid, logging
print(os.getcwd(), sys.argv, time.time(), random.random(), uuid.uuid4())
logging.basicConfig()
p.read_text()
eval('1')
from time import *
";
        let found = judged(
            &[
                ("infrastructure/outbound/a.py", source),
                ("composition/b.py", source),
                ("__main__.py", source),
                ("tests/test_a.py", source),
            ],
            "python",
            "none",
        );
        assert!(found.is_empty(), "{found:?}");
        // And the screens of a project with a UI are judged in `presentation` and not in `ui`
        let found = judged(
            &[
                ("ui/pages/home.py", "import time\nx = time.time()\n"),
                ("presentation/models/m.py", "import time\nx = time.time()\n"),
            ],
            "python",
            "atomic",
        );
        assert_eq!(found, ["presentation/models/m.py:2 (time.time) clock"]);
    }

    #[test]
    fn a_rust_method_the_net_judges_is_left_out_by_a_definition_in_any_file_of_the_project() {
        let files = [
            ("crates/domain/Cargo.toml", "[package]\nname = \"domain\"\n"),
            (
                "crates/domain/src/lib.rs",
                "pub fn f(p: &Path, s: &S) {\n    p.exists();\n    s.mkdir_all();\n    s.read_dir(p);\n    p.read_dir();\n}\n",
            ),
            (
                "crates/domain/tests/fake.rs",
                "struct F;\nimpl F { fn exists(&self) -> bool { true } fn read_dir(&self, p: &str) {} }\n",
            ),
        ];
        let tree = Fake::new(&files);
        let judged = problems(&tree, &Readers, &declared("rust", "none")).unwrap();
        // `exists()` and `read_dir(p)` are the project's; `read_dir()` takes another number of parameters
        let lines: Vec<&str> = judged
            .forbidden
            .iter()
            .map(|f| f.detail.split(':').nth(1).unwrap())
            .collect();
        assert_eq!(lines, ["5"]);
        assert_eq!(
            judged.excluded.line().as_deref(),
            Some(
                "I/O net: left out, as the project defines a method of the same name and number of parameters: \
                 exists(0), read_dir(1)"
            )
        );
    }

    /// The findings and the problems of a project of `stack` with the UI `ui` and `declaration` after its `ui`,
    /// over `files`: each finding as `file:line package (the imports of it the line holds)`.
    fn allowing(
        stack: &str,
        ui: &str,
        declaration: &str,
        files: &[(&str, &str)],
    ) -> (Vec<String>, Vec<String>) {
        let text = format!("stack = \"{stack}\"\nareas = []\nui_design = \"{ui}\"\n{declaration}");
        let declared = Declared::new(domain::declaration::parse_declaration(&text).unwrap())
            .unwrap_or_else(|e| panic!("{e:#?}"));
        let found = problems(&Fake::new(files), &Readers, &declared).unwrap();
        let said = found
            .forbidden
            .iter()
            .map(|f| {
                let names = match &f.rule {
                    Rule::InnerIo { names } => names.join(", "),
                    Rule::Direction
                    | Rule::RawHtml
                    | Rule::RawType
                    | Rule::ValidatedType
                    | Rule::Copy(_) => String::new(),
                };
                format!(
                    "{}:{} {} ({names})",
                    f.file,
                    f.detail.split(':').nth(1).unwrap_or_default(),
                    f.import
                )
            })
            .collect();
        (said, found.problems)
    }

    const PYPROJECT: &str = "[project]\nname = \"shop\"\ndependencies = [\"pydantic\", \"attrs\", \"requests\", \
                             \"python-dotenv\"]\n";

    #[test]
    fn a_package_imported_on_several_lines_is_one_finding_of_the_file_and_the_package() {
        let (found, problems) = allowing(
            "python",
            "none",
            "",
            &[
                ("pyproject.toml", PYPROJECT),
                (
                    "domain/a.py",
                    "import requests\nimport attrs\nfrom requests import get\n\n\ndef f():\n    import requests.adapters\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            found,
            [
                "domain/a.py:1 requests (requests, requests.adapters, requests.get)",
                "domain/a.py:2 attrs (attrs)",
            ]
        );
        let tree = Fake::new(&[
            ("pyproject.toml", PYPROJECT),
            (
                "domain/a.py",
                "import requests\nimport attrs\nfrom requests import get\n",
            ),
        ]);
        let declared = Declared::new(
            domain::declaration::parse_declaration(
                "stack = \"python\"\nareas = []\nui_design = \"none\"\n",
            )
            .unwrap(),
        )
        .unwrap();
        let judged = texts_of(&tree, &declared);
        assert_eq!(judged.len(), 2, "{judged:?}");
        assert!(
            judged[0].ends_with(", on lines 1, 3\nimport requests"),
            "{}",
            judged[0]
        );
        assert!(!judged[1].contains("on lines"), "{}", judged[1]);
    }

    /// The findings of a tree as their texts, in the order they are printed
    fn texts_of(tree: &Fake, declared: &Declared) -> Vec<String> {
        problems(tree, &Readers, declared)
            .unwrap()
            .forbidden
            .into_iter()
            .map(|f| f.detail)
            .collect()
    }

    #[test]
    fn the_lines_of_an_entry_are_one_finding_and_an_approval_of_the_entry_matches_it() {
        use domain::approvals::{Approved, Kept, shown_all, sort};
        let source =
            "import time\nprint('a')\nx = time.time()\nprint('b')\ny = time.time()\nprint('c')\n";
        let tree = Fake::new(&[("domain/a.py", source)]);
        let found = problems(&tree, &Readers, &declared("python", "none"))
            .unwrap()
            .forbidden;
        // Two entries in the file, however many lines each is on, in the order of their first lines
        assert_eq!(found.len(), 2, "{found:?}");
        let imports: Vec<&str> = found.iter().map(|f| f.import.as_str()).collect();
        assert_eq!(imports, ["terminal", "clock"]);
        assert!(
            found[0].detail.starts_with("domain/a.py:2: ")
                && found[0].detail.ends_with(
                    "uses the terminal or opens a file (print), which does I/O (entry `terminal`), on lines 2, 4, 6\nprint('a')"
                ),
            "{}",
            found[0].detail
        );
        assert!(
            found[1].detail.ends_with(
                "reads the clock (time.time), which does I/O (entry `clock`), on lines 3, 5\nx = time.time()"
            ),
            "{}",
            found[1].detail
        );
        // The approval is made for the file and the entry as it was: it approves the one finding of the entry, and
        // prints the names the file uses under it
        let kept = |import: &str| Kept {
            from: "domain/a.py".into(),
            import: import.into(),
            reason: "the framework asks for it".into(),
            approved: Approved {
                by: "someone".into(),
                at: "2026-11-17T09:00:00+09:00".into(),
            },
        };
        let entries = [kept("terminal")];
        let sorted = sort(&found, &entries);
        assert_eq!(sorted.approved.len(), 1);
        assert_eq!(sorted.forbidden.len(), 1);
        assert_eq!(sorted.forbidden[0].import, "clock");
        assert!(sorted.stale.is_empty());
        assert!(
            shown_all(&sorted)[0].ends_with("; now used: print"),
            "{:?}",
            shown_all(&sorted)
        );
        // An entry for a file that does the act on one line only is just as stale or not as before
        let tree = Fake::new(&[("domain/a.py", "print('a')\n")]);
        let found = problems(&tree, &Readers, &declared("python", "none"))
            .unwrap()
            .forbidden;
        assert_eq!(found.len(), 1);
        assert!(!found[0].detail.contains("on lines"));
        assert_eq!(sort(&found, &entries).approved.len(), 1);
    }

    #[test]
    fn a_python_package_is_judged_by_the_layer_or_level_that_may_import_it() {
        let (found, problems) = allowing(
            "python",
            "atomic",
            "[dependencies]\nimports = { dotenv = \"python-dotenv\" }\nallowed = { domain = [\"Pydantic\"], \
             application = [\"attrs\"], presentation = [\"python_dotenv\"], \"presentation.models\" = [\"requests\"] }\n",
            &[
                ("pyproject.toml", PYPROJECT),
                (
                    "domain/a.py",
                    "import pydantic\nimport attrs\nimport requests\nimport os\n",
                ),
                (
                    "application/b.py",
                    "from attrs import define\nimport pydantic\nfrom domain import a\n",
                ),
                (
                    "presentation/models/m.py",
                    "import requests\nfrom dotenv import load_dotenv\nimport attrs\n",
                ),
                (
                    "presentation/display/d.py",
                    "import requests\nfrom dotenv import load_dotenv\n",
                ),
                // Not judged: the layers that do the I/O, wire and draw, the entry file and a test
                ("infrastructure/outbound/o.py", "import requests\n"),
                ("composition/c.py", "import requests\n"),
                ("ui/pages/p.py", "import requests\n"),
                ("__main__.py", "import requests\n"),
                ("tests/test_a.py", "import requests\n"),
            ],
        );
        // The name is PEP 503's, an import name is of the distribution `imports` maps it to, a layer's key covers its
        // levels, and a level's key adds to that level alone
        assert_eq!(
            found,
            [
                "application/b.py:2 pydantic (pydantic)",
                "domain/a.py:2 attrs (attrs)",
                "domain/a.py:3 requests (requests)",
                "presentation/display/d.py:1 requests (requests)",
                "presentation/models/m.py:3 attrs (attrs)",
            ]
        );
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn a_unit_adds_its_packages_to_the_projects_for_its_own_code() {
        let two = "[project]\nname = \"x\"\ndependencies = [\"pydantic\", \"attrs\"]\n";
        let (found, problems) = allowing(
            "python",
            "none",
            "[dependencies]\nallowed = { domain = [\"pydantic\"] }\n\n[[unit]]\nname = \"a\"\npath = \"a\"\n\
             allowed = { domain = [\"attrs\"] }\n\n[[unit]]\nname = \"b\"\npath = \"b\"\n",
            &[
                ("a/pyproject.toml", two),
                ("b/pyproject.toml", two),
                ("a/domain/x.py", "import pydantic\nimport attrs\n"),
                ("b/domain/x.py", "import pydantic\nimport attrs\n"),
            ],
        );
        assert_eq!(found, ["b/domain/x.py:2 attrs (attrs)"]);
        assert!(problems.is_empty(), "{problems:?}");
        let message = problems_of(
            "[[unit]]\nname = \"a\"\npath = \"a\"\nallowed = { domain = [\"attrs\"] }\n",
            &[
                ("a/pyproject.toml", two),
                ("a/domain/x.py", "import pydantic\n"),
            ],
        );
        assert_eq!(
            message,
            [
                ".config/rotproof.toml: allowed of unit \"a\" lists attrs for domain, which no file of domain of unit \
              \"a\" imports: take it out, so that the list does not keep what is gone"
            ]
        );
    }

    /// The problems of a Python project without a UI.
    fn problems_of(declaration: &str, files: &[(&str, &str)]) -> Vec<String> {
        allowing("python", "none", declaration, files).1
    }

    #[test]
    fn what_is_allowed_that_no_manifest_lists_or_no_file_imports_is_gone() {
        let (found, problems) = allowing(
            "python",
            "atomic",
            "[dependencies]\nallowed = { domain = [\"pydantic\", \"attrs\", \"ghost\"], \"presentation.models\" = \
             [\"requests\"] }\n",
            &[
                ("pyproject.toml", PYPROJECT),
                ("domain/a.py", "import pydantic\n"),
                ("presentation/display/d.py", "import requests\n"),
            ],
        );
        assert_eq!(found, ["presentation/display/d.py:1 requests (requests)"]);
        let lead = ".config/rotproof.toml: allowed under [dependencies] lists";
        assert_eq!(
            problems,
            [
                format!(
                    "{lead} attrs for domain, which no file of domain imports: take it out, so that the list does not keep what is gone"
                ),
                format!(
                    "{lead} ghost for domain, which no manifest of the project lists as a dependency: take it out"
                ),
                format!(
                    "{lead} requests for presentation.models, which no file of presentation.models imports: take it out, so that the list does not keep what is gone"
                ),
            ]
        );
        // No manifest read: what is listed is not known, and only what no file imports is gone
        let (found, problems) = allowing(
            "python",
            "none",
            "[dependencies]\nallowed = { domain = [\"pydantic\", \"attrs\"] }\n",
            &[("domain/a.py", "import pydantic\nimport requests\n")],
        );
        assert_eq!(found, ["domain/a.py:2 requests (requests)"]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("lists attrs for domain, which no file of domain imports"));
    }

    #[test]
    fn the_typescript_layout_allows_react_in_the_models_and_a_package_is_its_name_whatever_its_subpath()
     {
        let (found, problems) = allowing(
            "typescript",
            "atomic",
            "[dependencies]\nallowed = { domain = [\"zod\"], \"presentation.models\" = [\"zustand\"] }\n",
            &[
                (
                    "package.json",
                    "{\"name\":\"shop\",\"dependencies\":{\"react\":\"1\",\"react-dom\":\"1\",\"zod\":\"1\",\"zustand\":\"1\",\
                     \"lodash\":\"1\"}}",
                ),
                (
                    "src/domain/a.ts",
                    "import { z } from 'zod/v4';\nimport _ from 'lodash';\nimport React from 'react';\nimport path from 'node:path';\n",
                ),
                (
                    "src/presentation/models/m.ts",
                    "import { useState } from 'react';\nimport create from 'zustand';\nimport { createRoot } from \
                     'react-dom/client';\nimport { z } from 'zod';\nimport { useRef } from 'react/jsx-runtime';\n",
                ),
                (
                    "src/presentation/display/d.ts",
                    "import { useState } from 'react';\n",
                ),
                // A test, a layer that does the I/O, the view and the entry file are not judged
                ("src/domain/a.test.ts", "import _ from 'lodash';\n"),
                (
                    "src/infrastructure/outbound/o.ts",
                    "import _ from 'lodash';\n",
                ),
                (
                    "src/ui/pages/p.tsx",
                    "import { createRoot } from 'react-dom/client';\n",
                ),
                (
                    "src/main.tsx",
                    "import { createRoot } from 'react-dom/client';\n",
                ),
            ],
        );
        assert_eq!(
            found,
            [
                "src/domain/a.ts:2 lodash (lodash)",
                "src/domain/a.ts:3 react (react)",
                "src/presentation/display/d.ts:1 react (react)",
                "src/presentation/models/m.ts:3 react-dom (react-dom/client)",
                "src/presentation/models/m.ts:4 zod (zod)",
            ]
        );
        // `react` is the layout's and is no name of the declaration, so it is never gone
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn a_finding_for_a_package_says_what_to_do_and_names_the_place() {
        let tree = Fake::new(&[
            ("pyproject.toml", PYPROJECT),
            ("domain/a.py", "import os\nfrom requests import get, post\n"),
        ]);
        let found = problems(&tree, &Readers, &declared("python", "none")).unwrap();
        let [one] = &found.forbidden[..] else {
            panic!("{:?}", found.forbidden);
        };
        assert_eq!(
            one.detail,
            "domain/a.py:2: move the code that needs the package to infrastructure, behind a port the use case is \
             given, or, when the package does no I/O, ask the person whether to allow it for domain (allowed under \
             [dependencies] in .config/rotproof.toml; an agent never adds it to pass the check): imports \
             requests.get, requests.post, of the package requests, which domain may not import\n\
             from requests import get, post"
        );
        // Approved by the file and the package, with the imports it holds said
        assert_eq!(
            (one.file.as_str(), one.import.as_str()),
            ("domain/a.py", "requests")
        );
        assert_eq!(
            one.rule,
            Rule::InnerIo {
                names: vec!["requests.get".into(), "requests.post".into()]
            }
        );
    }

    #[test]
    fn a_rust_crate_is_judged_by_its_own_manifest_and_names_no_package_of_a_list() {
        let (found, problems) = allowing(
            "rust",
            "none",
            "",
            &[
                (
                    "crates/domain/Cargo.toml",
                    "[package]\nname = \"domain\"\n\n[dependencies]\nserde = \"1\"\n",
                ),
                (
                    "crates/domain/src/lib.rs",
                    "use serde::Serialize;\npub struct A;\n",
                ),
            ],
        );
        assert!(
            found.is_empty() && problems.is_empty(),
            "{found:?} {problems:?}"
        );
    }
}
