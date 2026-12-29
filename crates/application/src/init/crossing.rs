//! What `rotproof init` tells a project that an upgrade crosses a version that moved code or that fails what passed
//! before. The words are constants of `domain::crossing`; which of them apply is read from the tree and the
//! declaration, and nothing is moved. What needs the readers of the manifests is said apart ([`pinned`]), after the
//! upgrade, as the document of the units is drafted.
//!
//! The rule: "Upgrading Rotproof" in SPECIFICATION.md.

use crate::create::ui_in_tree;
use crate::declaration::declared;
use crate::tree::exactly;
use domain::crossing::{
    ABSENT_IMPORTED, ALIASES_READ, COMMENTS_AS_GITHUB, COPIES_FAIL, DAYS_WRITTEN, ENCODED_HASH,
    ENTRY_COMMENTS_READ, GLOB_IMPORTS, GLOB_PART_ROOT, IGNORE_AFTER_OPTION, IMPORT_PART_ROOT,
    INDEX_SPELLED, KNOWLEDGE_RC4, LAYERS_PAGE_LEFT, LINKS_FOLLOWED, LINKS_ON_WINDOWS, LINKS_OUT,
    LOCKED, LOCKED_MOVES, LOCKED_REQUIREMENTS, MACOS_DROPPED, NESTED_CRATES_READ, NESTING_FAILS,
    ONION, OWN_NAME_JUDGED, PACKAGE_FILE_JUDGED, PIN_MATCHES, PORTS_MOVED, PRESENTATION,
    PRESENTATION_ADDED, PROCESSES_FAIL, PYTHON_ENTRY_IMPORTED, PYTHON_LOOKUP, PYTHON_OTHER_UNITS,
    RAW_HTML_CALLS, RAW_TYPES_FAIL, RESOLUTION_FIRST, ROOT_INNERMOST, RUST_RC4, RUST_RC5, STRICTER,
    STRICTER_RC4, STRICTER_RC5, SUBPATH_IMPORTS, TEMPLATE_NAMES, TEXTS_ON_ONE_LINE,
    TYPESCRIPT_IMPORTS_RC5, UI_NONE, UI_SPLIT, UNEXPORTED_OF_A_PART, UNREAD_FAILS, UNSAFE_SAID,
    UNSEEN_FAILS, VALIDATED_TYPES_FAIL, WORK_LEFT, WORK_STOPPED, crosses, old_paths, retired,
};
use domain::declaration_upgrade::Fields;
use domain::guide::LAYERS;
use domain::layers::{NO_UI, RECORDS_ONLY, layout};
use domain::paths::join;
use protocol::inbound::Upgraded;
use protocol::outbound::{Parsers, Tree};

/// Add to `upgraded.moves` what an upgrade from `upgraded.from` to `running` tells a project that pins Rotproof, when
/// it crosses [`STRICTER`]. A manifest or a workflow that cannot be read counts as one that may pin; a declaration that
/// cannot be read gets nothing, as the other checks say why.
pub fn pinned(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    upgraded: &mut Upgraded,
    running: &str,
) -> Result<(), String> {
    if !crosses(STRICTER, &upgraded.from, running) {
        return Ok(());
    }
    let Ok(declared) = declared(tree).map_err(|e| e.to_string())? else {
        return Ok(());
    };
    let found = crate::pin::pins(tree, parsers, &declared, None).map_err(|e| e.to_string())?;
    if !found.pins.is_empty() || !found.unread.is_empty() {
        upgraded.moves.push(format!("pin: {PIN_MATCHES}"));
        upgraded.moves.push(format!("macOS: {MACOS_DROPPED}"));
    }
    Ok(())
}

/// A project of one stack as an upgrade reads it: the project itself, or, when it declares parts, one of them.
struct Project<'a> {
    /// Where it starts, from the root of the repository: "" for the root itself
    home: String,
    stack: Option<&'a str>,
    ui: Option<&'a str>,
    absent: &'a [String],
    /// Whether it declares units
    units: bool,
    /// Whether the `absent` of one of its units names anything
    unit_absent: bool,
}

impl Project<'_> {
    /// Whether it has layers, which a repository of records only has not.
    fn has_code(&self) -> bool {
        self.stack
            .is_some_and(|stack| layout(stack, NO_UI).is_some())
    }
}

/// The projects the upgrade of a declaration reads, in the order the declaration writes them.
fn projects(declared: &Fields) -> Vec<Project<'_>> {
    if declared.parts.is_empty() {
        return vec![Project {
            home: String::new(),
            stack: declared.stack.as_deref(),
            ui: declared.ui.as_deref(),
            absent: &declared.absent,
            units: declared.units,
            unit_absent: declared.unit_absent,
        }];
    }
    declared
        .parts
        .iter()
        .map(|part| Project {
            home: if part.root == "." {
                String::new()
            } else {
                part.root.clone()
            },
            stack: part.stack.as_deref(),
            ui: part.ui.as_deref(),
            absent: &part.absent,
            units: part.units,
            unit_absent: part.unit_absent,
        })
        .collect()
}

/// `said` added to `moves`, each line once: two parts of one stack say what the stack asks alike.
fn add(moves: &mut Vec<String>, said: impl IntoIterator<Item = String>) {
    for line in said {
        if !moves.contains(&line) {
            moves.push(line);
        }
    }
}

/// What a person is told to move for the tables an upgrade from `from` to `running` crosses, in the order the tables
/// came. Nothing when it crosses none.
pub(super) fn moves(tree: &dyn Tree, declared: &Fields, from: &str, running: &str) -> Vec<String> {
    let projects = projects(declared);
    let mut moves = Vec::new();
    if crosses(ONION, from, running) {
        for project in &projects {
            add(&mut moves, onion_moves(tree, project));
        }
    }
    if crosses(WORK_STOPPED, from, running) && tree.found("docs/work") == Some(true) {
        moves.push(format!("docs/work/: {WORK_LEFT}"));
    }
    if crosses(PRESENTATION, from, running) {
        for project in &projects {
            add(&mut moves, presentation_moves(tree, project));
        }
    }
    if crosses(LOCKED, from, running) {
        for project in &projects {
            add(&mut moves, locked_moves(tree, project));
        }
    }
    // Said to a project that keeps knowledge documents, of any stack: none is read here, as `rotproof check` names
    // each document that fails and what it holds
    if crosses(STRICTER, from, running) && tree.found(KNOWLEDGE_DIR) == Some(true) {
        moves.push(format!("{KNOWLEDGE_DIR}/: {DAYS_WRITTEN}"));
        moves.push(format!("{KNOWLEDGE_DIR}/: {TEXTS_ON_ONE_LINE}"));
        moves.push(format!("{KNOWLEDGE_DIR}/: {INDEX_SPELLED}"));
        moves.push(format!("{KNOWLEDGE_DIR}/: {RESOLUTION_FIRST}"));
    }
    // Said to a Python project that declares units, whether or not a unit has such a file: none is looked for, as
    // `rotproof check` names each one that fails
    if crosses(STRICTER, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("python") && project.units)
    {
        moves.push(format!("units: {PACKAGE_FILE_JUDGED}"));
    }
    // Said to a TypeScript project, whether or not it writes such an import: none is looked for, as `rotproof check`
    // names each one that fails
    if crosses(STRICTER, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("typescript"))
    {
        moves.push(format!("aliases: {ALIASES_READ}"));
    }
    // Said to a Python or TypeScript project, whether or not it writes such an import, as for the aliases
    if crosses(STRICTER, from, running)
        && projects
            .iter()
            .any(|project| matches!(project.stack, Some("python" | "typescript")))
    {
        moves.push(format!("own name: {OWN_NAME_JUDGED}"));
    }
    // Said to a Python project, whether or not a comment holds the option, as for the own name
    if crosses(STRICTER, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("python"))
    {
        moves.push(format!("comments: {IGNORE_AFTER_OPTION}"));
    }
    // Said to a Rust project, whether or not a layer holds such a crate or `src/` a marker, as for the own name
    if crosses(STRICTER, from, running)
        && projects.iter().any(|project| project.stack == Some("rust"))
    {
        moves.push(format!("nested crates: {NESTED_CRATES_READ}"));
        moves.push(format!("src/: {ENTRY_COMMENTS_READ}"));
    }
    // Said to a project with code, whether or not its protocol layer holds a raw type or a layer imports a file that no
    // check reads: none is looked for, as `rotproof check` names each one it finds. A repository of records only has no
    // layer to judge
    if crosses(STRICTER, from, running) && projects.iter().any(Project::has_code) {
        moves.push(format!("protocol: {RAW_TYPES_FAIL}"));
        moves.push(format!("layers: {UNREAD_FAILS}"));
        moves.push(format!("layers: {UNSEEN_FAILS}"));
    }
    // Said to a project with code, as above: no file is read here for how deep it nests, as `rotproof check` names each
    if crosses(STRICTER_RC4, from, running) && projects.iter().any(Project::has_code) {
        moves.push(format!("nesting: {NESTING_FAILS}"));
    }
    // Said to a TypeScript project, whether or not it writes such an import, as for the aliases
    if crosses(STRICTER_RC4, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("typescript"))
    {
        moves.push(format!("subpath imports: {SUBPATH_IMPORTS}"));
    }
    // Said to a TypeScript project, whether or not it calls `import.meta.glob`: no code is read here, as `rotproof
    // check` names each
    if crosses(STRICTER_RC4, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("typescript"))
    {
        moves.push(format!("import.meta.glob: {GLOB_IMPORTS}"));
    }
    // Said to a TypeScript project that declares a part below the root, whether or not a glob starts with `/` there: a
    // part at the root, and a project of one stack, are read from the root of the repository as before
    if crosses(STRICTER_RC4, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("typescript") && !project.home.is_empty())
    {
        moves.push(format!("import.meta.glob in a part: {GLOB_PART_ROOT}"));
    }
    // Said to a TypeScript project, whether or not it makes either call: no code is read here, as `rotproof check`
    // names each
    if crosses(STRICTER_RC5, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("typescript"))
    {
        moves.push(format!("raw html: {RAW_HTML_CALLS}"));
    }
    // Said to a TypeScript project, whether or not it writes any of these imports, as the calls above are
    if crosses(STRICTER_RC5, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("typescript"))
    {
        moves.push(format!("typescript imports: {TYPESCRIPT_IMPORTS_RC5}"));
    }
    // Said to a TypeScript project that declares a part below the root, as the same of a glob is above
    if crosses(STRICTER_RC5, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("typescript") && !project.home.is_empty())
    {
        moves.push(format!("imports in a part: {IMPORT_PART_ROOT}"));
    }
    // Said where a TypeScript part has another beside it whose unit has a package it may import
    let typescript = |project: &&Project| project.stack == Some("typescript");
    if crosses(STRICTER_RC5, from, running)
        && projects.iter().filter(typescript).count() > 1
        && projects
            .iter()
            .filter(typescript)
            .any(|project| project.units)
    {
        moves.push(format!("packages of a part: {UNEXPORTED_OF_A_PART}"));
    }
    // Said to a Python project, whether or not it imports one: no code is read here, as `rotproof check` names each
    if crosses(STRICTER_RC5, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("python"))
    {
        moves.push(format!("entry file: {PYTHON_ENTRY_IMPORTED}"));
    }
    // Said to a Python project, whether or not it has a port: no code is read here, as `rotproof check` names each
    // parameter
    if crosses(STRICTER_RC5, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("python"))
    {
        moves.push(format!("validated types: {VALIDATED_TYPES_FAIL}"));
    }
    // Said to a Python project, whether or not it starts a process, as for the entry files
    if crosses(STRICTER_RC5, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("python"))
    {
        moves.push(format!("processes: {PROCESSES_FAIL}"));
    }
    // Said to a Python project with screens, whether or not a template writes such a name: no template is read here. A
    // root project that declares no UI is given the one the tree has, as the refresh after this gives it
    let screens = |project: &Project| {
        let ui = match (project.ui, project.home.is_empty()) {
            (Some(ui), _) => ui.to_string(),
            (None, true) => ui_in_tree(tree, "python"),
            (None, false) => return false,
        };
        project.stack == Some("python") && ui != NO_UI
    };
    if crosses(STRICTER_RC5, from, running) && projects.iter().any(screens) {
        moves.push(format!("template names: {TEMPLATE_NAMES}"));
    }
    // Said to a project that declares something absent, whether or not anything imports it
    if crosses(STRICTER_RC5, from, running)
        && projects
            .iter()
            .any(|project| !project.absent.is_empty() || project.unit_absent)
    {
        moves.push(format!("absent: {ABSENT_IMPORTED}"));
    }
    // Said to a project with code, whether or not it holds a copy: no code is read here, as `rotproof check` names each
    if crosses(STRICTER_RC5, from, running) && projects.iter().any(Project::has_code) {
        moves.push(format!("copies: {COPIES_FAIL}"));
    }
    // Said to a project that declares units, whether or not one sits so: `rotproof check` names it
    if crosses(STRICTER_RC5, from, running) && projects.iter().any(|project| project.units) {
        moves.push(format!("unit roots: {ROOT_INNERMOST}"));
    }
    // Said to a Rust project, whether or not it writes `unsafe`: no code is read here, as `rotproof check` names each
    if crosses(STRICTER_RC4, from, running)
        && projects.iter().any(|project| project.stack == Some("rust"))
    {
        moves.push(format!("unsafe: {UNSAFE_SAID}"));
    }
    // Said to a Rust project, whether or not it names either: no code is read here, as `rotproof check` names each
    if crosses(STRICTER_RC4, from, running)
        && projects.iter().any(|project| project.stack == Some("rust"))
    {
        moves.push(format!("rust: {RUST_RC4}"));
    }
    // Said to a Rust project, whether or not it writes any of them, as the two readings above are
    if crosses(STRICTER_RC5, from, running)
        && projects.iter().any(|project| project.stack == Some("rust"))
    {
        moves.push(format!("rust: {RUST_RC5}"));
    }
    // Said to a project that keeps knowledge documents, of any stack: none is read here, as for the days written
    if crosses(STRICTER_RC4, from, running) && tree.found(KNOWLEDGE_DIR) == Some(true) {
        moves.push(format!("{KNOWLEDGE_DIR}/: {KNOWLEDGE_RC4}"));
    }
    // Said to a Python project, whether or not it writes such an import, as for the own name
    if crosses(STRICTER_RC4, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("python"))
    {
        moves.push(format!("python imports: {PYTHON_LOOKUP}"));
    }
    // Said to a Python project that declares units, whether or not one imports such a name: no code is read here, as
    // `rotproof check` names each. Without units there is no other unit's directory to look in
    if crosses(STRICTER_RC4, from, running)
        && projects
            .iter()
            .any(|project| project.stack == Some("python") && project.units)
    {
        moves.push(format!("python units: {PYTHON_OTHER_UNITS}"));
    }
    // Said to a repository of records only that still has the page on the layers, which the refresh after this removes:
    // read before it runs, so that a project that has no page is told nothing
    if crosses(STRICTER_RC4, from, running)
        && projects
            .iter()
            .all(|project| project.stack == Some(RECORDS_ONLY))
        && exactly(tree, LAYERS).is_ok()
    {
        moves.push(format!("{LAYERS}: {LAYERS_PAGE_LEFT}"));
    }
    // Said to a project whose tree holds a link, as the walk of the files meets it. A tree that cannot be walked is
    // told too: the line is short, and the check says what is wrong with the walk
    if crosses(STRICTER, from, running) && tree.links("").map_or(true, |links| !links.is_empty()) {
        moves.push(format!("links: {LINKS_FOLLOWED}"));
    }
    // Said to a project whose tree holds a link, as above: one that takes a place Rotproof writes out of the root has
    // stopped the upgrade before this is said
    if crosses(STRICTER_RC4, from, running)
        && tree.links("").map_or(true, |links| !links.is_empty())
    {
        moves.push(format!("links out of the root: {LINKS_OUT}"));
    }
    // Said to a project whose tree holds a link, as above, on any system: who upgrades it may work on another
    if crosses(STRICTER_RC5, from, running)
        && tree.links("").map_or(true, |links| !links.is_empty())
    {
        moves.push(format!("links on Windows: {LINKS_ON_WINDOWS}"));
    }
    // Said to a project that keeps records, whose knowledge documents and log are read for links: none is read here,
    // as `rotproof check` names each link that fails
    if crosses(STRICTER_RC4, from, running) && tree.found("docs") == Some(true) {
        moves.push(format!("docs/: {ENCODED_HASH}"));
    }
    // Said to a project that keeps records, whether or not one holds a comment: no record is read here, as above
    if crosses(STRICTER_RC5, from, running) && tree.found("docs") == Some(true) {
        moves.push(format!("docs/: {COMMENTS_AS_GITHUB}"));
    }
    moves
}

/// Where a project keeps its knowledge documents.
const KNOWLEDGE_DIR: &str = "docs/knowledge";

/// What a Python project is told on becoming locked: to list its dependencies, lock them and keep one `.venv`, and,
/// when `requirements-dev.txt` is there, to move the pin of Rotproof out of it. Nothing for another stack. The file is
/// looked for at the root of the project, which is the part's root for a part.
fn locked_moves(tree: &dyn Tree, project: &Project) -> Vec<String> {
    if project.stack != Some("python") {
        return Vec::new();
    }
    let mut moves = vec![LOCKED_MOVES.to_string()];
    if tree.found(&join(&project.home, "requirements-dev.txt")) == Some(false) {
        moves.push(format!(
            "{}requirements-dev.txt: {LOCKED_REQUIREMENTS}",
            prefix(&project.home)
        ));
    }
    moves
}

/// The directory of a project with a `/` after it, for the path of a file in it: nothing for the root.
fn prefix(home: &str) -> String {
    if home.is_empty() {
        String::new()
    } else {
        format!("{home}/")
    }
}

/// How to move the code of a project of a stack onto the onion table: each retired layer that is there, with where its
/// code goes, and what moved inside the layers that stay. Nothing for a repository of records only.
fn onion_moves(tree: &dyn Tree, project: &Project) -> Vec<String> {
    // Only where the layers live is read, which no UI changes
    let Some(layout) = project
        .stack
        .and_then(|stack| layout(stack, NO_UI))
        .map(|layout| layout.rooted(&project.home))
    else {
        return Vec::new();
    };
    let found: Vec<_> = retired(&layout)
        .into_iter()
        .filter(|(_, path, _)| tree.found(path) == Some(true))
        .collect();
    let mut moves: Vec<String> = found
        .iter()
        .map(|(name, path, goes)| {
            format!(
                "{path}/ holds the layer {name} of the table before {ONION}, which is gone: {goes}"
            )
        })
        .collect();
    moves.push(format!("in the layers that stay, {PORTS_MOVED}"));
    // The code moved by hand leaves its old paths in the files no check reads
    if !found.is_empty() {
        let paths: Vec<String> = found.into_iter().map(|(_, path, _)| path).collect();
        moves.push(old_paths(&paths));
    }
    moves
}

/// What a project is told of the table that splits the UI, by the `ui_design` it declares, or the one the refresh is
/// about to add from the tree. Nothing for a repository of records only. A part declares its own, so none is made up
/// for it.
fn presentation_moves(tree: &dyn Tree, project: &Project) -> Vec<String> {
    let Some(stack) = project.stack else {
        return Vec::new();
    };
    let ui = match (project.ui, project.home.is_empty()) {
        (Some(ui), _) => ui.to_string(),
        (None, true) => ui_in_tree(tree, stack),
        (None, false) => return Vec::new(),
    };
    let Some(layout) = layout(stack, &ui).map(|layout| layout.rooted(&project.home)) else {
        return Vec::new();
    };
    let path = |name: &str| layout.layer_path(name);
    let has = |name: &str| !layout.leaves_out(name);
    let mut moves = Vec::new();
    if has("presentation")
        && !project.absent.iter().any(|a| a == "presentation")
        && tree.found(&path("presentation")).is_none()
    {
        moves.push(PRESENTATION_ADDED.to_string());
    }
    if has("ui") && tree.found(&path("ui")) == Some(true) {
        moves.push(format!("{}/: {UI_SPLIT}", path("ui")));
    }
    if !has("ui") && project.absent.iter().any(|a| a == "ui") {
        moves.push(UI_NONE.to_string());
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::init::init;
    use crate::tree::fake::Fake;
    use domain::declaration::DECLARATION;
    use domain::declaration_upgrade::fields;
    use infrastructure::outbound::readers::Readers;
    use protocol::inbound::Initialized;
    use protocol::outbound::Writer;

    #[test]
    fn crossing_the_onion_table_says_how_to_move_the_layers_once_and_moves_nothing() {
        let tree = Fake::default();
        assert!(matches!(
            init(&tree, &tree, Some("python"), Some("atomic"), "x", "0.3.0"),
            Ok(Initialized::Declared(..))
        ));
        // Up to 0.3.0 whatever this Rotproof is: the declaration is written with its version
        let written = tree.text(DECLARATION).unwrap();
        let running = format!("files = \"{}\"", domain::version::VERSION);
        assert!(written.contains(&running), "{written}");
        tree.write(DECLARATION, &written.replace(&running, "files = \"0.3.0\""))
            .unwrap();
        tree.write("handler/__init__.py", "").unwrap();
        tree.write("utils/text.py", "").unwrap();
        let Ok(Initialized::Upgraded(upgraded)) = init(&tree, &tree, None, None, "x", "0.4.0")
        else {
            panic!("upgraded");
        };
        assert_eq!(upgraded.moves.len(), 4, "{:#?}", upgraded.moves);
        assert!(
            upgraded.moves[0]
                .starts_with("handler/ holds the layer handler of the table before 0.4.0")
        );
        assert!(upgraded.moves[1].starts_with("utils/ holds the layer utils"));
        assert!(upgraded.moves[2].contains("protocol.outbound"));
        // The last line names the directories it found, and says to search the files no check reads for them
        assert_eq!(
            upgraded.moves[3],
            old_paths(&["handler".to_string(), "utils".to_string()])
        );
        assert!(
            upgraded.moves[3].contains("(handler/ and utils/)")
                && upgraded.moves[3].contains("documents, scripts, configuration, comments"),
            "{}",
            upgraded.moves[3]
        );
        // It keeps nothing behind, and moves nothing
        assert!(upgraded.files_set && upgraded.by_hand.is_empty());
        assert_eq!(tree.text("handler/__init__.py").as_deref(), Some(""));
        // Said once: the next run does not cross 0.4.0
        let Ok(Initialized::Upgraded(again)) = init(&tree, &tree, None, None, "x", "0.4.0") else {
            panic!("upgraded");
        };
        assert!(again.moves.is_empty(), "{:#?}", again.moves);

        // A repository of records only has no layers to move
        let records = Fake::default();
        assert!(init(&records, &records, Some("none"), None, "x", "0.3.0").is_ok());
        let written = records.text(DECLARATION).unwrap();
        records
            .write(DECLARATION, &written.replace(&running, "files = \"0.3.0\""))
            .unwrap();
        let Ok(Initialized::Upgraded(none)) = init(&records, &records, None, None, "x", "0.4.0")
        else {
            panic!("upgraded");
        };
        assert!(none.moves.is_empty());
    }

    #[test]
    fn crossing_the_onion_table_names_only_the_retired_directories_it_found() {
        let moves = |planted: &[&str]| {
            let tree = Fake::default();
            tree.write(
                DECLARATION,
                "stack = \"rust\"\nareas = []\nui_design = \"none\"\nfiles = \"0.3.0\"\n",
            )
            .unwrap();
            for path in planted {
                tree.write(path, "").unwrap();
            }
            let Ok(Initialized::Upgraded(upgraded)) = init(&tree, &tree, None, None, "x", "0.4.0")
            else {
                panic!("upgraded");
            };
            upgraded.moves
        };
        // One directory: it alone is named, with its path from the root
        let one = moves(&["crates/utils/src/lib.rs"]);
        assert_eq!(one.len(), 3, "{one:#?}");
        assert!(one[2].contains("(crates/utils/)"), "{}", one[2]);
        assert!(!one[2].contains("handler"), "{}", one[2]);
        // None: the layers that stay move, and there is no old path to search for
        let none = moves(&[]);
        assert_eq!(none.len(), 1, "{none:#?}");
        assert!(none[0].contains("protocol.outbound"));
    }

    #[test]
    fn crossing_the_end_of_work_records_says_what_docs_work_is_now_and_moves_nothing() {
        let upgrade = |files: &str, running: &str, planted: &[&str]| {
            let tree = Fake::default();
            tree.write(
                DECLARATION,
                &format!("stack = \"none\"\nfiles = \"{files}\"\n"),
            )
            .unwrap();
            for path in planted {
                tree.write(path, "kept\n").unwrap();
            }
            let Ok(Initialized::Upgraded(upgraded)) = init(&tree, &tree, None, None, "x", running)
            else {
                panic!("upgraded");
            };
            assert!(upgraded.by_hand.is_empty());
            // Nothing in docs/work/ is moved, rewritten or taken out
            for path in planted {
                assert_eq!(tree.text(path).as_deref(), Some("kept\n"), "{path}");
            }
            upgraded.moves
        };
        let planted = [
            "docs/work/index.md",
            "docs/work/a.md",
            "docs/work/closed.md",
        ];
        // A project of before 1.0 with docs/work/ is told what it is now, in one line
        let said = upgrade("0.4.0", WORK_STOPPED, &planted);
        assert_eq!(said, [format!("docs/work/: {WORK_LEFT}")]);
        for word in ["index.md, closed.md or rules.md", "docs/index.md", "issues"] {
            assert!(WORK_LEFT.contains(word), "{word}");
        }
        // One without it has nothing to be told, and one already at the version was told then
        assert!(upgrade("0.4.0", WORK_STOPPED, &["docs/log.md"]).is_empty());
        assert!(upgrade(WORK_STOPPED, "1.0.0-rc.3", &planted).is_empty());
        assert!(upgrade(WORK_STOPPED, WORK_STOPPED, &planted).is_empty());
    }

    #[test]
    fn crossing_the_split_of_the_ui_says_what_to_declare_and_what_moves_once() {
        // A project of rc.2, which had no ui in its declaration, with `absent` and the files `planted`, upgraded to the
        // table that splits the UI: what it is told, and the ui the refresh added
        let moves = |stack: &str, absent: &str, planted: &[&str]| {
            let tree = Fake::default();
            let areas = if stack == "none" { "" } else { "areas = []\n" };
            tree.write(
                DECLARATION,
                &format!(
                    "stack = \"{stack}\"\n{areas}absent = [{absent}]\nfiles = \"1.0.0-rc.2\"\n"
                )
                .replace("absent = []\n", ""),
            )
            .unwrap();
            for path in planted {
                tree.write(path, "").unwrap();
            }
            let Ok(Initialized::Upgraded(upgraded)) =
                init(&tree, &tree, None, None, "x", PRESENTATION)
            else {
                panic!("upgraded");
            };
            assert!(upgraded.files_set && upgraded.by_hand.is_empty());
            // Said once: the next run does not cross it
            let Ok(Initialized::Upgraded(again)) =
                init(&tree, &tree, None, None, "x", PRESENTATION)
            else {
                panic!("upgraded");
            };
            assert!(again.moves.is_empty(), "{:#?}", again.moves);
            // It moves nothing and makes no layer
            assert_eq!(tree.found("presentation"), None);
            let declared = fields(&tree.text(DECLARATION).unwrap()).unwrap();
            (upgraded.moves, declared.ui)
        };
        let atomic = Some("atomic".to_string());
        let none = Some("none".to_string());
        // A project with screens keeps them: presentation is to be made, and the state of its pages moves there
        let (python, ui) = moves("python", "", &["ui/pages/__init__.py"]);
        assert_eq!(ui, atomic);
        assert_eq!(python.len(), 2, "{python:#?}");
        assert_eq!(python[0], PRESENTATION_ADDED);
        assert!(python[1].starts_with("ui/: ui imports neither application nor domain"));
        let (typescript, ui) = moves("typescript", "", &["src/ui/index.ts"]);
        assert_eq!(ui, atomic);
        assert!(typescript[1].starts_with("src/ui/: "), "{typescript:#?}");
        // presentation declared absent already is not asked for
        let (python, _) = moves("python", "\"presentation\"", &["ui/pages/__init__.py"]);
        assert_eq!(python.len(), 1, "{python:#?}");
        // One that declared ui absent has no screens: ui_design = "none" says so, and the entry in absent is to go
        assert_eq!(
            moves("python", "\"ui\"", &[]),
            (vec![UI_NONE.to_string()], none.clone())
        );
        // One without ui says nothing more
        assert_eq!(moves("typescript", "", &[]), (Vec::new(), none.clone()));
        assert_eq!(moves("rust", "", &[]), (Vec::new(), none));
        assert_eq!(moves("none", "", &[]), (Vec::new(), None));
    }

    #[test]
    fn crossing_the_lock_of_python_says_what_the_project_does_and_edits_no_file() {
        let moves = |stack: &str, planted: &[&str], running: &str| {
            let tree = Fake::default();
            let areas = if stack == "none" {
                ""
            } else {
                "areas = []\nui_design = \"none\"\n"
            };
            tree.write(
                DECLARATION,
                &format!("stack = \"{stack}\"\n{areas}files = \"2.0.0-rc.1\"\n"),
            )
            .unwrap();
            for path in planted {
                tree.write(path, "pinned\n").unwrap();
            }
            let Ok(Initialized::Upgraded(upgraded)) = init(&tree, &tree, None, None, "x", running)
            else {
                panic!("upgraded");
            };
            for path in planted {
                assert_eq!(tree.text(path).as_deref(), Some("pinned\n"), "{path}");
            }
            upgraded.moves
        };
        // A Python project with the requirements file of before is told of it, after the rule for the project
        let said = moves("python", &["requirements-dev.txt"], LOCKED);
        assert_eq!(said.len(), 2, "{said:#?}");
        assert_eq!(said[0], LOCKED_MOVES);
        assert_eq!(
            said[1],
            format!("requirements-dev.txt: {LOCKED_REQUIREMENTS}")
        );
        // One without it is told the first only, and another stack nothing
        assert_eq!(moves("python", &[], LOCKED), [LOCKED_MOVES]);
        assert!(moves("rust", &[], LOCKED).is_empty());
        assert!(moves("none", &[], LOCKED).is_empty());
        // Not before the version it comes with
        assert!(moves("python", &["requirements-dev.txt"], "2.0.0-rc.1").is_empty());
    }

    #[test]
    fn crossing_the_version_that_reads_the_records_more_strictly_says_what_a_knowledge_document_holds()
     {
        let declared = fields("stack = \"none\"\nareas = []\n").unwrap();
        let with_knowledge = Fake::new(&[("docs/knowledge/a.md", "")]);
        // A project that keeps knowledge documents is told, whatever its stack, and no document is read or changed
        assert_eq!(
            moves(&with_knowledge, &declared, "2.0.0-rc.2", STRICTER),
            [
                format!("docs/knowledge/: {DAYS_WRITTEN}"),
                format!("docs/knowledge/: {TEXTS_ON_ONE_LINE}"),
                format!("docs/knowledge/: {INDEX_SPELLED}"),
                format!("docs/knowledge/: {RESOLUTION_FIRST}")
            ]
        );
        assert_eq!(
            with_knowledge.text("docs/knowledge/a.md").as_deref(),
            Some("")
        );
        // One without the directory has no day to write, and an upgrade that does not cross the version says nothing
        assert!(moves(&Fake::default(), &declared, "2.0.0-rc.2", STRICTER).is_empty());
        assert!(moves(&with_knowledge, &declared, "2.0.0-rc.1", "2.0.0-rc.2").is_empty());
        assert_eq!(
            moves(&with_knowledge, &declared, STRICTER, "2.0.0"),
            [
                format!("docs/knowledge/: {KNOWLEDGE_RC4}"),
                format!("docs/: {ENCODED_HASH}"),
                format!("docs/: {COMMENTS_AS_GITHUB}")
            ]
        );
        // A release that follows the candidates crosses it too, and the next versions that read them otherwise
        assert_eq!(moves(&with_knowledge, &declared, "1.0.0", "2.0.0").len(), 7);
    }

    #[test]
    fn crossing_the_version_that_fails_a_day_of_verified_to_come_says_so_to_a_project_with_knowledge()
     {
        let declared = fields("stack = \"none\"\nareas = []\n").unwrap();
        let said = |tree: &Fake, from: &str, running: &str| -> Vec<String> {
            moves(tree, &declared, from, running)
                .into_iter()
                .filter(|line| line.starts_with("docs/knowledge/: "))
                .collect()
        };
        let with_knowledge = Fake::new(&[("docs/knowledge/a.md", "")]);
        assert_eq!(
            said(&with_knowledge, STRICTER, STRICTER_RC4),
            [format!("docs/knowledge/: {KNOWLEDGE_RC4}")]
        );
        // Records with no knowledge document have neither to fix; and an upgrade that does not cross it says nothing
        let with_log = Fake::new(&[("docs/log.md", "")]);
        assert!(said(&with_log, STRICTER, STRICTER_RC4).is_empty());
        assert!(said(&with_knowledge, STRICTER_RC4, "2.0.0").is_empty());
        for word in ["verified", "stale_after", "follows", "directory", "clock"] {
            assert!(KNOWLEDGE_RC4.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_cuts_a_link_before_decoding_it_says_so_to_a_project_with_records()
    {
        let declared = fields("stack = \"none\"\nareas = []\n").unwrap();
        let with_log = Fake::new(&[("docs/log.md", "")]);
        assert_eq!(
            moves(&with_log, &declared, STRICTER, STRICTER_RC4),
            [format!("docs/: {ENCODED_HASH}")]
        );
        // No records, no link to read; and an upgrade that does not cross the version says nothing
        assert!(moves(&Fake::default(), &declared, STRICTER, STRICTER_RC4).is_empty());
        assert!(
            !moves(&with_log, &declared, STRICTER_RC4, "2.0.0")
                .contains(&format!("docs/: {ENCODED_HASH}"))
        );
    }

    #[test]
    fn crossing_the_version_that_reads_the_code_more_strictly_says_that_the_package_file_of_a_unit_is_judged()
     {
        // What is said of the unit's package file alone: the rule of the raw types is said to every project with code
        let units = |declared: &Fields, from: &str, running: &str| -> Vec<String> {
            moves(&Fake::default(), declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("units: "))
                .collect()
        };
        let unit = "\n[[unit]]\nname = \"shop\"\npath = \"shop\"\n";
        let python = fields(&format!("stack = \"python\"\nareas = []\n{unit}")).unwrap();
        assert_eq!(
            units(&python, "2.0.0-rc.2", STRICTER),
            [format!("units: {PACKAGE_FILE_JUDGED}")]
        );
        // A project with no unit has no package file of one, and no other stack has such a file
        let whole = fields("stack = \"python\"\nareas = []\n").unwrap();
        assert!(units(&whole, "2.0.0-rc.2", STRICTER).is_empty());
        let typescript = fields(&format!("stack = \"typescript\"\nareas = []\n{unit}")).unwrap();
        assert!(units(&typescript, "2.0.0-rc.2", STRICTER).is_empty());
        assert!(units(&python, STRICTER, "2.0.0").is_empty());
    }

    #[test]
    fn crossing_the_version_that_reads_the_code_more_strictly_says_that_aliases_are_read_to_typescript_alone()
     {
        let aliases = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("aliases: "))
                .collect()
        };
        let typescript = "stack = \"typescript\"\nareas = []\n";
        assert_eq!(
            aliases(typescript, "2.0.0-rc.2", STRICTER),
            [format!("aliases: {ALIASES_READ}")]
        );
        assert!(aliases(typescript, STRICTER, "2.0.0").is_empty());
        // A part of TypeScript beside one of Python is told too
        let parted = "areas = []\n\n[[part]]\nroot = \"web\"\nstack = \"typescript\"\n\n[[part]]\nroot = \"api\"\nstack = \"python\"\n";
        assert_eq!(aliases(parted, "2.0.0-rc.2", STRICTER).len(), 1);
        for other in ["python", "rust", "none"] {
            assert!(
                aliases(
                    &format!("stack = \"{other}\"\nareas = []\n"),
                    "2.0.0-rc.2",
                    STRICTER
                )
                .is_empty(),
                "{other}"
            );
        }
    }

    #[test]
    fn crossing_the_version_that_reads_the_code_more_strictly_says_that_the_own_name_is_judged_to_python_and_typescript()
     {
        let own = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("own name: "))
                .collect()
        };
        for stack in ["python", "typescript"] {
            let declaration = format!("stack = \"{stack}\"\nareas = []\n");
            assert_eq!(
                own(&declaration, "2.0.0-rc.2", STRICTER),
                [format!("own name: {OWN_NAME_JUDGED}")],
                "{stack}"
            );
            assert!(own(&declaration, STRICTER, "2.0.0").is_empty(), "{stack}");
        }
        // Once for a repository of parts, whatever their stacks
        let parted = "areas = []\n\n[[part]]\nroot = \"web\"\nstack = \"typescript\"\n\n[[part]]\nroot = \"api\"\nstack = \"python\"\n";
        assert_eq!(own(parted, "2.0.0-rc.2", STRICTER).len(), 1);
        for other in ["rust", "none"] {
            assert!(
                own(
                    &format!("stack = \"{other}\"\nareas = []\n"),
                    "2.0.0-rc.2",
                    STRICTER
                )
                .is_empty(),
                "{other}"
            );
        }
    }

    #[test]
    fn crossing_the_version_that_reads_the_code_more_strictly_says_that_nested_crates_are_read_to_rust_alone()
     {
        let nested = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("nested crates: "))
                .collect()
        };
        let rust = "stack = \"rust\"\nareas = []\n";
        assert_eq!(
            nested(rust, "2.0.0-rc.2", STRICTER),
            [format!("nested crates: {NESTED_CRATES_READ}")]
        );
        // With the comments of the root package's `src/`, said to the same projects
        let declared = fields(rust).unwrap();
        let said = moves(&Fake::default(), &declared, "2.0.0-rc.2", STRICTER);
        assert!(said.contains(&format!("src/: {ENTRY_COMMENTS_READ}")));
        let declared = fields("stack = \"typescript\"\nareas = []\n").unwrap();
        let said = moves(&Fake::default(), &declared, "2.0.0-rc.2", STRICTER);
        assert!(!said.iter().any(|line| line.starts_with("src/: ")));
        assert!(nested(rust, STRICTER, "2.0.0").is_empty());
        // A Rust part beside one of TypeScript is told too
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"rust\"\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\n";
        assert_eq!(nested(parted, "2.0.0-rc.2", STRICTER).len(), 1);
        for other in ["python", "typescript", "none"] {
            assert!(
                nested(
                    &format!("stack = \"{other}\"\nareas = []\n"),
                    "2.0.0-rc.2",
                    STRICTER
                )
                .is_empty(),
                "{other}"
            );
        }
    }

    #[test]
    fn crossing_the_version_that_reads_the_comments_more_strictly_says_ignore_errors_to_python_alone()
     {
        let comments = |stack: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(&format!("stack = \"{stack}\"\nareas = []\n")).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("comments: "))
                .collect()
        };
        assert_eq!(
            comments("python", "2.0.0-rc.2", STRICTER),
            [format!("comments: {IGNORE_AFTER_OPTION}")]
        );
        assert!(comments("python", STRICTER, "2.0.0").is_empty());
        for other in ["typescript", "rust", "none"] {
            assert!(
                comments(other, "2.0.0-rc.2", STRICTER).is_empty(),
                "{other}"
            );
        }
    }

    #[test]
    fn crossing_the_version_that_judges_raw_types_says_so_to_a_project_with_code_and_to_no_other() {
        // And that an import of code no check reads fails, and an import of a file of a layer that no check reads,
        // said to the same projects
        let said = [
            format!("protocol: {RAW_TYPES_FAIL}"),
            format!("layers: {UNREAD_FAILS}"),
            format!("layers: {UNSEEN_FAILS}"),
        ];
        for stack in ["python", "typescript", "rust"] {
            let declared = fields(&format!("stack = \"{stack}\"\nareas = []\n")).unwrap();
            // What is said of the aliases of TypeScript alone, and of the own name of Python and TypeScript, are the
            // tests above
            let moved: Vec<String> = moves(&Fake::default(), &declared, "2.0.0-rc.2", STRICTER)
                .into_iter()
                .filter(|line| {
                    ![
                        "aliases: ",
                        "own name: ",
                        "nested crates: ",
                        "comments: ",
                        "src/: ",
                    ]
                    .iter()
                    .any(|start| line.starts_with(start))
                })
                .collect();
            assert_eq!(moved, said, "{stack}");
            // Said once: not by an upgrade that starts at the version or after it, which says what the next one asks
            let mut next = vec![format!("nesting: {NESTING_FAILS}")];
            if stack == "typescript" {
                next.push(format!("subpath imports: {SUBPATH_IMPORTS}"));
                next.push(format!("import.meta.glob: {GLOB_IMPORTS}"));
                next.push(format!("raw html: {RAW_HTML_CALLS}"));
                next.push(format!("typescript imports: {TYPESCRIPT_IMPORTS_RC5}"));
            }
            if stack == "python" {
                next.push(format!("entry file: {PYTHON_ENTRY_IMPORTED}"));
                next.push(format!("validated types: {VALIDATED_TYPES_FAIL}"));
                next.push(format!("processes: {PROCESSES_FAIL}"));
            }
            next.push(format!("copies: {COPIES_FAIL}"));
            if stack == "rust" {
                next.push(format!("unsafe: {UNSAFE_SAID}"));
                next.push(format!("rust: {RUST_RC4}"));
                next.push(format!("rust: {RUST_RC5}"));
            }
            if stack == "python" {
                next.push(format!("python imports: {PYTHON_LOOKUP}"));
            }
            assert_eq!(
                moves(&Fake::default(), &declared, STRICTER, "2.0.0"),
                next,
                "{stack}"
            );
            assert!(moves(&Fake::default(), &declared, "2.0.0-rc.2", "2.0.0-rc.2").is_empty());
        }
        // A repository of records only has no protocol layer, and a declaration with no stack says nothing
        let records = fields("stack = \"none\"\nareas = []\n").unwrap();
        assert!(moves(&Fake::default(), &records, "2.0.0-rc.2", STRICTER).is_empty());
        let unnamed = fields("areas = []\n").unwrap();
        assert!(moves(&Fake::default(), &unnamed, "2.0.0-rc.2", STRICTER).is_empty());
        for word in ["approve", "baseline", "raw_types", "any value"] {
            assert!(RAW_TYPES_FAIL.contains(word), "{word}");
        }
        for word in ["gitignore", "starts with a dot", "unchecked", "track"] {
            assert!(UNSEEN_FAILS.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_judges_nesting_says_so_to_a_project_with_code_and_to_no_other() {
        let nesting = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("nesting: "))
                .collect()
        };
        for stack in ["python", "typescript", "rust"] {
            let declaration = format!("stack = \"{stack}\"\nareas = []\n");
            assert_eq!(
                nesting(&declaration, STRICTER, STRICTER_RC4),
                [format!("nesting: {NESTING_FAILS}")],
                "{stack}"
            );
            assert!(nesting(&declaration, STRICTER_RC4, "2.0.0").is_empty());
        }
        assert!(nesting("stack = \"none\"\nareas = []\n", STRICTER, STRICTER_RC4).is_empty());
        assert!(nesting("areas = []\n", STRICTER, STRICTER_RC4).is_empty());
        assert!(NESTING_FAILS.contains(&format!("{} levels", domain::nesting::LIMIT)));
    }

    #[test]
    fn crossing_the_version_that_resolves_subpath_imports_says_so_to_typescript_alone() {
        let subpath = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("subpath imports: "))
                .collect()
        };
        let typescript = "stack = \"typescript\"\nareas = []\n";
        assert_eq!(
            subpath(typescript, STRICTER, STRICTER_RC4),
            [format!("subpath imports: {SUBPATH_IMPORTS}")]
        );
        assert!(subpath(typescript, STRICTER_RC4, "2.0.0").is_empty());
        // A TypeScript part beside one of Python is told too, once
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"python\"\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\n";
        assert_eq!(subpath(parted, STRICTER, STRICTER_RC4).len(), 1);
        for other in ["python", "rust", "none"] {
            assert!(
                subpath(
                    &format!("stack = \"{other}\"\nareas = []\n"),
                    STRICTER,
                    STRICTER_RC4
                )
                .is_empty(),
                "{other}"
            );
        }
    }

    #[test]
    fn crossing_the_version_that_fails_the_calls_that_write_html_says_so_to_typescript_alone() {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("raw html: "))
                .collect()
        };
        let typescript = "stack = \"typescript\"\nareas = []\n";
        assert_eq!(
            said(typescript, STRICTER_RC4, STRICTER_RC5),
            [format!("raw html: {RAW_HTML_CALLS}")]
        );
        assert!(said(typescript, STRICTER_RC5, "2.0.0").is_empty());
        assert!(said(typescript, STRICTER, STRICTER_RC4).is_empty());
        for other in ["python", "rust", "none"] {
            let declaration = format!("stack = \"{other}\"\nareas = []\n");
            assert!(
                said(&declaration, STRICTER_RC4, STRICTER_RC5).is_empty(),
                "{other}"
            );
        }
        for word in ["setAttribute", "execCommand", "raw_html", "the person"] {
            assert!(RAW_HTML_CALLS.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_fails_processes_template_names_and_absent_imports_says_each_where_it_applies()
     {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter_map(|said| {
                    let start = said.split(':').next().unwrap().to_string();
                    ["processes", "template names", "absent"]
                        .contains(&start.as_str())
                        .then_some(start)
                })
                .collect()
        };
        let of = |declaration: &str| said(declaration, STRICTER_RC4, STRICTER_RC5);
        assert_eq!(of("stack = \"python\"\nareas = []\n"), ["processes"]);
        assert_eq!(
            of("stack = \"python\"\nui_design = \"atomic\"\nabsent = [\"presentation\"]\n"),
            ["processes", "template names", "absent"]
        );
        assert_eq!(
            of("stack = \"typescript\"\nui_design = \"atomic\"\nabsent = []\n"),
            Vec::<String>::new()
        );
        for stack in ["typescript", "rust"] {
            let declaration = format!("stack = \"{stack}\"\nabsent = [\"domain\"]\n");
            assert_eq!(of(&declaration), ["absent"], "{stack}");
        }
        // What a unit declares absent, and a part's unit, is absent too
        let unit = "stack = \"rust\"\n\n[[unit]]\nname = \"a\"\nabsent = [\"domain\"]\n";
        assert_eq!(of(unit), ["absent"]);
        let part = "[[part]]\nroot = \"ui\"\nstack = \"typescript\"\n\n[[part.unit]]\nname = \"a\"\n\
                    absent = [\"domain\"]\n";
        assert_eq!(of(part), ["absent"]);
        // A unit whose list is empty declares nothing absent
        let none = "stack = \"rust\"\n\n[[unit]]\nname = \"a\"\nabsent = []\n";
        assert!(of(none).is_empty());
        assert!(of("stack = \"none\"\nareas = []\n").is_empty());
        let all = "stack = \"python\"\nui_design = \"atomic\"\nabsent = [\"presentation\"]\n";
        assert!(said(all, STRICTER_RC5, "2.0.0").is_empty());
        assert!(said(all, STRICTER, STRICTER_RC4).is_empty());
    }

    #[test]
    fn crossing_the_version_that_fails_a_copy_says_so_once_to_every_project_with_code() {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("copies: "))
                .collect()
        };
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"rust\"\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\n";
        for declaration in [
            "stack = \"python\"\nareas = []\n",
            "stack = \"typescript\"\nareas = []\n",
            "stack = \"rust\"\nareas = []\n",
            parted,
        ] {
            assert_eq!(
                said(declaration, STRICTER_RC4, STRICTER_RC5),
                [format!("copies: {COPIES_FAIL}")],
                "{declaration}"
            );
            assert!(said(declaration, STRICTER_RC5, "2.0.0").is_empty());
            assert!(said(declaration, STRICTER, STRICTER_RC4).is_empty());
        }
        let records = "stack = \"none\"\nareas = []\n";
        assert!(said(records, STRICTER_RC4, STRICTER_RC5).is_empty());
        for word in ["shared unit", "argument", "in other words", "baseline"] {
            assert!(COPIES_FAIL.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_reads_comments_as_github_does_says_so_to_a_project_that_keeps_records()
     {
        let line = format!("docs/: {COMMENTS_AS_GITHUB}");
        let records = Fake::new(&[("docs/log.md", "")]);
        let said = |tree: &Fake, stack: &str, from: &str, running: &str| -> bool {
            let declared = fields(&format!("stack = \"{stack}\"\nareas = []\n")).unwrap();
            moves(tree, &declared, from, running).contains(&line)
        };
        for stack in ["python", "typescript", "rust", "none"] {
            // Once: by the upgrade that crosses the version, and not by one that starts at it or ends before it
            assert!(said(&records, stack, STRICTER_RC4, STRICTER_RC5), "{stack}");
            assert!(!said(&records, stack, STRICTER_RC5, "2.0.0"), "{stack}");
            assert!(!said(&records, stack, STRICTER, STRICTER_RC4), "{stack}");
            assert!(
                !said(&Fake::default(), stack, STRICTER_RC4, STRICTER_RC5),
                "{stack}"
            );
        }
        for word in [
            "inline code",
            "list item",
            "<div>",
            "hides",
            "close it",
            "rotproof check",
        ] {
            assert!(COMMENTS_AS_GITHUB.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_judges_what_a_port_takes_says_so_to_python_alone() {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("validated types: "))
                .collect()
        };
        let python = "stack = \"python\"\nareas = []\n";
        assert_eq!(
            said(python, STRICTER_RC4, STRICTER_RC5),
            [format!("validated types: {VALIDATED_TYPES_FAIL}")]
        );
        assert!(said(python, STRICTER_RC5, "2.0.0").is_empty());
        // A Python part beside one of TypeScript is told too, once
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"typescript\"\n\n[[part]]\nroot = \"api\"\nstack = \"python\"\n";
        assert_eq!(said(parted, STRICTER_RC4, STRICTER_RC5).len(), 1);
        for other in ["typescript", "rust", "none"] {
            let declaration = format!("stack = \"{other}\"\nareas = []\n");
            assert!(
                said(&declaration, STRICTER_RC4, STRICTER_RC5).is_empty(),
                "{other}"
            );
        }
        for word in ["validated_types", "Ask the person", "baseline", "Callable"] {
            assert!(VALIDATED_TYPES_FAIL.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_reads_the_innermost_root_says_so_to_a_project_that_declares_units()
    {
        let line = format!("unit roots: {ROOT_INNERMOST}");
        let said = |declaration: &str, from: &str, running: &str| -> bool {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running).contains(&line)
        };
        let unit = "\n[[unit]]\nname = \"billing\"\npath = \"billing\"\n";
        for stack in ["python", "typescript", "rust"] {
            let plain = format!("stack = \"{stack}\"\nareas = []\n");
            let declaration = format!("{plain}{unit}");
            assert!(said(&declaration, STRICTER_RC4, STRICTER_RC5), "{stack}");
            assert!(!said(&declaration, STRICTER_RC5, "2.0.0"), "{stack}");
            // A project that declares no unit has no root of a unit
            assert!(!said(&plain, STRICTER_RC4, STRICTER_RC5), "{stack}");
        }
        for word in ["root", "rotproof check", "move its path"] {
            assert!(ROOT_INNERMOST.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_reads_the_globs_of_vite_says_so_to_typescript_alone() {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("import.meta.glob: "))
                .collect()
        };
        let typescript = "stack = \"typescript\"\nareas = []\n";
        assert_eq!(
            said(typescript, STRICTER, STRICTER_RC4),
            [format!("import.meta.glob: {GLOB_IMPORTS}")]
        );
        assert!(said(typescript, STRICTER_RC4, "2.0.0").is_empty());
        for other in ["python", "rust", "none"] {
            let declaration = format!("stack = \"{other}\"\nareas = []\n");
            assert!(
                said(&declaration, STRICTER, STRICTER_RC4).is_empty(),
                "{other}"
            );
        }
    }

    #[test]
    fn crossing_the_version_that_reads_a_slash_of_a_glob_from_the_root_of_the_part_says_so_to_a_typescript_part()
     {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("import.meta.glob in a part: "))
                .collect()
        };
        let line = [format!("import.meta.glob in a part: {GLOB_PART_ROOT}")];
        // A TypeScript part below the root, beside one of Python or not, is told once
        let parted = |first: &str, second: &str| {
            format!(
                "areas = []\n\n[[part]]\nroot = \"{first}\"\nstack = \"typescript\"\n\n\
                 [[part]]\nroot = \"{second}\"\nstack = \"typescript\"\n"
            )
        };
        assert_eq!(said(&parted("ui", "web"), STRICTER, STRICTER_RC4), line);
        assert_eq!(said(&parted(".", "web"), STRICTER, STRICTER_RC4), line);
        let beside = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"python\"\n\n\
                      [[part]]\nroot = \"ui\"\nstack = \"typescript\"\n";
        assert_eq!(said(beside, STRICTER, STRICTER_RC4), line);
        // Said once, not by an upgrade that starts at the version or after it
        assert!(said(&parted("ui", "web"), STRICTER_RC4, "2.0.0").is_empty());
        // A project of one stack and a part at the root read `/` from the root of the repository, as before; a part
        // of another stack is no TypeScript
        let one = "stack = \"typescript\"\nareas = []\n";
        assert!(said(one, STRICTER, STRICTER_RC4).is_empty());
        let at_root = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"typescript\"\n";
        assert!(said(at_root, STRICTER, STRICTER_RC4).is_empty());
        let others = "areas = []\n\n[[part]]\nroot = \"ui\"\nstack = \"python\"\n\n\
                      [[part]]\nroot = \"web\"\nstack = \"rust\"\n";
        assert!(said(others, STRICTER, STRICTER_RC4).is_empty());
        // It names what changes and how to write it
        for word in ["part", "root of the repository", "(./ or ../)"] {
            assert!(GLOB_PART_ROOT.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_judges_more_typescript_imports_says_which_in_one_line_to_typescript_alone()
     {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("typescript imports: "))
                .collect()
        };
        let typescript = "stack = \"typescript\"\nareas = []\n";
        assert_eq!(
            said(typescript, STRICTER_RC4, STRICTER_RC5),
            [format!("typescript imports: {TYPESCRIPT_IMPORTS_RC5}")]
        );
        assert!(said(typescript, STRICTER_RC5, "2.0.0").is_empty());
        assert!(said(typescript, STRICTER, STRICTER_RC4).is_empty());
        for other in ["python", "rust", "none"] {
            let declaration = format!("stack = \"{other}\"\nareas = []\n");
            assert!(
                said(&declaration, STRICTER_RC4, STRICTER_RC5).is_empty(),
                "{other}"
            );
        }
        for word in [
            "cast",
            "globalThis.require",
            "compilerOptions.paths",
            "#name",
            "entry file",
            "?worker",
            "?url",
        ] {
            assert!(TYPESCRIPT_IMPORTS_RC5.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_fails_an_unexported_subpath_of_another_part_says_so_where_a_part_has_such_a_package()
     {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("packages of a part: "))
                .collect()
        };
        let part = |root: &str, stack: &str| {
            format!("\n[[part]]\nroot = \"{root}\"\nstack = \"{stack}\"\n")
        };
        let unit = "\n[[part.unit]]\nname = \"kit\"\npath = \"admin/kit\"\nroot = \"admin/kit\"\n";
        let both = |first: &str, second: &str| {
            format!(
                "areas = []\n{}{}{unit}",
                part("web", first),
                part("admin", second)
            )
        };
        let typescript = both("typescript", "typescript");
        assert_eq!(
            said(&typescript, STRICTER_RC4, STRICTER_RC5),
            [format!("packages of a part: {UNEXPORTED_OF_A_PART}")]
        );
        assert!(said(&typescript, STRICTER, STRICTER_RC4).is_empty());
        assert!(said(&typescript, STRICTER_RC5, "2.0.0").is_empty());
        // Parts of two stacks, one part alone and parts with no unit have no such package
        for declaration in [
            both("python", "typescript"),
            both("python", "python"),
            format!("areas = []\n{}{unit}", part("admin", "typescript")),
            format!(
                "areas = []\n{}{}",
                part("web", "typescript"),
                part("admin", "typescript")
            ),
        ] {
            assert!(
                said(&declaration, STRICTER_RC4, STRICTER_RC5).is_empty(),
                "{declaration}"
            );
        }
    }

    #[test]
    fn crossing_the_version_that_fails_an_import_of_an_entry_file_says_so_to_python_alone_in_a_line_of_its_own()
     {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("entry file: "))
                .collect()
        };
        let python = "stack = \"python\"\nareas = []\n";
        assert_eq!(
            said(python, STRICTER_RC4, STRICTER_RC5),
            [format!("entry file: {PYTHON_ENTRY_IMPORTED}")]
        );
        assert!(said(python, STRICTER_RC5, "2.0.0").is_empty());
        assert!(said(python, STRICTER, STRICTER_RC4).is_empty());
        for other in ["typescript", "rust", "none"] {
            let declaration = format!("stack = \"{other}\"\nareas = []\n");
            assert!(
                said(&declaration, STRICTER_RC4, STRICTER_RC5).is_empty(),
                "{other}"
            );
        }
        // One Python part among parts of other stacks is told all the same
        let mixed = "areas = []\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\n\n\
                     [[part]]\nroot = \"api\"\nstack = \"python\"\n";
        assert_eq!(
            said(mixed, STRICTER_RC4, STRICTER_RC5),
            [format!("entry file: {PYTHON_ENTRY_IMPORTED}")]
        );
        for word in ["__main__.py", "entry of a unit", "import __main__"] {
            assert!(PYTHON_ENTRY_IMPORTED.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_reads_a_slash_of_an_import_from_the_root_of_the_part_says_so_to_a_typescript_part()
     {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("imports in a part: "))
                .collect()
        };
        let part = |root: &str, stack: &str| {
            format!("areas = []\n\n[[part]]\nroot = \"{root}\"\nstack = \"{stack}\"\n")
        };
        let ui = part("ui", "typescript");
        assert_eq!(
            said(&ui, STRICTER_RC4, STRICTER_RC5),
            [format!("imports in a part: {IMPORT_PART_ROOT}")]
        );
        // Said once, not by an upgrade that ends before the version or starts at it
        assert!(said(&ui, STRICTER, STRICTER_RC4).is_empty());
        assert!(said(&ui, STRICTER_RC5, "2.0.0").is_empty());
        // Where the root of the project is the root of the repository, nothing changes, and no other stack writes `/`
        for declaration in [
            "stack = \"typescript\"\nareas = []\n".to_string(),
            part(".", "typescript"),
            part("ui", "python"),
        ] {
            assert!(
                said(&declaration, STRICTER_RC4, STRICTER_RC5).is_empty(),
                "{declaration}"
            );
        }
    }

    #[test]
    fn crossing_the_version_that_reads_the_reasons_of_unsafe_says_so_to_rust_alone() {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("unsafe: "))
                .collect()
        };
        let rust = "stack = \"rust\"\nareas = []\n";
        assert_eq!(
            said(rust, STRICTER, STRICTER_RC4),
            [format!("unsafe: {UNSAFE_SAID}")]
        );
        assert!(said(rust, STRICTER_RC4, "2.0.0").is_empty());
        // A Rust part beside one of TypeScript is told too, once
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"rust\"\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\n";
        assert_eq!(said(parted, STRICTER, STRICTER_RC4).len(), 1);
        for other in ["python", "typescript", "none"] {
            assert!(
                said(
                    &format!("stack = \"{other}\"\nareas = []\n"),
                    STRICTER,
                    STRICTER_RC4
                )
                .is_empty(),
                "{other}"
            );
        }
    }

    #[test]
    fn crossing_the_version_that_reads_the_any_of_core_and_extern_crate_self_says_so_to_rust_alone()
    {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("rust: "))
                .collect()
        };
        let rust = "stack = \"rust\"\nareas = []\n";
        assert_eq!(
            said(rust, STRICTER, STRICTER_RC4),
            [format!("rust: {RUST_RC4}")]
        );
        // The next version that reads Rust closer says its own, and an upgrade that starts at it says nothing
        assert_eq!(
            said(rust, STRICTER_RC4, STRICTER_RC5),
            [format!("rust: {RUST_RC5}")]
        );
        assert_eq!(said(rust, STRICTER, STRICTER_RC5).len(), 2);
        assert!(said(rust, STRICTER_RC5, "2.0.0").is_empty());
        // A Rust part beside one of Python is told too, once
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"python\"\n\n[[part]]\nroot = \"cli\"\nstack = \"rust\"\n";
        assert_eq!(said(parted, STRICTER, STRICTER_RC4).len(), 1);
        for other in ["python", "typescript", "none"] {
            assert!(
                said(
                    &format!("stack = \"{other}\"\nareas = []\n"),
                    STRICTER,
                    STRICTER_RC4
                )
                .is_empty(),
                "{other}"
            );
        }
        for word in ["core::any::Any", "extern crate self"] {
            assert!(RUST_RC4.contains(word), "{word}");
        }
        for word in [
            "#![cfg(test)]",
            "#[cfg(test)]",
            "extern crate self as domain",
            "self::p::outbound::Port",
            "r#env",
            "associated type",
            "bound in a function",
        ] {
            assert!(RUST_RC5.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_looks_python_modules_up_one_way_says_so_to_python_alone() {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("python imports: "))
                .collect()
        };
        let python = "stack = \"python\"\nareas = []\n";
        assert_eq!(
            said(python, STRICTER, STRICTER_RC4),
            [format!("python imports: {PYTHON_LOOKUP}")]
        );
        assert!(said(python, STRICTER_RC4, "2.0.0").is_empty());
        // A Python part beside one of TypeScript is told too, once
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"python\"\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\n";
        assert_eq!(said(parted, STRICTER, STRICTER_RC4).len(), 1);
        for other in ["typescript", "rust", "none"] {
            assert!(
                said(
                    &format!("stack = \"{other}\"\nareas = []\n"),
                    STRICTER,
                    STRICTER_RC4
                )
                .is_empty(),
                "{other}"
            );
        }
    }
    #[test]
    fn crossing_the_version_that_looks_no_name_up_in_another_units_directory_says_so_to_python_with_units()
     {
        let said = |declaration: &str, from: &str, running: &str| -> Vec<String> {
            let declared = fields(declaration).unwrap();
            moves(&Fake::default(), &declared, from, running)
                .into_iter()
                .filter(|said| said.starts_with("python units: "))
                .collect()
        };
        let units =
            "stack = \"python\"\nareas = []\n\n[[unit]]\nname = \"billing\"\npath = \"billing\"\n";
        assert_eq!(
            said(units, STRICTER, STRICTER_RC4),
            [format!("python units: {PYTHON_OTHER_UNITS}")]
        );
        assert!(said(units, STRICTER_RC4, "2.0.0").is_empty());
        // A project with no unit has no other unit's directory: it is told what the lookup asks, not this
        assert!(said("stack = \"python\"\nareas = []\n", STRICTER, STRICTER_RC4).is_empty());
        // A Python part with units beside one of TypeScript is told once; a part without units is not told
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"python\"\n\n[[part.unit]]\nname = \"billing\"\n\
                      path = \"billing\"\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\n";
        assert_eq!(said(parted, STRICTER, STRICTER_RC4).len(), 1);
        let bare = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"python\"\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\n";
        assert!(said(bare, STRICTER, STRICTER_RC4).is_empty());
        for other in ["typescript", "rust"] {
            assert!(
                said(
                    &format!(
                        "stack = \"{other}\"\nareas = []\n\n[[unit]]\nname = \"a\"\npath = \"a\"\n"
                    ),
                    STRICTER,
                    STRICTER_RC4
                )
                .is_empty(),
                "{other}"
            );
        }
        for word in ["celery", "manifest", "rotproof check"] {
            assert!(PYTHON_OTHER_UNITS.contains(word), "{word}");
        }
    }

    #[test]
    fn crossing_the_version_that_follows_links_says_so_to_a_tree_that_holds_one_and_to_no_other() {
        let declared = fields("stack = \"none\"\nareas = []\n").unwrap();
        let said = [format!("links: {LINKS_FOLLOWED}")];
        // A link the walk follows, and one it leaves out: either is a link
        let followed = Fake::default();
        followed.link("domain/lib", None);
        assert_eq!(moves(&followed, &declared, "2.0.0-rc.2", STRICTER), said);
        let left_out = Fake::default();
        left_out.link("domain/gone.py", Some("leads to nothing"));
        assert_eq!(moves(&left_out, &declared, "2.0.0-rc.2", STRICTER), said);
        // A tree with no link is told nothing, and neither is an upgrade that does not cross the version
        assert!(moves(&Fake::default(), &declared, "2.0.0-rc.2", STRICTER).is_empty());
        assert!(moves(&followed, &declared, STRICTER_RC5, "2.0.0").is_empty());
    }

    #[test]
    fn crossing_the_version_that_writes_nothing_out_of_the_root_says_so_to_a_tree_that_holds_a_link()
     {
        let declared = fields("stack = \"none\"\nareas = []\n").unwrap();
        let said = |tree: &Fake, from: &str, running: &str| -> Vec<String> {
            moves(tree, &declared, from, running)
                .into_iter()
                .filter(|line| line.starts_with("links out of the root: "))
                .collect()
        };
        let linked = Fake::default();
        linked.link("docs", None);
        assert_eq!(
            said(&linked, STRICTER, STRICTER_RC4),
            [format!("links out of the root: {LINKS_OUT}")]
        );
        // Once, and not to a tree with no link
        assert!(said(&linked, STRICTER_RC4, "2.0.0").is_empty());
        assert!(said(&Fake::default(), STRICTER, STRICTER_RC4).is_empty());
    }

    #[test]
    fn crossing_the_version_that_judges_links_on_windows_anew_says_so_to_a_tree_that_holds_a_link()
    {
        let declared = fields("stack = \"none\"\nareas = []\n").unwrap();
        let linked = Fake::default();
        linked.link("docs", None);
        assert_eq!(
            moves(&linked, &declared, STRICTER_RC4, STRICTER_RC5),
            [format!("links on Windows: {LINKS_ON_WINDOWS}")]
        );
        // Once, and not to a tree with no link
        assert!(moves(&linked, &declared, STRICTER_RC5, "2.0.0").is_empty());
        assert!(moves(&Fake::default(), &declared, STRICTER_RC4, STRICTER_RC5).is_empty());
    }

    #[test]
    fn crossing_the_version_that_fails_a_left_over_page_on_the_layers_says_so_to_records_only_that_hold_it()
     {
        let said =
            |declaration: &str, planted: &[&str], from: &str, running: &str| -> Vec<String> {
                let declared = fields(declaration).unwrap();
                let tree = Fake::default();
                for path in planted {
                    tree.write(path, "old\n").unwrap();
                }
                moves(&tree, &declared, from, running)
                    .into_iter()
                    .filter(|line| line.starts_with(".rotproof/layers.md: "))
                    .collect()
            };
        let records = "stack = \"none\"\nareas = []\n";
        let page = [".rotproof/layers.md"];
        assert_eq!(
            said(records, &page, STRICTER, STRICTER_RC4),
            [format!(".rotproof/layers.md: {LAYERS_PAGE_LEFT}")]
        );
        // Said once, and not to a project that has no page to take away
        assert!(said(records, &page, STRICTER_RC4, "2.0.0").is_empty());
        assert!(said(records, &[], STRICTER, STRICTER_RC4).is_empty());
        // A project with layers keeps its page
        for stack in ["python", "typescript", "rust"] {
            let declaration = format!("stack = \"{stack}\"\nareas = []\n");
            assert!(
                said(&declaration, &page, STRICTER, STRICTER_RC4).is_empty(),
                "{stack}"
            );
        }
        let parted = "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"rust\"\n";
        assert!(said(parted, &page, STRICTER, STRICTER_RC4).is_empty());
        for word in ["rotproof check", "rotproof create", "removed"] {
            assert!(LAYERS_PAGE_LEFT.contains(word), "{word}");
        }
    }

    #[test]
    fn an_upgrade_across_that_version_removes_the_page_that_is_left_over_in_records_only() {
        let tree = Fake::new(&[
            (
                DECLARATION,
                "stack = \"none\"\nareas = []\nfiles = \"2.0.0-rc.3\"\n",
            ),
            (".rotproof/layers.md", "old\n"),
        ]);
        let Ok(Initialized::Upgraded(upgraded)) = init(&tree, &tree, None, None, "x", STRICTER_RC4)
        else {
            panic!("upgraded");
        };
        assert_eq!(
            upgraded.moves,
            [format!(".rotproof/layers.md: {LAYERS_PAGE_LEFT}")]
        );
        assert_eq!(upgraded.made.removed, [".rotproof/layers.md"]);
        assert_eq!(tree.found(".rotproof/layers.md"), None);
    }

    /// What `pinned` adds to the moves of an upgrade from `from` to `running` of the project of `declaration` that
    /// holds `files`, and the files as they are after it.
    fn pin_said(
        declaration: &str,
        files: &[(&str, &str)],
        from: &str,
        running: &str,
    ) -> (Vec<String>, Fake) {
        let mut all = vec![(DECLARATION, declaration)];
        all.extend_from_slice(files);
        let tree = Fake::new(&all);
        let mut upgraded = Upgraded {
            from: from.to_string(),
            ..Upgraded::default()
        };
        pinned(&tree, &Readers, &mut upgraded, running).unwrap();
        (upgraded.moves, tree)
    }

    const PYTHON: &str = "stack = \"python\"\nareas = []\nui_design = \"none\"\n";

    #[test]
    fn crossing_the_version_that_fails_a_pin_of_another_version_says_so_to_a_project_that_pins_and_edits_nothing()
     {
        let said = [
            format!("pin: {PIN_MATCHES}"),
            format!("macOS: {MACOS_DROPPED}"),
        ];
        let pinned = "[dependency-groups]\ndev = [\"rotproof==2.0.0rc2\"]\n";
        let (moves, tree) = pin_said(
            PYTHON,
            &[("pyproject.toml", pinned)],
            "2.0.0-rc.2",
            STRICTER,
        );
        assert_eq!(moves, said);
        // No manifest is edited
        assert_eq!(tree.text("pyproject.toml").as_deref(), Some(pinned));
        // Any pin counts, a range as well as the exact version, in a unit's manifest too
        let unit = format!("{PYTHON}[[unit]]\nname = \"shop\"\npath = \"shop\"\n");
        let ranged = "[dependency-groups]\ndev = [\"rotproof>=2\"]\n";
        assert_eq!(
            pin_said(
                &unit,
                &[("shop/pyproject.toml", ranged)],
                "2.0.0-rc.2",
                STRICTER
            )
            .0,
            said
        );
        let package = "{\"devDependencies\": {\"rotproof\": \"2.0.0-rc.2\"}}";
        let typescript = "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n";
        assert_eq!(
            pin_said(
                typescript,
                &[("package.json", package)],
                "2.0.0-rc.2",
                STRICTER
            )
            .0,
            said
        );
        // The workflow of any stack: the key is read, and nothing else
        let workflow = "env:\n  ROTPROOF_VERSION: \"2.0.0-rc.2\"\n";
        for stack in ["stack = \"none\"\nareas = []\n", PYTHON, typescript] {
            let (moves, tree) = pin_said(
                stack,
                &[(".github/workflows/ci.yml", workflow)],
                "2.0.0-rc.2",
                STRICTER,
            );
            assert_eq!(moves, said, "{stack}");
            assert_eq!(
                tree.text(".github/workflows/ci.yml").as_deref(),
                Some(workflow)
            );
        }
        // A manifest that cannot be read may hold the pin, and `rotproof check` says why it cannot be read
        assert_eq!(
            pin_said(
                PYTHON,
                &[("pyproject.toml", "[project\n")],
                "2.0.0-rc.2",
                STRICTER
            )
            .0,
            said
        );
    }

    #[test]
    fn a_project_that_pins_nothing_is_told_nothing_of_the_pin_and_nor_is_an_upgrade_that_does_not_cross()
     {
        let pinned = "[dependency-groups]\ndev = [\"rotproof==2.0.0rc2\"]\n";
        let none = [
            // Nothing pinned: a dependency of another name, a workflow with no key, a repository of records
            pin_said(
                PYTHON,
                &[("pyproject.toml", "[dependency-groups]\ndev = [\"ruff\"]\n")],
                "2.0.0-rc.2",
                STRICTER,
            )
            .0,
            pin_said(PYTHON, &[], "2.0.0-rc.2", STRICTER).0,
            pin_said(
                "stack = \"none\"\nareas = []\n",
                &[(".github/workflows/ci.yml", "name: CI\n")],
                "2.0.0-rc.2",
                STRICTER,
            )
            .0,
            pin_said(
                "stack = \"none\"\nareas = []\n",
                &[],
                "2.0.0-rc.2",
                STRICTER,
            )
            .0,
            // The version is crossed once: not by an upgrade that starts at it or after it, or ends before it
            pin_said(PYTHON, &[("pyproject.toml", pinned)], STRICTER, "2.0.0").0,
            pin_said(
                PYTHON,
                &[("pyproject.toml", pinned)],
                "2.0.0-rc.1",
                "2.0.0-rc.2",
            )
            .0,
            // A declaration that cannot be read is told by the other checks
            pin_said(
                "not toml = = =",
                &[("pyproject.toml", pinned)],
                "2.0.0-rc.2",
                STRICTER,
            )
            .0,
        ];
        for moves in none {
            assert!(moves.is_empty(), "{moves:?}");
        }
        for word in [
            "rotproof==",
            "package.json",
            "ROTPROOF_VERSION",
            "exact version",
            "edits none",
        ] {
            assert!(PIN_MATCHES.contains(word), "{word}");
        }
        for word in [
            "macOS",
            "Windows x86_64",
            "Linux x86_64",
            "npm",
            "source",
            "not supported",
        ] {
            assert!(MACOS_DROPPED.contains(word), "{word}");
        }
    }
}
