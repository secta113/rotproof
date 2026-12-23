//! `rotproof create`: make what `.config/rotproof.toml` declares and the tree does not have yet. What it makes and
//! rewrites is listed for a person in the help of `rotproof create` (`cli.rs`).
//!
//! A present layer (its path exists) is the project's, and nothing in it is touched. Layers are made only with `--yes`:
//! a project that ran `rotproof create` straight after `rotproof init`, never listing in absent what it lacks, would
//! otherwise get every layer of the stack (`ui` and its five levels in a command-line tool), and `rotproof create`
//! never deletes them again. A run that makes no layer, as after an upgrade, needs no `--yes`.
//!
//! A project that declares parts is made part by part, each as a project of its stack that starts at the part's root
//! (the views of `Declared::views`, which are the project itself when it declares none), and the files the repository
//! has once are written for all of them. A project of parts of several stacks chooses where Rotproof is installed from
//! with `--install`, and a run that needs the choice and has none writes nothing.
//!
//! It never runs by itself, so a layer removed by mistake fails the check instead of coming back.

use crate::bundle::Bundle;
use crate::declaration::{Source, source};
use crate::tree::{exactly, read_text, read_written};
use domain::bundle::{KNOWLEDGE, LOG, in_docs, log_path, record_tags as tags_in};
use domain::declaration::{DECLARATION, Declared, MISSING, parse_declaration, unreadable};
use domain::declaration_text::{First, completed, lacking};
use domain::declaration_upgrade::fields;
use domain::guide::{GUIDE, LAYERS, guide_of, layers_page_of};
use domain::layers::{Language, NO_UI, Place, layout, table, uis};
use domain::locked::{Locked, is_lock};
use domain::members::{Package, entry_package, extended};
use domain::paths::{inside, join};
use domain::project::{
    INSTALLS, Install, PartTree, PythonTree, WORKFLOW, install_needed, manifest_package,
    parted_files, parted_install, project_files,
};
use domain::running::{PATH as RUNNING_PATH, RUNNING};
use domain::tree::{Written, with_lf};
use domain::written::By;
use protocol::inbound::Made;
use protocol::outbound::{Tree, Writer};

/// What a run does with the layers that are neither present nor declared absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layers {
    /// Make them (`--yes`)
    Make,
    /// Stop before anything is written when there is one (no `--yes`)
    Stop,
    /// Leave them, and make the rest (`rotproof init` on an upgrade)
    Leave,
}

/// The text of a declaration completed with the fields it lacked, and the fields added as `name = value`.
type Completed = (String, Vec<String>);

/// Make what is missing in `tree`, writing through `out`, for the project named `name` (its root directory's). Layers
/// are made only when `yes` says so. `install` is the channel `--install` named, which only a project that declares
/// parts of more than one stack takes. `Err` is a declaration that cannot be read, a file that cannot be written,
/// layers to make without `yes`, or a project of several stacks that was not told where Rotproof is installed from:
/// then nothing is written.
pub fn create(
    tree: &dyn Tree,
    out: &dyn Writer,
    name: &str,
    yes: bool,
    install: Option<&str>,
) -> Result<Made, String> {
    make(
        tree,
        out,
        name,
        if yes { Layers::Make } else { Layers::Stop },
        install,
    )
}

/// What `rotproof create` does after an upgrade, never making a layer: the fields the declaration lacks, the files
/// Rotproof generates, and the records skeleton and the project's files where they are missing. A layer that is
/// missing stays missing, for `rotproof check` to name. The workflow and the `README.md` of a project of several
/// stacks, which say where Rotproof is installed from, are left to `rotproof create --install` when they are not there.
pub fn refresh(tree: &dyn Tree, out: &dyn Writer, name: &str) -> Result<Made, String> {
    make(tree, out, name, Layers::Leave, None)
}

/// Make what is missing, in the order a project is built: the declaration completed and the layers it declares, the
/// records skeleton, the guide and the page on running Rotproof, the project's files written once, and the index
/// files. Nothing is written before the declaration reads and fits its stack, and before the layers to make are known
/// to be wanted. A project that declares parts has each part's layers and files made as for a project of its stack
/// that starts at the part's root.
fn make(
    tree: &dyn Tree,
    out: &dyn Writer,
    name: &str,
    mode: Layers,
    install: Option<&str>,
) -> Result<Made, String> {
    let mut made = Made::default();
    let (declared, completed) = read_declared(tree)?;
    let (chosen, needs_install) = installation(tree, &declared, install)?;
    let layers = to_make(tree, &declared, mode, needs_install)?;
    if needs_install && mode != Layers::Leave {
        return Err(format!("{} Nothing was written.", install_needed()));
    }
    // Known before anything is written: an entry file with no place for its package stops the run
    let packages = if mode == Layers::Leave {
        vec![Vec::new(); layers.len()]
    } else {
        entry_packages(tree, &declared)?
    };
    // The code this run makes, each file once, known before anything is written
    let mut code: Vec<(String, String)> = layers
        .iter()
        .flatten()
        .flat_map(|place| place.files.iter().cloned())
        .collect();
    if mode != Layers::Leave {
        plan_entries(tree, &declared, &mut code);
        plan_unit_manifests(tree, &declared, name, &mut code);
    }
    let new_packages = plan_packages(tree, &packages, &mut code);
    // Before anything is written: a place behind a link out of the root stops the run whole, and so does a file of
    // code it makes there, which is no place `rotproof check` reads
    let making: Vec<String> = code.iter().map(|(path, _)| path.clone()).collect();
    crate::written::refuse(tree, By::Create, Some(&declared), &making)?;
    if let Some((text, added)) = completed {
        write(out, DECLARATION, &text, &mut made)?;
        made.added = added;
    }
    for (path, text) in &code {
        write(out, path, text, &mut made)?;
    }
    write_records(tree, out, &mut made)?;
    write_guide(tree, out, &declared, &mut made)?;
    write_running(tree, out, &mut made)?;
    let crates = crates_of(&layers, &packages);
    let install = Installed {
        chosen,
        named: install,
        needed: needs_install,
    };
    write_project(tree, out, &declared, &crates, name, &install, &mut made)?;
    let crates = crates_of(&layers, &new_packages);
    write_members(tree, out, &declared, &crates, &mut made)?;
    write_indexes(tree, out, &declared, &mut made)?;
    // Asked by the command that wrote the guide, as it is there now for the agent to be pointed at
    if let Some(present) = crate::project::unanswered(tree, &declared) {
        made.question = domain::pointer::question(&present);
    }
    Ok(made)
}

/// Where the project installs Rotproof from, and whether it was told: what `rotproof create` writes of the workflow
/// and the README depends on it.
struct Installed<'a> {
    /// The channel, when the project's stack or the project chose one
    chosen: Option<Install>,
    /// What `--install` named
    named: Option<&'a str>,
    /// Whether a project of several stacks has no channel yet and needs one: the workflow or the README is not there
    needed: bool,
}

/// Where the project installs Rotproof from, and whether a channel is needed that nobody chose: a project that declares
/// parts of more than one stack, and has no workflow or no `README.md` yet, was not told by `--install`. A project that
/// declares no part takes no `--install`, and installs from the channel of its stack. `Err` is a choice that does not
/// fit the project.
fn installation(
    tree: &dyn Tree,
    declared: &Declared,
    named: Option<&str>,
) -> Result<(Option<Install>, bool), String> {
    if !declared.is_parted() {
        if named.is_some() {
            parted_install(declared, named)?;
        }
        return Ok((None, false));
    }
    let chosen = parted_install(declared, named)?;
    let needed =
        chosen.is_none() && (tree.found(WORKFLOW).is_none() || tree.found(README).is_none());
    Ok((chosen, needed))
}

/// The README `rotproof create` writes once.
const README: &str = "README.md";

/// The declaration as `rotproof create` goes on from it, and the completed text with the fields added when it lacked
/// any (`complete`): not written yet. The file is read once; what it holds is parsed as it is, and completed as
/// [`with_lf`] reads it.
fn read_declared(tree: &dyn Tree) -> Result<(Declared, Option<Completed>), String> {
    match source(tree).map_err(|e| e.to_string())? {
        Source::Missing => Err(MISSING.into()),
        Source::Spelled(why) => Err(unreadable(&why)),
        // A declaration that lacks `ui` reads, and fails only once the stack is known: it is completed all the same
        Source::Text(raw) => match complete(tree, &raw)? {
            // Written only once the completed declaration reads and fits its stack, so a declaration that fails for
            // another reason is left as it was
            Some((text, added)) => {
                let declaration = parse_declaration(&text).map_err(|why| unreadable(&why))?;
                let declared = Declared::new(declaration).map_err(|found| found.join("\n"))?;
                Ok((declared, Some((text, added))))
            }
            None => Ok((
                Declared::new(parse_declaration(&raw).map_err(|why| unreadable(&why))?)
                    .map_err(|found| found.join("\n"))?,
                None,
            )),
        },
    }
}

/// The layers this run makes in each part of the project, in the order of the parts (in the project itself when it
/// declares none): those neither present nor declared absent, or none in a run that leaves them. `Err` when there are
/// some and the run was not told to make them, which says too that a channel to install Rotproof from is needed
/// (`needs_install`).
fn to_make<'a>(
    tree: &dyn Tree,
    declared: &'a Declared,
    mode: Layers,
    needs_install: bool,
) -> Result<Vec<Vec<&'a Place>>, String> {
    // A level whose layer is declared absent is absent too. A level of a layer about to be made is not there either
    let mut layers: Vec<Vec<&Place>> = declared
        .views()
        .into_iter()
        .map(|view| {
            view.places
                .iter()
                .filter(|place| !view.is_absent(place) && tree.found(&place.path).is_none())
                .collect()
        })
        .collect();
    // Before anything is written: a project that never listed in absent what it lacks would get every layer
    match mode {
        Layers::Stop if layers.iter().any(|layers| !layers.is_empty()) => {
            return Err(unconfirmed(
                &layers.concat(),
                declared.is_parted(),
                needs_install,
            ));
        }
        Layers::Leave => layers.iter_mut().for_each(Vec::clear),
        _ => {}
    }
    Ok(layers)
}

/// Whether `path` is there, or this run makes it already (in `code`).
fn taken(tree: &dyn Tree, code: &[(String, String)], path: &str) -> bool {
    tree.found(path).is_some() || code.iter().any(|(made, _)| made == path)
}

/// The entry files the declared units name that are not there, each with the layout's text for an entry file, added to
/// `code`: an upgrade, which makes no layer, makes no code either. The implicit unit's entry is not made here: it is
/// the root package's file in Rust, and optional elsewhere.
fn plan_entries(tree: &dyn Tree, declared: &Declared, code: &mut Vec<(String, String)>) {
    for view in declared.views() {
        let Some(text) = view.layout.as_ref().and_then(|layout| layout.entry_file()) else {
            continue;
        };
        let entries = view
            .units
            .iter()
            .filter(|unit| unit.declared)
            .flat_map(|unit| &unit.entries);
        for entry in entries {
            if !taken(tree, code, entry) {
                code.push((entry.clone(), text.to_string()));
            }
        }
    }
}

/// The manifest at the root of each declared unit that has none, in a stack whose units have one of their own, as the
/// layout writes it, added to `code`: never over one that is there, once for a root units share, and named by the root
/// whatever order declares the units ([`manifest_package`]). A manifest the project's files write (a Python project's
/// at its root, with the pin of Rotproof) is the project's, written with them. An upgrade, which makes no layer, writes
/// none either.
fn plan_unit_manifests(
    tree: &dyn Tree,
    declared: &Declared,
    project: &str,
    code: &mut Vec<(String, String)>,
) {
    let projects = written_once(declared);
    for view in declared.views() {
        let Some(layout) = &view.layout else { continue };
        let Some(text) = &layout.unit_manifest else {
            continue;
        };
        for unit in view.units.iter().filter(|unit| unit.declared) {
            let dir = unit.manifest_dir();
            let path = join(dir, &layout.manifest);
            if projects.contains(&path) || taken(tree, code, &path) {
                continue;
            }
            let package = manifest_package(view, project, dir);
            code.push((path, text.trim_start().replace("{package}", &package)));
        }
    }
}

/// The crates a run makes or has in one part: the layers it makes, and the packages that hold the entry files of its
/// units.
struct Crates<'a> {
    layers: &'a [&'a Place],
    packages: &'a [Package],
}

/// The crates of each part, from the layers and the packages of each.
fn crates_of<'a>(layers: &'a [Vec<&'a Place>], packages: &'a [Vec<Package>]) -> Vec<Crates<'a>> {
    layers
        .iter()
        .zip(packages)
        .map(|(layers, packages)| Crates { layers, packages })
        .collect()
}

/// The package of each entry file the declared units name, in each part, in a stack whose entry file needs one: where
/// its manifest sits is read from the entry's path. An entry file that is not there and has no place for its package
/// fails, before anything is written; one that is there, whatever its path, is the project's.
fn entry_packages(tree: &dyn Tree, declared: &Declared) -> Result<Vec<Vec<Package>>, String> {
    let mut all = Vec::new();
    for view in declared.views() {
        let mut packages = Vec::new();
        if let Some(layout) = &view.layout {
            for unit in view.units.iter().filter(|unit| unit.declared) {
                for (nth, entry) in unit.entries.iter().enumerate() {
                    match entry_package(layout, &unit.name, nth, entry) {
                        Ok(Some(package)) => packages.push(package),
                        Ok(None) => {}
                        Err(why) if tree.found(entry).is_none() => {
                            return Err(format!("{DECLARATION}: {why}"));
                        }
                        Err(_) => {}
                    }
                }
            }
        }
        all.push(packages);
    }
    Ok(all)
}

/// The manifest of each package in `packages` that is not there, which the entry file needs to be a crate, added to
/// `code`: never over one that is. The packages made, for the workspace to name.
fn plan_packages(
    tree: &dyn Tree,
    packages: &[Vec<Package>],
    code: &mut Vec<(String, String)>,
) -> Vec<Vec<Package>> {
    let mut all = Vec::new();
    for view in packages {
        let mut made = Vec::new();
        for package in view {
            if !taken(tree, code, &package.manifest) {
                code.push((package.manifest.clone(), package.text.clone()));
                made.push(package.clone());
            }
        }
        all.push(made);
    }
    all
}

/// The records skeleton: the directory of the knowledge documents, and the log when there is none.
fn write_records(tree: &dyn Tree, out: &dyn Writer, made: &mut Made) -> Result<(), String> {
    let dir = in_docs(KNOWLEDGE);
    out.make_dir(&dir).map_err(|e| format!("{dir}: {e}"))?;
    let log = log_path();
    if tree.found(&log).is_none() {
        write(out, &log, LOG, made)?;
    }
    Ok(())
}

/// The guide and the page on the layers beside it, each when it is not what Rotproof writes for the project: for the
/// stack, or for the stacks of its parts. A repository of records only has no page on the layers, and one that is
/// there, left from when the project had layers, is taken away, as the list of who reads the shared units is.
fn write_guide(
    tree: &dyn Tree,
    out: &dyn Writer,
    declared: &Declared,
    made: &mut Made,
) -> Result<(), String> {
    let guide = guide_of(declared);
    if read_text(tree, GUIDE).ok().as_ref() != Some(&guide) {
        write(out, GUIDE, &guide, made)?;
    }
    match layers_page_of(declared) {
        Some(page) => {
            if read_text(tree, LAYERS).ok().as_ref() != Some(&page) {
                write(out, LAYERS, &page, made)?;
            }
        }
        None if exactly(tree, LAYERS).is_ok() => {
            out.remove(LAYERS).map_err(|e| format!("{LAYERS}: {e}"))?;
            made.removed.push(LAYERS.to_string());
        }
        None => {}
    }
    Ok(())
}

/// The page on running Rotproof, when it is not what Rotproof writes. It is the same for every project.
fn write_running(tree: &dyn Tree, out: &dyn Writer, made: &mut Made) -> Result<(), String> {
    if read_text(tree, RUNNING_PATH).ok().as_deref() != Some(RUNNING) {
        write(out, RUNNING_PATH, RUNNING, made)?;
    }
    Ok(())
}

/// The project's files written once, outside `docs/`, each where it is not there yet; and what the stack does not have
/// Rotproof write yet. The crates a workspace lists are the layers that are there and those this run makes, and the
/// packages of the entry files. A project that declares parts has the files of each part written for it as for a
/// project of its stack, and the files that are the repository's once, for all of them.
fn write_project(
    tree: &dyn Tree,
    out: &dyn Writer,
    declared: &Declared,
    made_crates: &[Crates],
    name: &str,
    install: &Installed,
    made: &mut Made,
) -> Result<(), String> {
    if declared.is_parted() {
        return write_parted_project(tree, out, declared, made_crates, name, install, made);
    }
    let crates = crates_in(tree, declared, &made_crates[0]);
    let (files, not_written) = project_files(declared, name, &crates, &python_tree(tree, ""));
    let kept = entries_kept_out(tree, declared);
    for (path, text) in files {
        if tree.found(path).is_none() && !kept.iter().any(|entry| entry == path) {
            write(out, path, &text, made)?;
        }
    }
    made.not_written = not_written;
    Ok(())
}

/// The paths of the project's files `rotproof create` writes once, from the root, for the project `declared`: those of
/// [`write_project`], whatever the tree holds and wherever Rotproof is installed from, for `rotproof check` and the
/// writing commands to know every place Rotproof writes (`crate::written`). An entry file among them (Rust's
/// `src/main.rs`) is code, which a link may bring into the project, and is left out.
pub fn written_once(declared: &Declared) -> Vec<String> {
    let entries: Vec<String> = declared
        .views()
        .into_iter()
        .filter_map(|view| view.layout.as_ref()?.entry.clone())
        .collect();
    let mut paths = all_written_once(declared);
    paths.retain(|path| !entries.contains(path));
    paths
}

/// The files among [`written_once`] that `rotproof create` changes when they are there, which no other file of them
/// is: the manifest of a Rust project's or part's workspace, whose `members` it edits (`write_members`). Such a file is
/// a place Rotproof writes whether or not it is there.
pub fn edited_when_there(declared: &Declared) -> Vec<String> {
    declared
        .views()
        .into_iter()
        .filter_map(|view| {
            let layout = view.layout.as_ref()?;
            (layout.language == Language::Rust).then(|| join(&view.home, &layout.code))
        })
        .collect()
}

/// [`written_once`], the entry files included.
fn all_written_once(declared: &Declared) -> Vec<String> {
    if !declared.is_parted() {
        let (files, _) = project_files(declared, "", &[], &PythonTree::default());
        return files
            .into_iter()
            .map(|(path, _)| path.to_string())
            .collect();
    }
    let trees: Vec<PartTree> = declared
        .views()
        .iter()
        .map(|_| PartTree {
            crates: Vec::new(),
            python: PythonTree::default(),
        })
        .collect();
    // Without a channel, the README and the workflow, which say where Rotproof is installed from, are left out
    let mut paths: Vec<String> = parted_files(declared, "", &trees, None)
        .files
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    paths.extend([README.to_string(), WORKFLOW.to_string()]);
    paths
}

/// The entry files the root files of a layout hold (Rust's `src/main.rs`) that are not written, in each part: such an
/// entry is the root package's, and goes only with the manifest beside it. A manifest that is there is the project's,
/// and so is that root: a workspace with no package (the form of a Tauri app) would get an entry with no package,
/// which the check fails, and a package of a library a binary it never had. The implicit unit's entry is optional, so
/// the check asks for none.
fn entries_kept_out(tree: &dyn Tree, declared: &Declared) -> Vec<String> {
    declared
        .views()
        .into_iter()
        .filter_map(|view| {
            let layout = view.layout.as_ref()?;
            let entry = layout.entry.as_ref()?;
            let units = !view.declaration.units.is_empty();
            let at_root = layout
                .root_files(units)
                .iter()
                .any(|file| &file.path == entry);
            let manifest = join(&view.home, &layout.manifest);
            (at_root && tree.found(&manifest).is_some()).then(|| entry.clone())
        })
        .collect()
}

/// The files of a project that declares parts, each once and where it is not there yet. What the project was told of
/// the channel, and what Rotproof leaves to it, is `not_written`.
fn write_parted_project(
    tree: &dyn Tree,
    out: &dyn Writer,
    declared: &Declared,
    made_crates: &[Crates],
    name: &str,
    install: &Installed,
    made: &mut Made,
) -> Result<(), String> {
    let trees: Vec<PartTree> = declared
        .views()
        .into_iter()
        .zip(made_crates)
        .map(|(view, made_crates)| PartTree {
            crates: crates_in(tree, view, made_crates),
            python: python_tree(tree, &view.home),
        })
        .collect();
    let parted = parted_files(declared, name, &trees, install.chosen);
    let mut left: Vec<String> = parted.not_written.into_iter().collect();
    let kept = entries_kept_out(tree, declared);
    for (path, text) in parted.files {
        if kept.contains(&path) {
            continue;
        }
        if tree.found(&path).is_none() {
            write(out, &path, &text, made)?;
        } else if let Some(named) = install.named.filter(|_| path == WORKFLOW) {
            left.push(format!(
                "{WORKFLOW} is there already, so --install {named} changed nothing: the workflow is the project's"
            ));
        }
    }
    if install.needed {
        left.push(format!(
            "the CI workflow and the README.md, which say where Rotproof is installed from, are not there: the \
             parts are of more than one stack, so run `rotproof create --install <{}>` to choose",
            INSTALLS.join("|")
        ));
    }
    made.not_written = (!left.is_empty()).then(|| left.join("; and "));
    Ok(())
}

/// The directories of the crates a workspace at the root of the project `view` lists, from that root: the layers that
/// are there or this run makes, and the packages of the entry files.
fn crates_in(tree: &dyn Tree, view: &Declared, made_crates: &Crates) -> Vec<String> {
    let mut crates: Vec<String> = view
        .places
        .iter()
        .filter(|place| place.is_layer() && !view.is_absent(place))
        .filter(|place| {
            tree.found(&place.path).is_some()
                || made_crates
                    .layers
                    .iter()
                    .any(|made| made.path == place.path)
        })
        .map(|place| view.in_project(&place.path).to_string())
        .collect();
    crates.extend(
        made_crates
            .packages
            .iter()
            .map(|p| view.in_project(&p.dir).to_string()),
    );
    crates
}

/// What the root of a Python project, at `home` from the root of the repository ("" for the root), holds that decides
/// the files written for it: the lock file it has (the tool of its CI is the tool that made it), and whether its
/// `pyproject.toml` is there without Rotproof pinned in it. Read for every stack, which the other stacks ignore.
fn python_tree(tree: &dyn Tree, home: &str) -> PythonTree {
    let names: Vec<String> = tree
        .entries(home)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, is_dir)| !is_dir)
        .map(|(name, _)| name)
        .collect();
    PythonTree {
        locked: Locked::of_names(&names),
        has_lock: names.iter().any(|name| is_lock(name)),
        unpinned: read_text(tree, &join(home, "pyproject.toml"))
            .is_ok_and(|text| !text.contains("rotproof")),
    }
}

/// In a Rust project, the workspace in the `Cargo.toml` at the root, when the project has one and this run did not
/// write it, gets the crates of the layers and the entry packages this run made among its members, and loses a glob
/// that would match a unit's directory, which has no `Cargo.toml` (`domain::members`). It is said, in `made.changed`.
/// A workspace whose members already match every crate made, as the glob an older Rotproof wrote does in a project
/// with no unit, is left as it is. In a project that declares parts, each Rust part's workspace is that at its root,
/// which lists the crates of the part from there.
fn write_members(
    tree: &dyn Tree,
    out: &dyn Writer,
    declared: &Declared,
    made_crates: &[Crates],
    made: &mut Made,
) -> Result<(), String> {
    for (view, made_crates) in declared.views().into_iter().zip(made_crates) {
        write_members_of(tree, out, view, made_crates, made)?;
    }
    Ok(())
}

/// [`write_members`] for the project `view`, a project of one stack or a part.
fn write_members_of(
    tree: &dyn Tree,
    out: &dyn Writer,
    view: &Declared,
    made_crates: &Crates,
    made: &mut Made,
) -> Result<(), String> {
    let Some(layout) = &view.layout else {
        return Ok(());
    };
    // The manifest at the root, which the layout names as what its code is
    let manifest = join(&view.home, &layout.code);
    if layout.language != Language::Rust
        || (made_crates.layers.is_empty() && made_crates.packages.is_empty())
        || made.written.contains(&manifest)
        || tree.found(&manifest) != Some(false)
    {
        return Ok(());
    }
    // A manifest that is not text is the project's, and no crate of a layer is the less made for it
    let Ok((text, written)) = read_written(tree, &manifest) else {
        return Ok(());
    };
    let crates: Vec<String> = made_crates
        .layers
        .iter()
        .filter(|place| place.is_layer())
        .map(|place| view.in_project(&place.path).to_string())
        .chain(
            made_crates
                .packages
                .iter()
                .map(|p| view.in_project(&p.dir).to_string()),
        )
        .collect();
    let mut files = tree.files("").map_err(|e| e.to_string())?;
    files.extend(
        made_crates
            .layers
            .iter()
            .flat_map(|place| place.files.iter().map(|(path, _)| path.clone())),
    );
    files.extend(made_crates.packages.iter().map(|p| p.manifest.clone()));
    // Cargo reads a workspace's members from its manifest's directory
    let files: Vec<String> = files
        .iter()
        .filter(|path| inside(path, &view.home))
        .map(|path| view.in_project(path).to_string())
        .collect();
    if let Some(edited) = extended(&text, &crates, &files) {
        out.write(&manifest, &written.restore(&edited.text))
            .map_err(|e| format!("{manifest}: {e}"))?;
        made.changed
            .extend(edited.said.into_iter().map(|said| (manifest.clone(), said)));
    }
    Ok(())
}

/// The index files and the rules of the knowledge documents, each where it is not what Rotproof writes from the
/// documents as they are now; and the documents left out of them.
fn write_indexes(
    tree: &dyn Tree,
    out: &dyn Writer,
    declared: &Declared,
    made: &mut Made,
) -> Result<(), String> {
    let bundle = Bundle::new(tree, declared.declaration.areas.clone());
    let (files, problems) = bundle.expected().map_err(|e| e.to_string())?;
    crate::index::spelled_as_written(tree, files.iter().map(|(path, _)| path.as_str()))?;
    for (path, text) in files {
        if read_text(tree, &path).ok().as_ref() != Some(&text) {
            write(out, &path, &text, made)?;
        }
    }
    made.left_out = problems.into_iter().collect();
    Ok(())
}

/// The project the declaration `raw` declares once `rotproof create` has completed it with the fields it lacks, as
/// [`refresh`] reads it after an upgrade has written it: `None` when it does not read, as the refresh then writes
/// nothing either.
pub fn as_refreshed(tree: &dyn Tree, raw: &str) -> Option<Declared> {
    Declared::new(parse_declaration(&as_completed(tree, raw)?).ok()?).ok()
}

/// The text of the declaration `raw` once `rotproof create` has completed it with the fields it lacks: `raw` itself
/// when it lacks none or is not TOML, and `None` when what a field is completed with cannot be read.
pub fn as_completed(tree: &dyn Tree, raw: &str) -> Option<String> {
    Some(match complete(tree, raw).ok()? {
        Some((text, _)) => text,
        None => raw.to_string(),
    })
}

/// The declaration with every field of [`ADDED`](domain::declaration_text::ADDED) it lacks, each under its comment, and
/// the fields added as `name = value`. `raw` is the text of the file as it is, which also gives how it was written.
/// `None` when it lacks none, or is not TOML: then its own error stands.
fn complete(tree: &dyn Tree, raw: &str) -> Result<Option<Completed>, String> {
    let text = with_lf(raw);
    let was = Written::of(raw);
    let Some(lacking) = lacking(&text) else {
        return Ok(None);
    };
    if lacking.is_empty() {
        return Ok(None);
    }
    let mut values = Vec::new();
    for name in lacking {
        let value = match name {
            "areas" => First::List(record_tags(tree)?),
            "ui_design" => {
                let stack = fields(&text)?.stack.unwrap_or_default();
                First::Name(ui_in_tree(tree, &stack))
            }
            name => {
                unreachable!("every field Rotproof adds has a rule for its first value: {name}")
            }
        };
        values.push((name, value));
    }
    // As the project wrote it: the text was read with every line ending `\n`, and a declaration checked out with CRLF
    // would otherwise change on every line, not only where a field was added
    let (text, added) = completed(&text, &values);
    Ok(Some((was.restore(&text), added)))
}

/// The UI whose layers `tree` holds: the first UI `stack` offers with a layer of the table there, or
/// [`NO_UI`] when none is. The first value of `ui`, so a project keeps the layers it made: one with `ui/` keeps it,
/// and one without, which had declared it absent or never made it, is checked for no screens.
pub fn ui_in_tree(tree: &dyn Tree, stack: &str) -> String {
    let Some(base) = layout(stack, NO_UI) else {
        return NO_UI.to_string();
    };
    let table = table();
    uis(stack)
        .unwrap_or_default()
        .into_iter()
        .find(|ui| {
            table
                .layers
                .iter()
                .filter(|l| l.ui.contains(ui))
                .any(|l| tree.found(&base.layer_path(&l.name)) == Some(true))
        })
        .unwrap_or_else(|| NO_UI.to_string())
}

/// Every tag the knowledge documents use, sorted by name: the first value of `areas`, so the documents that fit their
/// one-area rule keep fitting once the field exists.
fn record_tags(tree: &dyn Tree) -> Result<Vec<String>, String> {
    if tree.found(&in_docs(KNOWLEDGE)) != Some(true) {
        return Ok(Vec::new());
    }
    let docs = Bundle::new(tree, Vec::new())
        .read_folder(KNOWLEDGE)
        .map_err(|e| e.to_string())?;
    Ok(tags_in(&docs).into_iter().collect())
}

/// What `rotproof create` says when it would make `layers` and was not told to: each with its path, and how to go on.
/// In a project that declares parts, `absent` is each part's, and the line that says where Rotproof is installed from
/// is added when `needs_install`, so that one run says all there is to decide.
fn unconfirmed(layers: &[&Place], parted: bool, needs_install: bool) -> String {
    let listed: Vec<String> = layers
        .iter()
        .map(|place| format!("  {}/ ({})", place.path, place.name))
        .collect();
    let whose = if parted {
        "the absent of its part"
    } else {
        "absent"
    };
    let mut said = format!(
        "rotproof create would make these layers, and makes them only with --yes:\n{}\nDeclare in {whose} in \
         {DECLARATION} the ones this project does not have, then run `rotproof create --yes`.",
        listed.join("\n")
    );
    if needs_install {
        said.push_str(&format!("\nAlso: {}", install_needed()));
    }
    said.push_str(" Nothing was written.");
    said
}

fn write(out: &dyn Writer, path: &str, text: &str, made: &mut Made) -> Result<(), String> {
    out.write(path, text).map_err(|e| format!("{path}: {e}"))?;
    made.written.push(path.to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;

    #[test]
    fn the_declaration_is_read_once_whether_or_not_it_lacks_a_field() {
        for (declaration, added) in [
            ("stack = \"none\"\nareas = [\"a\"]\n", 0),
            ("stack = \"python\"\nareas = [\"a\"]\n", 1),
            ("stack = \"python\"\n", 2),
        ] {
            let tree = Fake::new(&[(DECLARATION, declaration)]);
            let made = create(&tree, &tree, "project", true, None).unwrap();
            assert_eq!(made.added.len(), added, "{declaration}");
            assert_eq!(tree.reads_of(DECLARATION), 1, "{declaration}");
        }
    }

    #[test]
    fn the_entry_files_a_unit_declares_are_made_from_the_layouts_text_and_never_over_one_that_is_there()
     {
        for (stack, path, unit_path) in [
            ("python", "bin/run.py", "app"),
            ("typescript", "apps/web/src/main.tsx", "packages/app/src"),
            ("rust", "apps/cli/src/main.rs", "crates/app"),
        ] {
            let declaration = format!(
                "stack = \"{stack}\"\nareas = [\"a\"]\nui_design = \"none\"\n\n[[unit]]\nname = \"app\"\npath = \"{unit_path}\"\n\
                 entry = [\"{path}\"]\nabsent = [\"application\", \"protocol\", \"domain\"]\n\n[[unit]]\nname = \"lib\"\n\
                 path = \"{}\"\n",
                unit_path.replace("app", "lib")
            );
            let text = layout(stack, "none")
                .unwrap()
                .entry_file()
                .unwrap()
                .to_string();
            // Made once, with the layout's text whatever the entry is named, and by `create` alone: an upgrade makes
            // no code
            let tree = Fake::new(&[(DECLARATION, &declaration)]);
            refresh(&tree, &tree, "project").unwrap();
            assert!(tree.text(path).is_none(), "{stack}");
            let made = create(&tree, &tree, "project", true, None).unwrap();
            assert_eq!(tree.text(path).as_deref(), Some(text.as_str()), "{stack}");
            assert!(made.written.iter().any(|w| w == path), "{stack}");
            let tree = Fake::new(&[(DECLARATION, &declaration), (path, "mine\n")]);
            create(&tree, &tree, "project", true, None).unwrap();
            assert_eq!(tree.text(path).as_deref(), Some("mine\n"), "{stack}");
        }
    }

    #[test]
    fn the_entry_of_the_root_package_is_written_only_with_its_manifest() {
        let declaration = "stack = \"rust\"\nareas = [\"a\"]\nui_design = \"none\"\n";
        // Neither is there: the package and its entry are written together
        let tree = Fake::new(&[(DECLARATION, declaration)]);
        create(&tree, &tree, "project", true, None).unwrap();
        assert!(tree.text("Cargo.toml").unwrap().contains("[package]"));
        assert!(tree.text("src/main.rs").is_some());
        // A workspace with no package (a Tauri app), or a package of a library: the root is the project's, and gets
        // no entry, by an upgrade or by `create`
        for manifest in [
            "[workspace]\nmembers = [\"crates/*\"]\n",
            "[package]\nname = \"lib\"\n",
        ] {
            let tree = Fake::new(&[(DECLARATION, declaration), ("Cargo.toml", manifest)]);
            refresh(&tree, &tree, "project").unwrap();
            let made = create(&tree, &tree, "project", true, None).unwrap();
            assert!(tree.text("src/main.rs").is_none(), "{manifest}");
            assert!(
                !made.written.iter().any(|w| w == "src/main.rs"),
                "{manifest}"
            );
        }
        // The same in each part: the part at the root keeps its workspace and gets no entry, the other gets both
        let parted = "areas = [\"a\"]\n\n[[part]]\nroot = \".\"\nstack = \"rust\"\nui_design = \"none\"\n\n\
                      [[part]]\nroot = \"tools\"\nstack = \"rust\"\nui_design = \"none\"\n";
        let tree = Fake::new(&[
            (DECLARATION, parted),
            ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
        ]);
        create(&tree, &tree, "project", true, None).unwrap();
        assert!(tree.text("src/main.rs").is_none());
        assert!(tree.text("tools/Cargo.toml").unwrap().contains("[package]"));
        assert!(tree.text("tools/src/main.rs").is_some());
    }

    #[test]
    fn each_declared_unit_gets_a_manifest_at_its_root_once_and_never_over_one_that_is_there() {
        // core and billing share no root; shop sits in billing's root, so that root is written once, for billing
        let units = "\n[[unit]]\nname = \"core\"\npath = \"packages/core/src/core\"\nroot = \"packages/core\"\n\
                     shared = true\n\n[[unit]]\nname = \"billing\"\npath = \"packages/billing/src/billing\"\n\
                     root = \"packages/billing\"\n\n[[unit]]\nname = \"shop\"\npath = \"packages/billing/src/shop\"\n\
                     root = \"packages/billing\"\n";
        for (stack, manifest, name) in [
            ("python", "pyproject.toml", "name = \"core\"\n"),
            ("typescript", "package.json", "\"name\": \"core\",\n"),
        ] {
            let declaration =
                format!("stack = \"{stack}\"\nareas = [\"a\"]\nui_design = \"none\"\n{units}");
            let core = format!("packages/core/{manifest}");
            let billing = format!("packages/billing/{manifest}");
            // An upgrade writes none, as it makes no layer
            let tree = Fake::new(&[(DECLARATION, &declaration)]);
            refresh(&tree, &tree, "project").unwrap();
            assert!(tree.text(&core).is_none(), "{stack}");
            let made = create(&tree, &tree, "project", true, None).unwrap();
            assert!(tree.text(&core).unwrap().contains(name), "{stack}");
            assert!(tree.text(&billing).unwrap().contains("billing"), "{stack}");
            assert_eq!(
                made.written.iter().filter(|w| **w == billing).count(),
                1,
                "{stack}"
            );
            let tree = Fake::new(&[(DECLARATION, &declaration), (&core, "mine\n")]);
            create(&tree, &tree, "project", true, None).unwrap();
            assert_eq!(tree.text(&core).as_deref(), Some("mine\n"), "{stack}");
        }
        // A Rust unit's layers are crates, and the unit has no manifest of its own
        let tree = Fake::new(&[(DECLARATION, UNITS)]);
        let made = create(&tree, &tree, "project", true, None).unwrap();
        assert!(
            !made
                .written
                .iter()
                .any(|w| w == "crates/billing/Cargo.toml"),
            "{:?}",
            made.written
        );
    }

    #[test]
    fn a_manifest_units_share_is_named_by_its_root_whatever_order_declares_them() {
        let unit = |name: &str, root: &str| {
            let path = match root {
                "." => format!("src/{name}"),
                _ => format!("{root}/src/{name}"),
            };
            format!("\n[[unit]]\nname = \"{name}\"\npath = \"{path}\"\nroot = \"{root}\"\n")
        };
        for (stack, manifest, field) in [
            ("python", "pyproject.toml", "name = \"{}\"\n"),
            ("typescript", "package.json", "\"name\": \"{}\",\n"),
        ] {
            let named = |name: &str| field.replace("{}", name);
            for order in [["billing", "shop"], ["shop", "billing"]] {
                // A root two units share is named for its directory, which neither unit names before the other
                let units: String = order
                    .iter()
                    .map(|name| unit(name, "packages/kit"))
                    .collect();
                let declaration =
                    format!("stack = \"{stack}\"\nareas = [\"a\"]\nui_design = \"none\"\n{units}");
                let tree = Fake::new(&[(DECLARATION, &declaration)]);
                create(&tree, &tree, "Project", true, None).unwrap();
                let text = tree.text(&format!("packages/kit/{manifest}")).unwrap();
                assert!(text.contains(&named("kit")), "{stack} {order:?}: {text}");
                // At the root of the project, the manifest is the project's, by the project's name
                let units: String = order.iter().map(|name| unit(name, ".")).collect();
                let declaration =
                    format!("stack = \"{stack}\"\nareas = [\"a\"]\nui_design = \"none\"\n{units}");
                let tree = Fake::new(&[(DECLARATION, &declaration)]);
                create(&tree, &tree, "Project", true, None).unwrap();
                let text = tree.text(manifest).unwrap();
                // npm takes no capital letter in a new package's name
                let project = if stack == "typescript" {
                    "project"
                } else {
                    "Project"
                };
                assert!(text.contains(&named(project)), "{stack} {order:?}: {text}");
            }
            // One unit at the root of the project has the project's manifest too
            let declaration = format!(
                "stack = \"{stack}\"\nareas = [\"a\"]\nui_design = \"none\"\n{}",
                unit("shop", ".")
            );
            let tree = Fake::new(&[(DECLARATION, &declaration)]);
            create(&tree, &tree, "project", true, None).unwrap();
            let text = tree.text(manifest).unwrap();
            assert!(text.contains(&named("project")), "{stack}: {text}");
            // In Python it is the project's file, which pins Rotproof
            assert_eq!(
                text.contains("rotproof=="),
                stack == "python",
                "{stack}: {text}"
            );
            // A root a unit has alone is named for the unit, as it is
            let declaration = format!(
                "stack = \"{stack}\"\nareas = [\"a\"]\nui_design = \"none\"\n{}",
                unit("shop_", "packages/shop_")
            );
            let tree = Fake::new(&[(DECLARATION, &declaration)]);
            create(&tree, &tree, "project", true, None).unwrap();
            let text = tree.text(&format!("packages/shop_/{manifest}")).unwrap();
            assert!(text.contains(&named("shop_")), "{stack}: {text}");
        }
    }

    const UNITS: &str = "stack = \"rust\"\nareas = [\"a\"]\nui_design = \"none\"\n\n[[unit]]\nname = \"billing\"\n\
                         path = \"crates/billing\"\nabsent = [\"application\", \"infrastructure\", \"protocol\"]\n";

    #[test]
    fn the_workspace_of_a_project_that_declares_units_lists_the_crates_it_has() {
        let tree = Fake::new(&[(DECLARATION, UNITS)]);
        let made = create(&tree, &tree, "project", true, None).unwrap();
        assert!(made.changed.is_empty());
        // A workspace and no package: the entry files are the units'
        assert_eq!(
            tree.text("Cargo.toml").as_deref(),
            Some(
                "[workspace]\nmembers = [\n    \"crates/billing/composition\",\n    \"crates/billing/domain\",\n]\n\
                 resolver = \"3\"\n"
            )
        );
        assert!(tree.text("src/main.rs").is_none());
        // A crate that is not there is not listed, and one that is, is, whoever made it
        let tree = Fake::new(&[
            (DECLARATION, UNITS),
            ("crates/billing/domain/Cargo.toml", "[package]\n"),
        ]);
        refresh(&tree, &tree, "project").unwrap();
        assert!(
            tree.text("Cargo.toml")
                .unwrap()
                .contains("members = [\n    \"crates/billing/domain\",\n]")
        );
    }

    #[test]
    fn a_workspace_that_is_there_is_changed_only_for_a_crate_it_does_not_name_and_it_is_said() {
        let older = "[workspace]\nmembers = [\"crates/*\"]\n";
        let with =
            |declaration: &str| Fake::new(&[(DECLARATION, declaration), ("Cargo.toml", older)]);
        // No unit: the glob matches what is made
        let tree = with("stack = \"rust\"\nareas = [\"a\"]\nui_design = \"none\"\n");
        let made = create(&tree, &tree, "project", true, None).unwrap();
        assert!(made.changed.is_empty() && tree.text("Cargo.toml").as_deref() == Some(older));
        // No unit, and the workspace Rotproof writes now, which names its crates: a layer made later is added to it
        let tree = Fake::new(&[(
            DECLARATION,
            "stack = \"rust\"\nareas = [\"a\"]\nui_design = \"none\"\nabsent = [\"application\"]\n",
        )]);
        create(&tree, &tree, "project", true, None).unwrap();
        assert!(
            !tree
                .text("Cargo.toml")
                .unwrap()
                .contains("\"crates/application\"")
        );
        let declaration = "stack = \"rust\"\nareas = [\"a\"]\nui_design = \"none\"\n";
        tree.write(DECLARATION, declaration).unwrap();
        let made = create(&tree, &tree, "project", true, None).unwrap();
        assert_eq!(
            made.changed,
            [(
                "Cargo.toml".to_string(),
                "added to members: crates/application".to_string()
            )]
        );
        assert!(
            tree.text("Cargo.toml")
                .unwrap()
                .contains("    \"crates/application\",\n]")
        );
        // Units, and a run that makes no crate: nothing to add
        let tree = with(UNITS);
        let made = refresh(&tree, &tree, "project").unwrap();
        assert!(made.changed.is_empty() && tree.text("Cargo.toml").as_deref() == Some(older));
        // Units, and crates made: the glob would match `crates/billing`
        let made = create(&tree, &tree, "project", true, None).unwrap();
        assert_eq!(made.changed.len(), 2, "{:?}", made.changed);
        assert!(made.changed.iter().all(|(path, _)| path == "Cargo.toml"));
        assert!(!made.written.iter().any(|path| path == "Cargo.toml"));
        let text = tree.text("Cargo.toml").unwrap();
        assert!(
            !text.contains('*') && text.contains("crates/billing/domain"),
            "{text}"
        );
        // The crates are listed now: the next run changes nothing
        let again = create(&tree, &tree, "project", true, None).unwrap();
        assert!(
            again.changed.is_empty() && tree.text("Cargo.toml").as_deref() == Some(text.as_str())
        );
    }

    /// A shared unit, and an app whose entry file is `entry`, in a package at `apps/cli`
    fn with_app(entry: &str) -> String {
        format!(
            "stack = \"rust\"\nareas = [\"a\"]\nui_design = \"none\"\n\n[[unit]]\nname = \"core\"\npath = \"crates/core\"\n\
             shared = true\n\n[[unit]]\nname = \"cli\"\npath = \"apps/cli/crates\"\nroot = \"apps/cli\"\n\
             entry = [\"{entry}\"]\nabsent = [\"application\", \"protocol\", \"domain\"]\n"
        )
    }

    #[test]
    fn the_entry_file_of_a_rust_unit_is_made_with_the_package_that_holds_it_and_the_workspace_names_it()
     {
        let tree = Fake::new(&[(DECLARATION, &with_app("apps/cli/src/main.rs"))]);
        let made = create(&tree, &tree, "project", true, None).unwrap();
        assert!(made.written.iter().any(|w| w == "apps/cli/src/main.rs"));
        assert_eq!(
            tree.text("apps/cli/Cargo.toml").as_deref(),
            Some(
                "[package]\nname = \"cli\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n"
            )
        );
        let workspace = tree.text("Cargo.toml").unwrap();
        assert!(workspace.contains("    \"apps/cli\",\n"), "{workspace}");
        assert!(
            workspace.contains("    \"apps/cli/crates/composition\",\n"),
            "{workspace}"
        );
        assert!(!workspace.contains("[package]"), "{workspace}");
        // The project's own package and entry file stay as they are
        let tree = Fake::new(&[
            (DECLARATION, &with_app("apps/cli/src/main.rs")),
            ("apps/cli/src/main.rs", "fn main() {}\n"),
            ("apps/cli/Cargo.toml", "[package]\nname = \"mine\"\n"),
        ]);
        create(&tree, &tree, "project", true, None).unwrap();
        assert_eq!(
            tree.text("apps/cli/Cargo.toml").as_deref(),
            Some("[package]\nname = \"mine\"\n")
        );
        // An upgrade makes no code, and no package for it
        let tree = Fake::new(&[(DECLARATION, &with_app("apps/cli/src/main.rs"))]);
        refresh(&tree, &tree, "project").unwrap();
        assert!(tree.text("apps/cli/Cargo.toml").is_none());
    }

    #[test]
    fn an_entry_file_with_no_place_for_its_package_stops_a_run_before_it_writes_anything() {
        let declaration = with_app("apps/cli/main.rs");
        let tree = Fake::new(&[(DECLARATION, &declaration)]);
        let why = create(&tree, &tree, "project", true, None).unwrap_err();
        assert!(
            why.starts_with(&format!(
                "{DECLARATION}: unit \"cli\" declares entry \"apps/cli/main.rs\": a Rust entry file is <dir>/src/main.rs"
            )),
            "{why}"
        );
        assert!(tree.text("Cargo.toml").is_none() && tree.text("docs/log.md").is_none());
        // An entry file that is there is the project's, wherever it is
        let tree = Fake::new(&[
            (DECLARATION, &declaration),
            ("apps/cli/main.rs", "fn main() {}\n"),
        ]);
        create(&tree, &tree, "project", true, None).unwrap();
        assert!(tree.text("apps/cli/Cargo.toml").is_none());
    }

    #[test]
    fn the_page_on_the_layers_is_taken_away_from_a_project_with_no_layers_and_kept_in_one_with_layers()
     {
        let records = "stack = \"none\"\nareas = [\"a\"]\n";
        // Left from when the project had layers: taken away, and said, by create and by an upgrade alike
        for run in [false, true] {
            let tree = Fake::new(&[(DECLARATION, records), (LAYERS, "old page\n")]);
            let made = if run {
                create(&tree, &tree, "project", true, None).unwrap()
            } else {
                refresh(&tree, &tree, "project").unwrap()
            };
            assert_eq!(made.removed, [LAYERS], "{run}");
            assert!(!made.written.iter().any(|path| path == LAYERS), "{run}");
            assert_eq!(tree.found(LAYERS), None, "{run}");
            // Nothing is left to take away the next time
            let again = create(&tree, &tree, "project", true, None).unwrap();
            assert!(again.removed.is_empty(), "{again:?}");
        }
        // No page, no removal, and none is written
        let tree = Fake::new(&[(DECLARATION, records)]);
        let made = create(&tree, &tree, "project", true, None).unwrap();
        assert!(made.removed.is_empty(), "{made:?}");
        assert_eq!(tree.found(LAYERS), None);
        // A project with layers has its page written, and rewritten when it differs, and none is taken away
        let python = "stack = \"python\"\nareas = [\"a\"]\nui_design = \"none\"\n";
        let tree = Fake::new(&[(DECLARATION, python), (LAYERS, "old page\n")]);
        let made = create(&tree, &tree, "project", true, None).unwrap();
        assert!(made.removed.is_empty(), "{made:?}");
        assert!(made.written.iter().any(|path| path == LAYERS), "{made:?}");
        let declared = crate::declaration::declared(&tree).unwrap().unwrap();
        assert_eq!(tree.text(LAYERS), layers_page_of(&declared));
    }

    #[test]
    fn the_page_on_the_layers_behind_a_link_out_of_the_root_is_not_taken_away() {
        let tree = Fake::new(&[
            (DECLARATION, "stack = \"none\"\nareas = [\"a\"]\n"),
            (LAYERS, "old page\n"),
        ]);
        tree.link_out(LAYERS, "/elsewhere/layers.md");
        let why = create(&tree, &tree, "project", true, None).unwrap_err();
        assert!(
            why.contains(LAYERS) && why.ends_with("Nothing was written."),
            "{why}"
        );
        assert_eq!(tree.text(LAYERS).as_deref(), Some("old page\n"));
    }
}
