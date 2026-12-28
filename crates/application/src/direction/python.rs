//! The direction check of a Python project, read from the tree. Each module is found by `lookup.rs`, and each file is
//! read as the module its path in the project says (`Declared::in_project`, which every check that reads Python passes
//! to the reader). An import that a vocabulary may allow is judged by how the reader says it was written
//! (`Source::forms`).
//!
//! The rules: "Python imports", "Python imports of a test", "The vocabularies a port imports",
//! "Imports of an entry file", "Imports between units" and "Parts" in SPECIFICATION.md.

use std::collections::BTreeMap;
use std::io;

use super::lookup::{By, Lookup, has_python};
use super::moving::{Moving, python_files};
use super::templates::templates;
use super::vocabulary::Landings;
use super::{At, Direction, layer_files, misread, test_dirs};
use crate::dependencies::listing;
use crate::tree::{Resolver, Seen, entry_files, is_dir, is_file, read_code};
use domain::code::{Form, module_parts, python_module_files};
use domain::declaration::{Beside, Declared};
use domain::dependencies::python::distribution_of;
use domain::direction::{
    Landing, Way, absent_at, entry_imported, judged_landing, landing_of, names_the_program,
};
use domain::file_imports::FileImport;
use domain::layers::{Language, Layout, Place, Table, table};
use domain::moving::Barred;
use domain::outside::{Why, listed_in};
use domain::owners::manifest_dir_of;
use domain::paths::{join, parent, within};
use domain::readers::read_of;
use domain::units::Unit;
use domain::vocabulary;
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// The direction check of a Python project: every import of a `.py` file in a layer, of the entry file and of the
/// package file of a unit, as the module it names.
pub(super) fn python<'a>(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &'a Declared,
    layout: &Layout,
    places: &[&'a Place],
    entries: &'a [Place],
    moving: &mut Moving<'a>,
) -> io::Result<Direction> {
    let units = &declared.units;
    let package_files = package_files(tree, layout, &table(), units)?;
    let others = entry_files(tree, entries).into_iter().chain(
        package_files
            .iter()
            .map(|(path, place)| (path.clone(), place)),
    );
    let files = layer_files(tree, layout, places, others, |path| {
        module_parts(path).join("/")
    })?;
    let mut walk = Walk {
        tree,
        parsers,
        declared,
        layout,
        places,
        entries,
        // Where each unit is looked up: the directory that holds it, by the name Python imports it as
        imported: units.iter().filter_map(Unit::python_import).collect(),
        lookup: Lookup::read(tree, parsers, declared, layout)?,
        // The files read are the layers', the entry files' and the packages': none is a test, and no test is read
        tests: test_dirs(tree, layout, units),
        resolver: Resolver::new(tree),
        seen: Seen::new(tree),
        landings: Landings::new(tree, parsers, layout.language),
        moving,
        direction: Direction::default(),
    };
    for (path, from) in files {
        walk.file(&path, from)?;
    }
    walk.finish()
}

/// The walk of the files of a Python project: what it has found, and what every import is judged with.
struct Walk<'a, 'r> {
    tree: &'r dyn Tree,
    parsers: &'r dyn Parsers,
    declared: &'a Declared,
    layout: &'r Layout,
    places: &'r [&'a Place],
    /// The entry files of the units, there or not
    entries: &'a [Place],
    /// The directory that holds each unit, by the name Python imports the unit as
    imported: BTreeMap<&'a str, &'a str>,
    lookup: Lookup<'r>,
    /// The directories of tests ([`test_dirs`])
    tests: Vec<String>,
    resolver: Resolver<'r>,
    seen: Seen<'r>,
    /// What the files that `protocol.inbound` imports from its own unit's `domain` define, each read once
    landings: Landings<'r>,
    moving: &'r mut Moving<'a>,
    direction: Direction,
}

impl<'a> Walk<'a, '_> {
    /// One file of a layer, an entry file or the package file of a unit: each of its imports.
    fn file(&mut self, path: &str, from: &Place) -> io::Result<()> {
        let problems = &mut self.direction.problems;
        let Some(source) = read_code(self.tree, path, "imports", problems)? else {
            return Ok(());
        };
        let read = self.parsers.python(&source, self.declared.in_project(path));
        if let Some((line, why)) = &read.error {
            problems.push(misread(path, "Python", *line, why));
        }
        for (index, (line, module)) in read.imports.into_iter().enumerate() {
            let dotted = module.join(".");
            let at = At {
                path,
                line,
                from,
                name: &dotted,
            };
            self.import(at, &module, read.forms.get(index))?;
        }
        Ok(())
    }

    /// One import, through the steps [`At`] lists. `module` is what it names, and `form` how it is written.
    fn import(&mut self, at: At, module: &[String], form: Option<&Form>) -> io::Result<()> {
        let (tree, declared, places) = (self.tree, self.declared, self.places);
        let Some((target, by)) = self.resolve(at, module, form) else {
            return Ok(());
        };
        let what = format!("imports {}", at.name);
        // Before the place it lands in, whatever that is: no part imports another, and `unchecked` and `moving`,
        // which leave out what a part checks, leave no import of another part out
        if let Some((other, landed)) = beside_module(declared, &self.imported, module, &target) {
            self.direction
                .of_another_part(at, &format!("{what} ({landed})"), other);
            return Ok(());
        }
        self.moving.read_by(at.from, || python_files(&target));
        if let Some(test) = self.test_of(&target) {
            self.direction.of_a_test(at, &what, &test);
            return Ok(());
        }
        if let Some(entry) = self.entry_of(at.path, module, form, &target) {
            if let Some(entry) = entry {
                self.direction.of_an_entry(at, &what, &entry, self.entries);
            }
            return Ok(());
        }
        // What an inner layer reads of the code that no check reads, which the direction check lets through, and
        // what a file of any layer does, for the share of its layer that reads it
        let mut files = python_files(&target);
        // Asked before the places that are there, which the one declared absent is not among
        if listed_in(declared, &files).is_none()
            && let Some(place) = self.absent_of(at.path, module, &target, by)?
        {
            self.direction
                .of_an_absent(at, &what, place, &Way::default());
            return Ok(());
        }
        let to = landing_of(&target, places, &declared.units);
        if to.is_none() {
            files.extend(listed_module(declared, module).unwrap_or_default());
        }
        self.direction
            .listed(declared, at, places, || files.clone());
        let Some(to) = to else {
            self.judge_nowhere(at, by, &files);
            return Ok(());
        };
        self.direction
            .file_imports
            .push(FileImport::of(at.path, at.from, places, to));
        // A file of a layer that the walk leaves out, which no check reads
        if let Landing::Place(layer) = to
            && let Some(found) = unseen_module(tree, &self.seen, &layer.path, &target)?
        {
            self.direction.unseen(at, layer, found);
        }
        self.judge(at, to, &what, by, form)?;
        self.direction.linked(at, to);
        self.direction.reads.extend(read_of(at.from, to, at.name));
        Ok(())
    }

    /// The place declared absent that the import by the file at `path`, of `module`, is of ([`absent_module`]).
    fn absent_of(
        &self,
        path: &str,
        module: &[String],
        target: &str,
        by: By,
    ) -> io::Result<Option<&'a Place>> {
        absent_module(self.tree, self.declared, path, module, target, by, |name| {
            let Some(directory) = manifest_dir_of(&self.declared.units, path) else {
                return Ok(false);
            };
            let manifest = join(directory, &self.layout.manifest);
            let read = listing(
                self.tree,
                self.parsers,
                Language::Python,
                &manifest,
                &mut Vec::new(),
            )?;
            Ok(read.is_some_and(|listing| listing.deps.iter().any(|dep| dep.name == name)))
        })
    }

    /// The test that the module at `target` is, as a finding says so: `None` when it is none.
    fn test_of(&self, target: &str) -> Option<String> {
        let dir = self.tests.iter().find(|dir| within(target, dir))?;
        Some(format!("in {dir}/, which holds tests"))
    }

    /// The entry file that the import by the file at `path`, of the module at `target`, is of, as a finding says
    /// which: `None` when it is of none, and `Some(None)` for `__main__` in an entry file, which is that file itself,
    /// so that nothing of the import is judged.
    fn entry_of(
        &self,
        path: &str,
        module: &[String],
        form: Option<&Form>,
        target: &str,
    ) -> Option<Option<String>> {
        if names_the_program(module, form.is_some_and(|form| form.relative)) {
            let itself = self.entries.iter().any(|entry| entry.path == path);
            let program = "the program that started, which is an entry file";
            return Some((!itself).then(|| program.to_string()));
        }
        // The module Python loads for the name: the longest part of it that a file is, in the case the tree has it
        let there = python_files(target)
            .into_iter()
            .find(|file| self.tree.found(file) == Some(false))
            .map(|file| self.resolver.of(&file));
        let files: Vec<String> = there.into_iter().collect();
        let entry = entry_imported(&files, path, self.entries)?;
        Some(Some(format!("the entry file {entry}")))
    }

    /// Where the module is, from the root, and how it was found. `None` ends the import there: it is by the name of
    /// the package that units share, which is a problem.
    fn resolve(&mut self, at: At, module: &[String], form: Option<&Form>) -> Option<(String, By)> {
        let At {
            path,
            line,
            name: dotted,
            ..
        } = at;
        let relative = form.is_some_and(|form| form.relative);
        let found = self.lookup.find(path, module, relative);
        // A file this check reads is always of a unit, so it never finds the package units share as code of no
        // unit. Should a declaration give one none, its import by that name lands in no layer, and says so
        if found.by == By::Shared {
            let name = self.lookup.shared_name(path).unwrap_or_default();
            self.direction.problems.push(format!(
                "{path}:{line}: imports {dotted} by {name}, the name of the package that units share, and lands \
                 in no layer, so its layer cannot be judged: import a module of a layer, through the name of its \
                 unit or by the layer's name from the root of the project"
            ));
            return None;
        }
        Some((self.resolver.of(&found.path), found.by))
    }

    /// An import that lands in no unit: a problem when it is by the name of the file's own package and in no path the
    /// declaration lists (`files`), as nothing else would say that it is not judged.
    fn judge_nowhere(&mut self, at: At, by: By, files: &[String]) {
        let At {
            path,
            line,
            name: dotted,
            ..
        } = at;
        if let Some(name) = self.lookup.own_name(path).filter(|_| by == By::Own)
            && listed_in(self.declared, files).is_none()
        {
            self.direction.problems.push(format!(
                "{path}:{line}: imports {dotted} by {name}, the name of its own package, and lands in no \
                 layer, so its layer cannot be judged: import a module of a layer, through the name of the \
                 package or by the layer's name from the root of the project"
            ));
        }
    }

    /// The finding for the import, when it has one. A `protocol.inbound` importing its own unit's `domain` is judged
    /// by the names it takes, not by the table.
    fn judge(
        &mut self,
        at: At,
        to: Landing,
        what: &str,
        by: By,
        form: Option<&Form>,
    ) -> io::Result<()> {
        let named = self.landings.named(at.from, to, |place| {
            named_in(
                self.tree,
                &self.resolver,
                &self.lookup,
                at.path,
                place,
                form?,
            )
        })?;
        if let Some((taken, defined)) = named {
            self.direction.forbidden.extend(vocabulary::judged(
                at.path, at.line, at.name, what, &taken, defined,
            ));
        } else {
            // A name that no unit gives, found in a layer of a unit at the root
            let bare = !matches!(by, By::Unit | By::Own) && at_root(to, &self.declared.units);
            self.direction.forbidden.extend(judged_landing(
                at.path,
                at.line,
                at.name,
                what,
                at.from,
                to,
                &Way::Module { bare },
            ));
        }
        Ok(())
    }

    /// What the walk says once every file is read: the code that is moving, then the templates.
    fn finish(mut self) -> io::Result<Direction> {
        self.read_moving()?;
        self.direction.templates = templates(
            self.tree,
            self.layout,
            self.places,
            &self.declared.units,
            &mut self.direction.problems,
            &mut self.direction.forbidden,
        )?;
        Ok(self.direction)
    }

    /// What each of the files that are moving imports, as the module it names: a file or a package of another that is
    /// moving, or else where it lands in the layers. A file it cannot read is no finding: the code that is moving is
    /// not checked.
    fn read_moving(&mut self) -> io::Result<()> {
        let (tree, declared) = (self.tree, self.declared);
        for path in self.moving.files() {
            let Some(source) = read_code(tree, &path, "imports", &mut Vec::new())? else {
                continue;
            };
            let read = self.parsers.python(&source, declared.in_project(&path));
            for ((_, module), form) in read.imports.iter().zip(&read.forms) {
                let found = self.lookup.find(&path, module, form.relative);
                // The package units share, of no unit, lands nowhere: it says nothing of where the file would go
                if found.by == By::Shared {
                    continue;
                }
                let at = self.resolver.of(&found.path);
                let what = format!("imports {}", module.join("."));
                if let Some(test) = self.test_of(&at) {
                    self.moving
                        .bars(&path, Barred::Test(format!("{what}, {test}")));
                } else if let Some(Some(entry)) = self.entry_of(&path, module, Some(form), &at) {
                    self.moving
                        .bars(&path, Barred::Entry(format!("{what}, {entry}")));
                }
                self.moving.imports(
                    &path,
                    python_files(&at),
                    landing_of(&at, self.places, &declared.units),
                );
            }
        }
        Ok(())
    }
}

/// The file of the module at `at`, from the root, imported into the directory `layer` that no check reads, with why
/// ([`Seen::unseen`]): the module itself and each package above it down to the layer are asked, as Python loads them
/// all. Of the two files a module may be, the one that is there is asked, and both where neither is, so that a fresh
/// checkout and a machine that has built tell the same.
fn unseen_module(
    tree: &dyn Tree,
    seen: &Seen,
    layer: &str,
    at: &str,
) -> io::Result<Option<(String, Why)>> {
    let mut module = at;
    while within(module, layer) {
        let files: Vec<String> = python_module_files(module)
            .into_iter()
            .filter(|file| within(file, layer))
            .collect();
        let mut walked = false;
        for file in &files {
            walked |= seen.walks(layer, file)?;
        }
        if walked {
            module = parent(module);
            continue;
        }
        let there = files.iter().find(|file| tree.found(file) == Some(false));
        let judged = there.map_or(files.as_slice(), std::slice::from_ref);
        for file in judged {
            if let Some(why) = seen.unseen(layer, file)? {
                return Ok(Some((file.clone(), why)));
            }
        }
        module = parent(module);
    }
    Ok(None)
}

/// The place declared absent that an import of `module` by the file at `file` is of, `target` and `by` being where and
/// how [`Lookup`] found it: "Imports of what is declared absent" in SPECIFICATION.md. `listed` says whether the file's
/// manifest lists a distribution.
pub(crate) fn absent_module<'a>(
    tree: &dyn Tree,
    declared: &'a Declared,
    file: &str,
    module: &[String],
    target: &str,
    by: By,
    listed: impl FnOnce(&str) -> io::Result<bool>,
) -> io::Result<Option<&'a Place>> {
    let mut targets = vec![target.to_string()];
    if by == By::Nowhere {
        let from_root = module.join("/");
        let mut at = parent(file);
        while at != declared.home && !at.is_empty() {
            targets.push(join(at, &from_root));
            at = parent(at);
        }
    }
    // A module of the place's name that is a file is no layer
    let found = targets.iter().find_map(|target| {
        absent_at(target, declared).filter(|place| !is_file(tree, &format!("{}.py", place.path)))
    });
    let mapped = &declared.declaration.dependencies.imports;
    if found.is_some() && by == By::Nowhere && listed(&distribution_of(module, mapped).0)? {
        return Ok(None);
    }
    Ok(found)
}

/// The part beside this one that `module` is in, and the path it is at, when it is code of another part: where this
/// part's lookup found it (`at`) is in one, or its first name is that of a unit of another part (`imported` holds the
/// names of this part's own units). No file is read for it.
pub(crate) fn beside_module<'a>(
    declared: &'a Declared,
    imported: &BTreeMap<&str, &str>,
    module: &[String],
    at: &str,
) -> Option<(&'a Beside, String)> {
    if declared.beside.is_empty() {
        return None;
    }
    if let Some(other) = declared.elsewhere(at) {
        return Some((other, at.to_string()));
    }
    let first = module.first()?;
    if imported.contains_key(first.as_str()) {
        return None;
    }
    let from_root = module.join("/");
    let by_unit = declared
        .beside
        .iter()
        .filter(|other| other.language == Language::Python)
        .flat_map(|other| &other.units)
        .filter_map(Unit::python_import)
        .find(|(name, _)| name == first)
        .map(|(_, directory)| join(directory, &from_root));
    by_unit.and_then(|path| Some((declared.elsewhere(&path)?, path)))
}

/// The files `module` may be, by its path from the root of the repository, when a part imports it and the whole
/// repository lists that path in `unchecked` or `moving`. `None` when it does not, and for a project of one stack,
/// which looks every module up from the root already.
pub(crate) fn listed_module(declared: &Declared, module: &[String]) -> Option<Vec<String>> {
    if declared.home.is_empty() || module.is_empty() {
        return None;
    }
    let files = python_files(&module.join("/"));
    listed_in(declared, &files).map(|_| files)
}

/// Whether the module at `at`, the path from the root where it is found, is a file of a path `unchecked` or `moving`
/// lists, and so code of the repository and no package. It is asked of the path alone, so it answers for a module
/// that is found nowhere too.
pub(crate) fn listed_at(declared: &Declared, at: &str) -> bool {
    !at.is_empty() && listed_in(declared, &python_files(at)).is_some()
}

/// Whether a part's import whose first name is `name` names a directory or a `.py` file at the root of the repository
/// that is likely code of the repository rather than a package, which the findings on the package say.
pub(crate) fn at_the_root(tree: &dyn Tree, declared: &Declared, name: &str) -> bool {
    let file = format!("{name}.py");
    let module = |dir: &str| {
        declared
            .layout
            .as_ref()
            .is_some_and(|layout| has_python(tree, layout, dir))
    };
    !declared.home.is_empty()
        && ((tree.found(name) == Some(true) && declared.in_no_part(name) && module(name))
            || (tree.found(&file) == Some(false) && declared.in_no_part(&file)))
}

/// The file of the module that an import of the `domain` of `to` is of, and the names it takes from it, for what a
/// `protocol.inbound` may read of its own unit's `domain`. The reader says how the import was written (`Form`): the
/// module and the name it takes. No name is taken by `import m.n`, nor by a name that is a module; `from m import *`
/// takes `*`.
///
/// `None` when the file of the module is not in `domain`: the table judges the import.
fn named_in(
    tree: &dyn Tree,
    resolver: &Resolver,
    lookup: &Lookup,
    file: &str,
    to: &Place,
    form: &Form,
) -> Option<(String, Vec<String>)> {
    let target = lookup.find(file, &form.module, form.relative).path;
    if target.is_empty() {
        return None;
    }
    let at = resolver.of(&target);
    let in_domain = |file: &String| is_file(tree, file) && within(file, &to.path);
    let file = python_module_files(&at).into_iter().find(in_domain)?;
    let taken = match form.name.as_deref() {
        None => Vec::new(),
        Some("*") => vec!["*".to_string()],
        Some(name) => {
            let own = join(&at, name);
            if python_module_files(&own).iter().any(in_domain) {
                Vec::new()
            } else {
                vec![name.to_string()]
            }
        }
    };
    Some((file, taken))
}

/// Whether an import lands in a place of the unit that sits at the root of the project.
fn at_root(to: Landing, units: &[Unit]) -> bool {
    match to {
        Landing::Place(place) => units
            .iter()
            .any(|unit| unit.name == place.unit.name && unit.at_home()),
        Landing::InUnit(_) => false,
    }
}

/// The code files that sit directly in the directory of a unit and belong to its package (`__init__.py`), each as a
/// place that imports no layer. A unit at the root has none: its package file is the project's, and a unit whose
/// directory is not there is the structure check's to say.
pub(crate) fn package_files(
    tree: &dyn Tree,
    layout: &Layout,
    table: &Table,
    units: &[Unit],
) -> io::Result<Vec<(String, Place)>> {
    let mut found = Vec::new();
    for unit in units.iter().filter(|unit| unit.declared && !unit.at_home()) {
        if !is_dir(tree, &unit.path) {
            continue;
        }
        for (name, is_dir) in tree.entries(&unit.path)? {
            if !is_dir && layout.is_unit_file(&name) {
                let path = join(&unit.path, &name);
                let place = unit.own_file_place(layout, table, &path);
                found.push((path, place));
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::super::read;
    use crate::tree::fake::Fake;
    use domain::declaration::{Declared, parse_declaration};
    use domain::forbidden::Rule;
    use domain::paths::join;
    use infrastructure::outbound::readers::Readers;

    /// A `[[unit]]` table: `more` is the lines after its `path`, each ending in a newline.
    fn unit(name: &str, path: &str, more: &str) -> String {
        format!("[[unit]]\nname = \"{name}\"\npath = \"{path}\"\n{more}")
    }

    /// The declaration of a Python project with the `[[unit]]` tables `units`.
    fn declaration(units: &[String]) -> String {
        format!(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n{}",
            units.join("\n")
        )
    }

    /// Every layer and level there is, which a unit that lacks nothing holds.
    const ALL: &[&str] = &[
        "domain",
        "application",
        "protocol/inbound",
        "protocol/outbound",
        "infrastructure/inbound",
        "infrastructure/outbound",
        "composition",
    ];

    /// What an app that has an entry holds.
    const APP: &[&str] = &[
        "infrastructure/inbound",
        "infrastructure/outbound",
        "composition",
    ];

    /// The line of an app's `absent`.
    const APP_ABSENT: &str = "absent = [\"domain\", \"application\", \"protocol\"]\n";

    /// What the direction check finds in a project that declares `units`, in the tree made of the layers each unit
    /// holds (a directory and the layers in it, each an empty package) and of `files`: what the table forbids as the
    /// findings say it, and every problem.
    fn check(
        units: &[String],
        layers: &[(&str, &[&str])],
        files: &[(&str, &str)],
    ) -> (Vec<String>, Vec<String>) {
        let declared = Declared::new(parse_declaration(&declaration(units)).unwrap())
            .unwrap_or_else(|e| panic!("{e:#?}"));
        let mut tree: Vec<(String, &str)> = Vec::new();
        for (at, names) in layers {
            tree.extend(
                names
                    .iter()
                    .map(|name| (join(at, &format!("{name}/__init__.py")), "")),
            );
        }
        tree.extend(files.iter().map(|(path, text)| (path.to_string(), *text)));
        let tree: Vec<(&str, &str)> = tree.iter().map(|(p, t)| (p.as_str(), *t)).collect();
        let found = read(&Fake::new(&tree), &Readers, &declared).unwrap();
        // By file, as the layers' files come before the entry files
        let mut forbidden: Vec<String> = found.forbidden.into_iter().map(|f| f.detail).collect();
        forbidden.sort();
        (forbidden, found.problems)
    }

    #[test]
    fn a_file_of_a_layer_the_declaration_gave_no_unit_would_say_its_import_of_the_shared_package_lands_in_no_layer()
     {
        // Planted: the paths of the units hold their layers, so no declaration gives a file of a layer no unit. Moving
        // the units away once the places are made leaves the layers of billing of no unit, under the manifest both
        // units share
        let units = [
            unit("billing", "src/billing", "root = \".\"\n"),
            unit("shop", "src/shop", "root = \".\"\n"),
        ];
        let mut declared = Declared::new(parse_declaration(&declaration(&units)).unwrap())
            .unwrap_or_else(|e| panic!("{e:#?}"));
        for unit in &mut declared.units {
            unit.path = format!("elsewhere/{}", unit.name);
        }
        let tree = Fake::new(&[
            ("pyproject.toml", "[project]\nname = \"kit\"\n"),
            ("src/billing/domain/__init__.py", ""),
            ("src/billing/domain/money.py", ""),
            ("src/billing/application/__init__.py", ""),
            (
                "src/billing/application/pay.py",
                "from kit.domain import money\n",
            ),
        ]);
        let found = read(&tree, &Readers, &declared).unwrap();
        assert_eq!(
            found.problems,
            [
                "src/billing/application/pay.py:1: imports kit.domain.money by kit, the name of the package that \
                 units share, and lands in no layer, so its layer cannot be judged: import a module of a layer, \
                 through the name of its unit or by the layer's name from the root of the project"
            ]
        );
    }

    /// A modular monolith: the units sit side by side at the root, where the program starts.
    fn monolith() -> Vec<String> {
        vec![
            unit("core", "core", "shared = true\n"),
            unit("billing", "billing", ""),
            unit("shipping", "shipping", ""),
            unit(
                "cli",
                "cli",
                &format!("entry = [\"cli/__main__.py\"]\n{APP_ABSENT}"),
            ),
        ]
    }

    const MONOLITH: &[(&str, &[&str])] = &[
        ("core", ALL),
        ("billing", ALL),
        ("shipping", ALL),
        ("cli", APP),
    ];

    #[test]
    fn in_a_modular_monolith_a_unit_is_imported_by_its_name_from_the_root() {
        let (forbidden, problems) = check(
            &monolith(),
            MONOLITH,
            &[
                // The shared unit's domain, the unit's own layers by name and relatively
                (
                    "billing/application/pay.py",
                    "from core.domain import money\nfrom billing.domain import invoice\nfrom ..domain import fee\n",
                ),
                // A unit that is not shared is no one's to import
                (
                    "billing/domain/invoice.py",
                    "from shipping.domain import parcel\n",
                ),
                (
                    "shipping/composition/wire.py",
                    "from billing.domain import invoice\n",
                ),
                // The composition of a unit reads the shared unit through its protocol and its domain (the value types
                // the ports take), and builds none of its insides
                (
                    "billing/composition/wire.py",
                    "from core.protocol.inbound import port\nfrom core.domain import money\n\
                     from core.infrastructure.outbound import db\n",
                ),
                // An app's composition wires the units that are not shared, through their composition and protocol,
                // and builds none of their insides; of the shared unit it reads the domain too
                (
                    "cli/composition/wire.py",
                    "from billing.composition import wire\nimport shipping.protocol.outbound\n\
                     import shipping.infrastructure.outbound.db\nfrom core.domain import money\n\
                     from core.application import pay\n",
                ),
                // The entry file reads its own unit's composition, and not another's
                (
                    "cli/__main__.py",
                    "from cli.composition import wire\nfrom billing.composition import wire as other\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "billing/composition/wire.py:3: imports core.infrastructure.outbound.db, in infrastructure.outbound of \
                 unit core; the composition of a unit imports only the protocol and domain of a shared unit: core \
                 builds its own insides in its own composition",
                "billing/domain/invoice.py:1: imports shipping.domain.parcel, in domain of unit shipping; billing \
                 imports no unit that is not shared, and shipping is not: an app's composition wires the two",
                "cli/__main__.py:2: imports billing.composition.wire, in composition of unit billing; cli imports no \
                 unit that is not shared, and billing is not: an app's composition wires the two",
                "cli/composition/wire.py:3: imports shipping.infrastructure.outbound.db, in infrastructure.outbound \
                 of unit shipping; the composition of an app imports only the composition and protocol of a unit \
                 that is not shared: shipping builds its own insides in its own composition",
                "cli/composition/wire.py:5: imports core.application.pay, in application of unit core; the \
                 composition of an app imports only the composition, protocol and domain of a shared unit: core \
                 builds its own insides in its own composition",
                "shipping/composition/wire.py:1: imports billing.domain.invoice, in domain of unit billing; shipping \
                 imports no unit that is not shared, and billing is not: an app's composition wires the two",
            ]
        );
    }

    #[test]
    fn an_import_by_a_literal_through_importlib_or_dunder_import_is_judged_as_the_import_statement_is()
     {
        let (forbidden, problems) = check(
            &monolith(),
            MONOLITH,
            &[
                (
                    "shipping/application/q1.py",
                    "import importlib\nimportlib.import_module(\"billing.domain.invoice\")\n",
                ),
                (
                    "shipping/application/q2.py",
                    "__import__(\"billing.domain.invoice\")\n",
                ),
                // Built at run time: not seen
                (
                    "shipping/application/q3.py",
                    "import importlib\nname = \"billing.domain.invoice\"\nimportlib.import_module(name)\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "shipping/application/q1.py:2: imports billing.domain.invoice, in domain of unit billing; shipping \
                 imports no unit that is not shared, and billing is not: an app's composition wires the two",
                "shipping/application/q2.py:1: imports billing.domain.invoice, in domain of unit billing; shipping \
                 imports no unit that is not shared, and billing is not: an app's composition wires the two",
            ]
        );
    }

    #[test]
    fn in_a_src_layout_monorepo_a_unit_is_looked_up_in_the_directory_that_holds_it() {
        let units = [
            unit(
                "core",
                "packages/core/src/core",
                "shared = true\nroot = \"packages/core\"\n",
            ),
            unit(
                "billing",
                "packages/billing/src/billing",
                "root = \"packages/billing\"\n",
            ),
            unit(
                "cli",
                "apps/cli/src/cli",
                &format!("entry = [\"apps/cli/__main__.py\"]\nroot = \"apps/cli\"\n{APP_ABSENT}"),
            ),
        ];
        let (forbidden, problems) = check(
            &units,
            &[
                ("packages/core/src/core", ALL),
                ("packages/billing/src/billing", ALL),
                ("apps/cli/src/cli", APP),
            ],
            &[
                // What a unit reads of the shared one, and of itself
                (
                    "packages/billing/src/billing/infrastructure/inbound/api.py",
                    "from core.protocol.inbound import port\nfrom billing.protocol import inbound\n\
                     from core.application import use_case\nfrom ..inbound import x\n",
                ),
                (
                    "packages/billing/src/billing/application/pay.py",
                    "from core import domain\nimport core.domain.money\nimport os\nimport numpy\n",
                ),
                // The root has no `domain`, so a bare name judges nothing, and a name that is nothing is not either
                (
                    "packages/billing/src/billing/application/bare.py",
                    "from domain import money\nimport nothing.at.all\n",
                ),
                (
                    "apps/cli/__main__.py",
                    "from cli.composition import wire\nimport billing\n",
                ),
                (
                    "apps/cli/src/cli/composition/wire.py",
                    "from billing.composition import wire\nfrom core.composition import other\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "apps/cli/__main__.py:2: imports billing, in the unit billing outside its layers; import the module \
                 of a layer, such as billing.protocol.inbound",
                "packages/billing/src/billing/infrastructure/inbound/api.py:3: imports core.application.use_case, \
                 in application of unit core; infrastructure.inbound may import `protocol.inbound`",
            ]
        );
    }

    #[test]
    fn a_bare_layer_name_in_a_nested_unit_is_the_layer_of_the_unit_at_the_root_and_the_finding_says_so()
     {
        // The project holds layers of its own (the unit at the root), and a package beside them
        let units = [
            unit("shop", ".", ""),
            unit("billing", "packages/billing/src/billing", ""),
        ];
        let layers: &[(&str, &[&str])] = &[
            ("", &["domain", "protocol/inbound"]),
            ("packages/billing/src/billing", ALL),
        ];
        let (forbidden, problems) = check(
            &units,
            layers,
            &[
                // Python finds `domain` from where the program starts: the root's, which a unit that is not shared
                // does not import
                (
                    "packages/billing/src/billing/application/pay.py",
                    "from domain import money\nfrom billing.domain import money as own\nfrom ..domain import fee\n",
                ),
                // The root's layers are read by name, as the root's own
                ("application/root.py", "from domain import money\n"),
                // Its own layer by its own name is no finding
                (
                    "packages/billing/src/billing/domain/own.py",
                    "from billing.domain import money\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        let hint = "(Python finds domain from where the program starts; the unit's own layer is billing.domain)";
        assert_eq!(
            forbidden,
            [format!(
                "packages/billing/src/billing/application/pay.py:1: imports domain.money, in domain of unit shop; \
                 billing imports no unit that is not shared, and shop is not: an app's composition wires the two {hint}"
            )]
        );
        // A shared unit at the root is read by name, and the hint comes only with a finding
        let units = [
            unit("shop", ".", "shared = true\n"),
            unit("billing", "packages/billing/src/billing", ""),
        ];
        let (forbidden, problems) = check(
            &units,
            layers,
            &[
                (
                    "packages/billing/src/billing/application/pay.py",
                    "from domain import money\nfrom protocol.inbound import port\n",
                ),
                (
                    "packages/billing/src/billing/domain/own.py",
                    "from protocol.inbound import port\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "packages/billing/src/billing/domain/own.py:1: imports protocol.inbound.port, in protocol.inbound of \
                 unit shop; domain imports no other layer (Python finds protocol.inbound from where the program \
                 starts; the unit's own layer is billing.protocol.inbound)"
            ]
        );
    }

    #[test]
    fn a_bare_layer_name_the_root_lacks_is_found_above_the_file_in_the_units_own_layers() {
        // No unit at the root, so a program that runs `domain` started in the unit's own directory, which holds it: the
        // import is judged there, as the dependencies check takes it for code of the project
        let (forbidden, problems) = check(
            &monolith(),
            MONOLITH,
            &[(
                "billing/application/pay.py",
                "from domain import money\nimport application\nimport infrastructure.outbound.db\n",
            )],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "billing/application/pay.py:3: imports infrastructure.outbound.db, in infrastructure.outbound; \
                 application may import `protocol` and `domain`"
            ]
        );
        // The unit at the root without a `domain` or an `infrastructure` of its own: the unit's own are found, the
        // first of which its application may import and the second not
        let units = [
            unit("shop", ".", ""),
            unit("billing", "packages/billing/src/billing", ""),
        ];
        let (forbidden, problems) = check(
            &units,
            &[
                ("", &["application", "protocol/inbound"]),
                ("packages/billing/src/billing", ALL),
            ],
            &[(
                "packages/billing/src/billing/application/pay.py",
                "from domain import money\nimport infrastructure.outbound.db\n",
            )],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "packages/billing/src/billing/application/pay.py:2: imports infrastructure.outbound.db, in \
                 infrastructure.outbound; application may import `protocol` and `domain`"
            ]
        );
    }

    #[test]
    fn a_relative_import_that_climbs_to_the_root_is_judged_and_one_that_climbs_out_of_it_is_not() {
        // Python runs the first when the root is a package imported from its parent; the second leaves the project
        let (forbidden, problems) = check(
            &[],
            &[("", ALL)],
            &[
                ("infrastructure/outbound/db.py", "db = 1\n"),
                (
                    "domain/x.py",
                    "from ..infrastructure.outbound import db\nfrom .. import application\nfrom ...elsewhere import thing\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "domain/x.py:1: imports infrastructure.outbound.db, in infrastructure.outbound; domain imports no \
                 other layer",
                "domain/x.py:2: imports application, in application; domain imports no other layer",
            ]
        );
    }

    #[test]
    fn a_relative_import_of_a_file_at_the_root_starts_at_the_root() {
        // `__main__.py` is the root package's file: one dot is the root, as Python reads it when the root is a package
        let (forbidden, problems) = check(
            &[],
            &[("", ALL)],
            &[
                ("infrastructure/outbound/db.py", "db = 1\n"),
                (
                    "__main__.py",
                    "from .infrastructure.outbound import db\nfrom . import composition\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "__main__.py:1: imports infrastructure.outbound.db, in infrastructure.outbound; __main__.py may \
                 import `composition`"
            ]
        );
    }

    #[test]
    fn a_module_found_from_a_directory_above_the_unit_is_judged_where_it_lands() {
        // As a program started in `packages/billing`, where the unit's manifest is, finds it: `src` is no unit's name
        // and the root holds none, so the directories above the file are looked in
        let units = [unit(
            "billing",
            "packages/billing/src/billing",
            "root = \"packages/billing\"\n",
        )];
        let (forbidden, problems) = check(
            &units,
            &[("packages/billing/src/billing", ALL)],
            &[
                (
                    "packages/billing/src/billing/infrastructure/outbound/db.py",
                    "db = 1\n",
                ),
                (
                    "packages/billing/src/billing/domain/a.py",
                    "from src.billing.infrastructure.outbound.db import db\nimport src.billing.domain\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        // Its own layer is no finding
        assert_eq!(
            forbidden,
            [
                "packages/billing/src/billing/domain/a.py:1: imports src.billing.infrastructure.outbound.db.db, in \
                 infrastructure.outbound; domain imports no other layer"
            ]
        );
    }

    #[test]
    fn import_billing_lands_in_the_unit_outside_its_layers_however_it_is_written() {
        let units = [
            unit("core", "packages/core/src/core", "shared = true\n"),
            unit("billing", "packages/billing/src/billing", ""),
            // An app, whose composition wires the units: it may read a layer of another, and the unit as a whole not
            unit(
                "shipping",
                "shipping",
                "entry = [\"shipping/__main__.py\"]\n",
            ),
        ];
        let layers: &[(&str, &[&str])] = &[
            ("packages/core/src/core", ALL),
            ("packages/billing/src/billing", ALL),
            ("shipping", ALL),
        ];
        let outside = |import: &str, of: &str| {
            format!(
                "shipping/composition/wire.py:1: imports {import}, in the unit {of} outside its layers; import the \
                 module of a layer, such as {of}.protocol.inbound"
            )
        };
        for (text, import, of) in [
            ("import billing\n", "billing", "billing"),
            ("import billing as b\n", "billing", "billing"),
            ("from billing import models\n", "billing.models", "billing"),
            ("from billing import *\n", "billing", "billing"),
            ("import billing.models\n", "billing.models", "billing"),
            ("import core\n", "core", "core"),
            ("from core.helpers import x\n", "core.helpers.x", "core"),
        ] {
            let (forbidden, problems) =
                check(&units, layers, &[("shipping/composition/wire.py", text)]);
            assert!(problems.is_empty(), "{problems:#?}");
            assert_eq!(forbidden, [outside(import, of)], "{text}");
        }
        // A layer of a unit is named by its module, and the unit's own code outside its layers is no one's
        let (forbidden, problems) = check(
            &units,
            layers,
            &[
                (
                    "shipping/composition/wire.py",
                    "from billing import composition\nfrom billing.protocol import inbound\nimport core.protocol.outbound\n",
                ),
                (
                    "shipping/domain/own.py",
                    "import shipping\nfrom shipping import helper\n",
                ),
                (
                    "packages/billing/src/billing/domain/own.py",
                    "import billing\nfrom billing import helper\n",
                ),
            ],
        );
        assert!(
            problems.is_empty() && forbidden.is_empty(),
            "{forbidden:#?}"
        );
    }

    #[test]
    fn the_example_in_the_finding_for_the_code_outside_the_layers_is_a_layer_the_unit_holds() {
        let units = [
            // A shared unit of value types: it has no `protocol`
            unit(
                "kernel",
                "kernel",
                "shared = true\nabsent = [\"protocol\"]\n",
            ),
            unit(
                "core",
                "core",
                "shared = true\nabsent = [\"protocol.outbound\"]\n",
            ),
            unit(
                "cli",
                "cli",
                &format!("entry = [\"cli/__main__.py\"]\n{APP_ABSENT}"),
            ),
        ];
        let layers: &[(&str, &[&str])] = &[
            ("kernel", &["domain", "application", "composition"]),
            ("core", &["domain", "protocol/inbound"]),
            ("cli", APP),
        ];
        let (forbidden, problems) = check(
            &units,
            layers,
            &[("cli/composition/wire.py", "import kernel\nimport core\n")],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        let outside = |import: &str, of: &str, example: &str| {
            format!(
                "cli/composition/wire.py:{import}, in the unit {of} outside its layers; import the module of a layer, \
                 such as {of}.{example}"
            )
        };
        assert_eq!(
            forbidden,
            [
                outside("1: imports kernel", "kernel", "domain"),
                outside("2: imports core", "core", "protocol.inbound"),
            ]
        );
    }

    #[test]
    fn the_input_ports_of_any_unit_read_the_domain_of_a_shared_unit_and_no_other() {
        let units = [
            unit("core", "core", "shared = true\n"),
            unit("steps", "steps", "shared = true\n"),
            unit("billing", "billing", ""),
            unit("shipping", "shipping", ""),
        ];
        let layers: &[(&str, &[&str])] = &[
            ("core", ALL),
            ("steps", ALL),
            ("billing", ALL),
            ("shipping", ALL),
        ];
        let (forbidden, problems) = check(
            &units,
            layers,
            &[
                // The shared unit's value types: from a unit that is not shared, and from another shared unit
                (
                    "billing/protocol/inbound/dto.py",
                    "from core.domain import money\nfrom core.protocol.inbound import port\n",
                ),
                (
                    "steps/protocol/inbound/dto.py",
                    "from core.domain import money\n",
                ),
                // The unit's own domain is read by name, which these files do not give (the package file of the
                // domain defines nothing); the domain of a unit that is not shared, and the levels beside it, are not
                (
                    "billing/protocol/inbound/own.py",
                    "from billing.domain import invoice\nfrom shipping.domain import parcel\n\
                     from core.protocol.outbound import port\n",
                ),
                (
                    "core/protocol/inbound/own.py",
                    "from core.domain import money\n",
                ),
                (
                    "steps/protocol/inbound/own.py",
                    "from shipping.domain import parcel\n",
                ),
                // Nothing else reads it further than the table lets it
                (
                    "billing/infrastructure/inbound/api.py",
                    "from core.domain import money\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "billing/infrastructure/inbound/api.py:1: imports core.domain.money, in domain of unit core; \
                 infrastructure.inbound may import `protocol.inbound`",
                "billing/protocol/inbound/own.py:1: imports billing.domain.invoice, in domain; protocol.inbound may \
                 import only vocabularies, by name, from the file of domain that defines them: `invoice` is not \
                 defined in this file (a name it only re-exports is not followed): import it from the file that \
                 defines it",
                "billing/protocol/inbound/own.py:2: imports shipping.domain.parcel, in domain of unit shipping; \
                 billing imports no unit that is not shared, and shipping is not: an app's composition wires the two",
                "billing/protocol/inbound/own.py:3: imports core.protocol.outbound.port, in protocol.outbound of \
                 unit core; protocol.inbound imports no other layer",
                "core/protocol/inbound/own.py:1: imports core.domain.money, in domain; protocol.inbound may import \
                 only vocabularies, by name, from the file of domain that defines them: `money` is not defined in \
                 this file (a name it only re-exports is not followed): import it from the file that defines it",
                "steps/protocol/inbound/own.py:1: imports shipping.domain.parcel, in domain of unit shipping; the \
                 shared unit steps imports only shared units, and shipping is not shared",
            ]
        );
    }

    /// What the domain of `billing` holds for the tests of its input ports: a vocabulary (`Kind`, `Level`), a record
    /// (`Song`), an enum with a rule (`Mood`) and a function (`play`) in `song.py`, a vocabulary in a package, and a
    /// module that only re-exports.
    const DOMAIN_FILES: &[(&str, &str)] = &[
        (
            "billing/domain/song.py",
            "from enum import Enum\n\nclass Kind(Enum):\n    A = 1\n    B = 2\n\n\
             class Level(str, Enum):\n    LOW = \"low\"\n\nclass Song:\n    title = \"\"\n\n\
             class Mood(Enum):\n    HAPPY = 1\n    def shout(self):\n        return 1\n\ndef play():\n    pass\n",
        ),
        (
            "billing/domain/shapes/__init__.py",
            "from enum import Enum\n\nclass Shape(Enum):\n    ROUND = 1\n",
        ),
        (
            "billing/domain/reexport.py",
            "from billing.domain.song import Kind\n",
        ),
    ];

    /// What the direction check finds in the units of a modular monolith, with `DOMAIN_FILES` of `billing` and `files`.
    fn with_domain(files: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
        let all: Vec<(&str, &str)> = DOMAIN_FILES.iter().chain(files).copied().collect();
        check(&monolith(), MONOLITH, &all)
    }

    #[test]
    fn an_input_port_imports_a_vocabulary_of_its_own_domain_by_name() {
        let (forbidden, problems) = with_domain(&[
            (
                "billing/protocol/inbound/dto.py",
                // By the unit's name and relatively, with an alias, several names at once, and from a package
                "from billing.domain.song import Kind\nfrom ...domain.song import Level\n\
                 from billing.domain.song import Kind as K, Level as L\nfrom billing.domain.shapes import Shape\n",
            ),
            // Where the import is written in the level does not matter
            (
                "billing/protocol/inbound/deep/more.py",
                "from billing.domain.song import Kind\n",
            ),
        ]);
        assert!(problems.is_empty(), "{problems:#?}");
        assert!(forbidden.is_empty(), "{forbidden:#?}");
    }

    #[test]
    fn an_input_port_is_told_why_a_record_an_enum_with_methods_or_a_function_of_its_own_domain_is_no_vocabulary()
     {
        let (forbidden, problems) = with_domain(&[(
            "billing/protocol/inbound/dto.py",
            "from billing.domain.song import Song\nfrom billing.domain.song import Mood\n\
             from billing.domain.song import play\nfrom billing.domain.song import Kind, Song as S\n",
        )]);
        assert!(problems.is_empty(), "{problems:#?}");
        let said = |line: usize, import: &str, name: &str| {
            format!(
                "billing/protocol/inbound/dto.py:{line}: imports {import}, in domain; protocol.inbound may import only \
                 vocabularies, by name, from the file of domain that defines them: `{name}` is a record, class, \
                 function or type, no vocabulary: write the shape the port shows in protocol.inbound, and convert in \
                 application"
            )
        };
        // An enum with a method is told to move it out, as in Rust
        let methods = "billing/protocol/inbound/dto.py:2: imports billing.domain.song.Mood, in domain; protocol.inbound \
                       may import only vocabularies, by name, from the file of domain that defines them: `Mood` is an \
                       enum that has methods, a rule of domain, so it is no vocabulary: move the methods into a \
                       function of domain that takes the kind";
        // The vocabulary beside a record passes, and the record is named as the file defines it, not by its alias
        assert_eq!(
            forbidden,
            [
                said(1, "billing.domain.song.Song", "Song"),
                methods.to_string(),
                said(3, "billing.domain.song.play", "play"),
                said(4, "billing.domain.song.Song", "Song"),
            ]
        );
    }

    #[test]
    fn a_name_the_file_of_its_own_domain_does_not_define_is_told_to_come_from_the_file_that_does() {
        let (forbidden, problems) = with_domain(&[(
            "billing/protocol/inbound/dto.py",
            // Re-exported by a module, and by the package, which defines nothing; and a name nowhere
            "from billing.domain.reexport import Kind\nfrom billing.domain import Kind as K\n\
             from billing.domain.song import Missing\n",
        )]);
        assert!(problems.is_empty(), "{problems:#?}");
        let said = |line: usize, import: &str, name: &str| {
            format!(
                "billing/protocol/inbound/dto.py:{line}: imports {import}, in domain; protocol.inbound may import only \
                 vocabularies, by name, from the file of domain that defines them: `{name}` is not defined in this \
                 file (a name it only re-exports is not followed): import it from the file that defines it"
            )
        };
        assert_eq!(
            forbidden,
            [
                said(1, "billing.domain.reexport.Kind", "Kind"),
                said(2, "billing.domain.Kind", "Kind"),
                said(3, "billing.domain.song.Missing", "Missing"),
            ]
        );
    }

    #[test]
    fn an_import_of_a_module_of_its_own_domain_or_a_glob_of_it_takes_no_name_and_fails() {
        let (forbidden, problems) = with_domain(&[(
            "billing/protocol/inbound/dto.py",
            // `domain.song.Kind` would be read by attribute then, and a submodule that `from` imports is a module too
            "import billing.domain.song\nfrom billing.domain import song\nfrom billing.domain.song import *\n\
             import billing.domain\nfrom billing.domain import *\nimport billing.domain.shapes as s\n\
             from billing.domain import shapes\n",
        )]);
        assert!(problems.is_empty(), "{problems:#?}");
        let said = |line: usize, import: &str| {
            format!(
                "billing/protocol/inbound/dto.py:{line}: imports {import}, in domain; protocol.inbound may import only \
                 vocabularies, by name, from the file of domain that defines them: this import takes no name, and \
                 what it brings in cannot be told: import each vocabulary by name"
            )
        };
        assert_eq!(
            forbidden,
            [
                said(1, "billing.domain.song"),
                said(2, "billing.domain.song"),
                said(3, "billing.domain.song"),
                said(4, "billing.domain"),
                said(5, "billing.domain"),
                said(6, "billing.domain.shapes"),
                said(7, "billing.domain.shapes"),
            ]
        );
    }

    #[test]
    fn an_import_of_a_module_not_in_domain_is_judged_by_the_table_and_fails_as_before() {
        let (forbidden, problems) = check(
            &monolith(),
            MONOLITH,
            &[(
                "billing/protocol/inbound/dto.py",
                // No file of domain is the module of the first, and the module of the second is the unit's own package
                "from billing.domain.nothing import Kind\nfrom billing import domain\n",
            )],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "billing/protocol/inbound/dto.py:1: imports billing.domain.nothing.Kind, in domain; protocol.inbound \
                 imports no other layer",
                "billing/protocol/inbound/dto.py:2: imports billing.domain, in domain; protocol.inbound imports no \
                 other layer",
            ]
        );
    }

    #[test]
    fn other_places_and_the_domain_of_another_unit_are_judged_by_the_table_as_before() {
        let (forbidden, problems) = with_domain(&[
            // The layers that the table lets read the domain, and the one it does not
            (
                "billing/application/pay.py",
                "from billing.domain.song import Song\n",
            ),
            (
                "billing/protocol/outbound/port.py",
                "from billing.domain.song import Kind\n",
            ),
            (
                "billing/infrastructure/inbound/api.py",
                "from billing.domain.song import Kind\n",
            ),
            // The input port of a unit reads a shared unit's domain whole, a record too, and the domain of a unit
            // that is not shared not at all
            (
                "billing/protocol/inbound/dto.py",
                "from core.domain.money import Money\nfrom shipping.domain.parcel import Kind\n",
            ),
            ("core/domain/money.py", "class Money:\n    pass\n"),
            (
                "shipping/domain/parcel.py",
                "from enum import Enum\n\nclass Kind(Enum):\n    A = 1\n",
            ),
        ]);
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "billing/infrastructure/inbound/api.py:1: imports billing.domain.song.Kind, in domain; \
                 infrastructure.inbound may import `protocol.inbound`",
                "billing/protocol/inbound/dto.py:2: imports shipping.domain.parcel.Kind, in domain of unit shipping; \
                 billing imports no unit that is not shared, and shipping is not: an app's composition wires the two",
            ]
        );
    }

    #[test]
    fn the_finding_for_an_import_of_the_own_domain_is_keyed_by_its_file_and_import() {
        let declared =
            Declared::new(parse_declaration(&declaration(&monolith())).unwrap()).unwrap();
        let mut tree: Vec<(String, &str)> = MONOLITH
            .iter()
            .flat_map(|(at, names)| {
                names
                    .iter()
                    .map(move |name| (join(at, &format!("{name}/__init__.py")), ""))
            })
            .collect();
        tree.extend(
            DOMAIN_FILES
                .iter()
                .map(|(path, text)| (path.to_string(), *text)),
        );
        tree.push((
            "billing/protocol/inbound/dto.py".to_string(),
            "from billing.domain.song import Song as S\n",
        ));
        let tree: Vec<(&str, &str)> = tree.iter().map(|(p, t)| (p.as_str(), *t)).collect();
        let found = read(&Fake::new(&tree), &Readers, &declared).unwrap();
        let [one] = found.forbidden.as_slice() else {
            panic!("{:#?}", found.forbidden);
        };
        // The module and the name, as an import of a layer's file is keyed: the alias is no part of it
        assert_eq!(one.file, "billing/protocol/inbound/dto.py");
        assert_eq!(one.import, "billing.domain.song.Song");
        assert_eq!(one.rule, Rule::Direction);
    }

    #[test]
    fn the_package_file_of_a_unit_is_read_as_a_place_that_imports_no_layer() {
        let units = [
            unit("core", "packages/core/src/core", "shared = true\n"),
            unit("billing", "packages/billing/src/billing", ""),
        ];
        let layers: &[(&str, &[&str])] = &[
            ("packages/core/src/core", ALL),
            ("packages/billing/src/billing", ALL),
        ];
        let (forbidden, problems) = check(
            &units,
            layers,
            &[
                (
                    "packages/billing/src/billing/__init__.py",
                    "from billing.domain import invoice\nfrom .application import pay\nfrom core.domain import money\n\
                     import billing\nimport core\nimport os\n",
                ),
                // Another file there is code outside the layers, which the structure check fails
                (
                    "packages/core/src/core/__init__.py",
                    "\"\"\"The package.\"\"\"\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        let at = "packages/billing/src/billing/__init__.py";
        assert_eq!(
            forbidden,
            [
                format!(
                    "{at}:1: imports billing.domain.invoice, in domain; {at} imports no other layer"
                ),
                format!(
                    "{at}:2: imports packages.billing.src.billing.application.pay, in application; {at} imports no other layer"
                ),
                format!(
                    "{at}:3: imports core.domain.money, in domain of unit core; {at} imports no other layer"
                ),
                format!(
                    "{at}:5: imports core, in the unit core outside its layers; import the module of a layer, such as \
                     core.protocol.inbound"
                ),
            ]
        );
        // The package of a unit at the root is the project's own, and one in a layer is the layer's
        let (forbidden, problems) = check(
            &[unit("shop", ".", "")],
            &[("", ALL)],
            &[
                ("__init__.py", "from domain import x\n"),
                ("domain/__init__.py", "from application import x\n"),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "domain/__init__.py:1: imports application.x, in application; domain imports no other layer"
            ]
        );
    }

    #[test]
    fn shared_units_of_a_src_layout_that_import_each_other_are_a_cycle() {
        let units = [
            unit("core", "packages/core/src/core", "shared = true\n"),
            unit("steps", "packages/steps/src/steps", "shared = true\n"),
        ];
        let (forbidden, problems) = check(
            &units,
            &[
                ("packages/core/src/core", ALL),
                ("packages/steps/src/steps", ALL),
            ],
            &[
                (
                    "packages/core/src/core/application/x.py",
                    "from steps.domain import a\n",
                ),
                (
                    "packages/steps/src/steps/domain/b.py",
                    "from core.domain import c\n",
                ),
            ],
        );
        // Each import is allowed by the table, as a layer reads the same layer of a shared unit: it is the two together
        assert!(forbidden.is_empty(), "{forbidden:#?}");
        assert_eq!(
            problems,
            [
                "the shared units import each other in a cycle: core \u{2192} steps \u{2192} core \
                 (packages/core/src/core/application/x.py:1 imports steps.domain.a; \
                 packages/steps/src/steps/domain/b.py:1 imports core.domain.c)"
            ]
        );
    }

    #[test]
    fn a_layer_the_entry_file_and_the_package_of_a_unit_import_no_module_of_a_tests_directory() {
        let (forbidden, problems) = check(
            &monolith(),
            MONOLITH,
            &[
                // The tests of a unit, and the tests of the project, where the program starts
                ("billing/tests/helper.py", ""),
                ("tests/helper.py", ""),
                (
                    "billing/application/pay.py",
                    "from billing.tests import helper\nimport tests.helper\nfrom ..domain import invoice\n",
                ),
                ("billing/__init__.py", "from billing.tests import helper\n"),
                ("cli/__main__.py", "import tests\n"),
                // A test imports the code and the tests, which is no import of any layer
                (
                    "billing/tests/test_pay.py",
                    "from billing.application import pay\nfrom billing.tests import helper\nimport tests.helper\n",
                ),
                // A name that is no directory of tests is another module
                (
                    "billing/application/other.py",
                    "import testing\nimport tests_helper\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        let said = |file: &str, line: usize, import: &str, dir: &str| {
            format!(
                "{file}:{line}: imports {import}, in {dir}/, which holds tests; code that is not a test imports no \
                 test: move what it needs out of the test into a layer"
            )
        };
        assert_eq!(
            forbidden,
            [
                said(
                    "billing/__init__.py",
                    1,
                    "billing.tests.helper",
                    "billing/tests"
                ),
                said(
                    "billing/application/pay.py",
                    1,
                    "billing.tests.helper",
                    "billing/tests"
                ),
                said("billing/application/pay.py", 2, "tests.helper", "tests"),
                said("cli/__main__.py", 1, "tests", "tests"),
            ]
        );
    }

    #[test]
    fn a_unit_named_like_a_module_of_the_standard_library_is_refused_before_any_import_is_read() {
        for (path, name) in [("queue", "queue"), ("packages/string/src/string", "string")] {
            let declaration = declaration(&[unit(name, path, "")]);
            let refused = Declared::new(parse_declaration(&declaration).unwrap()).unwrap_err();
            assert_eq!(
                refused,
                [format!(
                    ".config/rotproof.toml: unit \"{name}\" is at {path}/, named like a module of Python's standard \
                     library: Python would import one or the other depending on how it starts; name the directory \
                     otherwise"
                )]
            );
        }
        // The same name for a project that is no Python's
        let declaration = format!(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n{}",
            unit("queue", "packages/queue/src", "")
        );
        assert!(Declared::new(parse_declaration(&declaration).unwrap()).is_ok());
    }

    #[test]
    fn a_module_named_by_the_units_own_package_is_looked_up_from_the_units_directory() {
        // The implicit unit, whose manifest names its package `Shop`: the package installed, or a program started
        // above the project, finds `shop.infrastructure` there
        let files: &[(&str, &str)] = &[
            ("pyproject.toml", "[project]\nname = \"Shop\"\n"),
            (
                "infrastructure/inbound/h.py",
                "from shop.infrastructure.outbound.db import db\nfrom shop.protocol import inbound\n",
            ),
            // Nothing of a layer, and the package itself: what it imports cannot be judged
            (
                "application/a.py",
                "from shop.nothing import x\nimport shop\n",
            ),
            // A vocabulary of the unit's own `domain`, taken by its name through the package's name
            (
                "domain/color.py",
                "from enum import StrEnum\n\n\nclass Color(StrEnum):\n    RED = \"red\"\n",
            ),
            (
                "protocol/inbound/port.py",
                "from shop.domain.color import Color\n",
            ),
        ];
        let (forbidden, problems) = check(&[], &[("", ALL)], files);
        assert_eq!(
            forbidden,
            [
                "infrastructure/inbound/h.py:1: imports shop.infrastructure.outbound.db.db, in \
                 infrastructure.outbound; infrastructure.inbound may import `protocol.inbound`"
            ]
        );
        let unjudged = |line: usize, dotted: &str| {
            format!(
                "application/a.py:{line}: imports {dotted} by shop, the name of its own package, and lands in no \
                 layer, so its layer cannot be judged: import a module of a layer, through the name of the package \
                 or by the layer's name from the root of the project"
            )
        };
        assert_eq!(
            problems,
            [unjudged(1, "shop.nothing.x"), unjudged(2, "shop")]
        );
        // The import name the declaration maps to the package is its name as well
        let mapped = ["[dependencies]\nimports = { \"acme.shop\" = \"shop\" }\n".to_string()];
        let (forbidden, problems) = check(
            &mapped,
            &[("", ALL)],
            &[
                files[0],
                (
                    "domain/a.py",
                    "from acme.shop.infrastructure import outbound\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "domain/a.py:1: imports acme.shop.infrastructure.outbound, in infrastructure.outbound; domain imports \
              no other layer"
            ]
        );
    }

    #[test]
    fn a_name_python_finds_at_the_root_or_a_unit_is_imported_by_is_not_the_packages_own() {
        // A directory `shop` at the root is what Python finds first: no layer, so the import is not judged, as before
        let (forbidden, problems) = check(
            &[],
            &[("", ALL)],
            &[
                ("pyproject.toml", "[project]\nname = \"shop\"\n"),
                ("shop/__init__.py", ""),
                ("domain/a.py", "from shop.infrastructure import outbound\n"),
            ],
        );
        assert!(
            forbidden.is_empty() && problems.is_empty(),
            "{forbidden:#?} {problems:#?}"
        );
        // A unit's manifest that names its package as the directory is named: the unit, imported by that name
        let (forbidden, problems) = check(
            &monolith(),
            MONOLITH,
            &[
                ("billing/pyproject.toml", "[project]\nname = \"billing\"\n"),
                (
                    "billing/domain/a.py",
                    "from billing.infrastructure import outbound\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "billing/domain/a.py:1: imports billing.infrastructure.outbound, in infrastructure.outbound; domain \
              imports no other layer"
            ]
        );
        // One that names it otherwise: the rest is looked up in the unit's directory
        let (forbidden, problems) = check(
            &monolith(),
            MONOLITH,
            &[
                (
                    "billing/pyproject.toml",
                    "[project]\nname = \"acme-billing\"\n",
                ),
                (
                    "billing/domain/a.py",
                    "from acme_billing.infrastructure import outbound\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(
            forbidden,
            [
                "billing/domain/a.py:1: imports acme_billing.infrastructure.outbound, in infrastructure.outbound; \
              domain imports no other layer"
            ]
        );
    }

    /// The imports of a file no check reads in a project of one unit at the root, as `file -> target` for each.
    fn unseen(tree: &Fake) -> Vec<String> {
        let declared = Declared::new(parse_declaration(&declaration(&[])).unwrap()).unwrap();
        read(tree, &Readers, &declared)
            .unwrap()
            .unseen
            .iter()
            .map(|u| {
                format!(
                    "{}:{} {} -> {} ({:?})",
                    u.file, u.line, u.import, u.target, u.why
                )
            })
            .collect()
    }

    #[test]
    fn an_import_of_a_module_of_a_layer_that_git_ignores_is_unseen_there_or_not_by_the_module_and_each_package_above_it()
     {
        let layers = [("domain/__init__.py", ""), ("domain/sub/__init__.py", "")];
        let importer = "from domain.helper import copy\nfrom domain import tool\nfrom domain.sub import name\n";
        let files = |extra: &[(&'static str, &'static str)]| {
            let mut all = vec![("domain/a.py", importer)];
            all.extend_from_slice(&layers);
            all.extend_from_slice(extra);
            Fake::new(&all)
        };
        // Tracked
        let tree = files(&[("domain/helper.py", ""), ("domain/tool.py", "")]);
        assert!(unseen(&tree).is_empty());
        // There and ignored, the module a name is taken from and the module itself
        tree.ignore("domain/helper.py");
        tree.ignore("domain/tool.py");
        assert_eq!(
            unseen(&tree),
            [
                "domain/a.py:1 domain.helper.copy -> domain/helper.py (Ignored)",
                "domain/a.py:2 domain.tool -> domain/tool.py (Ignored)",
            ]
        );
        // Not there, as on a fresh checkout: the path the import writes is judged, and what is no module is none
        let tree = files(&[]);
        tree.ignore("domain/helper.py");
        assert_eq!(
            unseen(&tree),
            ["domain/a.py:1 domain.helper.copy -> domain/helper.py (Ignored)"]
        );
        // A package, ignored whole
        let tree = files(&[
            ("domain/pkg/__init__.py", ""),
            ("domain/b.py", "import domain.pkg\n"),
        ]);
        tree.ignore("domain/pkg");
        assert_eq!(
            unseen(&tree),
            ["domain/b.py:1 domain.pkg -> domain/pkg/__init__.py (Ignored)"]
        );
    }

    /// An app `app` with its entry file `app/tool.py` and `app/__main__.py`, and a shared unit `core`.
    fn entry_imports(files: &[(&str, &str)]) -> Vec<String> {
        let units = [
            unit(
                "app",
                "app",
                "entry = [\"app/__main__.py\", \"app/tool.py\"]\n",
            ),
            unit("core", "core", "shared = true\n"),
        ];
        let mut all = vec![("app/__main__.py", ""), ("app/tool.py", "")];
        all.extend_from_slice(files);
        let (forbidden, problems) = check(&units, &[("app", ALL), ("core", ALL)], &all);
        assert!(problems.is_empty(), "{problems:?}");
        forbidden
            .iter()
            .map(|detail| {
                let (at, rest) = detail.split_once(": ").unwrap();
                let import = rest.split_once("; no code imports an entry file, ");
                format!("{at} {}", import.map_or(rest, |(import, _)| import))
            })
            .collect()
    }

    #[test]
    fn an_import_of_an_entry_file_fails_in_python_however_it_is_written() {
        let found = entry_imports(&[
            (
                "app/domain/a.py",
                "from app.tool import x\n\
                 from .. import tool\n\
                 from ..__main__ import y\n\
                 import app.tool.more\n\
                 from typing import TYPE_CHECKING\n\
                 if TYPE_CHECKING:\n    from app.__main__ import z\n",
            ),
            ("app/composition/a.py", "from .. import __main__\n"),
            // The package file imports no layer, which would be no use if it could import the entry file
            ("app/__init__.py", "from .tool import x\n"),
            ("app/tool.py", "from . import __main__\n"),
        ]);
        let tool = "the entry file app/tool.py";
        let main = "the entry file app/__main__.py";
        assert_eq!(
            found,
            [
                format!("app/__init__.py:1 imports app.tool.x, {tool}"),
                format!("app/composition/a.py:1 imports app.__main__, {main}"),
                format!("app/domain/a.py:1 imports app.tool.x, {tool}"),
                format!("app/domain/a.py:2 imports app.tool, {tool}"),
                format!("app/domain/a.py:3 imports app.__main__.y, {main}"),
                format!("app/domain/a.py:4 imports app.tool.more, {tool}"),
                format!("app/domain/a.py:7 imports app.__main__.z, {main}"),
                format!("app/tool.py:1 imports app.__main__, {main}"),
            ]
        );
    }

    #[test]
    fn an_entry_file_listed_in_unchecked_or_moving_is_imported_by_no_python_code_all_the_same() {
        let listed = "stack = \"python\"\nareas = []\nui_design = \"none\"\nfiles = \"2.0.0\"\n\
                      unchecked = [\"app/__main__.py\"]\nmoving = [\"app/tool.py\"]\n";
        let app = unit(
            "app",
            "app",
            "entry = [\"app/__main__.py\", \"app/tool.py\"]\n",
        );
        let declared =
            Declared::new(parse_declaration(&format!("{listed}{app}")).unwrap()).unwrap();
        let tree = Fake::new(&[
            ("app/__main__.py", ""),
            ("app/tool.py", ""),
            ("app/domain/__init__.py", ""),
            (
                "app/domain/a.py",
                "from .. import __main__\nfrom .. import tool\n",
            ),
        ]);
        let found = read(&tree, &Readers, &declared).unwrap();
        assert_eq!(found.forbidden.len(), 2, "{:?}", found.forbidden);
        assert!(
            found
                .forbidden
                .iter()
                .all(|f| f.detail.contains(", the entry file app/")),
            "{:?}",
            found.forbidden
        );
    }

    #[test]
    fn the_program_that_started_is_an_entry_file_whoever_imports_it_but_an_entry_file() {
        // No file is looked up: a shared unit, which no entry file is of, reaches the app that started the program
        let found = entry_imports(&[
            (
                "core/domain/a.py",
                "import __main__\n\
                 from __main__ import x\n\
                 import importlib\n\
                 importlib.import_module('__main__')\n",
            ),
            ("app/tool.py", "import __main__\nfrom __main__ import x\n"),
        ]);
        let program = "the program that started, which is an entry file";
        assert_eq!(
            found,
            [
                format!("core/domain/a.py:1 imports __main__, {program}"),
                format!("core/domain/a.py:2 imports __main__.x, {program}"),
                format!("core/domain/a.py:4 imports __main__, {program}"),
            ]
        );
    }

    #[test]
    fn the_package_file_of_a_unit_does_not_import_the_program_that_started() {
        // It imports no layer, and is no entry file, so `__main__` named in it is another's
        let found = entry_imports(&[("app/__init__.py", "import __main__\n")]);
        assert_eq!(
            found,
            [
                "app/__init__.py:1 imports __main__, the program that started, which is an entry file"
            ]
        );
    }

    #[test]
    fn the_package_file_of_a_unit_is_imported_as_before() {
        // It imports no layer, so it reaches nothing
        let found = entry_imports(&[
            ("app/__init__.py", "x = 1\n"),
            ("app/composition/a.py", "from .. import x\nimport app\n"),
        ]);
        assert!(
            found.iter().all(|said| !said.contains("entry file")),
            "{found:?}"
        );
    }
}
