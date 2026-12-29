//! The dependencies check, read from the tree: each package's manifest against what its code imports, judged by
//! `domain::dependencies`. Each language collects what its code needs in its own module, with the readers of the
//! direction check and its resolution of where an import lands, and reads the tests too.
//!
//! What is installed is read in one place, Python's `.venv` (`venv.rs`), only to word the hint of a message.
//!
//! The rule: "The manifests and the lock file" in SPECIFICATION.md.

mod python;
mod rust;
mod typescript;
mod venv;

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use crate::direction::present_places;
use crate::tree::{is_file, read_code};
use domain::declaration::Declared;
pub use domain::dependencies::Use;
use domain::dependencies::{Kind, Listing, Problem, judge_with_moving};
use domain::layers::{Language, Layout, table};
use domain::owners::manifest_dir_of;
use domain::paths::join;
use domain::units::Unit;
use protocol::outbound::{Parsers, Tree};

/// What one run read of the manifests of the project, for the check of the declaration that names them.
#[derive(Debug, Default)]
struct ManifestsRead {
    /// Whether any manifest was read: a project whose manifests are all missing has nothing to compare
    any: bool,
    /// The runtime dependencies every manifest read lists, as the language compares names
    runtime: BTreeSet<String>,
    /// Every dependency every manifest read lists, of any kind, as the language compares names
    listed: BTreeSet<String>,
    /// Every import of a package (not of a unit, the standard library or a module of the project) in the code the
    /// check reads, tests included, whether or not the unit has a manifest: Python and TypeScript, and none in Rust,
    /// whose crates are not told from the paths that name them
    packages: Vec<Use>,
    /// Every import of a package in the files that are moving, which the check reads for nothing else: they are no part
    /// of what the manifests are compared with. Only for the files `read_all` was asked for (`Ask::Moving`)
    moving: Vec<Use>,
    /// What each manifest of a unit that could be read lists, by its path (the project's own too, in TypeScript, when
    /// a unit's is another): what the check of the pin of Rotproof takes from here, so that it reads none of them
    /// again. Python and TypeScript
    listings: BTreeMap<String, Listing>,
}

impl ManifestsRead {
    /// Takes in a manifest that was read: that there was one, its runtime dependencies and all of them.
    fn add_listing(&mut self, listing: &Listing) {
        self.any = true;
        self.runtime.extend(
            listing
                .deps
                .iter()
                .filter(|dep| dep.kind == Kind::Runtime)
                .map(|dep| dep.name.clone()),
        );
        self.listed
            .extend(listing.deps.iter().map(|dep| dep.name.clone()));
    }
}

/// What the code of one unit needs of a module it imports.
enum Needs {
    /// Nothing: its own code, the standard library, a module of the project, a builtin
    Nothing,
    /// Another unit's package, by the name of its distribution, and the name of the unit
    Unit(String, String),
    /// A package, by its name and, when the declaration did not map it (Python), the first part of the import
    Package(String, Option<String>),
    /// Code of another part, which the direction check says is not to be imported: no package, so the manifest need not
    /// list it, but when it lists the dependency of this name the import is a use of it, so that an import kept for a
    /// reason does not leave the dependency unused
    Beside(String),
    /// What is declared absent, which the direction check says is not to be imported: no package is needed for it. A
    /// dependency the manifest lists by the name of the unit it would be in is used by the import
    Absent(Option<String>),
}

impl Needs {
    /// The use of a dependency the manifest may list that an import of code of another part is, as [`Needs::used`]
    /// makes one of what the manifest must list: only a dependency that is listed is used by it, and none is missing.
    fn credit(&self, file: &str, line: usize, shown: String, test: bool) -> Option<Use> {
        let (Needs::Beside(package) | Needs::Absent(Some(package))) = self else {
            return None;
        };
        Some(Use {
            file: file.to_string(),
            line,
            shown,
            package: package.clone(),
            test,
            unit: None,
        })
    }

    /// The import at `line` of `file`, shown as `shown`, as a use, with the first part of the import when it is only
    /// taken to be of the package; `None` when it needs nothing.
    fn used(
        self,
        file: &str,
        line: usize,
        shown: String,
        test: bool,
    ) -> Option<(Use, Option<String>)> {
        let (package, unit, guess) = match self {
            Needs::Nothing | Needs::Beside(_) | Needs::Absent(_) => return None,
            Needs::Unit(package, name) => (package, Some(name), None),
            Needs::Package(package, guess) => (package, None, guess),
        };
        let used = Use {
            file: file.to_string(),
            line,
            shown,
            package,
            test,
            unit,
        };
        Some((used, guess))
    }
}

/// What the imports of the files that are read need, taken in one at a time.
#[derive(Default)]
struct Collected {
    /// What each manifest must list, by its path, with the imports that need it
    uses: BTreeMap<String, Vec<Use>>,
    /// By the path of a manifest, the imports that are uses of a dependency it lists and ask it to list none: those of
    /// the files that are moving, and of code of another part
    moved_by: BTreeMap<String, Vec<Use>>,
    /// Every import of a package, whether or not the unit has a manifest to compare it with
    packages: Vec<Use>,
    /// The first part of the import of each package that is taken to be of the distribution named like it, by the path
    /// of the manifest and the package: Python's alone
    guesses: BTreeMap<(String, String), String>,
}

impl Collected {
    /// Takes in what the import at `line` of `file`, shown as `shown`, needs, for the manifest at `manifest`.
    fn take(
        &mut self,
        manifest: &str,
        needed: Needs,
        file: &str,
        line: usize,
        shown: String,
        test: bool,
    ) {
        // Counted with what the code that is moving imports: a use of a dependency the manifest lists, and no package
        // the manifest must list
        if let Some(credit) = needed.credit(file, line, shown.clone(), test) {
            self.moved_by
                .entry(manifest.to_string())
                .or_default()
                .push(credit);
            return;
        }
        let Some((used, guess)) = needed.used(file, line, shown, test) else {
            return;
        };
        if let Some(guess) = guess {
            self.guesses
                .entry((manifest.to_string(), used.package.clone()))
                .or_insert(guess);
        }
        if used.unit.is_none() {
            self.packages.push(used.clone());
        }
        self.uses
            .entry(manifest.to_string())
            .or_default()
            .push(used);
    }
}

/// The packages the code of a project imports, and what its manifests list: what the allowlist of the inner layers
/// (`inner_io.rs`) is judged by, read as the dependencies check reads them.
#[derive(Debug, Default)]
pub struct Packages {
    /// Whether any manifest was read
    pub manifests: bool,
    /// What every manifest read lists, of any kind, as the language compares names
    pub listed: BTreeSet<String>,
    /// Each import of a package, in the order of the files and the lines of the code of the layers and the entry
    /// files, then the tests
    pub uses: Vec<Use>,
}

/// What the dependencies check reads of `declared`, with the findings dropped: Python and TypeScript only.
pub fn packages(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
) -> io::Result<Packages> {
    let read = read_all(tree, parsers, declared, Ask::Whole(&[]), &mut Vec::new())?;
    Ok(Packages {
        manifests: read.any,
        listed: read.listed,
        uses: read.packages,
    })
}

/// Every import of a package, as the check reads one, in each of the code files `files` that are moving into the
/// layers (`moving` in the declaration): the packages they need as the code of a layer would, from the manifest each
/// file is under. They are compared with no manifest, as the code of no layer is. Python and TypeScript only.
pub fn packages_of(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    files: &[String],
) -> io::Result<Vec<Use>> {
    Ok(read_all(tree, parsers, declared, Ask::Moving(files), &mut Vec::new())?.moving)
}

/// Every finding of the dependencies check of `declared`, in the order of the manifests. An error is a file that
/// could not be read at all.
pub fn problems(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
) -> io::Result<Vec<String>> {
    Ok(checked(tree, parsers, declared)?.found)
}

/// What the dependencies check found, with the manifests it read.
#[derive(Debug, Default)]
pub struct Checked {
    /// Every finding, in the order of the manifests
    pub found: Vec<String>,
    /// What each manifest of a unit lists, by its path: only a manifest that was there and could be read (one that
    /// could not is a finding in `found`)
    pub listings: BTreeMap<String, Listing>,
}

/// [`problems`], and the manifests it read, for the check that reads the same files after it.
pub fn checked(tree: &dyn Tree, parsers: &dyn Parsers, declared: &Declared) -> io::Result<Checked> {
    let Some(layout) = &declared.layout else {
        // A repository of records only has no code to compare
        return Ok(Checked::default());
    };
    let mut found = Vec::new();
    // The files that are moving are read for one rule: a runtime dependency only they import is used. Rust has none to
    // read: what it compares is the crates of the layers and of the entry files, and a moving crate is none of those
    let moving = if layout.language.reads_moving_imports() {
        crate::direction::moving_files(tree, declared)?
    } else {
        Vec::new()
    };
    let read = read_all(tree, parsers, declared, Ask::Whole(&moving), &mut found)?;
    if read.any {
        for name in
            domain::dependencies::stale(&without_import(declared, layout.language), &read.runtime)
        {
            found.push(format!(
                "{}: without_import under [dependencies] lists {name}, which no manifest lists as a dependency: take \
                 it out",
                domain::declaration::DECLARATION
            ));
        }
    }
    Ok(Checked {
        found,
        listings: read.listings,
    })
}

/// What a reading is for.
#[derive(Clone, Copy)]
enum Ask<'a> {
    /// The manifests and every import of the code the check reads, compared; with the files that are moving, whose
    /// imports count as uses of a runtime dependency and are compared with nothing else
    Whole(&'a [String]),
    /// The imports of a package in these files that are moving, and nothing else: the code of the layers is not read
    Moving(&'a [String]),
}

/// The manifests and the code of `declared` read by the reader of its language, the findings of the comparison into
/// `found`, or, when only the files that are moving are asked for, the imports of a package in them.
fn read_all(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    ask: Ask,
    found: &mut Vec<String>,
) -> io::Result<ManifestsRead> {
    let Some(layout) = &declared.layout else {
        return Ok(ManifestsRead::default());
    };
    let places = present_places(tree, declared);
    match layout.language {
        Language::Python => python::python(tree, parsers, declared, layout, &places, ask, found),
        Language::TypeScript => {
            typescript::typescript(tree, parsers, declared, layout, &places, ask, found)
        }
        Language::Rust => {
            let entries = declared.entries(&table());
            rust::rust(tree, parsers, declared, layout, &places, &entries, found)
        }
    }
}

/// The names `without_import` lists, as the language compares names.
fn without_import(declared: &Declared, language: Language) -> Vec<String> {
    declared
        .declaration
        .dependencies
        .without_import
        .iter()
        .map(|name| normalized(language, name.trim()))
        .collect()
}

/// A name as the language compares names.
fn normalized(language: Language, name: &str) -> String {
    match language {
        Language::Python => domain::dependencies::python::normalize(name),
        Language::TypeScript => name.to_string(),
        Language::Rust => domain::dependencies::rust::normalize(name),
    }
}

/// The manifest the file at `path`, which is moving, counts for: the directory of the one it is under
/// ([`manifest_dir_of`]), and its path. A file under no unit's manifest is still read for the packages it imports, and
/// counts for none (`None`, and an empty path): crediting a manifest it does not sit under could hide a dependency that
/// is unused there.
fn counted_for<'a>(layout: &Layout, units: &'a [Unit], path: &str) -> (Option<&'a str>, String) {
    let directory = manifest_dir_of(units, path);
    let manifest = directory.map_or_else(String::new, |dir| join(dir, &layout.manifest));
    (directory, manifest)
}

/// The manifest at `path`, read: `None` when there is none, which is no finding (a unit with no manifest is not
/// compared with it), or when it cannot be read, which is one in `found`.
pub(crate) fn listing(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    language: Language,
    path: &str,
    found: &mut Vec<String>,
) -> io::Result<Option<Listing>> {
    if !is_file(tree, path) {
        return Ok(None);
    }
    let Some(source) = read_code(tree, path, "dependencies", found)? else {
        return Ok(None);
    };
    match parsers.listing(language, &source) {
        Ok(listing) => Ok(Some(listing)),
        Err((line, why)) => {
            let format = match language {
                Language::TypeScript => "JSON",
                Language::Python | Language::Rust => "TOML",
            };
            found.push(format!(
                "{path}:{line}: cannot be read as {format} ({why}), so its dependencies cannot be compared with the \
                 imports: fix the file"
            ));
            Ok(None)
        }
    }
}

/// The problems of the manifest at `manifest`, whose dependencies are `listing`, with the imports of the files of its
/// unit (`uses`) and of the files that are moving (`moved_by`), each by the path of a manifest.
fn judge_manifest(
    language: Language,
    manifest: &str,
    listing: &Listing,
    uses: &BTreeMap<String, Vec<Use>>,
    moved_by: &BTreeMap<String, Vec<Use>>,
    without: &[String],
) -> Vec<Problem> {
    let used = uses.get(manifest).map_or(&[][..], Vec::as_slice);
    let moving = moved_by.get(manifest).map_or(&[][..], Vec::as_slice);
    judge_with_moving(language, listing, used, moving, without)
}

/// The path of the manifest `unit` is compared with.
pub(crate) fn manifest_of(layout: &Layout, unit: &Unit) -> String {
    join(unit.manifest_dir(), &layout.manifest)
}

/// The manifest of each unit that has one, by its path, each read once even when units share it. A manifest that cannot
/// be read is a finding in `found`.
fn read_listings(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    layout: &Layout,
    units: &[Unit],
    found: &mut Vec<String>,
) -> io::Result<BTreeMap<String, Listing>> {
    let mut listings = BTreeMap::new();
    let mut tried: BTreeSet<String> = BTreeSet::new();
    for unit in units {
        let path = manifest_of(layout, unit);
        if tried.insert(path.clone())
            && let Some(read) = listing(tree, parsers, layout.language, &path, found)?
        {
            listings.insert(path, read);
        }
    }
    Ok(listings)
}

/// What a reading asked for only the files that are moving gives: the imports of a package in them. The code of the
/// layers is no part of what was asked for.
fn only_moving(moved: Vec<(String, Use)>) -> ManifestsRead {
    ManifestsRead {
        moving: moved
            .into_iter()
            .map(|(_, used)| used)
            .filter(|used| used.unit.is_none())
            .collect(),
        ..ManifestsRead::default()
    }
}

/// The imports of the files that are moving, by the manifest each counts for ([`counted_for`]): where a runtime
/// dependency is used by them, which count for that and nothing else.
fn by_manifest(moved: Vec<(String, Use)>) -> BTreeMap<String, Vec<Use>> {
    let mut by_manifest: BTreeMap<String, Vec<Use>> = BTreeMap::new();
    for (manifest, used) in moved {
        by_manifest.entry(manifest).or_default().push(used);
    }
    by_manifest
}
