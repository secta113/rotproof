//! The direction check of a TypeScript project, read from the tree. Where a specifier lands is `code.rs`'s.
//!
//! The rules: "TypeScript imports", "TypeScript imports of a test", "Vite's `import.meta.glob`", "TypeScript `enum`",
//! "Imports of an entry file", "The vocabularies a port imports", "Imports between units" and "Parts" in
//! SPECIFICATION.md.

use std::io;

use super::moving::Moving;
use super::vocabulary::Landings;
use super::{At, Direction, layer_files, misread};
use crate::code::{
    globbed, is_test_module, lands, module_candidates, module_file, names_code, stands_for,
    unseen_module,
};
use crate::dependencies::listing;
use crate::tree::{Seen, entry_files, read_code, resolved};
use domain::code::{Import, Source, is_source, without_extension};
use domain::declaration::Declared;
use domain::definitions::Shape;
use domain::dependencies::Listing;
use domain::dependencies::typescript::{Specifier, specifier};
use domain::direction::{
    Landing, Way, absent_at, entry_imported, judged_landing, landing_of, place_of, starts_entries,
    takes_no_module,
};
use domain::file_imports::FileImport;
use domain::landing::{Aliases, Package, Reach, is_alias_spelling};
use domain::layers::{Language, Layout, Place};
use domain::moving::Barred;
use domain::outside::listed_in;
use domain::owners::manifest_dir_of;
use domain::paths::{join, parent, relative, within};
use domain::readers::read_of;
use domain::text::line_of;
use domain::units::package_roots;
use domain::vocabulary;
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// The direction check of a TypeScript project: every import of a source file in a layer and of the entry files, each
/// resolved to a path (`code::lands`) and judged by the place it sits in, or the unit it sits in outside the places.
pub(super) fn typescript<'a>(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &'a Declared,
    layout: &Layout,
    places: &[&'a Place],
    entries: &'a [Place],
    moving: &mut Moving<'a>,
) -> io::Result<Direction> {
    let units = &declared.units;
    // The packages are the declared units': the implicit unit of a project that declares none is no package
    let roots = package_roots(units);
    let aliases = parsers.typescript_aliases(tree, &declared.home, &roots)?;
    let direction = Direction {
        problems: aliases
            .problems
            .iter()
            .map(|why| format!("{why}; imports through it cannot be judged until it is fixed"))
            .collect(),
        ..Direction::default()
    };
    let files = layer_files(
        tree,
        layout,
        places,
        entry_files(tree, entries),
        str::to_string,
    )?;
    let mut walk = Walk {
        tree,
        parsers,
        declared,
        layout,
        places,
        entries,
        landings: Landings::new(tree, parsers, layout.language),
        seen: Seen::new(tree),
        packages_beside: packages_beside(tree, parsers, declared)?,
        aliases,
        moving,
        direction,
    };
    for (path, from) in files {
        walk.file(&path, from)?;
    }
    walk.finish()
}

/// The walk of the files of a TypeScript project: what it has found, and what every import is judged with.
struct Walk<'a, 'r> {
    tree: &'r dyn Tree,
    parsers: &'r dyn Parsers,
    declared: &'a Declared,
    layout: &'r Layout,
    places: &'r [&'a Place],
    /// The entry files of the units, there or not
    entries: &'a [Place],
    aliases: Aliases,
    /// The packages of the units of the parts beside this one ([`packages_beside`])
    packages_beside: Vec<Aliases>,
    seen: Seen<'r>,
    landings: Landings<'r>,
    moving: &'r mut Moving<'a>,
    direction: Direction,
}

impl Walk<'_, '_> {
    /// One file of a layer, or an entry file: what it is judged by itself, then each of its imports.
    fn file(&mut self, path: &str, from: &Place) -> io::Result<()> {
        // A test is no code of a layer: its imports are no layer's, as the imports of Python's `tests/` are read by no
        // check
        if !is_source(path) || self.layout.is_test_file(path) {
            return Ok(());
        }
        let problems = &mut self.direction.problems;
        let Some(source) = read_code(self.tree, path, "imports", problems)? else {
            return Ok(());
        };
        let read = self.parsers.typescript(&source, path);
        if let Some((line, why)) = &read.error {
            problems.push(misread(path, "TypeScript", *line, why));
        }
        self.forbid_enums(path, &source);
        for (line, import) in self.imports_of(path, read)? {
            let at = At {
                path,
                line,
                from,
                name: &import.specifier,
            };
            self.import(at, &import.names)?;
        }
        Ok(())
    }

    /// No layer holds an enum, in a file of a layer or the entry file, wherever it is declared. A file the outline
    /// cannot read has its finding from the reader of the imports, and gives no second one.
    fn forbid_enums(&mut self, path: &str, source: &str) {
        let Ok(outline) = self.parsers.outline(Language::TypeScript, source, path) else {
            return;
        };
        for definition in outline.iter().filter(|d| d.shape == Shape::Enum) {
            let line = line_of(source, definition.start);
            self.direction.forbidden.push(vocabulary::enum_written(
                path,
                line,
                &definition.names.join("."),
            ));
        }
    }

    /// The imports of the file in the order of their lines: those it writes, and one of each file a call of
    /// `import.meta.glob` matches, on the line of the call.
    fn imports_of(&mut self, path: &str, read: Source<Import>) -> io::Result<Vec<(usize, Import)>> {
        let home = &self.declared.home;
        let globbed = globbed(self.tree, &self.aliases, home, path, &read.globs)?;
        self.direction.problems.extend(globbed.problems);
        let mut imports = read.imports;
        imports.extend(globbed.imports);
        imports.sort_by_key(|(line, _)| *line);
        Ok(imports)
    }

    /// One import, through the steps [`At`] lists. `names` is what it takes from the module.
    fn import(&mut self, at: At, names: &[String]) -> io::Result<()> {
        let (tree, declared, places) = (self.tree, self.declared, self.places);
        let Some(target) = self.resolve(at) else {
            return Ok(());
        };
        let what = format!("imports {} ({target})", at.name);
        // Before the place it lands in, whatever that is: no part imports another, and `unchecked` and `moving`,
        // which leave out what a part checks, leave no import of another part out
        if let Some(other) = declared.elsewhere(&target) {
            self.direction.of_another_part(at, &what, other);
            return Ok(());
        }
        self.moving.read_by(at.from, || module_candidates(&target));
        if let Some(test) = self.test_of(&target) {
            self.direction.of_a_test(at, &what, &test);
            return Ok(());
        }
        if let Some(entry) = self.entry_of(at.path, &target) {
            // By the layer the file sits in, not by how it is read: an entry file declared in a layer is read as
            // that layer's file too
            let only_started =
                takes_no_module(at.name) && place_of(at.path, places).is_some_and(starts_entries);
            if !only_started {
                self.direction.of_an_entry(at, &what, &entry, self.entries);
                return Ok(());
            }
            // What only starts it as a worker, or takes its URL, is judged as any import is from here on, by the
            // layer's reading alone: an entry file may import `composition` alone, and this takes nothing of a layer
            if at.from.path == at.path {
                return Ok(());
            }
        }
        // Asked before the places that are there, which the one declared absent is not among
        if listed_in(declared, &module_candidates(&target)).is_none()
            && let Some(place) = absent_module(tree, declared, &target)
            && !self.is_listed_package(at.path, at.name)?
        {
            let way = way_of(Landing::Place(place), &self.aliases, at.path);
            self.direction.of_an_absent(at, &what, place, &way);
            return Ok(());
        }
        // What an inner layer reads of the code that no check reads, which the direction check lets through, and
        // what a file of any layer does, for the share of its layer that reads it
        let listed = self
            .direction
            .listed(declared, at, places, || module_candidates(&target))
            .is_some();
        let Some(to) = landing_of(&target, places, &declared.units) else {
            // Code outside every unit. Asked of the path the import names, whether a file is there or not, so that a
            // build changes no answer
            if !listed && names_code(tree, &target) {
                let file = module_file(tree, &target).unwrap_or(target);
                self.direction.unread(at, file);
            }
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
        self.judge(at, to, &what, &target, names)?;
        self.direction.linked(at, to);
        self.names_read(at.from, to, &target, names);
        Ok(())
    }

    /// Where the import lands, from the root. `None` ends it there: a package, a specifier that does not tell where it
    /// lands, which is a problem, an export that leads outside every unit, or a subpath that the package of another
    /// part does not export, which is forbidden on the way.
    fn resolve(&mut self, at: At) -> Option<String> {
        let tree = self.tree;
        let At {
            path,
            line,
            name: specifier,
            ..
        } = at;
        match lands(tree, &self.aliases, path, specifier) {
            Reach::At(Some(target)) => Some(resolved(tree, &target)),
            Reach::At(None) => self.resolve_package(at),
            Reach::Unlisted { config } => {
                self.direction.problems.push(format!(
                    "{path}:{line}: imports {specifier}, which {config} does not export, so Node and tsc fail it \
                     and its layer cannot be judged: export the subpath in {config}, or import one that is exported"
                ));
                None
            }
            // A subpath import names no package and no path unless `imports` maps it
            Reach::Unmapped { why } => {
                self.direction.problems.push(format!(
                    "{path}:{line}: imports {specifier}, which {why}, so Node and tsc fail it and its layer \
                     cannot be judged: map it in the imports of the package.json, or import the file by its \
                     relative path"
                ));
                None
            }
            Reach::Missing {
                config,
                path: leads,
            } => self.resolve_missing(at, &config, &resolved(tree, &leads)),
        }
    }

    /// Where a specifier that is no path of this part lands: in another part, when it is the package of a unit there.
    /// Any other is a package, and nothing to judge, or an alias no `paths` maps, which is a problem.
    fn resolve_package(&mut self, at: At) -> Option<String> {
        let tree = self.tree;
        let At {
            path,
            line,
            name: specifier,
            ..
        } = at;
        // A package no unit of this part has: one of a unit of another part is code of that part, by its name
        // or by the `#name` that stands for it
        let package = stands_for(tree, &self.aliases, path, specifier)
            .unwrap_or_else(|| specifier.to_string());
        match package_beside(&self.packages_beside, &package) {
            Some((_, Some(target))) => Some(resolved(tree, &target)),
            // Of that part all the same, by the name of its package. It has no path to land on, so it ends here
            Some((package, None)) => {
                if let Some(other) = self.declared.elsewhere(&package.root) {
                    let what = format!(
                        "imports {specifier} (which {} does not export)",
                        package.config
                    );
                    self.direction.of_another_part(at, &what, other);
                }
                None
            }
            // An alias no `paths` maps names no package, and no path either: where it lands is not known
            None if is_alias_spelling(specifier) && !self.aliases.maps(path, specifier) => {
                self.direction.problems.push(format!(
                    "{path}:{line}: imports {specifier}, which no compilerOptions.paths of a tsconfig*.json \
                     at the project's root or at the root of the file's unit maps, so its layer cannot be \
                     judged: map it in paths, which tsc reads where it does not read the bundler's alias, or \
                     import the file by its relative path"
                ));
                None
            }
            None => None,
        }
    }

    /// An export of `config` that leads to `leads`, where no file is: a problem, and the import lands there all the
    /// same, when that is in a unit.
    fn resolve_missing(&mut self, at: At, config: &str, leads: &str) -> Option<String> {
        let At {
            path,
            line,
            name: specifier,
            ..
        } = at;
        // What is declared absent has no file to lead to: the finding of the import says so
        if absent_module(self.tree, self.declared, leads).is_some() {
            return Some(leads.to_string());
        }
        // Only where it lands in a unit: a build's output that is not there yet (`./dist/`) is in none. The import goes
        // on to be judged, so that the wrong path hides no rule it breaks
        landing_of(leads, self.places, &self.declared.units)?;
        self.direction.problems.push(format!(
            "{path}:{line}: imports {specifier}, which {config} exports as {leads}, where no file is: \
             the import names no file the package exports. Fix that export in {config}, or import a \
             subpath that leads to a file"
        ));
        Some(leads.to_string())
    }

    /// The finding for the import, when it has one. A `protocol.inbound` importing the `domain` of its own unit is
    /// judged by what the file it lands in defines, and by the table when that cannot be told: no file is there, or
    /// it cannot be parsed.
    fn judge(
        &mut self,
        at: At,
        to: Landing,
        what: &str,
        target: &str,
        names: &[String],
    ) -> io::Result<()> {
        let tree = self.tree;
        let named = self.landings.named(at.from, to, |_| {
            let file = module_file(tree, target)?;
            Some((file, names.to_vec()))
        })?;
        let finding = match named {
            Some((taken, defined)) => {
                vocabulary::judged(at.path, at.line, at.name, what, &taken, defined)
            }
            None => judged_landing(
                at.path,
                at.line,
                at.name,
                what,
                at.from,
                to,
                &way_of(to, &self.aliases, at.path),
            ),
        };
        self.direction.forbidden.extend(finding);
        Ok(())
    }

    /// The names the import reads of a shared unit: a name is the module the import lands in and each name it takes
    /// from it, or the module alone.
    fn names_read(&mut self, from: &Place, to: Landing, target: &str, names: &[String]) {
        let module = without_extension(target);
        if names.is_empty() {
            self.direction.reads.extend(read_of(from, to, module));
        }
        for name in names {
            self.direction
                .reads
                .extend(read_of(from, to, &format!("{module}: {name}")));
        }
    }

    /// Whether `specifier`, written in the file at `path`, is the name of a package that the file's manifest lists,
    /// which it is then, though `paths` take it to where a layer would be.
    fn is_listed_package(&self, path: &str, specifier: &str) -> io::Result<bool> {
        let Some(directory) = manifest_dir_of(&self.declared.units, path) else {
            return Ok(false);
        };
        let manifest = join(directory, &self.layout.manifest);
        let read = listing(
            self.tree,
            self.parsers,
            Language::TypeScript,
            &manifest,
            &mut Vec::new(),
        )?;
        Ok(read.is_some_and(|read| is_listed(&self.aliases, &read, specifier)))
    }

    /// The test that the module at `target` is, as a finding says so: `None` when it is none.
    fn test_of(&self, target: &str) -> Option<String> {
        is_test_module(self.tree, self.layout, target).then(|| {
            let patterns = self.layout.tests.as_ref().map(|tests| tests.patterns());
            format!("a test ({})", patterns.unwrap_or_default().join(", "))
        })
    }

    /// The entry file that the import by the file at `path`, of the module at `target`, is of, as a finding says
    /// which: `None` when it is of none, or of the importing file itself.
    fn entry_of(&self, path: &str, target: &str) -> Option<String> {
        // The file the module is there, in the case the tree has it, and the path the import writes, which may be an
        // entry that is not there
        let there = module_file(self.tree, target).map(|file| resolved(self.tree, &file));
        let files: Vec<String> = there.into_iter().chain([target.to_string()]).collect();
        let entry = entry_imported(&files, path, self.entries)?;
        Some(format!("the entry file {entry}"))
    }

    /// What the walk says once every file is read, with what it has found in them.
    fn finish(mut self) -> io::Result<Direction> {
        self.read_moving()?;
        Ok(self.direction)
    }

    /// What each of the files that are moving imports, resolved as it is for the files in the layers: a file that is
    /// moving too, or else where it lands in the layers. An import that cannot be resolved, and a file that cannot be
    /// read, are no finding: the code that is moving is not checked.
    fn read_moving(&mut self) -> io::Result<()> {
        let (tree, declared) = (self.tree, self.declared);
        for path in self.moving.files() {
            let Some(source) = read_code(tree, &path, "imports", &mut Vec::new())? else {
                continue;
            };
            let read = self.parsers.typescript(&source, &path);
            // What cannot be read of a call of `import.meta.glob` is no finding here, as no import here that cannot
            // be resolved is
            let globbed = globbed(tree, &self.aliases, &declared.home, &path, &read.globs)?.imports;
            for (_, import) in read.imports.into_iter().chain(globbed) {
                if let Reach::At(Some(target)) =
                    lands(tree, &self.aliases, &path, &import.specifier)
                {
                    let at = resolved(tree, &target);
                    let what = format!("imports {} ({at})", import.specifier);
                    if let Some(test) = self.test_of(&at) {
                        self.moving
                            .bars(&path, Barred::Test(format!("{what}, {test}")));
                    } else if let Some(entry) = self.entry_of(&path, &at) {
                        if takes_no_module(&import.specifier) {
                            self.moving.starts_an_entry(&path);
                        } else {
                            self.moving
                                .bars(&path, Barred::Entry(format!("{what}, {entry}")));
                        }
                    }
                    self.moving.imports(
                        &path,
                        module_candidates(&at),
                        landing_of(&at, self.places, &declared.units),
                    );
                }
            }
        }
        Ok(())
    }
}

/// The place declared absent that the module at `target` is in: `None` too where a file outside the place makes the
/// module, as `domain.ts` beside a `domain/` that is absent does.
pub(crate) fn absent_module<'a>(
    tree: &dyn Tree,
    declared: &'a Declared,
    target: &str,
) -> Option<&'a Place> {
    let place = absent_at(target, declared)?;
    module_file(tree, target)
        .is_none_or(|file| within(&file, &place.path))
        .then_some(place)
}

/// Whether `name` is written as a package that `manifest` lists, and is no unit's.
pub(crate) fn is_listed(aliases: &Aliases, manifest: &Listing, name: &str) -> bool {
    let (Specifier::Bare(package) | Specifier::Package(package)) = specifier(name) else {
        return false;
    };
    aliases.package_of(name).is_none() && manifest.deps.iter().any(|dep| dep.name == package)
}

/// The packages of the units of the TypeScript parts beside this one, which a specifier that names no package of this
/// part's units may be of: read only when some part beside has a unit that is declared, as the implicit unit of a part
/// is no package.
pub(crate) fn packages_beside(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
) -> io::Result<Vec<Aliases>> {
    declared
        .beside
        .iter()
        .filter(|other| other.language == Language::TypeScript)
        .filter(|other| other.units.iter().any(|unit| unit.declared))
        .map(|other| parsers.typescript_aliases(tree, &other.home, &package_roots(&other.units)))
        .collect()
}

/// The package of a unit of another part that `specifier` names, and where it lands, from the root: the file the
/// package exports it as, or none for what it does not export, which no other check says, as each part reads the
/// imports of its own files alone. `None` when no part beside has the package.
fn package_beside<'a>(
    packages: &'a [Aliases],
    specifier: &'a str,
) -> Option<(&'a Package, Option<String>)> {
    packages.iter().find_map(|aliases| {
        let (package, sub) = aliases.package_of(specifier)?;
        let path = match package.reach(sub) {
            Reach::At(path) => path,
            Reach::Unlisted { .. } | Reach::Missing { .. } | Reach::Unmapped { .. } => None,
        };
        Some((package, path))
    })
}

/// How an import of a layer of the unit `to` is written from the file `from`, for the finding that says an import
/// landed in the unit outside its layers (an import that lands in a place needs no words): where the layers begin,
/// through the unit's package or by a relative path, for the example of a layer to follow ([`Way`]).
fn way_of(to: Landing, aliases: &Aliases, from: &str) -> Way {
    let Landing::InUnit(unit) = to else {
        return Way::default();
    };
    match aliases.packages.iter().find(|p| p.root == unit.root) {
        Some(package) => {
            let dir = if package.exports.is_some() {
                String::new()
            } else {
                match relative(&package.root, &unit.path).as_str() {
                    "." => String::new(),
                    inside => inside.to_string(),
                }
            };
            Way::Package(if dir.is_empty() {
                package.name.clone()
            } else {
                join(&package.name, &dir)
            })
        }
        None => {
            let path = relative(parent(from), &unit.path);
            Way::Path(if path.starts_with('.') {
                path
            } else {
                format!("./{path}")
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tree::fake::Fake;
    use domain::declaration::{Declared, parse_declaration};
    use infrastructure::outbound::readers::Readers;

    /// An npm workspaces monorepo: `billing` (a package with no `exports`), `db` (shared, with `exports`) and `web`
    /// (an app), each package in `packages/` or `apps/` with its layers in its `src/`.
    const DECLARATION: &str = "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n\
        [[unit]]\nname = \"billing\"\npath = \"packages/billing/src\"\nroot = \"packages/billing\"\n\
        [[unit]]\nname = \"db\"\npath = \"packages/db/src\"\nroot = \"packages/db\"\nshared = true\n\
        [[unit]]\nname = \"web\"\npath = \"apps/web/src\"\nroot = \"apps/web\"\nentry = [\"apps/web/src/main.ts\"]\n";

    const DB: &str = "{ \"name\": \"@acme/db\", \"exports\": { \".\": \"./src/index.ts\", \
        \"./client\": { \"types\": \"./src/infrastructure/outbound/client.ts\", \"default\": \"./dist/client.js\" }, \
        \"./protocol/*\": \"./src/protocol/*/index.ts\", \"./internal/*\": null } }";

    fn read(files: &[(&str, &str)]) -> super::Direction {
        read_in(&tree_of(files))
    }

    fn read_in(tree: &Fake) -> super::Direction {
        let declared = Declared::new(parse_declaration(DECLARATION).unwrap()).unwrap();
        crate::direction::read(tree, &Readers, &declared).unwrap()
    }

    /// The tree of the monorepo with `files` in it.
    fn tree_of(files: &[(&str, &str)]) -> Fake {
        let mut all = vec![
            (
                "packages/billing/package.json",
                "{ \"name\": \"@acme/billing\" }",
            ),
            ("packages/db/package.json", DB),
            (
                "apps/web/package.json",
                "{ \"name\": \"@acme/web\", \"private\": true }",
            ),
            ("packages/billing/src/domain/index.ts", ""),
            ("packages/billing/src/application/index.ts", ""),
            ("packages/billing/src/index.ts", ""),
            ("packages/db/src/index.ts", ""),
            ("packages/db/src/domain/index.ts", ""),
            ("packages/db/src/protocol/inbound/index.ts", ""),
            ("packages/db/src/infrastructure/outbound/client.ts", ""),
            ("apps/web/src/composition/index.ts", ""),
            ("apps/web/src/main.ts", ""),
        ];
        all.extend_from_slice(files);
        Fake::new(&all)
    }

    fn details(direction: &super::Direction) -> Vec<&str> {
        direction
            .forbidden
            .iter()
            .map(|f| f.detail.as_str())
            .collect()
    }

    /// What an import of a file no check reads is said as: the file that imports and its line, what it lands on, and
    /// why.
    fn unseen(tree: &Fake) -> Vec<String> {
        read_in(tree)
            .unseen
            .iter()
            .map(|u| format!("{}:{} -> {} ({:?})", u.file, u.line, u.target, u.why))
            .collect()
    }

    const BILLING: &str = "packages/billing/src/domain";

    #[test]
    fn an_import_of_a_file_of_a_layer_that_git_ignores_is_unseen_there_or_not_and_one_nothing_imports_is_none()
     {
        let a = "import { g } from './gen';\nexport const a = g;\n";
        let (importer, gen_ts) = (format!("{BILLING}/a.ts"), format!("{BILLING}/gen.ts"));
        let said = [format!("{importer}:1 -> {gen_ts} (Ignored)")];
        // There, tracked: read by the walk
        let tree = tree_of(&[(&importer, a), (&gen_ts, "export const g = 1;\n")]);
        assert!(unseen(&tree).is_empty());
        // There, and ignored
        tree.ignore(&gen_ts);
        assert_eq!(unseen(&tree), said);
        // Not there, as on a fresh checkout of a project whose build makes it: the path the import writes is judged
        let tree = tree_of(&[(&importer, a)]);
        tree.ignore(&gen_ts);
        assert_eq!(unseen(&tree), said);
        // The directory it is in is ignored, as a module of the directory's index is
        let tree = tree_of(&[
            (
                &importer,
                "import { g } from './generated';\nexport const a = g;\n",
            ),
            (
                &format!("{BILLING}/generated/index.ts"),
                "export const g = 1;\n",
            ),
        ]);
        tree.ignore(&format!("{BILLING}/generated"));
        assert_eq!(
            unseen(&tree),
            [format!(
                "{importer}:1 -> {BILLING}/generated/index.ts (Ignored)"
            )]
        );
        // Nothing imports it
        let tree = tree_of(&[
            (&importer, "export const a = 1;\n"),
            (&gen_ts, "export const g = 1;\n"),
        ]);
        tree.ignore(&gen_ts);
        assert!(unseen(&tree).is_empty());
        // A stylesheet is no code, and what a pattern of another extension leaves out is not the module
        let tree = tree_of(&[
            (
                &importer,
                "import './theme.css';\nimport { t } from './tokens';\nexport const a = t;\n",
            ),
            (&format!("{BILLING}/theme.css"), ""),
            (&format!("{BILLING}/tokens.ts"), "export const t = 1;\n"),
        ]);
        tree.ignore(&format!("{BILLING}/tokens.js"));
        tree.ignore(&format!("{BILLING}/theme.css"));
        assert!(unseen(&tree).is_empty());
    }

    #[test]
    fn an_import_of_a_file_whose_path_below_its_layer_holds_a_name_with_a_dot_is_unseen() {
        let tree = tree_of(&[
            (
                &format!("{BILLING}/a.ts"),
                "import { g } from './.gen';\nimport { h } from './.d/x';\nexport const a = [g, h];\n",
            ),
            (&format!("{BILLING}/.gen.ts"), "export const g = 1;\n"),
            (&format!("{BILLING}/.d/x.ts"), "export const h = 1;\n"),
        ]);
        assert_eq!(
            unseen(&tree),
            [
                format!("{BILLING}/a.ts:1 -> {BILLING}/.gen.ts (Hidden)"),
                format!("{BILLING}/a.ts:2 -> {BILLING}/.d/x.ts (Hidden)"),
            ]
        );
    }

    #[test]
    fn a_unit_package_name_with_a_subpath_that_lands_in_a_layer_of_another_unit_is_judged() {
        // What passed unseen while `@acme/db/client` was taken for a third-party package: `domain` of one unit reaching
        // the infrastructure of another
        let found = read(&[(
            "packages/billing/src/domain/song.ts",
            "import { x } from \"@acme/db/client\";\n",
        )]);
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert_eq!(
            details(&found),
            [
                "packages/billing/src/domain/song.ts:1: imports @acme/db/client \
                 (packages/db/src/infrastructure/outbound/client.ts), in infrastructure.outbound of unit db; \
                 domain imports no other layer"
            ]
        );
    }

    #[test]
    fn an_alias_of_the_tsconfig_at_a_units_root_is_judged_in_that_unit_only() {
        // The `@/*` each package of a monorepo maps to its own `src/`: in billing it is billing's, and in web, whose
        // root maps none, it is placed nowhere
        let found = read(&[
            (
                "packages/billing/tsconfig.json",
                "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"./src/*\"] } } }",
            ),
            ("packages/billing/src/infrastructure/outbound/db.ts", ""),
            (
                "packages/billing/src/domain/song.ts",
                "import { db } from '@/infrastructure/outbound/db';\n",
            ),
            (
                "apps/web/src/composition/wire.ts",
                "import { db } from '@/infrastructure/outbound/db';\n",
            ),
        ]);
        assert_eq!(
            found.problems,
            [unmapped(
                "apps/web/src/composition/wire.ts",
                "@/infrastructure/outbound/db"
            )]
        );
        assert_eq!(
            details(&found),
            [
                "packages/billing/src/domain/song.ts:1: imports @/infrastructure/outbound/db \
                 (packages/billing/src/infrastructure/outbound/db), in infrastructure.outbound; domain imports no \
                 other layer"
            ]
        );
    }

    /// The problem of an import on line 1 of `file` written as an alias no `paths` maps.
    fn unmapped(file: &str, specifier: &str) -> String {
        format!(
            "{file}:1: imports {specifier}, which no compilerOptions.paths of a tsconfig*.json at the project's root \
             or at the root of the file's unit maps, so its layer cannot be judged: map it in paths, which tsc reads \
             where it does not read the bundler's alias, or import the file by its relative path"
        )
    }

    #[test]
    fn an_import_spelled_as_an_alias_that_no_paths_maps_fails_as_one_whose_layer_cannot_be_judged()
    {
        // As when the alias is the bundler's alone (`resolve.alias` of `vite.config.ts`), which tsc does not read
        let found = read(&[
            ("packages/billing/src/infrastructure/outbound/db.ts", ""),
            (
                "packages/billing/src/domain/a.ts",
                "import { db } from '@/infrastructure/outbound/db';\n",
            ),
            (
                "packages/billing/src/domain/b.ts",
                "import { db } from '~/infrastructure/outbound/db';\n",
            ),
            (
                "packages/billing/src/domain/c.ts",
                "import text from '@/content/intro.md?raw';\n",
            ),
            // A virtual module of a bundler's plugin, and a package of a scope, are no alias
            (
                "packages/billing/src/domain/d.ts",
                "import Home from '~icons/mdi/home';\nimport { z } from '@scope/z';\n",
            ),
        ]);
        assert_eq!(
            found.problems,
            [
                unmapped(
                    "packages/billing/src/domain/a.ts",
                    "@/infrastructure/outbound/db"
                ),
                unmapped(
                    "packages/billing/src/domain/b.ts",
                    "~/infrastructure/outbound/db"
                ),
                unmapped("packages/billing/src/domain/c.ts", "@/content/intro.md?raw"),
            ]
        );
        assert!(details(&found).is_empty(), "{:?}", details(&found));
    }

    #[test]
    fn a_pattern_in_exports_reaches_the_layer_it_names_and_the_table_allows_what_it_allows() {
        let found = read(&[
            (
                "packages/billing/src/application/play.ts",
                "import type { In } from \"@acme/db/protocol/inbound\";\n\
                 import { d } from \"@acme/db/protocol/inbound?raw\";\n",
            ),
            (
                "packages/billing/src/domain/song.ts",
                "import { In } from \"@acme/db/protocol/inbound\";\n",
            ),
        ]);
        assert_eq!(found.problems, Vec::<String>::new());
        assert_eq!(
            details(&found),
            [
                "packages/billing/src/domain/song.ts:1: imports @acme/db/protocol/inbound \
                 (packages/db/src/protocol/inbound/index.ts), in protocol.inbound of unit db; domain imports no \
                 other layer"
            ]
        );
    }

    #[test]
    fn the_package_itself_lands_in_the_unit_outside_its_layers() {
        let found = read(&[(
            "packages/billing/src/application/play.ts",
            "import { x } from \"@acme/db\";\n",
        )]);
        assert_eq!(found.problems, Vec::<String>::new());
        // A package with `exports`, which the pattern `./protocol/*` makes reach the layer
        assert_eq!(
            details(&found),
            [
                "packages/billing/src/application/play.ts:1: imports @acme/db (packages/db/src/index.ts), in the \
                 unit db outside its layers; import a layer through the package of the unit, such as \
                 @acme/db/protocol/inbound"
            ]
        );
    }

    /// What the units read of the shared ones, as (name, unit that reads it), in order.
    fn reads(direction: &super::Direction) -> Vec<(String, String)> {
        let mut reads: Vec<_> = direction
            .reads
            .iter()
            .map(|read| (read.name.clone(), read.by.clone()))
            .collect();
        reads.sort();
        reads
    }

    #[test]
    fn what_is_read_of_a_shared_unit_is_the_path_it_lands_in_and_each_name_the_import_takes() {
        let found = read(&[
            (
                "packages/billing/src/application/play.ts",
                "import type { In, Out as O } from \"@acme/db/protocol/inbound\";\n\
                 import * as all from \"@acme/db/protocol/inbound\";\n\
                 import client from \"@acme/db/client\";\n\
                 import \"@acme/db/client\";\n\
                 import { own } from \"../domain\";\n",
            ),
            (
                "apps/web/src/composition/wire.ts",
                "import { In } from \"@acme/db/protocol/inbound\";\n\
                 export * from \"@acme/db/client\";\n",
            ),
            // The package itself lands in the unit outside its layers, which is no name of a layer
            (
                "packages/billing/src/domain/song.ts",
                "import { x } from \"@acme/db\";\n",
            ),
        ]);
        // Each import of the package, by the unit it is in, is a link, with the one that lands outside the layers
        let mut links: Vec<(&str, &str)> = found
            .links
            .iter()
            .map(|link| (link.from.as_str(), link.to.as_str()))
            .collect();
        links.sort();
        links.dedup();
        assert_eq!(links, [("billing", "db"), ("web", "db")]);
        let said = |name: &str, by: &str| (name.to_string(), by.to_string());
        let inbound = "packages/db/src/protocol/inbound/index";
        let client = "packages/db/src/infrastructure/outbound/client";
        assert_eq!(
            reads(&found),
            [
                said(client, "billing"),
                said(&format!("{client}: *"), "web"),
                said(&format!("{client}: default"), "billing"),
                said(&format!("{inbound}: *"), "billing"),
                said(&format!("{inbound}: In"), "billing"),
                said(&format!("{inbound}: In"), "web"),
                said(&format!("{inbound}: Out"), "billing"),
            ]
        );
    }

    #[test]
    fn a_package_with_no_exports_is_told_to_import_a_layer_by_the_path_of_its_files() {
        let found = read(&[(
            "apps/web/src/composition/wire.ts",
            "import { x } from \"@acme/billing/src/index\";\n",
        )]);
        assert_eq!(found.problems, Vec::<String>::new());
        assert_eq!(
            details(&found),
            [
                "apps/web/src/composition/wire.ts:1: imports @acme/billing/src/index (packages/billing/src/index), \
                 in the unit billing outside its layers; import a layer through the package of the unit, such as \
                 @acme/billing/src/protocol/inbound"
            ]
        );
    }

    #[test]
    fn a_unit_with_no_package_is_told_to_import_a_layer_by_its_path_from_the_importing_file() {
        let declared = Declared::new(parse_declaration(DECLARATION).unwrap()).unwrap();
        let tree = Fake::new(&[
            ("packages/billing/src/domain/index.ts", ""),
            ("packages/billing/src/application/index.ts", ""),
            ("packages/billing/src/index.ts", ""),
            ("packages/db/src/domain/index.ts", ""),
            ("packages/db/src/index.ts", ""),
            ("apps/web/src/composition/index.ts", ""),
            ("apps/web/src/main.ts", ""),
            (
                "apps/web/src/composition/wire.ts",
                "import { y } from \"../../../../packages/billing/src/index\";\n",
            ),
            (
                "packages/billing/src/application/play.ts",
                "import { x } from \"../../../db/src/index\";\n",
            ),
        ]);
        let found = crate::direction::read(&tree, &Readers, &declared).unwrap();
        assert_eq!(found.problems, Vec::<String>::new());
        assert_eq!(
            details(&found),
            [
                "apps/web/src/composition/wire.ts:1: imports ../../../../packages/billing/src/index \
                 (packages/billing/src/index), in the unit billing outside its layers; import a layer by its path, \
                 such as ../../../../packages/billing/src/protocol/inbound",
                "packages/billing/src/application/play.ts:1: imports ../../../db/src/index \
                 (packages/db/src/index), in the unit db outside its layers; import a layer by its path, such as \
                 ../../../db/src/protocol/inbound"
            ]
        );
    }

    #[test]
    fn a_subpath_exports_does_not_list_is_a_problem_and_not_a_silent_package() {
        let found = read(&[(
            "packages/billing/src/domain/song.ts",
            "import a from \"@acme/db/domain\";\nimport b from \"@acme/db/internal/x\";\n\
             import c from \"@acme/db/client/x\";\n",
        )]);
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        let said = |line: usize, specifier: &str| {
            format!(
                "packages/billing/src/domain/song.ts:{line}: imports {specifier}, which packages/db/package.json \
                 does not export, so Node and tsc fail it and its layer cannot be judged: export the subpath in \
                 packages/db/package.json, or import one that is exported"
            )
        };
        assert_eq!(
            found.problems,
            [
                said(1, "@acme/db/domain"),
                said(2, "@acme/db/internal/x"),
                said(3, "@acme/db/client/x")
            ]
        );
    }

    #[test]
    fn an_export_that_leads_to_no_file_in_a_unit_is_a_problem_that_names_where_it_leads() {
        let declared = Declared::new(parse_declaration(DECLARATION).unwrap()).unwrap();
        let exports = "{ \"name\": \"@acme/db\", \"exports\": { \"./*\": \"./src/*/index.ts\", \
            \"./built/*\": \"./dist/*.js\", \"./esm/*\": \"./src/esm/*\", \"./typed/*\": \"./src/typed/*\" } }";
        let tree = Fake::new(&[
            (
                "packages/billing/package.json",
                "{ \"name\": \"@acme/billing\", \"exports\": { \"./*\": \"./src/*/index.ts\" } }",
            ),
            ("packages/db/package.json", exports),
            ("packages/billing/src/domain/index.ts", ""),
            ("packages/db/src/domain/index.ts", ""),
            ("packages/db/src/esm/x.ts", ""),
            ("packages/db/src/typed/y.d.ts", ""),
            // A rule the import breaks is still found where the path is wrong
            (
                "packages/db/src/domain/row.ts",
                "import a from \"@acme/billing/domain/nothing\";\n",
            ),
            (
                "packages/billing/src/domain/song.ts",
                "import a from \"@acme/db/domain\";\n\
                 import b from \"@acme/db/domain/invoice.ts\";\n\
                 import c from \"@acme/db/built/client\";\n\
                 import d from \"@acme/db/esm/x.js\";\n\
                 import e from \"@acme/db/typed/y\";\n\
                 import f from \"@acme/db/domain/invoice\";\n",
            ),
        ]);
        let found = crate::direction::read(&tree, &Readers, &declared).unwrap();
        // `invoice.ts/index.ts` is no file, and `invoice/index.ts` is none either. What `./dist/` leads to is not in
        // the tree and lands in no unit, so it is not judged; `x.js` is built from `x.ts`, and `y` is `y.d.ts`
        let said = |file: &str, line: usize, specifier: &str, package: &str, leads: &str| {
            format!(
                "{file}:{line}: imports {specifier}, which packages/{package}/package.json exports as {leads}, where \
                 no file is: the import names no file the package exports. Fix that export in \
                 packages/{package}/package.json, or import a subpath that leads to a file"
            )
        };
        let song = "packages/billing/src/domain/song.ts";
        assert_eq!(
            found.problems,
            [
                said(
                    song,
                    2,
                    "@acme/db/domain/invoice.ts",
                    "db",
                    "packages/db/src/domain/invoice.ts/index.ts"
                ),
                said(
                    song,
                    6,
                    "@acme/db/domain/invoice",
                    "db",
                    "packages/db/src/domain/invoice/index.ts"
                ),
                said(
                    "packages/db/src/domain/row.ts",
                    1,
                    "@acme/billing/domain/nothing",
                    "billing",
                    "packages/billing/src/domain/nothing/index.ts"
                ),
            ]
        );
        // The rule between units is still judged, by where the export leads
        let judged: Vec<&str> = details(&found)
            .into_iter()
            .filter(|detail| detail.starts_with("packages/db/"))
            .collect();
        assert_eq!(
            judged,
            [
                "packages/db/src/domain/row.ts:1: imports @acme/billing/domain/nothing \
                 (packages/billing/src/domain/nothing/index.ts), in domain of unit billing; the shared unit db \
                 imports only shared units, and billing is not shared"
            ]
        );
    }

    #[test]
    fn a_package_without_exports_is_reached_by_the_path_of_its_files() {
        let found = read(&[
            ("packages/billing/src/composition/index.ts", ""),
            (
                "apps/web/src/composition/wire.ts",
                "import { a } from \"@acme/billing/src/domain\";\n\
                 import { b } from \"@acme/billing/src/application/index\";\n\
                 import { c } from \"@acme/billing/src/composition\";\n",
            ),
            (
                "packages/db/src/domain/row.ts",
                "import { a } from \"@acme/billing/src/domain\";\n",
            ),
        ]);
        assert_eq!(found.problems, Vec::<String>::new());
        // The composition of an app wires a unit that is not shared, through its composition and protocol alone; a
        // shared unit imports shared units only
        let wired = "the composition of an app imports only the composition and protocol of a unit that is not \
                     shared: billing builds its own insides in its own composition";
        assert_eq!(
            details(&found),
            [
                &format!(
                    "apps/web/src/composition/wire.ts:1: imports @acme/billing/src/domain \
                     (packages/billing/src/domain), in domain of unit billing; {wired}"
                ),
                &format!(
                    "apps/web/src/composition/wire.ts:2: imports @acme/billing/src/application/index \
                     (packages/billing/src/application/index), in application of unit billing; {wired}"
                ),
                "packages/db/src/domain/row.ts:1: imports @acme/billing/src/domain (packages/billing/src/domain), \
                 in domain of unit billing; the shared unit db imports only shared units, and billing is not shared",
            ]
        );
    }

    #[test]
    fn a_relative_path_into_another_unit_is_judged_by_that_unit_too() {
        let found = read(&[(
            "packages/billing/src/domain/song.ts",
            "import { x } from \"../../../db/src/infrastructure/outbound/client\";\n",
        )]);
        assert_eq!(found.problems, Vec::<String>::new());
        assert_eq!(found.forbidden.len(), 1, "{:?}", details(&found));
        assert!(details(&found)[0].contains("in infrastructure.outbound of unit db"));
    }

    #[test]
    fn a_name_that_is_no_units_package_is_not_judged() {
        let found = read(&[(
            "packages/billing/src/domain/song.ts",
            "import React from \"react\";\nimport { x } from \"@acme/other/client\";\n\
             import { y } from \"@acme/db-extra\";\n",
        )]);
        assert_eq!(found.problems, Vec::<String>::new());
        assert!(found.forbidden.is_empty());
    }

    #[test]
    fn a_package_json_that_cannot_be_read_is_a_problem() {
        let declared = Declared::new(parse_declaration(DECLARATION).unwrap()).unwrap();
        let tree = Fake::new(&[
            (
                "packages/db/package.json",
                "{ \"name\": \"@acme/db\", \"exports\": 3 }",
            ),
            ("packages/billing/src/domain/index.ts", ""),
            ("packages/db/src/domain/index.ts", ""),
        ]);
        let found = crate::direction::read(&tree, &Readers, &declared).unwrap();
        assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
        assert!(
            found.problems[0].starts_with("packages/db/package.json: exports holds 3"),
            "{:?}",
            found.problems
        );
        assert!(
            found.problems[0].ends_with(
                "so the package @acme/db is not known; imports through it cannot be judged until it is fixed"
            )
        );
    }

    #[test]
    fn a_project_that_declares_no_unit_reads_the_package_json_at_its_root_alone() {
        let declared = Declared::new(
            parse_declaration("stack = \"typescript\"\nareas = []\nui_design = \"none\"\n")
                .unwrap(),
        )
        .unwrap();
        let tree = Fake::new(&[
            (
                "src/package.json",
                "{ \"name\": \"@acme/db\", \"exports\": {} }",
            ),
            (
                "src/domain/song.ts",
                "import { x } from \"@acme/db/client\";\n",
            ),
            ("src/application/play.ts", ""),
        ]);
        let found = crate::direction::read(&tree, &Readers, &declared).unwrap();
        assert!(
            found.problems.is_empty() && found.forbidden.is_empty(),
            "{found:?}"
        );
        assert_eq!(tree.reads_of("src/package.json"), 0);
    }

    #[test]
    fn an_import_by_the_name_of_the_projects_own_package_is_judged_where_it_lands() {
        let declared = Declared::new(
            parse_declaration("stack = \"typescript\"\nareas = []\nui_design = \"none\"\n")
                .unwrap(),
        )
        .unwrap();
        let read = |manifest: &str, imports: &str| {
            let tree = Fake::new(&[
                ("package.json", manifest),
                ("src/infrastructure/outbound/db.ts", ""),
                ("src/application/play.ts", ""),
                ("src/domain/song.ts", imports),
            ]);
            crate::direction::read(&tree, &Readers, &declared).unwrap()
        };
        // With no `exports`, by the path of its files, as a unit's package is
        let found = read(
            "{ \"name\": \"app\" }",
            "import { db } from \"app/src/infrastructure/outbound/db\";\n",
        );
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert_eq!(
            details(&found),
            [
                "src/domain/song.ts:1: imports app/src/infrastructure/outbound/db (src/infrastructure/outbound/db), \
              in infrastructure.outbound; domain imports no other layer"
            ]
        );
        // Through what `exports` lists, and a subpath it does not list is a problem
        let found = read(
            "{ \"name\": \"app\", \"exports\": { \"./*\": \"./src/*.ts\" } }",
            "import { db } from \"app/infrastructure/outbound/db\";\nimport { p } from \"app/application/play\";\n",
        );
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert_eq!(
            details(&found),
            [
                "src/domain/song.ts:1: imports app/infrastructure/outbound/db (src/infrastructure/outbound/db.ts), \
              in infrastructure.outbound; domain imports no other layer",
                "src/domain/song.ts:2: imports app/application/play (src/application/play.ts), in application; \
              domain imports no other layer"
            ]
        );
        let found = read(
            "{ \"name\": \"app\", \"exports\": { \".\": \"./src/index.ts\" } }",
            "import { db } from \"app/infrastructure/outbound/db\";\n",
        );
        assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
        assert!(found.forbidden.is_empty(), "{:?}", details(&found));
    }

    #[test]
    fn a_test_is_no_layers_code_so_what_it_imports_is_not_judged_and_what_imports_it_is() {
        let declared = Declared::new(
            parse_declaration("stack = \"typescript\"\nareas = []\nui_design = \"none\"\n")
                .unwrap(),
        )
        .unwrap();
        let tree = Fake::new(&[
            ("src/domain/index.ts", ""),
            ("src/application/index.ts", ""),
            ("src/application/play.ts", ""),
            // Tests import what their layer may not, and one another
            (
                "src/domain/song.test.ts",
                "import { play } from \"../application/play\";\nimport { h } from \"./__tests__/helper\";\n",
            ),
            (
                "src/domain/__tests__/helper.ts",
                "import { play } from \"../../application/play\";\n",
            ),
            ("src/domain/__tests__/index.ts", ""),
            (
                "src/domain/song.spec.js",
                "import { play } from \"../application/play.ts\";\n",
            ),
            // Code of a layer does not import one, by any spelling of it
            (
                "src/application/pay.ts",
                "import { a } from \"../domain/song.test\";\nimport { b } from \"../domain/song.spec.js\";\n\
                 import { c } from \"../domain/__tests__\";\nimport { d } from \"../domain/__tests__/helper.ts\";\n\
                 import { e } from \"../domain/song.test.json\";\nimport { f } from \"../domain/song\";\n",
            ),
            // These are no tests: the name has to be whole, and a JSON file with a test's name is no source
            ("src/domain/song.test.json", "{}"),
            ("src/domain/song.ts", ""),
        ]);
        let found = crate::direction::read(&tree, &Readers, &declared).unwrap();
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        let said: Vec<&str> = found.forbidden.iter().map(|f| f.detail.as_str()).collect();
        let at = |line: usize, import: &str, target: &str| {
            format!(
                "src/application/pay.ts:{line}: imports {import} ({target}), a test (*.test.*, *.spec.*, \
                 __tests__/); code that is not a test imports no test: move what it needs out of the test into a \
                 layer"
            )
        };
        assert_eq!(
            said,
            [
                at(1, "../domain/song.test", "src/domain/song.test"),
                at(2, "../domain/song.spec.js", "src/domain/song.spec.js"),
                at(3, "../domain/__tests__", "src/domain/__tests__"),
                at(
                    4,
                    "../domain/__tests__/helper.ts",
                    "src/domain/__tests__/helper.ts"
                ),
            ]
        );
        // Judged as the finding of an import is: an approval keeps it, by its file and import
        assert_eq!(found.forbidden[0].file, "src/application/pay.ts");
        assert_eq!(found.forbidden[0].import, "../domain/song.test");
    }

    /// What `domain` of billing defines, for what its `protocol.inbound` imports of it.
    const KINDS: &str = "export const KINDS = [\"a\", \"b\"] as const;\n\
        export type Kind = (typeof KINDS)[number];\n\
        export interface Song { title: string }\n\
        export class Album {}\n\
        export function play(): void {}\n\
        export enum Mode { On }\n";

    /// The findings for imports alone, the enum of `KINDS` being a finding of its own.
    fn imports(direction: &super::Direction) -> Vec<&str> {
        direction
            .forbidden
            .iter()
            .filter(|f| !f.import.starts_with("enum "))
            .map(|f| f.detail.as_str())
            .collect()
    }

    const INBOUND: &str = "packages/billing/src/protocol/inbound/play.ts";

    /// The findings for the import statements of billing's `protocol.inbound`, with `KINDS` as `domain/kinds.ts` and
    /// a barrel `domain/index.ts` that only re-exports.
    fn inbound(imports: &str) -> super::Direction {
        read(&[
            ("packages/billing/src/domain/kinds.ts", KINDS),
            (
                "packages/billing/src/domain/index.ts",
                "export { KINDS } from \"./kinds\";\n",
            ),
            (INBOUND, imports),
        ])
    }

    fn said(line: usize, import: &str, target: &str, ways: &str) -> String {
        format!(
            "{INBOUND}:{line}: imports {import} ({target}), in domain; protocol.inbound may import only vocabularies, \
             by name, from the file of domain that defines them: {ways}"
        )
    }

    #[test]
    fn a_protocol_inbound_imports_the_vocabularies_of_its_own_domain_by_name_from_the_file_that_defines_them()
     {
        let found = inbound(
            "import { KINDS, type Kind } from \"../../domain/kinds\";\n\
             import type { Kind as K } from \"../../domain/kinds.ts\";\n\
             import { KINDS as ALL } from \"../../domain/kinds\";\n\
             export { KINDS, type Kind } from \"../../domain/kinds\";\n",
        );
        assert_eq!(found.problems, Vec::<String>::new());
        assert_eq!(imports(&found), Vec::<&str>::new());
    }

    #[test]
    fn what_is_no_vocabulary_of_the_file_fails_with_how_to_write_it_instead() {
        let found = inbound(
            "import { Song } from \"../../domain/kinds\";\n\
             import { Album, play } from \"../../domain/kinds\";\n\
             import { Mode } from \"../../domain/kinds\";\n\
             import { Kind, Absent } from \"../../domain/kinds\";\n",
        );
        let target = "packages/billing/src/domain/kinds";
        let specifier = "../../domain/kinds";
        let shape = "a record, class, function or type, no vocabulary: write the shape the port shows in \
                     protocol.inbound, and convert in application";
        assert_eq!(
            imports(&found),
            [
                said(1, specifier, target, &format!("`Song` is {shape}")),
                said(
                    2,
                    specifier,
                    target,
                    &format!("`Album`, `play` are each {shape}")
                ),
                said(
                    3,
                    specifier,
                    target,
                    "`Mode` is a TypeScript enum, which no layer holds: write it as an array `as const`, with a type \
                     of its elements, and import that"
                ),
                said(
                    4,
                    specifier,
                    target,
                    "`Absent` is not defined in this file (a name it only re-exports is not followed): import it \
                     from the file that defines it"
                ),
            ]
        );
    }

    #[test]
    fn a_barrel_that_only_re_exports_a_vocabulary_does_not_define_it() {
        let found = inbound("import { KINDS } from \"../../domain\";\n");
        assert_eq!(
            imports(&found),
            [said(
                1,
                "../../domain",
                "packages/billing/src/domain",
                "`KINDS` is not defined in this file (a name it only re-exports is not followed): import it from \
                 the file that defines it"
            )]
        );
    }

    #[test]
    fn an_import_that_names_nothing_fails_for_it() {
        let found = inbound(
            "import * as kinds from \"../../domain/kinds\";\n\
             import kinds2 from \"../../domain/kinds\";\n\
             import \"../../domain/kinds\";\n\
             export * from \"../../domain/kinds\";\n",
        );
        let nothing = "this import takes no name, and what it brings in cannot be told: import each vocabulary by name";
        let target = "packages/billing/src/domain/kinds";
        assert_eq!(
            imports(&found),
            (1..=4)
                .map(|line| said(line, "../../domain/kinds", target, nothing))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_approval_of_such_an_import_is_keyed_by_the_file_and_the_specifier_as_it_always_was() {
        let found = inbound("import { Song } from \"../../domain/kinds\";\n");
        let key = |f: &&domain::forbidden::Forbidden| f.file == INBOUND;
        let ours: Vec<_> = found.forbidden.iter().filter(key).collect();
        assert_eq!(ours.len(), 1);
        assert_eq!(ours[0].import, "../../domain/kinds");
        assert_eq!(ours[0].rule, domain::forbidden::Rule::Direction);
    }

    #[test]
    fn a_landing_file_that_is_not_there_or_cannot_be_parsed_is_judged_by_the_table() {
        let found = read(&[
            (
                "packages/billing/src/domain/broken.ts",
                "export const = ;\nexport {\n",
            ),
            (
                INBOUND,
                "import { A } from \"../../domain/broken\";\nimport { B } from \"../../domain/nowhere\";\n",
            ),
        ]);
        let table = |line: usize, specifier: &str, target: &str| {
            format!(
                "{INBOUND}:{line}: imports {specifier} ({target}), in domain; protocol.inbound imports no other layer"
            )
        };
        assert_eq!(
            imports(&found),
            [
                table(
                    1,
                    "../../domain/broken",
                    "packages/billing/src/domain/broken"
                ),
                table(
                    2,
                    "../../domain/nowhere",
                    "packages/billing/src/domain/nowhere"
                ),
            ]
        );
    }

    #[test]
    fn another_place_importing_the_domain_and_another_units_domain_are_judged_as_before() {
        let found = read(&[
            ("packages/billing/src/domain/kinds.ts", KINDS),
            ("packages/db/src/domain/kinds.ts", KINDS),
            (
                "packages/billing/src/application/play.ts",
                "import { Song, Mode } from \"../domain/kinds\";\n",
            ),
            // The domain of a shared unit is read whole by the others, as it always was
            (
                INBOUND,
                "import { Song } from \"../../../../db/src/domain/kinds\";\n",
            ),
            // The domain of a unit that is not shared is not read by another unit
            (
                "apps/web/src/protocol/inbound/play.ts",
                "import { KINDS } from \"../../../../../packages/billing/src/domain/kinds\";\n",
            ),
        ]);
        assert_eq!(found.problems, Vec::<String>::new());
        assert_eq!(
            imports(&found),
            [
                "apps/web/src/protocol/inbound/play.ts:1: imports ../../../../../packages/billing/src/domain/kinds \
                 (packages/billing/src/domain/kinds), in domain of unit billing; web imports no unit that is not \
                 shared, and billing is not: an app's composition wires the two"
            ]
        );
    }

    fn enum_said(file: &str, line: usize, name: &str) -> String {
        format!(
            "{file}:{line}: declares enum {name}, a TypeScript enum, which no layer holds: write it as an array \
             `as const`, with a type of its elements"
        )
    }

    #[test]
    fn an_enum_in_the_code_of_any_layer_or_the_entry_file_is_a_finding_wherever_it_is_declared() {
        let found = read(&[
            (
                "packages/billing/src/domain/song.ts",
                "export const KINDS = [\"a\"] as const;\nexport enum Mode { On }\n\
                 declare const enum Hidden { A }\n",
            ),
            (
                "packages/billing/src/application/play.ts",
                "export default {};\n\nnamespace Ns {\n  export enum Inner { A }\n}\ndeclare enum Out { B }\n",
            ),
            ("apps/web/src/main.ts", "enum Entry { A }\n"),
            ("apps/web/src/composition/wire.ts", "const e = 1;\n"),
        ]);
        assert_eq!(found.problems, Vec::<String>::new());
        let mut said = details(&found);
        said.sort();
        assert_eq!(
            said,
            [
                enum_said("apps/web/src/main.ts", 1, "Entry"),
                enum_said("packages/billing/src/application/play.ts", 4, "Ns.Inner"),
                enum_said("packages/billing/src/application/play.ts", 6, "Out"),
                enum_said("packages/billing/src/domain/song.ts", 2, "Mode"),
                enum_said("packages/billing/src/domain/song.ts", 3, "Hidden"),
            ]
        );
        // An approval finds one by its file and the name written as `enum <name>`
        assert!(
            found
                .forbidden
                .iter()
                .any(|f| f.file == "apps/web/src/main.ts" && f.import == "enum Entry")
        );
    }

    #[test]
    fn a_test_or_a_file_the_outline_cannot_read_gives_no_finding_for_an_enum() {
        let found = read(&[
            ("packages/billing/src/domain/song.test.ts", "enum T { A }\n"),
            (
                "packages/billing/src/domain/__tests__/helper.ts",
                "enum U { A }\n",
            ),
            (
                "packages/billing/src/domain/broken.ts",
                "enum V { A }\nexport {\n",
            ),
            (
                "packages/billing/src/domain/plain.ts",
                "export const a = 1;\n",
            ),
        ]);
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        // The walk says the file cannot be read, once
        assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
        assert!(
            found.problems[0].starts_with("packages/billing/src/domain/broken.ts"),
            "{:?}",
            found.problems
        );
    }

    const APPLICATION: &str = "packages/billing/src/application";
    const NOT_APPLICATION: &str = "in application; domain imports no other layer";

    #[test]
    fn each_file_a_glob_of_vite_matches_is_an_import_judged_as_one_written_by_hand() {
        let a = format!("{BILLING}/a.ts");
        let found = read(&[
            (
                &a,
                "export const pages = import.meta.glob(['../application/*.ts', '!**/*.test.ts']);\n",
            ),
            ("packages/billing/src/application/use.ts", ""),
            ("packages/billing/src/application/use.test.ts", ""),
        ]);
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert_eq!(
            details(&found),
            [
                format!(
                    "{a}:1: imports ../application/index.ts ({APPLICATION}/index.ts), {NOT_APPLICATION}"
                ),
                format!(
                    "{a}:1: imports ../application/use.ts ({APPLICATION}/use.ts), {NOT_APPLICATION}"
                ),
            ]
        );
        // The same files, its own among them, from the root: the file that calls it is no import of its own
        let found = read(&[(
            &a,
            "export const all = import.meta.glob('/packages/billing/src/domain/*.ts', { eager: true });\n",
        )]);
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert!(found.forbidden.is_empty());
        // In a unit, `/` stays the root of the repository: the Vite root of a unit is not known, and the root of the
        // unit is not taken for it
        let found = read(&[(
            &a,
            "export const one = import.meta.glob('/packages/billing/src/application/*.ts');\n\
             export const two = import.meta.glob('/src/application/*.ts');\n",
        )]);
        assert_eq!(
            details(&found),
            [format!(
                "{a}:1: imports ../application/index.ts ({APPLICATION}/index.ts), {NOT_APPLICATION}"
            )]
        );
        assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
        assert!(
            found.problems[0]
                .contains("import.meta.glob /src/application/*.ts, which matches no file"),
            "{:?}",
            found.problems
        );
    }

    #[test]
    fn a_glob_of_vite_that_matches_nothing_cannot_be_read_or_has_an_alias_no_paths_maps_fails() {
        let a = format!("{BILLING}/a.ts");
        let found = read(&[(
            &a,
            "export const one = import.meta.glob('./pages/*.ts');\n\
             export const two = import.meta.glob(`./${dir}/*.ts`);\n\
             export const three = import.meta.glob('@/pages/*.ts');\n\
             export const four = import.meta.glob('./a.*');\n",
        )]);
        assert!(found.forbidden.is_empty());
        let problems: Vec<&str> = found.problems.iter().map(String::as_str).collect();
        assert_eq!(problems.len(), 4, "{problems:?}");
        assert!(problems[0].starts_with(&format!(
            "{a}:1: imports through import.meta.glob ./pages/*.ts, which matches no file"
        )));
        assert!(problems[1].starts_with(&format!(
            "{a}:2: imports through import.meta.glob what cannot be judged, as its patterns are no literal"
        )));
        assert!(problems[2].starts_with(&format!(
            "{a}:3: imports through import.meta.glob @/pages/*.ts, which no compilerOptions.paths"
        )));
        // Its own file alone is no match
        assert!(problems[3].starts_with(&format!(
            "{a}:4: imports through import.meta.glob ./a.*, which matches no file"
        )));
    }

    #[test]
    fn a_glob_of_vite_through_an_alias_of_paths_and_into_code_no_check_reads_is_judged() {
        let a = format!("{BILLING}/a.ts");
        let found = read(&[
            (
                &a,
                "export const one = import.meta.glob('@billing/application/*.ts');\n\
                 export const two = import.meta.glob('/libs/*.ts', { query: '?raw', import: 'default' });\n",
            ),
            (
                "tsconfig.json",
                "{ \"compilerOptions\": { \"paths\": { \"@billing/*\": [\"./packages/billing/src/*\"] } } }",
            ),
            ("libs/helper.ts", ""),
        ]);
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert_eq!(
            details(&found),
            [format!(
                "{a}:1: imports ../application/index.ts ({APPLICATION}/index.ts), {NOT_APPLICATION}"
            )]
        );
        let unread: Vec<String> = found
            .unread
            .iter()
            .map(|u| format!("{}:{} {} {}", u.file, u.line, u.import, u.target))
            .collect();
        assert_eq!(
            unread,
            [format!("{a}:2 ../../../../libs/helper.ts libs/helper.ts")]
        );
    }

    /// The monorepo above with an app of three entry files, one of them in a layer.
    const ENTRIES: &str = "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n\
        [[unit]]\nname = \"billing\"\npath = \"packages/billing/src\"\nroot = \"packages/billing\"\n\
        [[unit]]\nname = \"web\"\npath = \"apps/web/src\"\nroot = \"apps/web\"\n\
        entry = [\"apps/web/src/main.ts\", \"apps/web/src/worker.tsx\", \"apps/web/src/composition/server.ts\"]\n";

    /// Each forbidden import of the project of [`ENTRIES`] with `files`: the file and its line, and the entry file.
    fn entry_imports(files: &[(&str, &str)]) -> Vec<String> {
        let declared = Declared::new(parse_declaration(ENTRIES).unwrap()).unwrap();
        let found = crate::direction::read(&tree_of(files), &Readers, &declared).unwrap();
        details(&found)
            .iter()
            .map(|detail| {
                let at = detail.split(": ").next().unwrap();
                let entry = detail.split_once(", the entry file ");
                let entry = entry.and_then(|(_, rest)| rest.split_once("; no code imports"));
                format!("{at} {}", entry.map_or(*detail, |(entry, _)| entry))
            })
            .collect()
    }

    #[test]
    fn an_import_of_an_entry_file_fails_whoever_writes_it_and_however_it_is_written() {
        let found = entry_imports(&[
            (
                "apps/web/src/domain/a.ts",
                "import type { T } from '../main';\n\
                 export { x } from '../main.js';\n\
                 import '@acme/web/src/main';\n\
                 export const g = import.meta.glob('../worker.tsx');\n\
                 import '../worker?raw';\n",
            ),
            ("apps/web/src/composition/index.ts", "import '../main';\n"),
            // In a layer: judged as an entry file, not by what the table says of the layer
            (
                "apps/web/src/composition/server.ts",
                "export const s = 1;\n",
            ),
            (
                "apps/web/src/domain/b.ts",
                "import '../composition/server';\n",
            ),
            ("apps/web/src/worker.tsx", "import './main';\n"),
            // Of another unit: said as an entry file, once, and not as code outside its layers
            (
                "packages/billing/src/domain/a.ts",
                "import '../../../../apps/web/src/main';\n",
            ),
        ]);
        let (main, worker) = ("apps/web/src/main.ts", "apps/web/src/worker.tsx");
        assert_eq!(
            found,
            [
                format!("apps/web/src/composition/index.ts:1 {main}"),
                format!("apps/web/src/domain/a.ts:1 {main}"),
                format!("apps/web/src/domain/a.ts:2 {main}"),
                format!("apps/web/src/domain/a.ts:3 {main}"),
                format!("apps/web/src/domain/a.ts:4 {worker}"),
                format!("apps/web/src/domain/a.ts:5 {worker}"),
                "apps/web/src/domain/b.ts:1 apps/web/src/composition/server.ts".to_string(),
                format!("apps/web/src/worker.tsx:1 {main}"),
                format!("packages/billing/src/domain/a.ts:1 {main}"),
            ]
        );
    }

    #[test]
    fn an_import_of_the_path_of_an_entry_file_fails_where_no_file_is_there() {
        // No file is at apps/web/src/worker.tsx here: the path the import writes is the entry file all the same
        let found = entry_imports(&[("apps/web/src/domain/a.ts", "import '../worker.tsx';\n")]);
        assert_eq!(
            found,
            ["apps/web/src/domain/a.ts:1 apps/web/src/worker.tsx"]
        );
    }

    #[test]
    fn composition_and_infrastructure_start_an_entry_file_as_a_worker_or_take_its_url() {
        let started = "import W from '../worker?worker';\n\
                       import S from '../worker?sharedworker';\n\
                       import url from '../worker?url';\n\
                       import I from '../worker?inline&worker';\n";
        let found = entry_imports(&[
            ("apps/web/src/worker.tsx", ""),
            ("apps/web/src/composition/index.ts", started),
            (
                "apps/web/src/infrastructure/outbound/a.ts",
                "import W from '../../worker?worker&url';\n",
            ),
            // An inner layer and an entry file fail as for any import of one
            (
                "apps/web/src/domain/a.ts",
                "import W from '../worker?worker';\n",
            ),
            ("apps/web/src/main.ts", "import W from './worker?worker';\n"),
            // What gives what is inside fails in composition too
            (
                "apps/web/src/composition/raw.ts",
                "import a from '../worker?raw';\nimport b from '../worker?workers';\n\
                 import c from '../worker?worker=1';\n",
            ),
            // By a query or not, an import of an entry file in a layer is judged by the table
            (
                "apps/web/src/composition/server.ts",
                "export const s = 1;\n",
            ),
            (
                "apps/web/src/infrastructure/outbound/b.ts",
                "import W from '../../composition/server?worker';\n",
            ),
        ]);
        let worker = "apps/web/src/worker.tsx";
        assert_eq!(
            found[..5],
            [
                format!("apps/web/src/composition/raw.ts:1 {worker}"),
                format!("apps/web/src/composition/raw.ts:2 {worker}"),
                format!("apps/web/src/composition/raw.ts:3 {worker}"),
                format!("apps/web/src/domain/a.ts:1 {worker}"),
                found[4].clone(),
            ]
        );
        assert_eq!(found.len(), 6, "{found:?}");
        assert!(
            found[4].starts_with("apps/web/src/infrastructure/outbound/b.ts:1 ")
                && found[4].contains("in composition; infrastructure.outbound may import"),
            "{found:?}"
        );
        assert_eq!(found[5], format!("apps/web/src/main.ts:1 {worker}"));
    }

    #[test]
    fn an_entry_file_declared_in_a_layer_starts_a_worker_where_that_layer_may() {
        let declaration = "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n\
                           [[unit]]\nname = \"web\"\npath = \"apps/web/src\"\nroot = \"apps/web\"\n\
                           entry = [\"apps/web/src/main.ts\", \"apps/web/src/worker.ts\", \
                           \"apps/web/src/composition/server.ts\", \"apps/web/src/domain/server.ts\", \
                           \"apps/web/src/infrastructure/inbound/task.ts\"]\n\
                           [[unit]]\nname = \"billing\"\npath = \"packages/billing/src\"\n\
                           root = \"packages/billing\"\nentry = [\"packages/billing/src/worker.ts\"]\n";
        let declared = Declared::new(parse_declaration(declaration).unwrap()).unwrap();
        let files = [
            ("apps/web/src/worker.ts", ""),
            ("apps/web/src/infrastructure/inbound/task.ts", ""),
            ("packages/billing/src/worker.ts", ""),
            // Started from `composition`, wherever the worker is
            (
                "apps/web/src/composition/server.ts",
                "import w from '../worker?worker';\nimport u from '../worker?url';\n\
                 import t from '../infrastructure/inbound/task?sharedworker';\n\
                 import b from '../../../../packages/billing/src/worker?worker';\n",
            ),
            // An inner layer and no layer at all: the entry finding, and said once
            (
                "apps/web/src/domain/server.ts",
                "import w from '../worker?worker';\n",
            ),
            ("apps/web/src/main.ts", "import w from './worker?worker';\n"),
        ];
        let found = crate::direction::read(&tree_of(&files), &Readers, &declared).unwrap();
        let said: Vec<&str> = details(&found)
            .iter()
            .map(|detail| detail.split(": ").next().unwrap())
            .collect();
        // Another unit's worker is judged by the rules between units, once
        assert_eq!(
            said,
            [
                "apps/web/src/composition/server.ts:4",
                "apps/web/src/domain/server.ts:1",
                "apps/web/src/main.ts:1"
            ],
            "{:?}",
            found.forbidden
        );
    }

    #[test]
    fn an_entry_file_listed_in_unchecked_or_moving_is_imported_by_no_code_all_the_same() {
        let declaration = "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n\
                           unchecked = [\"src/main.tsx\"]\nmoving = [\"src/worker.ts\"]\n\
                           [[unit]]\nname = \"web\"\npath = \"src\"\nroot = \".\"\n\
                           entry = [\"src/main.tsx\", \"src/worker.ts\"]\n";
        let declared = Declared::new(parse_declaration(declaration).unwrap()).unwrap();
        let files = [
            ("src/main.tsx", ""),
            ("src/worker.ts", ""),
            (
                "src/domain/a.ts",
                "import '../main';\nimport '../worker';\n",
            ),
        ];
        let found = crate::direction::read(&tree_of(&files), &Readers, &declared).unwrap();
        assert_eq!(found.forbidden.len(), 2, "{:?}", found.forbidden);
        assert!(
            details(&found)
                .iter()
                .all(|detail| detail.contains(", the entry file src/")),
            "{:?}",
            found.forbidden
        );
    }

    #[test]
    fn an_entry_file_in_a_layer_that_imports_another_entry_file_is_told_once() {
        // It is read twice, as a file of its layer and as an entry file
        let found = entry_imports(&[("apps/web/src/composition/server.ts", "import '../main';\n")]);
        assert_eq!(
            found,
            ["apps/web/src/composition/server.ts:1 apps/web/src/main.ts"]
        );
    }

    #[test]
    fn a_test_and_the_entry_file_itself_import_an_entry_file() {
        let found = entry_imports(&[
            ("apps/web/src/domain/a.test.ts", "import '../main';\n"),
            ("apps/web/src/main.ts", "import './main';\n"),
            // A file beside the entry file by its name, which the import is of
            ("apps/web/src/main.test.ts", ""),
        ]);
        assert!(found.is_empty(), "{found:?}");
    }
}
