//! The dependencies check of a TypeScript project: what each `package.json` lists, against what the source files of its
//! unit import.
//!
//! The files are those the direction check reads: every source file in a layer, and the entry files; and the tests, the
//! files that the layout names as such (`*.test.*`, `__tests__/`), wherever they sit in the unit's `path`. A test uses
//! `devDependencies` and the code of a layer does not, and a unit below the root of the project may use those of the
//! project's own `package.json` too, which npm hoists to every package. An import is one of
//!
//! - **a file of the project**: a relative path, one from the root, an alias of `paths` or a module under a `baseUrl`:
//!   nothing is needed;
//! - **a unit's package**: a specifier that starts with the `name` of the `package.json` at another unit's root, which
//!   the importer's manifest lists by that name (`"@shop/kernel": "workspace:*"`);
//! - **a builtin of Node**, a path or a scheme: nothing is needed. A name Node reads as a builtin without `node:`
//!   (`fs`, `buffer`) is a package when the manifest lists one of that name;
//! - **a package**: `lodash/fp` is `lodash`, and `@shop/kernel/utils` is `@shop/kernel`.
//!
//! A subpath import (`#name`) is what the `imports` of the nearest `package.json` map it to: a file of the project, or
//! a package, read as above by its name. One they do not map needs nothing: the direction check fails it.
//!
//! A unit whose root holds no `package.json` is not compared with one.

use std::collections::BTreeMap;
use std::io;

use super::{
    Ask, Collected, ManifestsRead, Needs, Use, by_manifest, counted_for, judge_manifest, listing,
    manifest_of, only_moving, read_listings, without_import,
};
use crate::code::{lands, stands_for};
use crate::direction::layer_files;
use crate::direction::typescript::packages_beside;
use crate::tree::{code_files, entry_files, read_code};
use domain::code::is_source;
use domain::declaration::Declared;
use domain::dependencies::typescript::{Specifier, specifier};
use domain::dependencies::{Dep, Kind, Listing};
use domain::landing::{Aliases, Package, Reach};
use domain::layers::{Language, Layout, Place, table};
use domain::owners::{owner, sharing};
use domain::paths::{join, within};
use domain::units::{Unit, package_roots};
use protocol::outbound::{Parsers, Tree};

/// Where an import is looked up, and what it is.
struct Imports<'a> {
    tree: &'a dyn Tree,
    parsers: &'a dyn Parsers,
    units: &'a [Unit],
    /// The packages of this part's units, whose aliases also say where a path lands
    aliases: Aliases,
    /// Those of the parts beside it, which no path of this part leads to
    beside: Vec<Aliases>,
}

impl Imports<'_> {
    /// What an import needs, from the file at `path` that counts for the manifest in `directory` (`None` for a file
    /// under no unit's manifest): where it lands says what it is, as the direction check reads it.
    fn needs(&self, listing: &Listing, directory: Option<&str>, path: &str, from: &str) -> Needs {
        let Imports {
            tree,
            units,
            ref aliases,
            ref beside,
            ..
        } = *self;
        let of = |package: &Package, target: Option<&str>| {
            if Some(package.root.as_str()) == directory {
                return Needs::Nothing;
            }
            // The unit the message names: the one the import lands in, else the one unit of the package. A package that
            // units share is named by its own name when the import lands in none of them: no order of the units may
            // pick one
            let unit = target
                .and_then(|target| owner(units, target))
                .filter(|unit| unit.manifest_dir() == package.root)
                .or_else(|| match sharing(units, &package.root)[..] {
                    [unit] => Some(unit),
                    _ => None,
                })
                .filter(|unit| unit.declared);
            let name = unit.map_or_else(|| package.name.clone(), |unit| unit.name.clone());
            Needs::Unit(package.name.clone(), name)
        };
        let reach = lands(tree, aliases, path, from);
        // A `#name` that the `imports` of a `package.json` map to a package is an import of that package, by its name
        let named = stands_for(tree, aliases, path, from);
        let from = named.as_deref().unwrap_or(from);
        match reach {
            // What lands in a unit's directory through its name is its package; a path, an alias and a `baseUrl` land
            // there too, and are no package
            Reach::At(Some(target)) => match aliases.package_of(from) {
                Some((package, _)) if package.root.is_empty() || within(&target, &package.root) => {
                    of(package, Some(target.as_str()))
                }
                _ => Needs::Nothing,
            },
            Reach::At(None) => {
                // The package of a unit of another part is code of that part, whatever it exports: none is needed for
                // it, and a dependency the manifest lists by its name is used by it
                if let Some((package, _)) = beside.iter().find_map(|other| other.package_of(from)) {
                    return Needs::Beside(package.name.clone());
                }
                match specifier(from) {
                    Specifier::Neither => Needs::Nothing,
                    Specifier::Bare(name) if listing.find(&name, &ALL).is_none() => Needs::Nothing,
                    Specifier::Bare(name) | Specifier::Package(name) => Needs::Package(name, None),
                }
            }
            // The package is a unit's, and the direction check says what is wrong with the subpath
            Reach::Unlisted { .. } | Reach::Missing { .. } => aliases
                .package_of(from)
                .map_or(Needs::Nothing, |(package, _)| of(package, None)),
            // A `#name` the `imports` do not map is the direction check's problem, and names no package
            Reach::Unmapped { .. } => Needs::Nothing,
        }
    }

    /// Each import of the file at `path`, which counts for the manifest in `directory` that lists `listing`: its line,
    /// its specifier and what it needs. None of a file that cannot be read.
    fn of_file(
        &self,
        path: &str,
        listing: &Listing,
        directory: Option<&str>,
    ) -> io::Result<Vec<(usize, String, Needs)>> {
        let Some(source) = read_code(self.tree, path, "imports", &mut Vec::new())? else {
            return Ok(Vec::new());
        };
        Ok(self
            .parsers
            .typescript(&source, path)
            .imports
            .into_iter()
            .map(|(line, import)| {
                let needed = self.needs(listing, directory, path, &import.specifier);
                (line, import.specifier, needed)
            })
            .collect())
    }
}

/// Every kind of dependency, for a name that is listed at all.
const ALL: [Kind; 3] = [Kind::Runtime, Kind::Optional, Kind::Development];

/// The dependencies check of a TypeScript project, into `found`.
pub(super) fn typescript(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    layout: &Layout,
    places: &[&Place],
    ask: Ask,
    found: &mut Vec<String>,
) -> io::Result<ManifestsRead> {
    let units = &declared.units;
    let listings = read_listings(tree, parsers, layout, units, found)?;
    let root_manifest = join(&declared.home, &layout.manifest);
    let root = root_listing(tree, parsers, declared, &root_manifest, &listings, found)?;
    let roots = package_roots(units);
    let aliases = parsers.typescript_aliases(tree, &declared.home, &roots)?;
    let beside = packages_beside(tree, parsers, declared)?;
    let imports = Imports {
        tree,
        parsers,
        units,
        aliases,
        beside,
    };
    // The files that are moving, for the packages they import alone: no manifest is compared with them, as none is with
    // the code outside the layers
    let moving = match ask {
        Ask::Moving(moving) => {
            return Ok(only_moving(moved(layout, &imports, &listings, moving)?));
        }
        Ask::Whole(moving) => moving,
    };
    let mut collected = Collected {
        moved_by: by_manifest(moved(layout, &imports, &listings, moving)?),
        ..Collected::default()
    };
    // A unit without a manifest lists nothing, so a name Node also has as a builtin (`fs`) is Node's
    let nothing = Listing::default();
    let files = files(tree, declared, layout, places)?;
    for (path, unit_name) in files.iter().filter(|(path, _)| is_source(path)) {
        let Some(unit) = units.iter().find(|unit| unit.name == *unit_name) else {
            continue;
        };
        let manifest = manifest_of(layout, unit);
        let own = listings.get(&manifest).unwrap_or(&nothing);
        let test = layout.is_test_file(path);
        for (line, specifier, needed) in imports.of_file(path, own, Some(unit.manifest_dir()))? {
            collected.take(&manifest, needed, path, line, specifier, test);
        }
    }
    let without = without_import(declared, Language::TypeScript);
    let mut read = ManifestsRead {
        packages: collected.packages,
        ..ManifestsRead::default()
    };
    for (manifest, own) in &listings {
        read.add_listing(own);
        let judged = match root.as_ref().filter(|_| *manifest != root_manifest) {
            Some(root) => with_root_dev(own, root),
            None => own.clone(),
        };
        for problem in judge_manifest(
            Language::TypeScript,
            manifest,
            &judged,
            &collected.uses,
            &collected.moved_by,
            &without,
        ) {
            found.push(problem.said(Language::TypeScript, manifest, None));
        }
    }
    // What the project's own manifest lists is usable in every package of a workspace, hoisted
    if let Some(root) = &root {
        read.listed
            .extend(root.deps.iter().map(|dep| dep.name.clone()));
    }
    read.listings = listings;
    if let Some(root) = root {
        read.listings.entry(root_manifest).or_insert(root);
    }
    Ok(read)
}

/// The project's own manifest, at `manifest`, whose development dependencies every package of a workspace may use:
/// taken from `listings` when it is a unit's, and read when a unit's manifest is another.
fn root_listing(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    manifest: &str,
    listings: &BTreeMap<String, Listing>,
    found: &mut Vec<String>,
) -> io::Result<Option<Listing>> {
    Ok(match listings.get(manifest) {
        Some(root) => Some(root.clone()),
        None if declared
            .units
            .iter()
            .any(|unit| unit.manifest_dir() != declared.home) =>
        {
            listing(tree, parsers, Language::TypeScript, manifest, found)?
        }
        None => None,
    })
}

/// The files the check reads, each with the name of the unit it counts in: the code of the layers and the entry files,
/// then the tests.
fn files(
    tree: &dyn Tree,
    declared: &Declared,
    layout: &Layout,
    places: &[&Place],
) -> io::Result<Vec<(String, String)>> {
    let units = &declared.units;
    let entries = declared.entries(&table());
    let mut files: Vec<(String, String)> = layer_files(
        tree,
        layout,
        places,
        entry_files(tree, &entries),
        str::to_string,
    )?
    .into_iter()
    .map(|(path, place)| (path, place.unit.name.clone()))
    .collect();
    // The tests that sit in no layer (`src/helpers.test.ts`) are read as tests too, in the unit that holds their path
    // closest: no check but this one reads them, since structure and direction leave a test alone
    for unit in units {
        for path in code_files(tree, &unit.path, is_source)? {
            let held = units
                .iter()
                .filter(|other| within(&path, &other.path))
                .max_by_key(|other| other.path.len());
            if layout.is_test_file(&path)
                && held.is_some_and(|held| held.name == unit.name)
                && !declared.is_not_checked(&path)
                && !files.iter().any(|(read, _)| *read == path)
            {
                files.push((path, unit.name.clone()));
            }
        }
    }
    Ok(files)
}

/// Every import of a package, or of another unit's package, in the files `moving`, each with the manifest the file
/// counts for ([`counted_for`]).
fn moved(
    layout: &Layout,
    imports: &Imports,
    listings: &BTreeMap<String, Listing>,
    moving: &[String],
) -> io::Result<Vec<(String, Use)>> {
    let nothing = Listing::default();
    let mut moved = Vec::new();
    for path in moving.iter().filter(|path| is_source(path)) {
        let (directory, manifest) = counted_for(layout, imports.units, path);
        let own = listings.get(&manifest).unwrap_or(&nothing);
        for (line, specifier, needed) in imports.of_file(path, own, directory)? {
            if let Some((used, _)) = needed.used(path, line, specifier, false) {
                moved.push((manifest.clone(), used));
            }
        }
    }
    Ok(moved)
}

/// `own` with what the root's manifest `root` lists that it does not, as development dependencies on no line of it:
/// npm hoists those of the root to every package.
fn with_root_dev(own: &Listing, root: &Listing) -> Listing {
    let mut with = own.clone();
    with.deps.extend(
        root.deps
            .iter()
            .filter(|dep| own.find(&dep.name, &ALL).is_none())
            .map(|dep| Dep {
                kind: Kind::Development,
                line: 0,
                ..dep.clone()
            }),
    );
    with
}

#[cfg(test)]
mod tests {
    use super::super::problems;
    use crate::tree::fake::Fake;
    use domain::declaration::{Declared, parse_declaration};
    use infrastructure::outbound::readers::Readers;

    /// What the dependencies check finds in a TypeScript project declared as `declaration` (the fields after `ui`),
    /// over `files`.
    fn check(declaration: &str, files: &[(&str, &str)]) -> Vec<String> {
        let text = format!(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n{declaration}"
        );
        let declared =
            Declared::new(parse_declaration(&text).unwrap()).unwrap_or_else(|e| panic!("{e:#?}"));
        problems(&Fake::new(files), &Readers, &declared).unwrap()
    }

    const ONE: [(&str, &str); 2] = [
        ("src/domain/index.ts", ""),
        ("src/application/index.ts", ""),
    ];

    fn with<'a>(files: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
        let mut all = ONE.to_vec();
        all.extend_from_slice(files);
        all
    }

    const PACKAGE: &str = "{\n  \"name\": \"shop\",\n  \"dependencies\": {\n    \"react\": \"^18\",\n    \"lodash\": \"^4\"\n  \
                           },\n  \"devDependencies\": {\n    \"vitest\": \"^2\",\n    \"@types/node\": \"^22\"\n  }\n}\n";

    #[test]
    fn a_manifest_that_agrees_with_the_imports_passes() {
        let found = check(
            "",
            &with(&[
                ("package.json", PACKAGE),
                (
                    "src/application/a.ts",
                    "import { x } from \"./b\";\nimport fp from \"lodash/fp\";\nimport * as fs from \"node:fs\";\n\
                     import path from \"path\";\nimport React from \"react\";\nimport { y } from \"../domain\";\n",
                ),
                ("src/application/b.ts", "export const x = 1;\n"),
                (
                    "src/application/b.test.ts",
                    "import { test } from \"vitest\";\nimport { x } from \"./b\";\n",
                ),
            ]),
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_package_only_tests_import_is_said_to_belong_in_dev_dependencies() {
        let found = check(
            "",
            &with(&[
                ("package.json", PACKAGE),
                (
                    "src/application/a.test.ts",
                    "import { test } from \"vitest\";\nimport z from \"zod\";\n",
                ),
            ]),
        );
        let said = found
            .iter()
            .find(|said| said.contains("imports zod"))
            .unwrap_or_else(|| panic!("{found:#?}"));
        assert!(said.ends_with(": add it to devDependencies"), "{found:#?}");
    }

    #[test]
    fn a_package_imported_and_not_listed_is_missing_and_one_listed_and_not_imported_is_unused() {
        let found = check(
            "",
            &with(&[
                ("package.json", PACKAGE),
                (
                    "src/application/a.ts",
                    "import React from \"react\";\nimport z from \"zod\";\nimport { a } from \"zod/v4\";\n",
                ),
            ]),
        );
        assert_eq!(found.len(), 2, "{found:#?}");
        assert_eq!(
            found[0],
            "src/application/a.ts:2: imports zod, which needs the package zod, and package.json does not list it \
             (1 more import of it): add it to dependencies"
        );
        assert_eq!(
            found[1],
            "package.json:5: lists the dependency lodash, which no code imports: take it out, or, when the code uses \
             it without importing it, list it in without_import under [dependencies] in .config/rotproof.toml"
        );
    }

    #[test]
    fn a_name_node_has_without_the_prefix_is_a_package_when_the_manifest_lists_one() {
        let package = PACKAGE.replace(
            "\"react\": \"^18\"",
            "\"buffer\": \"^6\", \"react\": \"^18\"",
        );
        let uses = "import { Buffer } from \"buffer\";
import React from \"react\";
import _ from \"lodash\";
";
        let found = check(
            "",
            &with(&[("package.json", &package), ("src/application/a.ts", uses)]),
        );
        assert!(found.is_empty(), "{found:#?}");
        // Imported as Node's own, `buffer` is no use of the one listed
        let builtin = "import fs from \"fs\";
import React from \"react\";
import _ from \"lodash\";
";
        let found = check(
            "",
            &with(&[
                ("package.json", &package),
                ("src/application/a.ts", builtin),
            ]),
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].contains("lists the dependency buffer"),
            "{found:#?}"
        );
    }

    #[test]
    fn a_development_dependency_is_used_by_a_test_alone_and_never_unused_and_types_are_not_imported()
     {
        let uses = "import React from \"react\";\nimport _ from \"lodash\";\n";
        let tests = [
            // By its name, beside the code, in a directory of tests, and in no layer
            ("src/domain/a.test.ts", "import { test } from \"vitest\";\n"),
            (
                "src/domain/b.spec.tsx",
                "import { test } from \"vitest\";\n",
            ),
            (
                "src/domain/__tests__/c.ts",
                "import { test } from \"vitest\";\n",
            ),
            ("src/helper.test.ts", "import { test } from \"vitest\";\n"),
        ];
        let mut files = vec![("package.json", PACKAGE), ("src/domain/a.ts", uses)];
        files.extend(tests);
        let found = check("", &with(&files));
        assert!(found.is_empty(), "{found:#?}");
        // The code of a layer does not: the first import is said, with how many more there are
        let mut files = vec![
            ("package.json", PACKAGE),
            ("src/domain/a.ts", uses),
            (
                "src/domain/b.ts",
                "import { test } from \"vitest\";\nimport { it } from \"vitest\";\n",
            ),
            (
                "src/main.tsx",
                "import { test } from \"vitest\";\nimport { y } from \"./domain\";\n",
            ),
        ];
        files.extend(tests);
        let found = check("", &with(&files));
        assert_eq!(
            found,
            [
                "src/domain/b.ts:1: imports vitest, which package.json:8 lists for development only (2 more imports \
                 of it): the code of a layer uses runtime dependencies only, so move vitest to dependencies, or \
                 import it in a test alone (a file named *.test.* or *.spec.*, or in __tests__/)"
            ]
        );
        // A file outside `src/` is not read: `vite.config.ts` imports what it needs
        let mut files = vec![
            ("package.json", PACKAGE),
            ("src/domain/a.ts", uses),
            (
                "vite.config.ts",
                "import { defineConfig } from \"vitest/config\";\n",
            ),
        ];
        files.extend(tests);
        let found = check("", &with(&files));
        assert!(found.is_empty(), "{found:#?}");
        // A test in a path `unchecked` keeps is not read
        let found = check(
            "unchecked = [\"src/legacy\"]\n",
            &with(&[
                (
                    "package.json",
                    "{ \"name\": \"shop\", \"dependencies\": {} }",
                ),
                ("src/legacy/a.test.ts", "import z from \"zod\";\n"),
            ]),
        );
        assert!(found.is_empty(), "{found:#?}");
        // `@types/*` in dependencies is imported by nothing and is not unused
        let found = check(
            "",
            &with(&[
                (
                    "package.json",
                    "{ \"name\": \"shop\", \"dependencies\": { \"@types/node\": \"^22\" } }",
                ),
                ("src/domain/a.ts", "export const a = 1;\n"),
            ]),
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_dependency_only_the_code_that_is_moving_imports_is_used() {
        const LODASH: &str =
            "{\n  \"name\": \"shop\",\n  \"dependencies\": {\n    \"lodash\": \"^4\"\n  }\n}\n";
        let files = with(&[
            ("package.json", LODASH),
            ("legacy/old.ts", "import fp from \"lodash/fp\";\n"),
        ]);
        let found = check("moving = [\"legacy\"]\n", &files);
        assert!(found.is_empty(), "{found:#?}");
        // The same file not listed in `moving` is code outside the layers, which this check does not read either
        let found = check("", &files);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0]
                .starts_with("package.json:4: lists the dependency lodash, which no code imports"),
            "{found:#?}"
        );
        // Taking the import out of the moving file leaves the dependency unused again
        let found = check(
            "moving = [\"legacy\"]\n",
            &with(&[
                ("package.json", LODASH),
                ("legacy/old.ts", "export const x = 1;\n"),
            ]),
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].contains("lists the dependency lodash"),
            "{found:#?}"
        );
        // `unchecked` is not read at all, so it counts for nothing
        let found = check("unchecked = [\"legacy\"]\n", &files);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].contains("lists the dependency lodash"),
            "{found:#?}"
        );
    }

    #[test]
    fn an_import_by_the_code_that_is_moving_is_judged_by_no_other_rule() {
        let found = check(
            "moving = [\"legacy\"]\n",
            &with(&[
                ("package.json", PACKAGE),
                (
                    "src/application/a.ts",
                    "import React from \"react\";\nimport fp from \"lodash/fp\";\n",
                ),
                // A package the manifest does not list, and one it lists for development only
                (
                    "legacy/old.ts",
                    "import express from \"express\";\nimport { test } from \"vitest\";\n",
                ),
            ]),
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_dependency_the_code_that_is_moving_imports_is_not_one_only_tests_import() {
        const VITEST: &str =
            "{\n  \"name\": \"shop\",\n  \"dependencies\": {\n    \"vitest\": \"^2\"\n  }\n}\n";
        let files = with(&[
            ("package.json", VITEST),
            (
                "src/application/b.test.ts",
                "import { test } from \"vitest\";\n",
            ),
            ("legacy/old.ts", "import { vi } from \"vitest\";\n"),
        ]);
        let found = check("moving = [\"legacy\"]\n", &files);
        assert!(found.is_empty(), "{found:#?}");
        let found = check("", &files);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].contains("only tests import it"), "{found:#?}");
    }

    #[test]
    fn the_code_that_is_moving_counts_for_the_manifest_of_the_unit_that_holds_it() {
        const BILLING: &str =
            "{\n  \"name\": \"billing\",\n  \"dependencies\": {\n    \"lodash\": \"^4\"\n  }\n}\n";
        const CORE: &str =
            "{\n  \"name\": \"core\",\n  \"dependencies\": {\n    \"lodash\": \"^4\"\n  }\n}\n";
        let declaration = "moving = [\"billing/legacy\"]\n\
                           [[unit]]\nname = \"billing\"\npath = \"billing/src\"\nroot = \"billing\"\n\
                           [[unit]]\nname = \"core\"\npath = \"core/src\"\nroot = \"core\"\nshared = true\n";
        let found = check(
            declaration,
            &[
                ("billing/src/domain/index.ts", ""),
                ("billing/src/application/index.ts", ""),
                ("core/src/domain/index.ts", ""),
                ("core/src/application/index.ts", ""),
                ("billing/package.json", BILLING),
                ("core/package.json", CORE),
                // Held by the root of billing, outside the path of its layers
                ("billing/legacy/old.ts", "import fp from \"lodash/fp\";\n"),
            ],
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("core/package.json:4: lists the dependency lodash"),
            "{found:#?}"
        );
    }

    #[test]
    fn a_dependency_listed_in_without_import_counts_as_used() {
        let files = with(&[
            ("package.json", PACKAGE),
            ("src/domain/a.ts", "import React from \"react\";\n"),
        ]);
        assert_eq!(check("", &files).len(), 1);
        let found = check("[dependencies]\nwithout_import = [\"lodash\"]\n", &files);
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_unit_lists_the_packages_of_the_units_it_imports_and_may_use_the_root_dev_dependencies() {
        let declaration = "[[unit]]\nname = \"billing\"\npath = \"packages/billing/src\"\nroot = \"packages/billing\"\n\
                           [[unit]]\nname = \"kernel\"\npath = \"packages/kernel/src\"\nroot = \"packages/kernel\"\nshared = true\n";
        let files = |billing: &'static str| -> Vec<(&'static str, &'static str)> {
            vec![
                (
                    "package.json",
                    "{ \"private\": true, \"devDependencies\": { \"vitest\": \"^2\" } }",
                ),
                (
                    "packages/kernel/package.json",
                    "{ \"name\": \"@shop/kernel\", \"exports\": { \"./domain\": \"./src/domain/index.ts\" } }",
                ),
                ("packages/kernel/src/domain/index.ts", ""),
                ("packages/billing/package.json", billing),
                ("packages/billing/src/domain/index.ts", ""),
                (
                    "packages/billing/src/application/index.ts",
                    "import { m } from \"@shop/kernel/domain\";\nimport x from \"leftpad\";\n",
                ),
                // The root's development dependencies are the tests' of every package
                (
                    "packages/billing/src/application/index.test.ts",
                    "import { test } from \"vitest\";\n",
                ),
            ]
        };
        let found = check(
            declaration,
            &files("{ \"name\": \"@shop/billing\", \"dependencies\": { \"leftpad\": \"1\" } }"),
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(
            found[0],
            "packages/billing/src/application/index.ts:1: imports @shop/kernel/domain, the unit kernel, and \
             packages/billing/package.json does not list its package @shop/kernel: add it to dependencies"
        );
        let found = check(
            declaration,
            &files(
                "{ \"name\": \"@shop/billing\", \"dependencies\": { \"leftpad\": \"1\", \"@shop/kernel\": \"workspace:*\" } }",
            ),
        );
        assert!(found.is_empty(), "{found:#?}");
        // The code of a layer does not use them: the line is the root's, which the finding does not give
        let mut with_code = files(
            "{ \"name\": \"@shop/billing\", \"dependencies\": { \"leftpad\": \"1\", \"@shop/kernel\": \"workspace:*\" } }",
        );
        with_code.push((
            "packages/billing/src/domain/clock.ts",
            "import { vi } from \"vitest\";\n",
        ));
        let found = check(declaration, &with_code);
        assert_eq!(
            found,
            [
                "packages/billing/src/domain/clock.ts:1: imports vitest, which the manifest of the project's root \
                 lists for development only: the code of a layer uses runtime dependencies only, so list vitest in \
                 dependencies of packages/billing/package.json, or import it in a test alone (a file named *.test.* \
                 or *.spec.*, or in __tests__/)"
            ]
        );
    }

    #[test]
    fn a_unit_of_a_package_units_share_is_named_by_where_the_import_lands_whatever_order_declares_them()
     {
        let kernel = "[[unit]]\nname = \"kernel\"\npath = \"packages/kernel/src/kernel\"\nroot = \"packages/kernel\"\nshared = true\n";
        let money = "[[unit]]\nname = \"money\"\npath = \"packages/kernel/src/money\"\nroot = \"packages/kernel\"\nshared = true\n";
        let billing = "[[unit]]\nname = \"billing\"\npath = \"packages/billing/src\"\nroot = \"packages/billing\"\n";
        let files = |import: &'static str| -> Vec<(&'static str, &'static str)> {
            vec![
                (
                    "packages/kernel/package.json",
                    "{ \"name\": \"@shop/kernel\", \"exports\": { \"./domain\": \"./src/kernel/domain/index.ts\", \
                     \"./money\": \"./src/money/domain/index.ts\" } }",
                ),
                ("packages/kernel/src/kernel/domain/index.ts", ""),
                ("packages/kernel/src/money/domain/index.ts", ""),
                (
                    "packages/billing/package.json",
                    "{ \"name\": \"@shop/billing\" }",
                ),
                ("packages/billing/src/domain/index.ts", ""),
                ("packages/billing/src/application/index.ts", import),
            ]
        };
        for declaration in [
            format!("{kernel}{money}{billing}"),
            format!("{money}{kernel}{billing}"),
        ] {
            let found = check(
                &declaration,
                &files("import { m } from \"@shop/kernel/money\";\n"),
            );
            assert_eq!(
                found,
                [
                    "packages/billing/src/application/index.ts:1: imports @shop/kernel/money, the unit money, and \
                  packages/billing/package.json does not list its package @shop/kernel: add it to dependencies"
                ],
                "{declaration}"
            );
            // A subpath the package does not export lands nowhere, and the package is named, not one of its units
            let found = check(
                &declaration,
                &files("import { s } from \"@shop/kernel/secret\";\n"),
            );
            assert_eq!(found.len(), 1, "{declaration}\n{found:#?}");
            assert!(
                found[0].contains("imports @shop/kernel/secret, the unit @shop/kernel, and"),
                "{declaration}\n{found:#?}"
            );
        }
    }

    #[test]
    fn a_manifest_that_cannot_be_read_is_a_finding_and_a_missing_one_is_not() {
        let found = check(
            "",
            &with(&[
                ("package.json", "{ \"name\": "),
                ("src/domain/a.ts", "import z from \"zod\";\n"),
            ]),
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("package.json:1: cannot be read as JSON"),
            "{found:#?}"
        );
        let found = check(
            "",
            &with(&[("src/domain/a.ts", "import z from \"zod\";\n")]),
        );
        assert!(found.is_empty(), "{found:#?}");
    }
}
