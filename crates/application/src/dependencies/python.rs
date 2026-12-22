//! The dependencies check of a Python project: what each `pyproject.toml` lists, against what the code of its units
//! imports.
//!
//! The files are those the direction check reads (every `.py` file in a layer, the entry files and the `__init__.py`
//! of a unit), which count for the manifest of their unit, and the tests: the code files in the paths that are no
//! layers of a unit's directory or of its root (`tests/`), which count for the manifest they are under. An import is
//! one of
//!
//! - **a module of the unit itself**, or of a unit of the same manifest (units that share a root are one package):
//!   nothing is needed;
//! - **a unit of another manifest**: its package, which the importer's manifest lists by the name the unit's manifest
//!   gives (`[project] name`), or by the name of the unit when that has none;
//! - **the standard library**: nothing is needed;
//! - **a module of the project** that is in no layer (a file at the root, `tests/helpers.py`): nothing is needed. It is
//!   one where the direction check finds it in the project (`direction::lookup`, the one lookup both checks share), and
//!   a module it lands in a layer by is judged as above;
//! - **a package**: of the distribution the declaration maps it to (`imports` under `[dependencies]`), or else of the
//!   one named like its first part.
//!
//! A unit whose root holds no `pyproject.toml` is not compared with one.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use super::venv::Venv;
use super::{
    Ask, ManifestsRead, Needs, by_manifest, counted_for, judge_manifest, manifest_of, only_moving,
    read_listings, without_import,
};
use crate::direction::layer_files;
use crate::direction::lookup::{By, Lookup};
use crate::direction::python::{
    at_the_root, beside_module, listed_at, listed_module, package_files,
};
use crate::tree::{Resolver, code_files, entry_files, read_code};
use domain::code::module_parts;
use domain::declaration::{DECLARATION, Declared};
use domain::dependencies::python::{distribution_of, normalize};
use domain::dependencies::{Problem, Use};
use domain::direction::{Landing, landing_of};
use domain::layers::{Language, Layout, Place, table};
use domain::owners::manifest_dir_of;
use domain::paths::{join, parent};
use domain::python_stdlib::is_standard_library;
use domain::units::Unit;
use protocol::outbound::{Parsers, Tree};

/// Where an import is looked up, and what it is.
struct Imports<'a> {
    declared: &'a Declared,
    units: &'a [Unit],
    places: &'a [&'a Place],
    /// Each unit that has a directory to name it, by the name Python imports it as, and the directory that holds it
    imported: BTreeMap<&'a str, &'a str>,
    mapped: &'a BTreeMap<String, String>,
    /// The distribution of each unit, by its name
    distributions: BTreeMap<String, String>,
    /// Where a path lands, each asked once: the same module is imported by many files
    resolver: Resolver<'a>,
    /// Where a module is, as the direction check finds it
    lookup: Lookup<'a>,
}

impl Imports<'_> {
    /// What the code in the file at `file`, which counts for the manifest in the directory `package` (`None` for a file
    /// under no unit's manifest), needs of `module`.
    fn needs(&self, file: &str, package: Option<&str>, module: &[String], relative: bool) -> Needs {
        let Some(first) = module.first() else {
            return Needs::Nothing;
        };
        let found = self.lookup.find(file, module, relative);
        // The package units share, by its name from a file of none of them, is the project's own code, of no unit: it
        // needs nothing, and leaves every layer open to a file that is moving
        if found.by == By::Shared {
            return Needs::Nothing;
        }
        let at = self.resolver.of(&found.path);
        // Code of another part is no package, so none is needed for it: the direction check says it is not imported,
        // once. A manifest that lists the distribution named for it (a path dependency on the part) is not left
        // unused by an import that is approved
        if beside_module(self.declared, &self.imported, module, &at).is_some() {
            return Needs::Beside(distribution_of(module, self.mapped).0);
        }
        if let Some(landing) = landing_of(&at, self.places, self.units) {
            let to = match landing {
                Landing::Place(place) => &place.unit.name,
                Landing::InUnit(unit) => &unit.name,
            };
            // A unit of the manifest the file counts for is its own code: units that share a root are one package
            let own = self
                .units
                .iter()
                .any(|unit| unit.name == *to && Some(unit.manifest_dir()) == package);
            return match self.distributions.get(to) {
                Some(distribution) if !own => Needs::Unit(distribution.clone(), to.clone()),
                _ => Needs::Nothing,
            };
        }
        // Code of the project that lands in no layer is none, and the unit's own code, by the name of its package, is
        // none too: the direction check says that it cannot be judged. Code the declaration lists, where it is found
        // or, outside the part, from the root of the repository, is no package either
        if found.by != By::Nowhere
            || is_standard_library(first)
            || listed_at(self.declared, &at)
            || listed_module(self.declared, module).is_some()
        {
            return Needs::Nothing;
        }
        let (package, mapped) = distribution_of(module, self.mapped);
        Needs::Package(package, (!mapped).then(|| first.clone()))
    }
}

/// A code file the check reads, with the directory of the manifest it counts for and whether it is a test.
struct File {
    path: String,
    package: String,
    test: bool,
}

/// The dependencies check of a Python project, into `found`.
pub(super) fn python(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    layout: &Layout,
    places: &[&Place],
    ask: Ask,
    found: &mut Vec<String>,
) -> io::Result<ManifestsRead> {
    let units = &declared.units;
    let entries = declared.entries(&table());
    let listings = read_listings(tree, parsers, layout, units, found)?;
    let imports = Imports {
        declared,
        units,
        places,
        imported: units.iter().filter_map(Unit::python_import).collect(),
        mapped: &declared.declaration.dependencies.imports,
        distributions: units
            .iter()
            .map(|unit| {
                let named = listings
                    .get(&manifest_of(layout, unit))
                    .and_then(|l| l.name.clone());
                (
                    unit.name.clone(),
                    named.unwrap_or_else(|| normalize(&unit.name)),
                )
            })
            .collect(),
        resolver: Resolver::new(tree),
        lookup: Lookup::read(tree, parsers, declared, layout)?,
    };
    // The files that are moving, for the packages they import alone: no manifest is compared with them, as none is with
    // the code outside the layers
    let moving = match ask {
        Ask::Moving(moving) => {
            return Ok(only_moving(moved(
                tree, parsers, layout, units, &imports, moving,
            )?));
        }
        Ask::Whole(moving) => moving,
    };
    let mut moved_by = by_manifest(moved(tree, parsers, layout, units, &imports, moving)?);
    let mut files: Vec<File> = Vec::new();
    let package_files = package_files(tree, layout, &table(), units)?;
    let others = entry_files(tree, &entries).into_iter().chain(
        package_files
            .iter()
            .map(|(path, place)| (path.clone(), place)),
    );
    let code = layer_files(tree, layout, places, others, |path| {
        module_parts(path).join("/")
    })?;
    // The code of a layer, an entry file and a unit's `__init__.py` count for the manifest of their unit
    files.extend(code.into_iter().filter_map(|(path, place)| {
        let unit = units.iter().find(|unit| unit.name == place.unit.name)?;
        Some(File {
            path,
            package: unit.manifest_dir().to_string(),
            test: false,
        })
    }));
    // The tests, in the paths that are no layers of a unit's directory or its root, count for the manifest they are
    // under, whichever unit's directory names them, and are read in the order of their paths
    let directories: BTreeSet<String> = units
        .iter()
        .flat_map(|unit| {
            [
                layout.not_layers_in(&unit.path),
                layout.not_layers_in(&unit.root),
            ]
        })
        .flatten()
        .collect();
    for directory in directories {
        for path in code_files(tree, &directory, |name| layout.is_code(name))? {
            // Every directory read is under the root of a unit, which is the directory of a manifest
            let Some(package) = manifest_dir_of(units, &path) else {
                continue;
            };
            if !declared.is_not_checked(&path) && !files.iter().any(|file| file.path == path) {
                files.push(File {
                    package: package.to_string(),
                    path,
                    test: true,
                });
            }
        }
    }
    let mut uses: BTreeMap<String, Vec<Use>> = BTreeMap::new();
    // Every import of a package, whether or not the unit has a manifest to compare it with
    let mut packages: Vec<Use> = Vec::new();
    // The first part of the import of each package that is taken to be of the distribution named like it
    let mut guesses: BTreeMap<(String, String), String> = BTreeMap::new();
    for file in &files {
        let manifest = join(&file.package, &layout.manifest);
        let Some(source) = read_code(tree, &file.path, "imports", &mut Vec::new())? else {
            continue;
        };
        let read = parsers.python(&source, declared.in_project(&file.path));
        for ((line, module), form) in read.imports.into_iter().zip(&read.forms) {
            let needed = imports.needs(&file.path, Some(&file.package), &module, form.relative);
            // Counted with what the code that is moving imports: a use of a dependency the manifest lists, and no
            // package the manifest must list
            if let Some(credit) = needed.credit(&file.path, line, module.join("."), file.test) {
                moved_by.entry(manifest.clone()).or_default().push(credit);
                continue;
            }
            let Some((used, guess)) = needed.used(&file.path, line, module.join("."), file.test)
            else {
                continue;
            };
            if let Some(guess) = guess {
                guesses
                    .entry((manifest.clone(), used.package.clone()))
                    .or_insert(guess);
            }
            if used.unit.is_none() {
                packages.push(used.clone());
            }
            uses.entry(manifest.clone()).or_default().push(used);
        }
    }
    let without = without_import(declared, Language::Python);
    let mut read = ManifestsRead {
        packages,
        ..ManifestsRead::default()
    };
    let mut venvs = Venvs::new(tree, declared);
    for (manifest, listing) in &listings {
        read.add_listing(listing);
        for problem in judge_manifest(
            Language::Python,
            manifest,
            listing,
            &uses,
            &moved_by,
            &without,
        ) {
            let hint = match &problem {
                Problem::Missing { package, .. } => guesses
                    .get(&(manifest.clone(), package.clone()))
                    .map(|import| venvs.hint(parent(manifest), import, package)),
                _ => None,
            };
            found.push(problem.said(Language::Python, manifest, hint.as_deref()));
        }
    }
    read.listings = listings;
    Ok(read)
}

/// Every import of a package, or of another unit's package, in the files `moving`, each with the manifest the file
/// counts for ([`counted_for`]).
fn moved(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    layout: &Layout,
    units: &[Unit],
    imports: &Imports,
    moving: &[String],
) -> io::Result<Vec<(String, Use)>> {
    let mut moved = Vec::new();
    for path in moving {
        let (package, manifest) = counted_for(layout, units, path);
        let Some(source) = read_code(tree, path, "imports", &mut Vec::new())? else {
            continue;
        };
        let read = parsers.python(&source, imports.declared.in_project(path));
        for ((line, module), form) in read.imports.into_iter().zip(&read.forms) {
            if let Some((used, _)) = imports.needs(path, package, &module, form.relative).used(
                path,
                line,
                module.join("."),
                false,
            ) {
                moved.push((manifest.clone(), used));
            }
        }
    }
    Ok(moved)
}

/// The environments read for the hint of a message, each once.
struct Venvs<'a> {
    tree: &'a dyn Tree,
    /// The declaration of the project, whose `home` is the directory whose `.venv` is the other one asked for
    declared: &'a Declared,
    home: &'a str,
    read: BTreeMap<String, Option<Venv>>,
}

impl<'a> Venvs<'a> {
    fn new(tree: &'a dyn Tree, declared: &'a Declared) -> Self {
        Venvs {
            tree,
            declared,
            home: &declared.home,
            read: BTreeMap::new(),
        }
    }

    /// What to say of an import of `import` that is taken to be of the distribution `package`, which the manifest in
    /// `directory` does not list: what the environment in the `.venv` of the directory (or of the root) provides it
    /// as, when there is one, that it is likely code of the repository when the root holds it outside every part, and
    /// else how to say which distribution it is of.
    fn hint(&mut self, directory: &str, import: &str, package: &str) -> String {
        let tree = self.tree;
        let found = [join(directory, ".venv"), join(self.home, ".venv")]
            .into_iter()
            .find(|dir| {
                self.read
                    .entry(dir.clone())
                    .or_insert_with(|| Venv::read(tree, dir))
                    .is_some()
            });
        let venv = found.and_then(|dir| self.read.get(&dir).and_then(Option::as_ref));
        let providers = venv.map_or(&[][..], |venv| venv.providers(import));
        match (venv, providers.first()) {
            (Some(venv), Some(_)) if providers.iter().any(|name| name == package) => {
                format!("the environment in {} has it installed", venv.dir)
            }
            (Some(venv), Some(provider)) => format!(
                "the environment in {} provides {import} with {provider}: list {provider}, and map it with {import} \
                 = \"{provider}\" under imports in [dependencies] of {DECLARATION}",
                venv.dir
            ),
            // A directory or a file of that name at the root of the repository, outside the part: code of the
            // repository, more likely than a package
            _ if at_the_root(self.tree, self.declared, import) => format!(
                "{import} is at the root of the repository, outside this part: if it is code of the repository, add \
                 \"{import}\" to unchecked in {DECLARATION}"
            ),
            _ => format!(
                "if {import} is of a distribution of another name, list that, and map it with {import} = \
                 \"<distribution>\" under imports in [dependencies] of {DECLARATION}"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::problems;
    use crate::tree::fake::Fake;
    use domain::declaration::{Declared, parse_declaration};
    use infrastructure::outbound::readers::Readers;

    /// What the dependencies check finds in a Python project declared as `declaration` (the fields after `ui`) over
    /// `files`.
    fn check(declaration: &str, files: &[(&str, &str)]) -> Vec<String> {
        let text = format!(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n{declaration}"
        );
        let declared =
            Declared::new(parse_declaration(&text).unwrap()).unwrap_or_else(|e| panic!("{e:#?}"));
        let mut all: Vec<(&str, &str)> =
            vec![("domain/__init__.py", ""), ("application/__init__.py", "")];
        all.extend_from_slice(files);
        problems(&Fake::new(&all), &Readers, &declared).unwrap()
    }

    const PYPROJECT: &str = "[project]\nname = \"shop\"\ndependencies = [\"requests>=2\", \"python-dotenv\"]\n\
                             \n[dependency-groups]\ndev = [\"pytest\"]\n";

    #[test]
    fn a_project_whose_manifest_agrees_with_its_imports_passes() {
        let found = check(
            "[dependencies]\nimports = { dotenv = \"python-dotenv\" }\n",
            &[
                ("pyproject.toml", PYPROJECT),
                (
                    "application/a.py",
                    "import os\nimport requests\nfrom dotenv import load_dotenv\nfrom domain import x\nimport helper\n",
                ),
                ("domain/x.py", "from . import y\nimport typing\n"),
                ("helper.py", ""),
                (
                    "tests/test_a.py",
                    "import pytest\nimport requests\nfrom helper import f\nfrom domain import x\n",
                ),
            ],
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn an_import_the_declaration_does_not_map_is_of_the_distribution_named_like_it() {
        let found = check(
            "",
            &[
                ("pyproject.toml", PYPROJECT),
                (
                    "application/a.py",
                    "import requests\nfrom dotenv import load_dotenv\n",
                ),
            ],
        );
        // `dotenv` is of `dotenv`, which the manifest does not list, and `python-dotenv` is imported by nothing
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(found[0].starts_with("application/a.py:2: imports dotenv.load_dotenv, which needs the package dotenv, and pyproject.toml does not list it"), "{found:#?}");
        assert!(
            found[0].contains(
                "map it with dotenv = \"<distribution>\" under imports in [dependencies]"
            )
        );
        assert!(
            found[1].starts_with("pyproject.toml:3: lists the dependency python-dotenv"),
            "{found:#?}"
        );
    }

    #[test]
    fn a_mapped_import_is_of_the_distribution_the_declaration_names() {
        let found = check(
            "[dependencies]\nimports = { dotenv = \"python-dotenv\" }\n",
            &[
                ("pyproject.toml", PYPROJECT),
                (
                    "application/a.py",
                    "import requests\nfrom dotenv import load_dotenv\n",
                ),
            ],
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_dependency_no_code_imports_is_unused_unless_the_declaration_says_it_is_used_without_an_import()
     {
        let files = [
            ("pyproject.toml", PYPROJECT),
            ("application/a.py", "import requests\n"),
        ];
        let found = check("", &files);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].starts_with(
            "pyproject.toml:3: lists the dependency python-dotenv, which no code imports"
        ));
        let found = check(
            "[dependencies]\nwithout_import = [\"Python_Dotenv\"]\n",
            &files,
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_name_in_without_import_that_no_manifest_lists_is_stale() {
        let found = check(
            "[dependencies]\nwithout_import = [\"gone\", \"python-dotenv\"]\n",
            &[
                ("pyproject.toml", PYPROJECT),
                ("application/a.py", "import requests\n"),
            ],
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with(
                ".config/rotproof.toml: without_import under [dependencies] lists gone"
            )
        );
    }

    #[test]
    fn a_development_dependency_serves_a_test_and_not_a_layer() {
        let found = check(
            "",
            &[
                (
                    "pyproject.toml",
                    "[project]\nname = \"shop\"\ndependencies = []\n[dependency-groups]\ndev = [\"pytest\"]\n",
                ),
                ("domain/a.py", "import pytest\n"),
                ("tests/test_a.py", "import pytest\n"),
            ],
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with(
                "domain/a.py:1: imports pytest, which pyproject.toml:5 lists for development only"
            ),
            "{found:#?}"
        );
    }

    #[test]
    fn a_runtime_dependency_only_the_tests_import_is_to_move_to_development() {
        let found = check(
            "",
            &[
                (
                    "pyproject.toml",
                    "[project]\nname = \"shop\"\ndependencies = [\"pytest\"]\n",
                ),
                ("domain/a.py", "import os\n"),
                ("tests/test_a.py", "import pytest\n"),
            ],
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].contains("only tests import it: move it to a group of [dependency-groups]"),
            "{found:#?}"
        );
    }

    #[test]
    fn a_unit_imports_another_by_the_distribution_its_manifest_names() {
        let declaration = "[[unit]]\nname = \"billing\"\npath = \"billing\"\n\
                           [[unit]]\nname = \"core\"\npath = \"core\"\nshared = true\n";
        let layers = [
            ("billing/domain/__init__.py", ""),
            ("billing/application/__init__.py", ""),
            ("core/domain/__init__.py", ""),
            ("core/domain/money.py", ""),
            ("core/pyproject.toml", "[project]\nname = \"Shop_Core\"\n"),
            (
                "billing/application/pay.py",
                "from core.domain import money\n",
            ),
        ];
        let mut with = layers.to_vec();
        with.push((
            "billing/pyproject.toml",
            "[project]\nname = \"billing\"\ndependencies = []\n",
        ));
        let found = check(declaration, &with);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].starts_with("billing/application/pay.py:1: imports core.domain.money, the unit core, and billing/pyproject.toml does not list its package shop-core"), "{found:#?}");
        let mut with = layers.to_vec();
        with.push((
            "billing/pyproject.toml",
            "[project]\nname = \"billing\"\ndependencies = [\"shop-core\"]\n",
        ));
        assert!(check(declaration, &with).is_empty());
        // A unit nobody imports is a dependency nobody uses
        let mut with = layers.to_vec();
        with.push(("billing/application/pay.py", "import os\n"));
        with.push((
            "billing/pyproject.toml",
            "[project]\nname = \"billing\"\ndependencies = [\"shop-core\"]\n",
        ));
        let found = check(declaration, &with);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].starts_with(
            "billing/pyproject.toml:3: lists the dependency shop-core, which no code imports"
        ));
    }

    /// Two units that share the root of the project, `billing` and `shop`, `billing` first when `billing_first`, after
    /// the fields `top`.
    fn sharing_the_root(top: &str, billing_first: bool) -> String {
        let billing = "[[unit]]\nname = \"billing\"\npath = \"src/billing\"\nroot = \".\"\n";
        let shop = "[[unit]]\nname = \"shop\"\npath = \"src/shop\"\nroot = \".\"\n";
        match billing_first {
            true => format!("{top}{billing}{shop}"),
            false => format!("{top}{shop}{billing}"),
        }
    }

    /// The layers of the two units of [`sharing_the_root`], with `files`.
    fn shared_layers<'a>(files: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
        let mut all = vec![
            ("src/billing/domain/__init__.py", ""),
            ("src/billing/domain/money.py", ""),
            ("src/billing/application/__init__.py", ""),
            ("src/shop/domain/__init__.py", ""),
            ("src/shop/application/__init__.py", ""),
        ];
        all.extend_from_slice(files);
        all
    }

    #[test]
    fn units_that_share_a_root_are_one_package_whatever_order_declares_them() {
        let files = shared_layers(&[
            (
                "src/shop/application/buy.py",
                "from billing.domain import money\n",
            ),
            // A test of the root, under the manifest both units share, of neither of them
            (
                "tests/test_buy.py",
                "from billing.domain import money\nfrom shop.application import buy\n",
            ),
            // A manifest with no name of its own: no unit of it is a package for it to list
            ("pyproject.toml", "[project]\ndependencies = []\n"),
        ]);
        for billing_first in [true, false] {
            let declaration = sharing_the_root("", billing_first);
            let found = check(&declaration, &files);
            assert!(found.is_empty(), "{declaration}\n{found:#?}");
        }
    }

    #[test]
    fn the_code_that_is_moving_counts_for_the_manifest_the_units_share_whatever_order_declares_them()
     {
        let files = shared_layers(&[
            (
                "pyproject.toml",
                "[project]\nname = \"kit\"\ndependencies = [\"requests\"]\n",
            ),
            // Outside the path of either unit, under the manifest of both
            ("legacy/old.py", "import requests\n"),
        ]);
        for billing_first in [true, false] {
            let declaration = sharing_the_root("moving = [\"legacy\"]\n", billing_first);
            let found = check(&declaration, &files);
            assert!(found.is_empty(), "{declaration}\n{found:#?}");
        }
        // One unit at the root of the project has the project's manifest as well
        let found = check(
            "moving = [\"legacy\"]\n[[unit]]\nname = \"shop\"\npath = \"src/shop\"\nroot = \".\"\n",
            &files,
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_dependency_only_the_code_that_is_moving_imports_is_used() {
        let files = [
            (
                "pyproject.toml",
                "[project]\nname = \"shop\"\ndependencies = [\"requests\"]\n",
            ),
            ("application/a.py", "import os\n"),
            ("legacy/old.py", "import requests\n"),
        ];
        let found = check("moving = [\"legacy\"]\n", &files);
        assert!(found.is_empty(), "{found:#?}");
        // The same file not listed in `moving` is code outside the layers, which this check does not read either
        let found = check("", &files);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with(
                "pyproject.toml:3: lists the dependency requests, which no code imports"
            ),
            "{found:#?}"
        );
        // Taking the import out of the moving file leaves the dependency unused again
        let found = check(
            "moving = [\"legacy\"]\n",
            &[files[0], files[1], ("legacy/old.py", "import os\n")],
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].contains("lists the dependency requests"),
            "{found:#?}"
        );
        // `unchecked` is not read at all, so it counts for nothing
        let found = check("unchecked = [\"legacy\"]\n", &files);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].contains("lists the dependency requests"),
            "{found:#?}"
        );
    }

    #[test]
    fn an_import_by_the_code_that_is_moving_is_judged_by_no_other_rule() {
        let found = check(
            "moving = [\"legacy\"]\n",
            &[
                (
                    "pyproject.toml",
                    "[project]\nname = \"shop\"\ndependencies = [\"requests\"]\n\
                     [dependency-groups]\ndev = [\"pytest\"]\n",
                ),
                ("application/a.py", "import requests\n"),
                // A package the manifest does not list, and one it lists for development only
                ("legacy/old.py", "import flask\nimport pytest\n"),
            ],
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_dependency_the_code_that_is_moving_imports_is_not_one_only_tests_import() {
        let files = [
            (
                "pyproject.toml",
                "[project]\nname = \"shop\"\ndependencies = [\"requests\"]\n",
            ),
            ("application/a.py", "import os\n"),
            ("tests/test_a.py", "import requests\n"),
            ("legacy/old.py", "import requests\n"),
        ];
        let found = check("moving = [\"legacy\"]\n", &files);
        assert!(found.is_empty(), "{found:#?}");
        let found = check("", &files);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].contains("only tests import it"), "{found:#?}");
    }

    #[test]
    fn the_code_that_is_moving_counts_for_the_manifest_it_is_under() {
        let declaration = "moving = [\"billing/legacy\", \"scripts\"]\n\
                           [[unit]]\nname = \"billing\"\npath = \"billing\"\n\
                           [[unit]]\nname = \"core\"\npath = \"core\"\nshared = true\n";
        const BILLING: &str = "[project]
name = \"billing\"
dependencies = [\"requests\"]
";
        const CORE: &str = "[project]
name = \"core\"
dependencies = [\"requests\"]
";
        let with = |legacy: &'static str| {
            vec![
                ("billing/domain/__init__.py", ""),
                ("billing/application/__init__.py", ""),
                ("core/domain/__init__.py", ""),
                ("core/application/__init__.py", ""),
                (
                    "billing/application/pay.py",
                    "import os
",
                ),
                (
                    "core/domain/money.py",
                    "import os
",
                ),
                ("billing/pyproject.toml", BILLING),
                ("core/pyproject.toml", CORE),
                ("billing/legacy/old.py", legacy),
            ]
        };
        // Billing's moving file uses billing's dependency, and core's is still unused
        let found = check(declaration, &with("import requests\n"));
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("core/pyproject.toml:3: lists the dependency requests"),
            "{found:#?}"
        );
        // A file under no unit's manifest counts for none: both dependencies are unused
        let mut outside = with("import os\n");
        outside.push(("scripts/run.py", "import requests\n"));
        let found = check(declaration, &outside);
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(
            found[0].starts_with("billing/pyproject.toml:3: lists the dependency requests"),
            "{found:#?}"
        );
        assert!(
            found[1].starts_with("core/pyproject.toml:3: lists the dependency requests"),
            "{found:#?}"
        );
    }

    #[test]
    fn a_unit_the_code_that_is_moving_imports_is_a_dependency_that_is_used() {
        let declaration = "moving = [\"billing/legacy\"]\n\
                           [[unit]]\nname = \"billing\"\npath = \"billing\"\n\
                           [[unit]]\nname = \"core\"\npath = \"core\"\nshared = true\n";
        let found = check(
            declaration,
            &[
                ("billing/domain/__init__.py", ""),
                ("billing/application/__init__.py", ""),
                ("core/domain/__init__.py", ""),
                ("core/domain/money.py", ""),
                ("core/pyproject.toml", "[project]\nname = \"Shop_Core\"\n"),
                (
                    "billing/pyproject.toml",
                    "[project]\nname = \"billing\"\ndependencies = [\"shop-core\"]\n",
                ),
                ("billing/legacy/old.py", "from core.domain import money\n"),
            ],
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_unit_whose_root_has_no_manifest_is_not_compared() {
        let found = check("", &[("application/a.py", "import requests\n")]);
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_manifest_that_cannot_be_read_is_a_finding() {
        let found = check(
            "",
            &[
                ("pyproject.toml", "[project\n"),
                ("application/a.py", "import requests\n"),
            ],
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with("pyproject.toml:1: cannot be read as TOML"),
            "{found:#?}"
        );
    }

    #[test]
    fn what_the_environment_provides_is_said_in_the_message_and_never_decides_it() {
        let files = [
            (
                "pyproject.toml",
                "[project]\nname = \"shop\"\ndependencies = []\n",
            ),
            ("application/a.py", "from dotenv import load_dotenv\n"),
            (
                ".venv/Lib/site-packages/python_dotenv-1.0.1.dist-info/RECORD",
                "dotenv/__init__.py,sha256=x,1\n",
            ),
        ];
        let found = check("", &files);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(
            found[0],
            "application/a.py:1: imports dotenv.load_dotenv, which needs the package dotenv, and pyproject.toml does \
             not list it: add it to dependencies in [project] (the environment in .venv provides dotenv with \
             python-dotenv: list python-dotenv, and map it with dotenv = \"python-dotenv\" under imports in \
             [dependencies] of .config/rotproof.toml)"
        );
        // With no environment the verdict is the same
        assert_eq!(check("", &files[..2]).len(), 1);
    }

    #[test]
    fn a_package_only_tests_import_is_said_to_belong_in_a_development_group() {
        let manifest = "[project]\nname = \"shop\"\ndependencies = []\n";
        let found = check(
            "",
            &[
                ("pyproject.toml", manifest),
                ("application/a.py", "x = 1\n"),
                ("tests/test_a.py", "import pytest\n"),
            ],
        );
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].contains("does not list it: add it to a group of [dependency-groups] ("),
            "{found:#?}"
        );
        let found = check(
            "",
            &[
                ("pyproject.toml", manifest),
                ("application/a.py", "import pytest\n"),
                ("tests/test_a.py", "import pytest\n"),
            ],
        );
        assert!(
            found[0].contains(
                "does not list it (1 more import of it): add it to dependencies in [project] ("
            ),
            "{found:#?}"
        );
    }

    #[test]
    fn a_namespace_package_is_mapped_by_a_dotted_name() {
        let found = check(
            "[dependencies]\nimports = { \"google.cloud.storage\" = \"google-cloud-storage\" }\n",
            &[
                (
                    "pyproject.toml",
                    "[project]\nname = \"shop\"\ndependencies = [\"google-cloud-storage\"]\n",
                ),
                (
                    "application/a.py",
                    "from google.cloud import storage\nfrom google.cloud.storage import blob\n",
                ),
            ],
        );
        // `from google.cloud import storage` names `google.cloud.storage`, which the entry covers
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_package_a_build_generates_is_code_of_the_project_where_unchecked_lists_it_before_and_after_the_build()
     {
        let manifest = "[project]\nname = \"shop\"\ndependencies = []\n";
        let problems_of = |declaration: &str, built: bool| {
            let text = format!(
                "stack = \"python\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n{declaration}"
            );
            let declared = Declared::new(parse_declaration(&text).unwrap()).unwrap();
            let mut all = vec![
                ("domain/__init__.py", ""),
                ("application/__init__.py", ""),
                ("pyproject.toml", manifest),
                ("application/a.py", "from gen import api_pb2\n"),
            ];
            if built {
                all.extend([("gen/__init__.py", ""), ("gen/api_pb2.py", "")]);
            }
            let tree = Fake::new(&all);
            tree.ignore("gen");
            problems(&tree, &Readers, &declared).unwrap()
        };
        // Git ignores it, so no file of it is walked: not listed, it is the package `gen`, built or not
        for built in [false, true] {
            let found = problems_of("", built);
            assert_eq!(found.len(), 1, "{found:#?}");
            assert!(
                found[0].starts_with(
                    "application/a.py:1: imports gen.api_pb2, which needs the package gen, and pyproject.toml does \
                     not list it"
                ),
                "{found:#?}"
            );
        }
        // Listed in unchecked, it is code of the project the declaration keeps out, before the build and after it
        for built in [false, true] {
            let found = problems_of("unchecked = [\"gen\"]\n", built);
            assert!(found.is_empty(), "{built}: {found:#?}");
        }
    }

    #[test]
    fn a_directory_with_no_python_file_is_no_module_of_the_project() {
        let manifest = "[project]\nname = \"shop\"\ndependencies = []\n";
        // `docker/` holds a Dockerfile alone, and `deploy/` its Python below a directory with none: `import docker` is
        // the package, and `import deploy` code of the project, as a namespace package is
        let files = [
            ("pyproject.toml", manifest),
            ("docker/Dockerfile", "FROM python\n"),
            ("deploy/scripts/run.py", ""),
            (
                "application/a.py",
                "import docker\nimport deploy.scripts.run\n",
            ),
        ];
        let found = check("", &files);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0].starts_with(
                "application/a.py:1: imports docker, which needs the package docker, and pyproject.toml does not \
                 list it"
            ),
            "{found:#?}"
        );
        // A `.py` file there makes it one, and so does one of its name
        let mut files = files.to_vec();
        files.push(("docker/build.py", ""));
        assert!(check("", &files).is_empty());
        let found = check(
            "",
            &[
                ("pyproject.toml", manifest),
                ("docker/Dockerfile", "FROM python\n"),
                ("docker.py", ""),
                ("application/a.py", "import docker\n"),
            ],
        );
        assert!(found.is_empty(), "{found:#?}");
    }
}
