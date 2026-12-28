//! The direction check of a Rust project, read from the tree: the manifest of each crate, and for a layer with levels
//! its code. What a layer's manifest lets its code name goes to `Direction::crates`, which `rotproof sizes` reads the
//! files by.
//!
//! The rules: "The crates of a Rust project", "The levels of a Rust crate", "Parts", "Who reads the shared units",
//! "What the layers import of code no check reads" and "What the layers may import" in SPECIFICATION.md.

use std::collections::BTreeMap;
use std::io;

use super::vocabulary::domain_crate;
use super::{At, Direction, layer_files};
use crate::tree::{Seen, code_files, entry_files, is_file, program_files, read_code};
use domain::code::{Dependency as ManifestDependency, Manifest, Origin};
use domain::declaration::Declared;
use domain::dependencies::rust::normalize;
use domain::direction::{Landing, Way, absent_at, judged_landing, landing_of};
use domain::file_imports::{Crate, CrateName, Site, Target};
use domain::layers::{Layout, Place};
use domain::members::workspace_dirs;
use domain::modules::{Dependency, file_module, judged_crate};
use domain::outside::Why;
use domain::paths::{file_name, join, normalize as normalized, parent};
use domain::readers::{Read, read_of};
use domain::rust::{
    code, declared_modules, is_source as is_rust, paths, renames, without_own_modules,
    without_tests,
};
use domain::text::line_of;
use domain::vocabulary::applies;
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// The direction check of a Rust project: every dependency the manifest of a crate in a layer, or of the package of an
/// entry file of any unit, declares, judged by the place (or the unit's code outside its layers) the path it comes
/// from lands in, and then the levels inside each crate.
pub(super) fn rust<'a>(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &'a Declared,
    layout: &Layout,
    places: &[&'a Place],
    entries: &'a [Place],
) -> io::Result<Direction> {
    let mut direction = Direction::default();
    let mut manifests = Manifests::new(parsers);
    let crates = crates(
        tree,
        layout,
        places,
        entries,
        &mut manifests,
        &mut direction.problems,
    )?;
    let mut walk = Walk {
        tree,
        parsers,
        declared,
        layout,
        places,
        manifests,
        seen: Seen::new(tree),
        depends: BTreeMap::new(),
        direction,
    };
    // The layers whose levels are judged with their crate, below
    let mut judged: Vec<&Place> = Vec::new();
    for (path, from) in crates {
        // What is found in a crate comes together, its manifest before its `src/`, and the crates come in byte order
        // (`crates`), so every finding is in the byte order of the whole path
        let layer = places
            .iter()
            .copied()
            .find(|p| p.is_layer() && join(&p.path, "Cargo.toml") == path)
            .filter(|layer| !judged.iter().any(|done| done.is_same(layer)));
        judged.extend(layer);
        walk.file(&path, from)?;
        if let Some(layer) = layer {
            walk.levels(layer)?;
        }
    }
    walk.finish(&judged)
}

/// The walk of the crates of a Rust project: what it has found, and what every dependency is judged with.
struct Walk<'a, 'r> {
    tree: &'r dyn Tree,
    parsers: &'r dyn Parsers,
    declared: &'a Declared,
    layout: &'r Layout,
    places: &'r [&'a Place],
    manifests: Manifests<'r>,
    seen: Seen<'r>,
    /// Each manifest's dependencies that land in a place, by the name the crate's code uses
    depends: BTreeMap<String, Vec<(String, &'a Place)>>,
    direction: Direction,
}

/// What the dependencies of one crate come to together, said once all of them are taken.
#[derive(Default)]
struct Reached<'a> {
    /// The crates of other shared units this crate depends on, by the name its code uses, and where each lands
    shared: Vec<(String, &'a Place)>,
    /// What the code of a crate of a layer may name, for the files of the layer that name it
    names: Vec<CrateName>,
}

impl<'a> Walk<'a, '_> {
    /// The crate whose manifest is at `path`: each of its dependencies, then what its code reads through them. A
    /// manifest that cannot be read has its finding, and gives nothing else here.
    fn file(&mut self, path: &str, from: &'a Place) -> io::Result<()> {
        let problems = &mut self.direction.problems;
        let Some(manifest) = self.manifests.read(self.tree, path, problems)? else {
            return Ok(());
        };
        let mut reached = Reached::default();
        for dependency in &manifest.dependencies {
            let at = At {
                path,
                line: dependency.line,
                from,
                name: &dependency.name,
            };
            self.import(at, &manifest, dependency, &mut reached)?;
        }
        if !reached.shared.is_empty() {
            self.direction.reads.extend(read_of_crate(
                self.tree,
                path,
                from,
                &reached.shared,
                &mut self.direction.problems,
            )?);
        }
        // The package of an entry file is no layer, whose files no share counts
        if !reached.names.is_empty() && !Site::of(from, self.places).entry {
            self.direction.crates.push(Crate {
                dir: parent(path).to_string(),
                names: reached.names,
            });
        }
        Ok(())
    }

    /// One dependency, through the steps [`At`] lists. What is said of the crate as a whole goes into `reached`.
    fn import(
        &mut self,
        at: At,
        manifest: &Manifest,
        dependency: &ManifestDependency,
        reached: &mut Reached<'a>,
    ) -> io::Result<()> {
        let (declared, places) = (self.declared, self.places);
        let Some((target, through)) = self.resolve(at, manifest, dependency)? else {
            // A crate that is not there lands nowhere, and is judged where the manifest writes it as absent
            if let Some(target) = self
                .manifests
                .written(self.tree, at.path, manifest, dependency)?
                && let Some(place) = absent_at(&target, declared)
            {
                let what = format!("depends on {} ({target})", at.name);
                self.direction.of_an_absent(at, &what, place, &Way::Crate);
            }
            return Ok(());
        };
        let what = format!("depends on {} ({target}{through})", at.name);
        // Before the place it lands in, whatever that is: no part imports another, and `unchecked` and `moving`,
        // which leave out what a part checks, leave no dependency on a crate of another part out
        if let Some(other) = declared.elsewhere(&target) {
            self.direction.of_another_part(at, &what, other);
            return Ok(());
        }
        if let Some(place) = absent_at(&target, declared) {
            self.direction.of_an_absent(at, &what, place, &Way::Crate);
            return Ok(());
        }
        // What a layer reads of a crate that no check reads, which the direction check lets through
        let listed = self
            .direction
            .listed(declared, at, places, || vec![target.clone()]);
        let landing = landing_of(&target, places, &declared.units);
        if landing.is_some() || listed.is_some() {
            reached.names.push(CrateName {
                name: normalize(at.name),
                to: landing.map(Target::of),
                listed,
            });
        }
        let Some(to) = landing else {
            // A crate outside every unit, which no check reads: it passes only where the declaration lists it. Its
            // manifest is what it lands in, so the finding names the crate's own directory
            if listed.is_none() {
                self.direction.unread(at, join(&target, "Cargo.toml"));
            }
            return Ok(());
        };
        // What the levels of a crate are judged by is a crate of a place, not the code of a unit beside its layers
        if let Landing::Place(to) = to {
            self.depends
                .entry(at.path.to_string())
                .or_default()
                .push((at.name.to_string(), to));
        }
        self.direction.forbidden.extend(judged_landing(
            at.path,
            at.line,
            at.name,
            &what,
            at.from,
            to,
            &Way::Crate,
        ));
        self.direction.linked(at, to);
        if let Landing::Place(to) = to
            && read_of(at.from, to, at.name).is_some()
        {
            reached.shared.push((at.name.replace('-', "_"), to));
        }
        Ok(())
    }

    /// Where the dependency comes from, from the root, and what the message says of the way there
    /// ([`Manifests::lands`]). Whether a check reads a crate it names inside a layer is asked here too, by the path
    /// the manifest writes: a crate that is not there lands nowhere, and no later step would ask.
    fn resolve(
        &mut self,
        at: At,
        manifest: &Manifest,
        dependency: &ManifestDependency,
    ) -> io::Result<Option<(String, &'static str)>> {
        let landed = self.manifests.lands(
            self.tree,
            at.path,
            manifest,
            dependency,
            &mut self.direction.problems,
        )?;
        // A crate inside a layer that no check reads, judged by the path the manifest writes where it is not there
        let written = match (&landed, &dependency.origin) {
            (Some((target, _)), _) => Some(target.clone()),
            (None, Origin::Path(rel)) => normalized(&join(parent(at.path), rel)),
            _ => None,
        };
        if let Some(dir) = written
            && let Some(Landing::Place(layer)) = landing_of(&dir, self.places, &self.declared.units)
            && let Some(found) = unseen_crate(&self.seen, &layer.path, &dir)?
        {
            self.direction.unseen(at, layer, found);
        }
        Ok(landed)
    }

    /// The levels inside the crate of `layer`, when it has them, which its manifest cannot tell apart: its code is
    /// read, and judged with what the crate depends on in other layers (`depends`). A `protocol` crate that depends on
    /// the `domain` of its own unit has that crate read too, whole, so that its `inbound` module can import the
    /// vocabularies of it by name ([`domain_crate`]).
    fn levels(&mut self, layer: &Place) -> io::Result<()> {
        let places = self.places;
        let levels: Vec<&Place> = places
            .iter()
            .copied()
            .filter(|p| p.is_level_of(layer))
            .collect();
        if levels.is_empty() {
            return Ok(());
        }
        let mut files = Vec::new();
        for path in code_files(self.tree, &join(&layer.path, "src"), is_rust)? {
            let problems = &mut self.direction.problems;
            if let Some(source) = read_code(self.tree, &path, "paths", problems)? {
                files.push((path, source));
            }
        }
        let mut dependencies = dependencies_of(layer, places, &self.depends);
        for dependency in &mut dependencies {
            if levels.iter().any(|level| applies(level, dependency.layer)) {
                dependency.vocabularies =
                    domain_crate(self.tree, self.parsers, self.layout, dependency.layer)?;
            }
        }
        let inside = judged_crate(&files, layer, &levels, &dependencies);
        self.direction.problems.extend(inside.problems);
        self.direction.forbidden.extend(inside.forbidden);
        Ok(())
    }

    /// What the walk says once every crate is read: the levels of the layers not in `judged`, then the modules that no
    /// check reads.
    fn finish(mut self, judged: &[&Place]) -> io::Result<Direction> {
        let places = self.places;
        // A layer whose crate has no manifest in the tree is still read for its levels
        for layer in places
            .iter()
            .copied()
            .filter(|p| p.is_layer() && !judged.iter().any(|done| done.is_same(p)))
        {
            self.levels(layer)?;
        }
        unseen_modules(
            self.tree,
            self.layout,
            &self.seen,
            places,
            &mut self.direction,
        )?;
        Ok(self.direction)
    }
}

/// The crate at `dir`, from the root, that a manifest of a layer depends on by a path inside the directory `layer`,
/// when no check reads it: the file that is left out (the directory, or its `Cargo.toml`) with why. A crate whose
/// manifest the walk of the layer finds is read, whatever is in it.
fn unseen_crate(seen: &Seen, layer: &str, dir: &str) -> io::Result<Option<(String, Why)>> {
    let manifest = join(dir, "Cargo.toml");
    if seen.walks(layer, &manifest)? {
        return Ok(None);
    }
    for path in [dir.to_string(), manifest] {
        if let Some(why) = seen.unseen(layer, &path)? {
            return Ok(Some((path, why)));
        }
    }
    Ok(None)
}

/// Each `mod x;` of a file of a layer's crates, outside the tests, whose file no check reads, said in `direction`: the
/// module is code of the layer, and nothing else would say that it is not looked at.
fn unseen_modules(
    tree: &dyn Tree,
    layout: &Layout,
    seen: &Seen,
    places: &[&Place],
    direction: &mut Direction,
) -> io::Result<()> {
    for layer in places.iter().copied().filter(|p| p.is_layer()) {
        for (path, source) in program_files(tree, layout, layer, "modules", &mut Vec::new())? {
            let code = without_tests(&code(&source));
            let stem = file_name(&path).trim_end_matches(".rs");
            let dir = match stem {
                "lib" | "main" | "mod" => parent(&path).to_string(),
                _ => join(parent(&path), stem),
            };
            for (at, names) in declared_modules(&code) {
                let Some((name, inside)) = names.split_last() else {
                    continue;
                };
                let base = inside
                    .iter()
                    .fold(dir.clone(), |dir, name| join(&dir, name));
                let files = [
                    join(&base, &format!("{name}.rs")),
                    join(&join(&base, name), "mod.rs"),
                ];
                let mut walked = false;
                for file in &files {
                    walked |= seen.walks(&layer.path, file)?;
                }
                if walked {
                    continue;
                }
                let there = files.iter().find(|file| tree.found(file) == Some(false));
                for file in there.map_or(files.as_slice(), std::slice::from_ref) {
                    if let Some(why) = seen.unseen(&layer.path, file)? {
                        let declaration = At {
                            path: &path,
                            line: line_of(&source, at),
                            from: layer,
                            name: &format!("mod {name}"),
                        };
                        direction.unseen(declaration, layer, (file.clone(), why));
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

/// The manifest of every crate the check reads, by its path from the root, each with the place its code is in. A
/// package that holds several entry files is read once for them all. An entry file with no package is a finding in
/// `found`.
pub(crate) fn crates<'a>(
    tree: &dyn Tree,
    layout: &Layout,
    places: &[&'a Place],
    entries: &'a [Place],
    manifests: &mut Manifests<'_>,
    found: &mut Vec<String>,
) -> io::Result<Vec<(String, &'a Place)>> {
    let mut crates = layer_files(tree, layout, places, [], str::to_string)?;
    for (entry_path, entry) in entry_files(tree, entries) {
        match manifests.package_of(tree, parent(&entry_path), found)? {
            // Entry files of one package, `src/main.rs` and `src/bin/w.rs`, are read through its manifest once
            Some(path) => {
                if !crates
                    .iter()
                    .any(|(at, from)| *at == path && from.unit.name == entry.unit.name)
                {
                    crates.push((path, entry));
                }
            }
            None => found.push(no_package(entry)),
        }
    }
    // The packages of the entry files among the crates of the layers, in the byte order of the path: the reader goes
    // through them in this order and does not sort what it finds
    crates.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(crates)
}

/// What the `.rs` files in the `src/` of the crate whose manifest is `manifest` name of the crates of shared units it
/// depends on (`shared`: the name its code uses for each, and the place it lands in), each name written from the
/// crate. Every file that could not be read goes into `found`.
fn read_of_crate(
    tree: &dyn Tree,
    manifest: &str,
    from: &Place,
    shared: &[(String, &Place)],
    found: &mut Vec<String>,
) -> io::Result<Vec<Read>> {
    let mut reads = Vec::new();
    let crates: Vec<&str> = shared.iter().map(|(name, _)| name.as_str()).collect();
    let landing = |name: &str| {
        shared
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, to)| *to)
    };
    for file in code_files(tree, &join(parent(manifest), "src"), is_rust)? {
        let Some(source) = read_code(tree, &file, "paths", found)? else {
            continue;
        };
        let code = without_own_modules(&code(&source), &file_module(&file));
        // The names this file binds to a path in one of those crates
        let bound: BTreeMap<String, Vec<String>> = renames(&code)
            .into_iter()
            .filter(|(_, _, path)| {
                path.first()
                    .is_some_and(|name| crates.contains(&name.as_str()))
            })
            .map(|(_, name, path)| (name, path))
            .collect();
        let mut starts = crates.clone();
        starts.extend(bound.keys().map(String::as_str));
        let mut named: Vec<Vec<String>> = bound.values().cloned().collect();
        for (_, segments) in paths(&code, &starts) {
            named.push(match bound.get(&segments[0]) {
                Some(renamed) => renamed.iter().chain(&segments[1..]).cloned().collect(),
                None => segments,
            });
        }
        for mut segments in named {
            if segments.len() > 1 && segments.last().map(String::as_str) == Some("self") {
                segments.pop();
            }
            if let Some(to) = landing(&segments[0]) {
                reads.extend(read_of(from, to, &segments.join("::")));
            }
        }
    }
    Ok(reads)
}

/// The finding for an entry file that is there and has no package to be compiled in: what it imports is not read.
fn no_package(entry: &Place) -> String {
    let of = if entry.unit.name.is_empty() {
        String::new()
    } else {
        format!(" of unit {}", entry.unit.name)
    };
    format!(
        "{}: the entry{of} has no Cargo.toml with a [package] from its directory up to the root, so what it imports \
         cannot be judged: give it a package, or take the entry file out",
        entry.path
    )
}

/// What the crate of `layer` depends on in other layers, by the name its code uses, from what the manifest of the crate
/// declares (`depends`).
fn dependencies_of<'a>(
    layer: &Place,
    places: &[&'a Place],
    depends: &BTreeMap<String, Vec<(String, &'a Place)>>,
) -> Vec<Dependency<'a>> {
    depends
        .get(&join(&layer.path, "Cargo.toml"))
        .into_iter()
        .flatten()
        .filter(|(_, to)| !to.is_same(layer))
        .map(|(name, to)| Dependency {
            name: name.replace('-', "_"),
            layer: to,
            levels: places
                .iter()
                .copied()
                .filter(|p| p.is_level_of(to))
                .collect(),
            vocabularies: None,
        })
        .collect()
}

/// Every manifest read by the Rust check, by its path from the root, so a workspace is read once for all its members
/// and a manifest that cannot be read is said once.
pub(crate) struct Manifests<'p> {
    parsers: &'p dyn Parsers,
    read: BTreeMap<String, Option<Manifest>>,
}

impl<'p> Manifests<'p> {
    pub(crate) fn new(parsers: &'p dyn Parsers) -> Self {
        Manifests {
            parsers,
            read: BTreeMap::new(),
        }
    }

    /// The manifest of the package an entry file in `dir` is compiled in, as Cargo finds it: the first `Cargo.toml`
    /// from `dir` up to the root that declares a `[package]` (a manifest of a workspace alone builds nothing), by its
    /// path from the root. A manifest that cannot be read is the one found, said once in `found`. `None` when there
    /// is none.
    fn package_of(
        &mut self,
        tree: &dyn Tree,
        dir: &str,
        found: &mut Vec<String>,
    ) -> io::Result<Option<String>> {
        for at in workspace_dirs(dir) {
            let path = join(&at, "Cargo.toml");
            if !is_file(tree, &path) {
                continue;
            }
            match self.read(tree, &path, found)? {
                Some(manifest) if !manifest.is_package => {}
                _ => return Ok(Some(path)),
            }
        }
        Ok(None)
    }

    /// The manifest at `path`, from the root: `None`, with a finding, when it cannot be read as TOML or UTF-8.
    pub(crate) fn read(
        &mut self,
        tree: &dyn Tree,
        path: &str,
        found: &mut Vec<String>,
    ) -> io::Result<Option<Manifest>> {
        if let Some(manifest) = self.read.get(path) {
            return Ok(manifest.clone());
        }
        let manifest = match read_code(tree, path, "dependencies", found)? {
            None => None,
            Some(source) => match self.parsers.manifest(&source) {
                Ok(manifest) => Some(manifest),
                Err((line, why)) => {
                    found.push(format!(
                        "{path}:{line}: cannot be read as TOML ({why}), so its dependencies cannot be judged: fix the file"
                    ));
                    None
                }
            },
        };
        self.read.insert(path.to_string(), manifest.clone());
        Ok(manifest)
    }

    /// The path from the root that `dependency`, of the manifest `manifest` at `path`, comes from, and what the message
    /// says of the way there. `None` when it names no path to judge: one from a registry or git, or one from a
    /// workspace that cannot be found, which is said in `found`.
    fn lands(
        &mut self,
        tree: &dyn Tree,
        path: &str,
        manifest: &Manifest,
        dependency: &ManifestDependency,
        found: &mut Vec<String>,
    ) -> io::Result<Option<(String, &'static str)>> {
        let dir = parent(path);
        let name = &dependency.name;
        let at = format!("{path}:{}", dependency.line);
        match &dependency.origin {
            Origin::Path(rel) => Ok(tree.landed(dir, rel).map(|target| (target, ""))),
            Origin::Workspace => {
                let Some((workspace, workspace_manifest)) =
                    self.workspace(tree, dir, manifest, found)?
                else {
                    let looked = match &manifest.workspace {
                        Some(rel) => {
                            format!("{rel}, which [package] workspace names, is no workspace")
                        }
                        None => {
                            format!("no Cargo.toml from {dir} up to the root declares one")
                        }
                    };
                    found.push(format!(
                        "{at}: {name} comes from the workspace, and {looked}, so it cannot be judged: declare the \
                         workspace, or give {name} a path"
                    ));
                    return Ok(None);
                };
                let Some(rel) = workspace_manifest.workspace_dependencies.get(name) else {
                    found.push(format!(
                        "{at}: {name} comes from the workspace, and {} has no {name} in \
                         [workspace.dependencies], so it cannot be judged: add it there, or give it a path",
                        join(&workspace, "Cargo.toml")
                    ));
                    return Ok(None);
                };
                // One from a registry or git names no place
                let Some(rel) = rel else {
                    return Ok(None);
                };
                Ok(tree
                    .landed(&workspace, rel)
                    .map(|target| (target, ", from the workspace")))
            }
        }
    }

    /// The path the manifest at `path` writes for `dependency`, from the root, of its own or of the workspace: `None`
    /// for one that writes none, as one of a registry. What cannot be told is [`Manifests::lands`]' to say.
    pub(crate) fn written(
        &mut self,
        tree: &dyn Tree,
        path: &str,
        manifest: &Manifest,
        dependency: &ManifestDependency,
    ) -> io::Result<Option<String>> {
        let dir = parent(path);
        match &dependency.origin {
            Origin::Path(rel) => Ok(normalized(&join(dir, rel))),
            Origin::Workspace => Ok(self
                .workspace(tree, dir, manifest, &mut Vec::new())?
                .and_then(|(workspace, manifest)| {
                    let rel = manifest.workspace_dependencies.get(&dependency.name)?;
                    normalized(&join(&workspace, rel.as_ref()?))
                })),
        }
    }

    /// The workspace of the manifest in `dir`, as Cargo finds it: the directory its `[package] workspace` names, or
    /// the first directory from `dir` up to the root whose `Cargo.toml` declares `[workspace]`. Its directory from the
    /// root and its manifest, or `None` when there is none in the project.
    fn workspace(
        &mut self,
        tree: &dyn Tree,
        dir: &str,
        manifest: &Manifest,
        found: &mut Vec<String>,
    ) -> io::Result<Option<(String, Manifest)>> {
        let dirs = match &manifest.workspace {
            // `[package] workspace` names the one directory to look in
            Some(rel) => tree.landed(dir, rel).into_iter().collect(),
            None => workspace_dirs(dir),
        };
        for at in dirs {
            let path = join(&at, "Cargo.toml");
            if is_file(tree, &path)
                && let Some(candidate) = self.read(tree, &path, found)?
                && candidate.is_workspace
            {
                return Ok(Some((at, candidate)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::layers::{UnitTag, layout, table};

    #[test]
    fn a_crate_depends_on_the_layer_of_another_unit_that_has_its_name() {
        let table = table();
        let layout = layout("rust", "none").unwrap();
        let unit = |name: &str| UnitTag {
            name: name.into(),
            shared: false,
            app: false,
        };
        let here = layout.places_in(&table, "crates", &unit("a"));
        let there = layout.places_in(&table, "packages/b", &unit("b"));
        let places: Vec<&Place> = here.iter().chain(&there).collect();
        let named = |places: &[Place], name: &str| places.iter().position(|p| p.name == name);
        let layer = &here[named(&here, "infrastructure").unwrap()];
        let manifest = join(&layer.path, "Cargo.toml");
        let own = &here[named(&here, "domain").unwrap()];
        let same_name = &there[named(&there, "infrastructure").unwrap()];
        let depends = BTreeMap::from([(
            manifest,
            vec![
                ("domain".to_string(), own),
                ("b-infrastructure".to_string(), same_name),
            ],
        )]);
        let dependencies = dependencies_of(layer, &places, &depends);
        let names: Vec<&str> = dependencies.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["domain", "b_infrastructure"]);
        // The levels are those of the unit the dependency is in
        assert!(dependencies[1].levels.iter().all(|l| l.unit.name == "b"));
        assert!(!dependencies[1].levels.is_empty());
    }

    use crate::direction::read;
    use crate::tree::fake::Fake;
    use domain::declaration::parse_declaration;
    use domain::units::Unit;
    use infrastructure::outbound::readers::Readers;

    /// The text of the manifest of a package `name` with the path dependencies `deps` (name, path from its directory).
    fn package(name: &str, deps: &[(&str, &str)]) -> String {
        let mut text =
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[dependencies]\n");
        for (dep, path) in deps {
            text.push_str(&format!("{dep} = {{ path = \"{path}\" }}\n"));
        }
        text
    }

    #[test]
    fn what_a_manifest_and_the_code_of_a_crate_forbid_is_listed_in_the_byte_order_of_the_path() {
        let on_infrastructure = [("infrastructure", "../infrastructure")];
        let tree = Fake::new(&[
            (
                "crates/domain/Cargo.toml",
                &package("domain", &on_infrastructure),
            ),
            (
                "crates/protocol/Cargo.toml",
                &package("protocol", &on_infrastructure),
            ),
            (
                "crates/infrastructure/Cargo.toml",
                &package("infrastructure", &[]),
            ),
            (
                "crates/infrastructure/src/lib.rs",
                "pub mod inbound;\npub mod outbound;\n",
            ),
            (
                "crates/infrastructure/src/inbound/mod.rs",
                "pub fn x() { crate::outbound::y(); }\n",
            ),
            (
                "crates/infrastructure/src/outbound/mod.rs",
                "pub fn y() {}\n",
            ),
        ]);
        let declared = Declared::new(
            parse_declaration("stack = \"rust\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        let found = read(&tree, &Readers, &declared).unwrap();
        let heads: Vec<&str> = found
            .forbidden
            .iter()
            .map(|f| f.detail.split(": ").next().unwrap())
            .collect();
        // The table names `protocol` before `domain`, and the manifests were all read before the code of any crate
        assert_eq!(
            heads,
            [
                "crates/domain/Cargo.toml:6",
                "crates/infrastructure/src/inbound/mod.rs:1",
                "crates/protocol/Cargo.toml:6",
            ]
        );
    }

    /// The units of a test project: name, path, whether it is shared, and its entry files.
    type Units<'a> = &'a [(&'a str, &'a str, bool, &'a [&'a str])];

    /// A Rust project of `units`, with `files`.
    fn project(units: Units, files: &[(&str, &str)]) -> (Fake, Declared) {
        let mut declared = Declared::new(
            parse_declaration("stack = \"rust\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        let layout = declared.layout.clone().unwrap();
        declared.units = units
            .iter()
            .map(|(name, path, shared, entries)| Unit {
                name: name.to_string(),
                path: path.to_string(),
                root: path.to_string(),
                home: String::new(),
                shared: *shared,
                entries: entries.iter().map(|e| e.to_string()).collect(),
                absent: Vec::new(),
                declared: true,
            })
            .collect();
        declared.places = declared
            .units
            .iter()
            .flat_map(|unit| unit.places(&layout, &table()))
            .collect();
        (Fake::new(files), declared)
    }

    /// The problems and the details of the forbidden imports the check finds.
    fn details(tree: &Fake, declared: &Declared) -> (Vec<String>, Vec<String>) {
        let found = read(tree, &Readers, declared).unwrap();
        let forbidden = found.forbidden.into_iter().map(|f| f.detail).collect();
        (found.problems, forbidden)
    }

    const UNITS: Units = &[
        ("core", "packages/core", true, &[]),
        ("billing", "packages/billing", false, &[]),
        ("shipping", "packages/shipping", false, &[]),
        ("cli", "apps/cli", false, &["apps/cli/src/main.rs"]),
    ];

    #[test]
    fn a_crate_of_a_unit_that_is_not_shared_depends_on_no_crate_of_another_such_unit() {
        let (tree, declared) = project(
            UNITS,
            &[
                (
                    "packages/shipping/infrastructure/Cargo.toml",
                    &package(
                        "shipping_infrastructure",
                        &[("billing_protocol", "../../billing/protocol")],
                    ),
                ),
                (
                    "packages/billing/protocol/Cargo.toml",
                    &package("billing_protocol", &[]),
                ),
            ],
        );
        let (problems, forbidden) = details(&tree, &declared);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            forbidden,
            [
                "packages/shipping/infrastructure/Cargo.toml:6: depends on billing_protocol \
                 (packages/billing/protocol), in protocol of unit billing; shipping imports no unit that is not \
                 shared, and billing is not: an app's composition wires the two"
            ]
        );
    }

    #[test]
    fn a_crate_depends_on_the_crates_of_a_shared_unit_as_on_its_own_and_on_no_application() {
        let (tree, declared) = project(
            UNITS,
            &[
                (
                    "packages/billing/infrastructure/Cargo.toml",
                    &package(
                        "billing_infrastructure",
                        &[
                            ("core_protocol", "../../core/protocol"),
                            ("core_domain", "../../core/domain"),
                        ],
                    ),
                ),
                (
                    "packages/billing/infrastructure/src/inbound/mod.rs",
                    "use core_protocol::inbound::Commands;\nuse core_protocol::outbound::Port;\n\
                     use ::core_protocol as p;\nuse p::outbound::Q;\n",
                ),
                (
                    "packages/billing/infrastructure/src/lib.rs",
                    "pub mod inbound;\n",
                ),
                (
                    "packages/billing/application/Cargo.toml",
                    &package(
                        "billing_application",
                        &[("core_application", "../../core/application")],
                    ),
                ),
                (
                    "packages/core/application/Cargo.toml",
                    &package("core_application", &[]),
                ),
                (
                    "packages/core/domain/Cargo.toml",
                    &package("core_domain", &[]),
                ),
                (
                    "packages/core/protocol/Cargo.toml",
                    &package("core_protocol", &[]),
                ),
                (
                    "packages/core/protocol/src/lib.rs",
                    "pub mod inbound;\npub mod outbound;\n",
                ),
                ("packages/core/protocol/src/inbound/mod.rs", ""),
                ("packages/core/protocol/src/outbound/mod.rs", ""),
            ],
        );
        let (problems, forbidden) = details(&tree, &declared);
        assert!(problems.is_empty(), "{problems:?}");
        // The crate may depend on the shared unit's `protocol` and `domain` as `infrastructure` does on its own, and
        // read its `protocol::inbound`; its use of `protocol::outbound` fails by the level it is in, and its
        // `application` may not depend on the shared unit's
        assert_eq!(
            forbidden,
            [
                "packages/billing/application/Cargo.toml:6: depends on core_application \
                 (packages/core/application), in application of unit core; application never imports another \
                 unit's application: composition passes a shared unit's use cases in",
                "packages/billing/infrastructure/src/inbound/mod.rs:2: uses core_protocol::outbound::Port, in \
                 protocol.outbound of unit core; infrastructure.inbound may import `protocol.inbound`",
                // A name bound with `as` to the crate of another unit, through a path with a leading `::`, is judged
                "packages/billing/infrastructure/src/inbound/mod.rs:4: uses core_protocol::outbound::Q through \
                 `p`, in protocol.outbound of unit core; infrastructure.inbound may import `protocol.inbound`",
            ]
        );
    }

    #[test]
    fn the_inbound_module_of_a_protocol_crate_names_the_domain_crate_of_a_shared_unit_and_the_vocabularies_of_its_own()
     {
        let (tree, declared) = project(
            UNITS,
            &[
                (
                    "packages/billing/protocol/Cargo.toml",
                    &package(
                        "billing_protocol",
                        &[
                            ("core_domain", "../../core/domain"),
                            ("billing_domain", "../domain"),
                        ],
                    ),
                ),
                (
                    "packages/billing/protocol/src/lib.rs",
                    "pub mod inbound;\npub mod outbound;\n",
                ),
                (
                    "packages/billing/protocol/src/inbound/mod.rs",
                    "use core_domain::Money;\nuse billing_domain::Invoice;\nuse billing_domain::money::{Currency, Tier};\n\
                     use billing_domain::money::Currency as C;\nuse billing_domain::money::Moved;\nfn f(_: C) {}\n\
                     use billing_domain::money;\nuse billing_domain::money::Kind::A;\n",
                ),
                (
                    "packages/billing/protocol/src/outbound/mod.rs",
                    "use core_domain::Money;\nuse billing_domain::Invoice;\nuse billing_domain::money::Tier;\n",
                ),
                (
                    "packages/billing/domain/Cargo.toml",
                    &package("billing_domain", &[]),
                ),
                (
                    "packages/billing/domain/src/lib.rs",
                    "pub mod money;\npub struct Invoice;\n",
                ),
                (
                    "packages/billing/domain/src/money.rs",
                    "pub enum Currency { Jpy, Usd }\npub enum Tier { A }\nimpl Tier { pub fn up(&self) {} }\n\
                     pub use crate::Invoice as Moved;\npub enum Kind { A }\n",
                ),
                (
                    "packages/core/domain/Cargo.toml",
                    &package("core_domain", &[]),
                ),
            ],
        );
        let (problems, forbidden) = details(&tree, &declared);
        assert!(problems.is_empty(), "{problems:?}");
        // The crate depends on both, as `protocol` may depend on `domain`. The level that is for ports of the use
        // cases takes the shared unit's whole, and its own unit's vocabularies by name from the module that defines
        // them: a record, an enum with methods, a name only re-exported, and a module are no vocabulary. The
        // outbound level takes the whole of it, as in any project
        let by_name = "protocol.inbound may import only vocabularies, by name, from the file of domain that defines them";
        let inbound = "packages/billing/protocol/src/inbound/mod.rs";
        assert_eq!(
            forbidden,
            [
                format!(
                    "{inbound}:2: uses billing_domain::Invoice, in domain; {by_name}: `Invoice` is a record, class, \
                     function or type, no vocabulary: write the shape the port shows in protocol.inbound, and \
                     convert in application"
                ),
                format!(
                    "{inbound}:3: uses billing_domain::money::Tier, in domain; {by_name}: `Tier` is an enum that has \
                     methods (the `impl` at packages/billing/domain/src/money.rs:3), a rule of domain, so it is no \
                     vocabulary: move the methods into a function of domain that takes the kind"
                ),
                format!(
                    "{inbound}:5: uses billing_domain::money::Moved, in domain; {by_name}: `Moved` is not defined in \
                     this file (a name it only re-exports is not followed): import it from the file that defines it"
                ),
                format!(
                    "{inbound}:7: uses billing_domain::money, in domain; {by_name}: this import takes no name, and \
                     what it brings in cannot be told: import each vocabulary by name"
                ),
            ]
        );
    }

    #[test]
    fn what_is_read_of_a_shared_unit_is_the_path_a_crate_writes_through_its_dependency_on_it() {
        let (tree, declared) = project(
            &[
                ("core", "packages/core", true, &[]),
                ("billing", "packages/billing", false, &[]),
                ("steps", "packages/steps", false, &[]),
            ],
            &[
                (
                    "packages/billing/application/Cargo.toml",
                    &package(
                        "billing_application",
                        &[("core-domain", "../../core/domain")],
                    ),
                ),
                (
                    "packages/billing/application/src/lib.rs",
                    "use core_domain::score::count;\nuse core_domain::{rank, tally::{a, self}};\n\
                     use core_domain::score;\nfn f() -> u8 { core_domain::score::other() }\n\
                     // core_domain::in::comment\nuse std::fmt;\n",
                ),
                (
                    "packages/steps/application/Cargo.toml",
                    &package("steps_application", &[("core_domain", "../../core/domain")]),
                ),
                (
                    "packages/steps/application/src/lib.rs",
                    "use core_domain as cd;\nuse core_domain::score as s;\nfn f() { cd::tally::b(); s::count(); }\n\
                     fn g() { crate::cd::tally::c(); self::s::sum(); }\n",
                ),
                (
                    "packages/steps/application/src/more.rs",
                    "use crate::lib_item;\n",
                ),
                (
                    "packages/core/domain/Cargo.toml",
                    &package("core_domain", &[]),
                ),
                // A crate that depends on no other unit is not read
                (
                    "packages/core/application/Cargo.toml",
                    &package("core_application", &[("core_domain", "../domain")]),
                ),
                (
                    "packages/core/application/src/lib.rs",
                    "use core_domain::inside;\n",
                ),
            ],
        );
        let found = read(&tree, &Readers, &declared).unwrap();
        // A crate depending on a crate of another unit is a link, and one depending on a crate of its own unit is none
        let mut links: Vec<(&str, &str)> = found
            .links
            .iter()
            .map(|link| (link.from.as_str(), link.to.as_str()))
            .collect();
        links.sort();
        links.dedup();
        assert_eq!(links, [("billing", "core"), ("steps", "core")]);
        let mut reads: Vec<(String, String)> = found
            .reads
            .iter()
            .map(|read| (read.name.clone(), read.by.clone()))
            .collect();
        // A name read twice, as `use a::b as c;` is a path and a rename, is listed once in the file
        reads.sort();
        reads.dedup();
        let said = |name: &str, by: &str| (name.to_string(), by.to_string());
        // A module imported whole is the module, a crate bound to a name is the crate, and what is reached through a
        // name bound with `as` is written from the crate
        assert_eq!(
            reads,
            [
                said("core_domain", "steps"),
                said("core_domain::rank", "billing"),
                said("core_domain::score", "billing"),
                said("core_domain::score", "steps"),
                said("core_domain::score::count", "billing"),
                said("core_domain::score::count", "steps"),
                said("core_domain::score::other", "billing"),
                said("core_domain::score::sum", "steps"),
                said("core_domain::tally", "billing"),
                said("core_domain::tally::a", "billing"),
                said("core_domain::tally::b", "steps"),
                said("core_domain::tally::c", "steps"),
            ]
        );
    }

    #[test]
    fn a_crate_of_a_unit_outside_its_layers_is_told_to_depend_on_the_crate_of_a_layer() {
        let (tree, declared) = project(
            UNITS,
            &[
                (
                    "packages/billing/application/Cargo.toml",
                    &package(
                        "billing_application",
                        &[("core_extras", "../../core/extras")],
                    ),
                ),
                (
                    "packages/core/extras/Cargo.toml",
                    &package("core_extras", &[]),
                ),
            ],
        );
        let (problems, forbidden) = details(&tree, &declared);
        assert!(problems.is_empty(), "{problems:?}");
        // A dependency of Cargo is no import of a module, so the finding says to depend on a crate
        assert_eq!(
            forbidden,
            [
                "packages/billing/application/Cargo.toml:6: depends on core_extras (packages/core/extras), in the \
                 unit core outside its layers; depend on the crate of a layer, such as core_protocol"
            ]
        );
    }

    #[test]
    fn the_entry_files_of_a_package_are_read_through_its_manifest_wherever_they_sit_in_it() {
        let both: Units = &[
            ("billing", "packages/billing", false, &[]),
            (
                "cli",
                "apps/cli",
                false,
                &["apps/cli/src/main.rs", "apps/cli/src/bin/w.rs"],
            ),
        ];
        let (tree, declared) = project(
            both,
            &[
                (
                    "apps/cli/Cargo.toml",
                    &package(
                        "cli",
                        &[
                            ("cli_composition", "composition"),
                            ("billing_domain", "../../packages/billing/domain"),
                        ],
                    ),
                ),
                ("apps/cli/src/main.rs", "fn main() {}\n"),
                ("apps/cli/src/bin/w.rs", "fn main() {}\n"),
                (
                    "apps/cli/composition/Cargo.toml",
                    &package("cli_composition", &[]),
                ),
                (
                    "packages/billing/domain/Cargo.toml",
                    &package("billing_domain", &[]),
                ),
            ],
        );
        // The manifest is the one of `apps/cli`, and its dependency is judged once for the two entry files
        let (problems, forbidden) = details(&tree, &declared);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(forbidden.len(), 1, "{forbidden:?}");
        assert!(
            forbidden[0].starts_with(
                "apps/cli/Cargo.toml:7: depends on billing_domain (packages/billing/domain), in domain of unit \
                 billing;"
            ),
            "{forbidden:?}"
        );
        // An entry file in `src/bin/` alone is read all the same
        let bin: Units = &[
            ("billing", "packages/billing", false, &[]),
            ("cli", "apps/cli", false, &["apps/cli/src/bin/w.rs"]),
        ];
        let (tree, declared) = project(
            bin,
            &[
                (
                    "apps/cli/Cargo.toml",
                    &package(
                        "cli",
                        &[("billing_domain", "../../packages/billing/domain")],
                    ),
                ),
                ("apps/cli/src/bin/w.rs", "fn main() {}\n"),
                (
                    "packages/billing/domain/Cargo.toml",
                    &package("billing_domain", &[]),
                ),
            ],
        );
        let (problems, forbidden) = details(&tree, &declared);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(forbidden.len(), 1, "{forbidden:?}");
    }

    #[test]
    fn an_entry_file_with_no_package_from_its_directory_up_to_the_root_is_a_problem() {
        let bin: Units = &[("cli", "apps/cli", false, &["apps/cli/src/bin/w.rs"])];
        let (tree, declared) = project(
            bin,
            &[
                ("apps/cli/src/bin/w.rs", "fn main() {}\n"),
                // Neither a workspace alone nor a manifest below the entry's directory builds the entry
                ("Cargo.toml", "[workspace]\nmembers = [\"apps/*\"]\n"),
                ("apps/cli/src/bin/other/Cargo.toml", &package("other", &[])),
            ],
        );
        let (problems, forbidden) = details(&tree, &declared);
        assert_eq!(
            problems,
            [
                "apps/cli/src/bin/w.rs: the entry of unit cli has no Cargo.toml with a [package] from its \
                 directory up to the root, so what it imports cannot be judged: give it a package, or take the \
                 entry file out"
            ]
        );
        assert!(forbidden.is_empty());
        // The implicit unit names no unit
        let declared = Declared::new(
            parse_declaration("stack = \"rust\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        let domain = package("domain", &[]);
        let tree = Fake::new(&[
            ("src/main.rs", "fn main() {}\n"),
            ("crates/domain/Cargo.toml", &domain),
        ]);
        let (problems, _) = details(&tree, &declared);
        assert_eq!(
            problems,
            [
                "src/main.rs: the entry has no Cargo.toml with a [package] from its directory up to the root, so \
                 what it imports cannot be judged: give it a package, or take the entry file out"
            ]
        );
        // With the package at the root, the walk from `src/` finds it
        let root = package("rotproof", &[]);
        let tree = Fake::new(&[
            ("src/main.rs", "fn main() {}\n"),
            ("Cargo.toml", &root),
            ("crates/domain/Cargo.toml", &domain),
        ]);
        assert_eq!(details(&tree, &declared), (vec![], vec![]));
        // An entry file that is not there says nothing
        let tree = Fake::new(&[("crates/domain/Cargo.toml", &domain)]);
        assert_eq!(details(&tree, &declared), (vec![], vec![]));
    }

    /// The imports of a file no check reads that the check finds in a Rust project of one unit, as `file:line import ->
    /// target (why)`.
    fn unseen(tree: &Fake) -> Vec<String> {
        let declared = Declared::new(
            parse_declaration("stack = \"rust\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        let found = read(tree, &Readers, &declared).unwrap();
        found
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
    fn a_module_of_a_crate_of_a_layer_and_a_crate_inside_it_that_git_ignores_are_unseen_there_or_not()
     {
        let manifest = package("domain", &[]);
        let nested = package("domain", &[("helper", "helper")]);
        let lib = "pub mod generated;\npub mod seen;\nmod inline {\n    pub mod deep;\n}\n#[cfg(test)]\nmod tests;\n\
                   pub mod parts;\n";
        let files = |extra: &[(&'static str, &'static str)]| {
            let mut all = vec![
                ("crates/domain/Cargo.toml", manifest.as_str()),
                ("crates/domain/src/lib.rs", lib),
                ("crates/domain/src/seen.rs", "mod under;\n"),
            ];
            all.extend_from_slice(extra);
            Fake::new(&all)
        };
        // A module of the crate: `x.rs`, `x/mod.rs` and, in a module with a body, its directory. `under` is declared
        // in `seen.rs`, so it is looked for in `seen/`
        let tree = files(&[
            ("crates/domain/src/generated.rs", ""),
            ("crates/domain/src/inline/deep.rs", ""),
            ("crates/domain/src/tests.rs", ""),
            ("crates/domain/src/parts/mod.rs", ""),
            ("crates/domain/src/seen/under.rs", ""),
        ]);
        assert!(unseen(&tree).is_empty());
        for there in [true, false] {
            let tree = if there {
                files(&[
                    ("crates/domain/src/generated.rs", ""),
                    ("crates/domain/src/inline/deep.rs", ""),
                    ("crates/domain/src/tests.rs", ""),
                    ("crates/domain/src/parts/mod.rs", ""),
                    ("crates/domain/src/seen/under.rs", ""),
                ])
            } else {
                files(&[])
            };
            // A test module is no code of the program, ignored or not
            for ignored in [
                "crates/domain/src/generated.rs",
                "crates/domain/src/inline/deep.rs",
                "crates/domain/src/tests.rs",
                "crates/domain/src/parts/mod.rs",
                "crates/domain/src/seen/under.rs",
            ] {
                tree.ignore(ignored);
            }
            assert_eq!(
                unseen(&tree),
                [
                    "crates/domain/src/lib.rs:1 mod generated -> crates/domain/src/generated.rs (Ignored)",
                    "crates/domain/src/lib.rs:4 mod deep -> crates/domain/src/inline/deep.rs (Ignored)",
                    "crates/domain/src/lib.rs:8 mod parts -> crates/domain/src/parts/mod.rs (Ignored)",
                    "crates/domain/src/seen.rs:1 mod under -> crates/domain/src/seen/under.rs (Ignored)",
                ],
                "there: {there}"
            );
        }
        // A crate inside the directory of a layer, which the manifest depends on by a path
        let crate_files = [
            ("crates/domain/Cargo.toml", nested.as_str()),
            ("crates/domain/src/lib.rs", "pub fn x() { helper::y() }\n"),
            (
                "crates/domain/helper/Cargo.toml",
                "[package]\nname = \"helper\"\n",
            ),
            ("crates/domain/helper/src/lib.rs", "pub fn y() {}\n"),
        ];
        let tree = Fake::new(&crate_files);
        assert!(unseen(&tree).is_empty());
        tree.ignore("crates/domain/helper");
        assert_eq!(
            unseen(&tree),
            ["crates/domain/Cargo.toml:6 helper -> crates/domain/helper (Ignored)"]
        );
        // Not there at all, ignored: the path the manifest writes
        let tree = Fake::new(&crate_files[..2]);
        tree.ignore("crates/domain/helper");
        assert_eq!(
            unseen(&tree),
            ["crates/domain/Cargo.toml:6 helper -> crates/domain/helper (Ignored)"]
        );
    }
}
