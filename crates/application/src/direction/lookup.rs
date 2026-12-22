//! Where a Python module is in the project: the one lookup the direction check and the dependencies check share, so
//! that, in a file the direction check judges, a module the dependencies check takes for code of the project is judged
//! by the direction check where it lands, and one the direction check finds nowhere is a package to the dependencies
//! check. A file it does not judge (a test at the root, code that is moving) may find code of the project that lands
//! nowhere ([`By::Shared`]), as nothing judges where its imports land.
//!
//! Python finds a module by its first name, in the directories of its path, which are set where the program starts and
//! which Rotproof does not read. So a module of a file is looked up, in this order:
//!
//! 1. **by the name Python imports a unit as**: in the directory that holds the unit (`packages/billing/src` for
//!    `billing`);
//! 2. **from the root of the project** (a part's root, for a part), as Python does when the program starts there;
//! 3. **by the name of the own package of the file's unit** (`[project] name` of its manifest, or the import name
//!    `imports` under `[dependencies]` maps to it), where the root holds nothing of that name: from the unit's
//!    directory, with the name taken off, as the package installed finds it. The unit is the one the declaration says
//!    the file is of (`domain::owners::owner`), whichever check reads it. A file the declaration gives no unit (outside
//!    every unit's path, under a manifest units share) finds the name of that manifest's package as code of the
//!    package, of no unit ([`By::Shared`]): it lands nowhere, and is no package either. Only a file whose imports no
//!    check judges is of no unit (a test at the root, code that is moving), so nothing is left unjudged that a check
//!    would judge;
//! 4. **from any other directory a program may start in**, where the name is none of the standard library: each
//!    directory above the importing file, the nearest first, which takes in the `root` of its own unit, as a program
//!    started in `packages/billing` finds `src.billing.domain`. The directories of other units are not looked in: a
//!    program that starts in another unit's directory is no program of this one, and a name that only that directory
//!    holds is a package to this one.
//!
//! A relative import is none of these: the reader resolved it to a path from the root, which is code of the project
//! wherever it lands, and never a package.
//!
//! A directory holds a name when it holds a file `<name>.py`, or a directory `<name>` with a `.py` file in it or below
//! (as the walk of the checks finds files: not one the project's `.gitignore` files leave out). A directory with no
//! `.py` file at all (`docker/` with a `Dockerfile`) is no module: Python imports the package installed under that
//! name before it. The first directory that holds the first name is where the module is; a module no directory holds
//! is read at its path from the root, as code a build generates, and is a package (or the standard library) to the
//! dependencies check.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

use crate::dependencies::{listing, manifest_of};
use crate::tree::is_dir;
use domain::declaration::Declared;
use domain::dependencies::python::distribution_of;
use domain::layers::Layout;
use domain::owners::{manifest_dir_of, owner};
use domain::paths::{file_name, join, parent};
use domain::python_stdlib::is_standard_library;
use domain::units::Unit;
use protocol::outbound::{Parsers, Tree};

/// How a module was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum By {
    /// The name Python imports a unit as
    Unit,
    /// The name of the importing unit's own package
    Own,
    /// A directory of the project that holds its first name
    Project,
    /// No directory of the project holds it: a package, or the standard library
    Nowhere,
    /// The name of the package of a manifest that units share, from a file of none of them: code of that package, of no
    /// unit, so it lands nowhere and its path is empty. Only a file no check judges the imports of is of no unit (a
    /// test at the root, code that is moving): it needs no package, and says nothing of where it would go
    Shared,
}

/// Where a module is: its path from the root, and how it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) path: String,
    pub(crate) by: By,
}

/// How the files of a Python project look a module up.
pub(crate) struct Lookup<'a> {
    tree: &'a dyn Tree,
    layout: &'a Layout,
    /// Each unit that has a directory to name it, by the name Python imports it as, and the directory that holds it
    imported: BTreeMap<&'a str, &'a str>,
    /// The directory the project starts at, which no directory above it is looked in
    home: &'a str,
    /// The units, which say what unit a file is of, and so the own package it may import by its name
    units: &'a [Unit],
    own: OwnNames<'a>,
    /// Whether each directory holds each name asked, asked once: the same module is imported by many files
    holds: RefCell<BTreeMap<(String, String), bool>>,
    /// The entries of each directory asked about, each read once
    entries: RefCell<BTreeMap<String, Vec<(String, bool)>>>,
}

impl<'a> Lookup<'a> {
    /// The lookup of the project `declared`, each unit's manifest read once.
    pub(crate) fn read(
        tree: &'a dyn Tree,
        parsers: &dyn Parsers,
        declared: &'a Declared,
        layout: &'a Layout,
    ) -> io::Result<Lookup<'a>> {
        Ok(Lookup {
            tree,
            layout,
            imported: declared
                .units
                .iter()
                .filter_map(Unit::python_import)
                .collect(),
            home: &declared.home,
            units: &declared.units,
            own: OwnNames::read(tree, parsers, declared, layout)?,
            holds: RefCell::new(BTreeMap::new()),
            entries: RefCell::new(BTreeMap::new()),
        })
    }

    /// Where the file at `file` finds `module`. A `relative` one is the path from the root the reader resolved it to,
    /// and code of the project wherever it lands.
    pub(crate) fn find(&self, file: &str, module: &[String], relative: bool) -> Found {
        let from_root = module.join("/");
        if relative {
            return Found {
                path: join(self.home, &from_root),
                by: By::Project,
            };
        }
        let Some(first) = module.first() else {
            return Found {
                path: String::new(),
                by: By::Nowhere,
            };
        };
        if let Some(directory) = self.imported.get(first.as_str()) {
            return Found {
                path: join(directory, &from_root),
                by: By::Unit,
            };
        }
        if self.holds(self.home, first) {
            return Found {
                path: join(self.home, &from_root),
                by: By::Project,
            };
        }
        let unit = owner(self.units, file);
        if let Some(path) = unit.and_then(|unit| self.own.path(unit, module)) {
            return Found { path, by: By::Own };
        }
        if unit.is_none()
            && self
                .shared_name(file)
                .is_some_and(|name| self.own.taken(name, module).is_some())
        {
            return Found {
                path: String::new(),
                by: By::Shared,
            };
        }
        let at_home = Found {
            path: join(self.home, &from_root),
            by: By::Nowhere,
        };
        if is_standard_library(first) {
            return at_home;
        }
        let mut above = Vec::new();
        let mut at = parent(file);
        while at != self.home && !at.is_empty() {
            above.push(at);
            at = parent(at);
        }
        above
            .into_iter()
            .find(|directory| self.holds(directory, first))
            .map_or(at_home, |directory| Found {
                path: join(directory, &from_root),
                by: By::Project,
            })
    }

    /// The name of the own package of the file at `file`: its unit's ([`owner`]). None for a file the declaration gives
    /// no unit.
    pub(crate) fn own_name(&self, file: &str) -> Option<&str> {
        self.own.name_in(owner(self.units, file)?.manifest_dir())
    }

    /// The name of the package of the manifest the file at `file` is under, when the declaration gives the file no unit
    /// ([`owner`]): a manifest that units share, as one that a unit has alone makes the file that unit's.
    pub(crate) fn shared_name(&self, file: &str) -> Option<&str> {
        if owner(self.units, file).is_some() {
            return None;
        }
        self.own.name_in(manifest_dir_of(self.units, file)?)
    }

    /// Whether `directory` holds the module `name`, each asked once: a file `name.py`, or a directory `name` that
    /// holds a `.py` file ([`has_python`]).
    fn holds(&self, directory: &str, name: &str) -> bool {
        let key = (directory.to_string(), name.to_string());
        if let Some(holds) = self.holds.borrow().get(&key) {
            return *holds;
        }
        let holds = self
            .entries
            .borrow_mut()
            .entry(directory.to_string())
            .or_insert_with(|| self.tree.entries(directory).unwrap_or_default())
            .iter()
            .any(|(entry, is_dir)| {
                if *is_dir {
                    entry == name && has_python(self.tree, self.layout, &join(directory, name))
                } else {
                    entry.strip_suffix(".py") == Some(name)
                }
            });
        self.holds.borrow_mut().insert(key, holds);
        holds
    }
}

/// Whether the directory `dir` holds a `.py` file, in it or below, as the walk of the checks finds files: what makes a
/// directory a module of the project. Asked of the directory first, which most packages answer with their
/// `__init__.py`, and then of the walk.
pub(crate) fn has_python(tree: &dyn Tree, layout: &Layout, dir: &str) -> bool {
    let entries = tree.entries(dir).unwrap_or_default();
    if entries
        .iter()
        .any(|(name, is_dir)| !is_dir && layout.is_code(name) && !tree.ignored(&join(dir, name)))
    {
        return true;
    }
    is_dir(tree, dir)
        && tree
            .files(dir)
            .unwrap_or_default()
            .iter()
            .any(|path| layout.is_code(file_name(path)))
}

/// The name each manifest of a unit gives its package (`[project] name`, normalized as PEP 503 compares names), and
/// where a module that starts with it is looked up from a file of a unit: the unit's directory. A manifest that is not
/// there, cannot be read or names no package gives none (a manifest that cannot be read is the dependencies check's to
/// say).
struct OwnNames<'a> {
    /// By the directory of each manifest that names its package: that name
    by_dir: BTreeMap<String, String>,
    /// What the declaration maps an import to (`imports` under `[dependencies]`)
    mapped: &'a BTreeMap<String, String>,
}

impl<'a> OwnNames<'a> {
    /// The names the manifests of the units of `declared` give, each manifest read once.
    fn read(
        tree: &'a dyn Tree,
        parsers: &dyn Parsers,
        declared: &'a Declared,
        layout: &Layout,
    ) -> io::Result<OwnNames<'a>> {
        let mut by_dir = BTreeMap::new();
        let mut read = BTreeSet::new();
        for unit in &declared.units {
            let dir = unit.manifest_dir();
            if !read.insert(dir) {
                continue;
            }
            let manifest = manifest_of(layout, unit);
            if let Some(name) = listing(tree, parsers, layout.language, &manifest, &mut Vec::new())?
                .and_then(|listing| listing.name)
            {
                by_dir.insert(dir.to_string(), name);
            }
        }
        Ok(OwnNames {
            by_dir,
            mapped: &declared.declaration.dependencies.imports,
        })
    }

    /// The name of the package of the manifest in `dir`.
    fn name_in(&self, dir: &str) -> Option<&str> {
        self.by_dir.get(dir).map(String::as_str)
    }

    /// The path from the root a file of `unit` imports `module` at, when the module starts with the name of the package
    /// of the unit's manifest: the rest of it, from the unit's directory. `None` for any other module.
    fn path(&self, unit: &Unit, module: &[String]) -> Option<String> {
        let taken = self.taken(self.name_in(unit.manifest_dir())?, module)?;
        Some(join(&unit.path, &module[taken..].join("/")))
    }

    /// How many names of `module` name the package `name`, when it starts with it: its first name (`api`), or the
    /// import name the declaration maps to the package. `None` for any other module.
    fn taken(&self, name: &str, module: &[String]) -> Option<usize> {
        let (package, mapped) = distribution_of(module, self.mapped);
        if package != name {
            return None;
        }
        let taken = if mapped {
            let dotted = module.join(".");
            self.mapped
                .keys()
                .filter(|key| {
                    dotted == **key
                        || dotted
                            .strip_prefix(key.as_str())
                            .is_some_and(|rest| rest.starts_with('.'))
                })
                .map(|key| key.split('.').count())
                .max()?
        } else {
            1
        };
        Some(taken)
    }
}

#[cfg(test)]
mod tests {
    use super::{By, Found, Lookup};
    use crate::tree::fake::Fake;
    use domain::declaration::{Declared, parse_declaration};
    use infrastructure::outbound::readers::Readers;

    /// A Python project of one unit, `billing` at `packages/billing/src/billing` with its manifest in
    /// `packages/billing`.
    fn declared() -> Declared {
        let text = "stack = \"python\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n\n[[unit]]\n\
                    name = \"billing\"\npath = \"packages/billing/src/billing\"\nroot = \"packages/billing\"\n";
        Declared::new(parse_declaration(text).unwrap()).unwrap_or_else(|e| panic!("{e:#?}"))
    }

    const FILE: &str = "packages/billing/src/billing/domain/a.py";

    /// Where `FILE` finds the absolute module `dotted` in `tree`.
    fn found(tree: &Fake, dotted: &str) -> Found {
        let declared = declared();
        let layout = declared.layout.as_ref().unwrap();
        let lookup = Lookup::read(tree, &Readers, &declared, layout).unwrap();
        let module: Vec<String> = dotted.split('.').map(String::from).collect();
        lookup.find(FILE, &module, false)
    }

    fn at(path: &str, by: By) -> Found {
        Found {
            path: path.to_string(),
            by,
        }
    }

    #[test]
    fn the_directories_above_the_file_are_asked_nearest_first() {
        let tree = Fake::new(&[
            (FILE, ""),
            ("packages/billing/src/billing/helpers.py", ""),
            ("packages/billing/helpers/__init__.py", ""),
        ]);
        assert_eq!(
            found(&tree, "helpers.x"),
            at("packages/billing/src/billing/helpers/x", By::Project)
        );
    }

    /// A project of the unit `billing` as above and a unit `shop` beside it, at `shop`, which a program that starts in
    /// `packages/billing` does not start in.
    fn with_shop() -> Declared {
        let text = "stack = \"python\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n\n[[unit]]\n\
                    name = \"billing\"\npath = \"packages/billing/src/billing\"\nroot = \"packages/billing\"\n\n\
                    [[unit]]\nname = \"shop\"\npath = \"shop\"\n";
        Declared::new(parse_declaration(text).unwrap()).unwrap_or_else(|e| panic!("{e:#?}"))
    }

    /// Where the file `from` of the unit `billing` finds the absolute module `dotted` in `tree`, in the project of the
    /// two units.
    fn found_beside_shop(tree: &Fake, from: &str, dotted: &str) -> Found {
        let declared = with_shop();
        let layout = declared.layout.as_ref().unwrap();
        let lookup = Lookup::read(tree, &Readers, &declared, layout).unwrap();
        let module: Vec<String> = dotted.split('.').map(String::from).collect();
        lookup.find(from, &module, false)
    }

    #[test]
    fn the_directory_of_another_unit_is_not_looked_in() {
        // `shop/celery.py` and `shop/application` are found only by a program that starts in `shop`, which is no
        // program of billing: the names are packages to it, read at the root where no directory holds them
        let tree = Fake::new(&[
            (FILE, ""),
            ("shop/celery.py", ""),
            ("shop/application/__init__.py", ""),
            ("shop/__init__.py", ""),
        ]);
        assert_eq!(
            found_beside_shop(&tree, FILE, "celery"),
            at("celery", By::Nowhere)
        );
        assert_eq!(
            found_beside_shop(&tree, FILE, "application.pay"),
            at("application/pay", By::Nowhere)
        );
        // The name shop is imported as is another thing: it is the unit's, found where the unit is
        assert_eq!(
            found_beside_shop(&tree, FILE, "shop.celery"),
            at("shop/celery", By::Unit)
        );
    }

    #[test]
    fn the_directories_above_the_file_hold_the_units_own_root_and_its_layers() {
        let tree = Fake::new(&[
            (FILE, ""),
            (
                "packages/billing/src/billing/infrastructure/outbound/db.py",
                "",
            ),
            ("shop/domain/__init__.py", ""),
        ]);
        // As a program started in `packages/billing`, the unit's `root`, finds `src.billing.infrastructure`
        assert_eq!(
            found_beside_shop(&tree, FILE, "src.billing.infrastructure.outbound.db"),
            at(
                "packages/billing/src/billing/infrastructure/outbound/db",
                By::Project
            )
        );
        // A bare name of a layer the unit has is found in the unit's directory, above the file
        assert_eq!(
            found_beside_shop(&tree, FILE, "infrastructure.outbound.db"),
            at(
                "packages/billing/src/billing/infrastructure/outbound/db",
                By::Project
            )
        );
        assert_eq!(
            found_beside_shop(&tree, FILE, "domain.money"),
            at("packages/billing/src/billing/domain/money", By::Project)
        );
        // One of a layer the unit lacks is found nowhere, though the shop has it: a package to the dependencies check
        let lacking = Fake::new(&[
            (
                "packages/billing/src/billing/infrastructure/outbound/a.py",
                "",
            ),
            ("shop/domain/__init__.py", ""),
        ]);
        assert_eq!(
            found_beside_shop(
                &lacking,
                "packages/billing/src/billing/infrastructure/outbound/a.py",
                "domain.money"
            ),
            at("domain/money", By::Nowhere)
        );
    }

    /// Where the file `from` finds the absolute module `dotted`, in a project whose units `fkg` and `core` share the
    /// manifest at the root, its package named `kit`, and whose unit `billing` has its own, named `paying`, the units
    /// declared in the order `names` gives.
    fn found_by_own_name(names: &[&str], from: &str, dotted: &str) -> Found {
        let table = |name: &str| {
            let (path, root) = match name {
                "fkg" => ("src/fkg", "."),
                "core" => ("src/fkg/core", "."),
                _ => ("packages/billing/src/billing", "packages/billing"),
            };
            format!("[[unit]]\nname = \"{name}\"\npath = \"{path}\"\nroot = \"{root}\"\n")
        };
        let tables: Vec<String> = names.iter().map(|name| table(name)).collect();
        let text = format!(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n\n{}",
            tables.join("\n")
        );
        let declared =
            Declared::new(parse_declaration(&text).unwrap()).unwrap_or_else(|e| panic!("{e:#?}"));
        let tree = Fake::new(&[
            ("pyproject.toml", "[project]\nname = \"kit\"\n"),
            (
                "packages/billing/pyproject.toml",
                "[project]\nname = \"paying\"\n",
            ),
            (from, ""),
        ]);
        let layout = declared.layout.as_ref().unwrap();
        let lookup = Lookup::read(&tree, &Readers, &declared, layout).unwrap();
        let module: Vec<String> = dotted.split('.').map(String::from).collect();
        lookup.find(from, &module, false)
    }

    #[test]
    fn a_file_finds_the_own_package_of_the_unit_it_is_of_whatever_order_declares_them() {
        for names in [["fkg", "core", "billing"], ["billing", "core", "fkg"]] {
            // In a unit's path, from that unit's directory
            assert_eq!(
                found_by_own_name(&names, "src/fkg/core/domain/a.py", "kit.domain.x"),
                at("src/fkg/core/domain/x", By::Own)
            );
            // Outside it, under a manifest of one unit: that unit's
            assert_eq!(
                found_by_own_name(&names, "packages/billing/tests/t.py", "paying.domain.x"),
                at("packages/billing/src/billing/domain/x", By::Own)
            );
            // Under the manifest two units share, outside both paths: the declaration gives the file no unit, so the
            // name is the package's, of neither unit, whichever comes first
            assert_eq!(
                found_by_own_name(&names, "tests/t.py", "kit.domain.x"),
                at("", By::Shared)
            );
            // Any other name from there is looked up as before
            assert_eq!(
                found_by_own_name(&names, "tests/t.py", "paying.domain.x"),
                at("paying/domain/x", By::Nowhere)
            );
        }
    }

    #[test]
    fn a_name_of_the_standard_library_is_not_looked_for_past_the_root() {
        // A file of its name above the importing file is not taken for it: the standard library's, read at the root
        let tree = Fake::new(&[(FILE, ""), ("packages/billing/json.py", "")]);
        assert_eq!(found(&tree, "json"), at("json", By::Nowhere));
        // At the root it is the project's, as Python finds it there first
        let tree = Fake::new(&[(FILE, ""), ("json.py", "")]);
        assert_eq!(found(&tree, "json"), at("json", By::Project));
    }

    #[test]
    fn a_directory_whose_python_git_ignores_is_no_module() {
        let files = [(FILE, ""), ("gen/__init__.py", ""), ("gen/api_pb2.py", "")];
        let tree = Fake::new(&files);
        assert_eq!(found(&tree, "gen.api_pb2"), at("gen/api_pb2", By::Project));
        // Its files are left out of the walk, and its `__init__.py` is not counted either
        tree.ignore("gen");
        assert_eq!(found(&tree, "gen.api_pb2"), at("gen/api_pb2", By::Nowhere));
    }
}
