//! Rotproof's own layers, checked by Rotproof's library as `rotproof check` checks a project's: every layer of the Rust
//! layout is a crate in `crates/`, each crate depends only on the layers the table allows and lists no dependency its
//! code does not name, and no comment in `crates/`
//! or in `xtask/` holds a marker (xtask is outside the layers, where the Rust layout does not look).
//!
//! Rotproof keeps no `.config/rotproof.toml` and no `docs/`: its records are kept outside the repository. So the
//! declaration is [`DECLARATION_TEXT`] below, put in place of the file on the tree the checks read, and the records
//! are not checked. No option of the command line serves this one repository.

use std::io;
use std::path::Path;

use application::tree::read_code;
use domain::declaration::{DECLARATION, Declared};
use domain::markers::{KNOWLEDGE_HEADING, Markers, in_file};
use infrastructure::outbound::disk::Disk;
use infrastructure::outbound::readers::Readers;
use protocol::outbound::Tree;

/// Rotproof's declaration: the Rust layout with no UI, every layer present. The records are kept outside, so it names
/// no area
pub const DECLARATION_TEXT: &str = "stack = \"rust\"\nareas = []\nui_design = \"none\"\n";

/// Where xtask sits, outside the layers: its comments are read for markers too
const XTASK: &str = "xtask";

/// The tree of the repository at `root`, with [`DECLARATION_TEXT`] at [`DECLARATION`]: every other path is the disk's.
struct WithDeclaration {
    disk: Disk,
}

impl WithDeclaration {
    /// The directory that holds the declaration, and its name in it
    fn place() -> (&'static str, &'static str) {
        DECLARATION
            .rsplit_once('/')
            .expect("the declaration sits in a directory")
    }
}

impl Tree for WithDeclaration {
    fn read(&self, path: &str) -> io::Result<String> {
        if path == DECLARATION {
            return Ok(DECLARATION_TEXT.into());
        }
        self.disk.read(path)
    }

    fn entries(&self, dir: &str) -> io::Result<Vec<(String, bool)>> {
        let (folder, name) = Self::place();
        let mut entries = match self.disk.entries(dir) {
            Ok(entries) => entries,
            Err(_) if dir == folder => Vec::new(),
            Err(e) => return Err(e),
        };
        let added = if dir.is_empty() {
            (folder, true)
        } else if dir == folder {
            (name, false)
        } else {
            return Ok(entries);
        };
        if !entries.iter().any(|(entry, _)| entry == added.0) {
            entries.push((added.0.to_string(), added.1));
        }
        Ok(entries)
    }

    fn files(&self, dir: &str) -> io::Result<Vec<String>> {
        self.disk.files(dir)
    }

    fn ignored(&self, path: &str) -> bool {
        self.disk.ignored(path)
    }

    fn ignores(&self, path: &str) -> bool {
        self.disk.ignores(path)
    }

    fn landed(&self, dir: &str, rel: &str) -> Option<String> {
        self.disk.landed(dir, rel)
    }

    fn found(&self, path: &str) -> Option<bool> {
        if path == DECLARATION {
            Some(false)
        } else if path == Self::place().0 {
            Some(true)
        } else {
            self.disk.found(path)
        }
    }
}

/// Every way Rotproof's own layers break the rules, each named by its check. An error is a file that could not be read.
pub fn problems(root: &Path) -> Result<Vec<String>, String> {
    let tree = WithDeclaration {
        disk: Disk::new(root),
    };
    let structure = application::structure::problems(&tree).map_err(|e| e.to_string())?;
    // A skipped check is a failure here: the declaration names a stack with layers, so nothing may be skipped
    let whys = structure.found.into_iter().chain(structure.skipped);
    let mut found: Vec<String> = named("structure", whys).collect();
    let Some(declared) = structure.declared else {
        return Ok(found);
    };
    let direction =
        application::direction::read(&tree, &Readers, &declared).map_err(|e| e.to_string())?;
    // Rotproof keeps no approvals: every forbidden import fails
    let forbidden = direction.forbidden.into_iter().map(|f| f.detail);
    found.extend(named(
        "direction",
        direction.problems.into_iter().chain(forbidden),
    ));
    // Each crate lists only the crates its code names: Cargo stops the ones it lacks
    let dependencies = application::dependencies::problems(&tree, &Readers, &declared)
        .map_err(|e| e.to_string())?;
    found.extend(named("dependencies", dependencies));
    let environment = application::environment::problems(&tree, &Readers, &declared)
        .map_err(|e| e.to_string())?;
    found.extend(named(
        "environment",
        environment.iter().map(|why| indented(why)),
    ));
    // Rotproof keeps no approvals: the I/O of `domain`, `protocol` and `application` fails, as in `rotproof check`
    let io =
        application::inner_io::problems(&tree, &Readers, &declared).map_err(|e| e.to_string())?;
    let forbidden = io.forbidden.into_iter().map(|f| f.detail);
    let whys = io.problems.into_iter().chain(forbidden);
    found.extend(named("inner I/O", whys.map(|why| indented(&why))));
    // Nor a raw type in `protocol`: no approval and no baseline here either
    let raw =
        application::raw_types::problems(&tree, &Readers, &declared).map_err(|e| e.to_string())?;
    let forbidden = raw.forbidden.into_iter().map(|f| f.detail);
    let whys = raw.problems.into_iter().chain(forbidden);
    found.extend(named("raw types", whys.map(|why| indented(&why))));
    // Nor a copy of a function: one in several files is one finding, as `rotproof check` prints it
    let kept = domain::kept_copies::KeptCopies::default();
    let copies = application::copies::problems(&tree, &Readers, &declared, &kept)
        .map_err(|e| e.to_string())?;
    let all: Vec<_> = copies.forbidden.iter().collect();
    let whys = copies.problems.iter().cloned().chain(copies.said(&all));
    found.extend(named("copies", whys));
    found.extend(comment_findings(&tree, &declared)?);
    Ok(found)
}

/// Each of `whys` named by the check that found it.
fn named(check: &str, whys: impl IntoIterator<Item = String>) -> impl Iterator<Item = String> {
    whys.into_iter().map(move |why| format!("{check}: {why}"))
}

/// A finding with the lines under its first one indented, so that they are seen to belong to it.
fn indented(why: &str) -> String {
    why.replace('\n', "\n    ")
}

/// What the files of `crates/`, read for their comments, are found to hold: the markers, those of `xtask/` with them,
/// the `unsafe` whose reason no comment gives, and code that nests too deep. Each stands under its heading.
fn comment_findings(tree: &dyn Tree, declared: &Declared) -> Result<Vec<String>, String> {
    // Rust has no comment that switches the type checker off, so the markers and the reasons of `unsafe` are read here
    let comments =
        application::markers::problems(tree, &Readers, declared).map_err(|e| e.to_string())?;
    let mut markers = comments.markers;
    xtask_markers(tree, &mut markers)?;
    // As `rotproof check` prints them: each heading once, and each finding under it with the line it names. Rotproof
    // declares no todo_link, so its headings offer no form
    let mut found = Vec::new();
    for (check, heading, under) in [
        ("markers", markers.heading(None), &markers.found),
        ("markers", KNOWLEDGE_HEADING.to_string(), &markers.knowledge),
        (
            "unsafe",
            domain::safety::HEADING.to_string(),
            &comments.unsafe_unsaid,
        ),
        ("nesting", domain::nesting::heading(), &comments.deep),
    ] {
        if !under.is_empty() {
            found.extend(named(check, [heading]));
            found.extend(under.iter().map(|why| format!("  {}", indented(why))));
        }
    }
    Ok(found)
}

/// The markers in the comments of the `.rs` files in [`XTASK`], read as the marker check reads a Rust layout's, added
/// to `markers`. xtask sits outside the layers, where the Rust layout does not look, and is Rotproof's code all the
/// same (user, 2026-10-05). The floor: at least one file is read.
fn xtask_markers(tree: &dyn Tree, markers: &mut Markers) -> Result<(), String> {
    let mut read = 0;
    let paths = tree.files(XTASK).map_err(|e| format!("{XTASK}: {e}"))?;
    for path in paths
        .iter()
        .filter(|path| domain::rust::is_source(domain::paths::file_name(path)))
    {
        let Some(source) =
            read_code(tree, path, "comments", &mut markers.found).map_err(|e| e.to_string())?
        else {
            continue;
        };
        read += 1;
        // Rotproof declares no todo_link: every marker fails
        for line in in_file(path, &source, &domain::rust::comments(&source), None) {
            markers.add(line);
        }
    }
    if read == 0 {
        markers
            .found
            .push(format!("no .rs file of {XTASK}/ was read"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_declaration_is_found_where_rotproof_looks_and_nothing_else_moves() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("crates/domain")).unwrap();
        std::fs::write(root.path().join("README.md"), "# Readme\n").unwrap();
        let tree = WithDeclaration {
            disk: Disk::new(root.path()),
        };
        assert_eq!(tree.read(DECLARATION).unwrap(), DECLARATION_TEXT);
        let mut top = tree.entries("").unwrap();
        top.sort();
        assert_eq!(
            top,
            [
                (".config".to_string(), true),
                ("README.md".to_string(), false),
                ("crates".to_string(), true),
            ]
        );
        assert_eq!(
            tree.entries(".config").unwrap(),
            [("rotproof.toml".to_string(), false)]
        );
        assert_eq!(tree.found(DECLARATION), Some(false));
        assert_eq!(tree.read("README.md").unwrap(), "# Readme\n");
        assert!(tree.entries("nowhere").is_err());
        // Read as Rotproof reads it, by its exact name
        let declaration = application::declaration::parsed(&tree).unwrap();
        assert_eq!(declaration.unwrap().unwrap().stack, "rust");
    }

    /// A tree of the Rust layout on disk with something planted for each check: the level `protocol.outbound` is not
    /// there, and the manifest of `composition` is no TOML
    fn planted() -> tempfile::TempDir {
        let copied = "pub fn total(items: &[u32], limit: u32) -> u32 {\n    let mut sum = 0;\n    \
                      for item in items {\n        if *item > limit {\n            return 0;\n        }\n        \
                      sum += item * 2 + item / 3 - item % 5;\n    }\n    sum\n}\n";
        let domain = format!(
            "use infrastructure::outbound;\n\
             pub fn home() {{\n    let _ = std::env::var(\"HOME\");\n    let _ = std::fs::read(\"x\");\n}}\n\
             // TODO: later\n\
             // NOTE: elsewhere\n\
             pub fn raw() {{\n    unsafe {{ home() }}\n}}\n{copied}"
        );
        let application = format!("use domain::total as _;\n{copied}");
        let deep = format!(
            "pub fn deep() {{\n{}{}}}\n",
            "{\n".repeat(60),
            "}\n".repeat(60)
        );
        let files = [
            (
                "Cargo.toml",
                "[package]\nname = \"app\"\n\n[dependencies]\ncomposition = { path = \"crates/composition\" }\n",
            ),
            (
                "crates/infrastructure/Cargo.toml",
                "[package]\nname = \"infrastructure\"\n",
            ),
            (
                "crates/infrastructure/src/lib.rs",
                "pub mod inbound;\npub mod outbound;\n",
            ),
            ("crates/infrastructure/src/inbound/mod.rs", ""),
            ("crates/infrastructure/src/outbound/mod.rs", ""),
            ("crates/protocol/src/inbound/mod.rs", ""),
            ("src/main.rs", "fn main() {\n    composition::run();\n}\n"),
            (
                "crates/domain/Cargo.toml",
                "[package]\nname = \"domain\"\n\n[dependencies]\nserde = \"1\"\n",
            ),
            ("crates/domain/src/lib.rs", domain.as_str()),
            (
                "crates/application/Cargo.toml",
                "[package]\nname = \"application\"\n\n[dependencies]\ndomain = { path = \"../domain\" }\n",
            ),
            ("crates/application/src/lib.rs", application.as_str()),
            (
                "crates/protocol/Cargo.toml",
                "[package]\nname = \"protocol\"\n",
            ),
            (
                "crates/protocol/src/lib.rs",
                "pub fn any(value: &dyn std::any::Any) {}\n",
            ),
            (
                "crates/composition/Cargo.toml",
                "[package]\nname = \"composition\"\n\n[dependencies\n",
            ),
            ("crates/composition/src/lib.rs", "pub fn run() {}\n"),
            ("crates/composition/src/deep.rs", deep.as_str()),
            ("xtask/src/main.rs", "// FIXME: now\nfn main() {}\n"),
        ];
        let root = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        root
    }

    #[test]
    fn each_finding_stands_under_its_check_in_the_order_of_the_checks() {
        // The first line of each as far as it names the place, as what follows is worded by the check, and the lines
        // under it whole, with what they are indented by
        let found: Vec<String> = problems(planted().path())
            .unwrap()
            .iter()
            .map(|why| {
                let (first, under) = why.split_at(why.find('\n').unwrap_or(why.len()));
                format!("{}{under}", first.chars().take(40).collect::<String>())
            })
            .collect();
        assert_eq!(
            found,
            [
                "structure: protocol.outbound is missing:",
                "direction: crates/composition/Cargo.toml",
                "direction: crates/protocol/src/lib.rs:1:",
                "dependencies: crates/domain/Cargo.toml:5",
                "environment: crates/domain/src/lib.rs:3:\n    let _ = std::env::var(\"HOME\");",
                "inner I/O: crates/domain/src/lib.rs:4: m\n    let _ = std::fs::read(\"x\");",
                "raw types: crates/protocol/src/lib.rs:1:\n    pub fn any(value: &dyn std::any::Any) {}",
                "copies: copy:ea67d3cb: one body in crate",
                "markers: no comment holds TODO or FIXME ",
                "  crates/domain/src/lib.rs:6\n    // TODO: later",
                "  xtask/src/main.rs:1\n    // FIXME: now",
                "markers: no comment holds NOTE (if it ex",
                "  crates/domain/src/lib.rs:7\n    // NOTE: elsewhere",
                "unsafe: every unsafe says why it is soun",
                "  crates/domain/src/lib.rs:9: no `// SAF\n    unsafe { home() }",
                "nesting: no file of code nests deeper th",
                "  crates/composition/src/deep.rs:61: the",
            ]
        );
    }
}
