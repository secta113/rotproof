//! The pin of Rotproof, read from the tree and judged by `domain::pin`: the dependency named `rotproof` in the manifest
//! at the root of the project (of each part, for a project that declares parts) and at the root of each unit (Python
//! and TypeScript), and `ROTPROOF_VERSION` in the workflow of a project whose stack installs Rotproof from the GitHub
//! Release (of a project with parts, when the stack of any part does: the workflow is the repository's, read once).
//!
//! A manifest of a unit is the one the dependencies check read, taken from what it read (`known`), so a run reads each
//! once; the manifest at the root of a project that declares units, which is no unit's, is read here. A lock file is
//! never read.

use std::collections::BTreeMap;
use std::io;

use crate::dependencies::manifest_of;
use crate::tree::{is_file, read_code};
use domain::declaration::Declared;
use domain::dependencies::Listing;
use domain::layers::Language;
use domain::paths::join;
use domain::pin::{Pin, in_listing, in_workflow, problems as judged};
use domain::project::{WORKFLOW, installs_from_release};
use domain::version::VERSION;
use protocol::outbound::{Parsers, Tree};

/// The pins a project writes, and the files that could not be read to find them.
#[derive(Debug, Default)]
pub struct Found {
    pub pins: Vec<Pin>,
    /// A manifest that is not TOML or JSON, or a file that is not UTF-8: the pin in it cannot be compared
    pub unread: Vec<String>,
}

/// Every pin of Rotproof in the project of `declared`, in the order of the manifests (the project's own, then each
/// unit's), then the workflow; a project with parts has the manifests of each part in turn, and the workflow after
/// them all. `known` is what the dependencies check read of the manifests of the units, by path, when it has run: the
/// manifest of a unit that is not in it was tried and cannot be read, which that check says. With `None`, every
/// manifest is read here. An error is a file that could not be read at all.
pub fn pins(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    known: Option<&BTreeMap<String, Listing>>,
) -> io::Result<Found> {
    let mut found = Found::default();
    for view in declared.views() {
        let mut own = pins_of(tree, parsers, view, known)?;
        found.pins.append(&mut own.pins);
        found.unread.append(&mut own.unread);
    }
    let mut workflow = Found::default();
    read_workflow(tree, declared, &mut workflow)?;
    found.pins.append(&mut workflow.pins);
    found.unread.append(&mut workflow.unread);
    Ok(found)
}

/// The pin in the workflow, when the stack of the project, or of a part of it, installs Rotproof from the Release.
fn read_workflow(tree: &dyn Tree, declared: &Declared, found: &mut Found) -> io::Result<()> {
    if declared
        .views()
        .iter()
        .any(|view| installs_from_release(&view.declaration.stack))
        && is_file(tree, WORKFLOW)
        && let Some(text) = read_code(tree, WORKFLOW, "pin of Rotproof", &mut found.unread)?
    {
        found.pins.extend(in_workflow(&text));
    }
    Ok(())
}

/// The pins in the manifests of the project that is `declared`, a view of one part or the project of one stack, as
/// [`pins`] says them: the workflow is not among them, which the project has once.
fn pins_of(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    known: Option<&BTreeMap<String, Listing>>,
) -> io::Result<Found> {
    let mut found = Found::default();
    if let Some(layout) = &declared.layout
        && matches!(layout.language, Language::Python | Language::TypeScript)
    {
        let units: Vec<String> = declared
            .units
            .iter()
            .map(|unit| manifest_of(layout, unit))
            .collect();
        let mut manifests = vec![join(&declared.home, &layout.manifest)];
        for path in &units {
            if !manifests.contains(path) {
                manifests.push(path.clone());
            }
        }
        for path in manifests {
            let read_here;
            let listing = match known.and_then(|known| known.get(&path)) {
                Some(listing) => Some(listing),
                // The dependencies check tried the manifest of a unit, and said why when it could not read it
                None if known.is_some() && units.contains(&path) => None,
                None => {
                    read_here = read(tree, parsers, layout.language, &path, &mut found.unread)?;
                    read_here.as_ref()
                }
            };
            if let Some(listing) = listing {
                found.pins.extend(in_listing(&path, listing));
            }
        }
    }
    Ok(found)
}

/// The manifest at `path` of a project in `language`, read for its pin: `None` when there is none, or it cannot be
/// read, which is said in `unread`.
fn read(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    language: Language,
    path: &str,
    unread: &mut Vec<String>,
) -> io::Result<Option<Listing>> {
    if !is_file(tree, path) {
        return Ok(None);
    }
    let Some(source) = read_code(tree, path, "pin of Rotproof", unread)? else {
        return Ok(None);
    };
    match parsers.listing(language, &source) {
        Ok(listing) => Ok(Some(listing)),
        Err((line, why)) => {
            let format = if language == Language::TypeScript {
                "JSON"
            } else {
                "TOML"
            };
            unread.push(format!(
                "{path}:{line}: cannot be read as {format} ({why}), so the pin of Rotproof in it cannot be compared \
                 with this Rotproof: fix the file"
            ));
            Ok(None)
        }
    }
}

/// Every finding of the check of the pin of Rotproof in the project of `declared`, against the Rotproof that runs: the
/// files that could not be read, then each pin that is not the exact version of this one, each part's in turn for a
/// project with parts, with the part named. An error is a file that could not be read at all.
pub fn problems(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
    known: &BTreeMap<String, Listing>,
) -> io::Result<Vec<String>> {
    let mut unread = Vec::new();
    let mut said = Vec::new();
    let judge = |said: &mut Vec<String>, pins: &[Pin], of: &str| {
        // One at a time: each pin gives at most one finding, and it is told whose it is
        for pin in pins {
            said.extend(
                judged(std::slice::from_ref(pin), VERSION)
                    .into_iter()
                    .map(|line| format!("{of}{line}")),
            );
        }
    };
    for view in declared.views() {
        let found = pins_of(tree, parsers, view, Some(known))?;
        let of = view.said_of();
        unread.extend(found.unread.into_iter().map(|line| format!("{of}{line}")));
        judge(&mut said, &found.pins, &of);
    }
    let mut workflow = Found::default();
    read_workflow(tree, declared, &mut workflow)?;
    unread.extend(workflow.unread);
    judge(&mut said, &workflow.pins, "");
    unread.extend(said);
    Ok(unread)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::declaration::parse_declaration;
    use domain::version::pep440_spelling;
    use infrastructure::outbound::readers::Readers;

    /// What this Rotproof is called by PyPI, which a Python pin writes.
    fn python() -> String {
        pep440_spelling(VERSION)
    }

    fn declared(declaration: &str) -> Declared {
        Declared::new(parse_declaration(declaration).unwrap()).unwrap_or_else(|e| panic!("{e:#?}"))
    }

    /// Every finding of the check of the pin in a project whose declaration is `declaration`, over `files`, with the
    /// manifests the dependencies check read, as `rotproof check` hands them over.
    fn said(declaration: &str, files: &[(&str, &str)]) -> Vec<String> {
        let tree = Fake::new(files);
        let declared = declared(declaration);
        let manifests = crate::dependencies::checked(&tree, &Readers, &declared).unwrap();
        problems(&tree, &Readers, &declared, &manifests.listings).unwrap()
    }

    const PYTHON: &str = "stack = \"python\"\nareas = []\nui_design = \"none\"\n";
    const TYPESCRIPT: &str = "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n";

    fn pyproject(requirement: &str) -> String {
        format!(
            "[project]\nname = \"x\"\ndependencies = []\n\n[dependency-groups]\ndev = [\"rotproof{requirement}\"]\n"
        )
    }

    #[test]
    fn a_python_pin_of_another_version_fails_with_its_file_and_line_and_the_one_that_matches_passes()
     {
        let found = said(PYTHON, &[("pyproject.toml", &pyproject("==0.0.1"))]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with(&format!(
                "pyproject.toml:6: pins rotproof 0.0.1, and this Rotproof is {VERSION}, which is newer than the pin"
            )),
            "{found:?}"
        );
        assert!(
            found[0].contains(&format!("`rotproof=={}`", python())),
            "{found:?}"
        );
        let found = said(PYTHON, &[("pyproject.toml", &pyproject("==99.0.0"))]);
        assert!(
            found[0].contains("which is older than the pin: run the Rotproof the project pins"),
            "{found:?}"
        );
        // The version that runs, in the spellings PEP 440 normalizes: no finding
        for spelling in [python(), VERSION.to_string(), python().to_uppercase()] {
            let found = said(
                PYTHON,
                &[("pyproject.toml", &pyproject(&format!("=={spelling}")))],
            );
            assert!(found.is_empty(), "{spelling}: {found:?}");
        }
        // A range fails, with the exact way to write it
        let found = said(PYTHON, &[("pyproject.toml", &pyproject(">=0"))]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("which is not one exact version"),
            "{found:?}"
        );
    }

    #[test]
    fn a_pin_is_found_in_every_table_of_dependencies_of_pyproject() {
        let source = "\
[project]
name = \"x\"
dependencies = [\"rotproof>=1\"]

[project.optional-dependencies]
extra = [\"Rotproof[x]==0.0.1\"]

[dependency-groups]
dev = [\"rotproof==0.0.2\"]

[tool.uv]
dev-dependencies = [\"rotproof==0.0.3\"]

[tool.pdm.dev-dependencies]
docs = [\"rotproof==0.0.4\"]

[tool.poetry.dependencies]
python = \"^3.12\"
rotproof = \"^0.0.5\"

[tool.poetry.dev-dependencies]
rotproof = \"0.0.6\"

[tool.poetry.group.lint.dependencies]
rotproof = { version = \"==0.0.7\", extras = [\"x\"] }

[tool.poetry.group.git.dependencies]
rotproof = { git = \"https://example.com/rotproof.git\" }
";
        let found = said(PYTHON, &[("pyproject.toml", source)]);
        let lines: Vec<&str> = found
            .iter()
            .map(|f| f.split(": pins").next().unwrap())
            .collect();
        assert_eq!(
            lines,
            [
                "pyproject.toml:3",
                "pyproject.toml:6",
                "pyproject.toml:9",
                "pyproject.toml:12",
                "pyproject.toml:15",
                "pyproject.toml:19",
                "pyproject.toml:22",
                "pyproject.toml:25",
                "pyproject.toml:28",
            ],
            "{found:#?}"
        );
        assert!(found[0].contains("as `rotproof>=1`"), "{found:?}");
        assert!(found[1].contains("pins rotproof 0.0.1,"), "{found:?}");
        assert!(found[5].contains("as `rotproof = \"^0.0.5\"`"), "{found:?}");
        assert!(found[6].contains("pins rotproof 0.0.6,"), "{found:?}");
        assert!(found[7].contains("pins rotproof 0.0.7,"), "{found:?}");
        assert!(found[8].contains("as a git source"), "{found:?}");
        // The version that runs, in the form each table takes: passes
        let ours = python();
        let source = format!(
            "[project]\nname = \"x\"\ndependencies = []\n[tool.poetry.dependencies]\nrotproof = \"{ours}\"\n\
             [tool.poetry.group.t.dependencies]\nrotproof = {{ version = \"={ours}\" }}\n"
        );
        assert_eq!(
            said(PYTHON, &[("pyproject.toml", &source)]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_typescript_pin_is_found_in_every_table_of_package_json() {
        let source = format!(
            "{{\n  \"name\": \"x\",\n  \"dependencies\": {{ \"rotproof\": \"0.0.1\" }},\n  \"devDependencies\": {{\n    \
             \"rotproof\": \"^{VERSION}\"\n  }},\n  \"peerDependencies\": {{ \"rotproof\": \"{VERSION}\" }},\n  \
             \"optionalDependencies\": {{ \"rotproof\": \"99.0.0\" }}\n}}\n"
        );
        let found = said(TYPESCRIPT, &[("package.json", &source)]);
        let described: Vec<String> = found
            .iter()
            .map(|f| f.split(", ").next().unwrap().to_string())
            .collect();
        assert_eq!(
            described,
            [
                "package.json:3: pins rotproof 0.0.1".to_string(),
                "package.json:8: pins rotproof 99.0.0".to_string(),
                format!("package.json:5: pins rotproof as `\"rotproof\": \"^{VERSION}\"`"),
            ],
            "{found:#?}"
        );
        // Another package that starts with the name is none
        let other =
            "{\"dependencies\": {\"rotproof-x\": \"0.0.1\", \"@rotproof/linux-x64\": \"0.0.1\"}}";
        assert!(said(TYPESCRIPT, &[("package.json", other)]).is_empty());
    }

    #[test]
    fn the_manifest_at_the_root_of_each_unit_is_read_and_the_one_at_the_root_of_the_project_too() {
        let declaration = format!(
            "{PYTHON}[[unit]]\nname = \"billing\"\npath = \"billing\"\n[[unit]]\nname = \"core\"\npath = \"core\"\n\
             shared = true\n"
        );
        let found = said(
            &declaration,
            &[
                ("pyproject.toml", &pyproject("==0.0.1")),
                ("billing/pyproject.toml", &pyproject("==0.0.2")),
                (
                    "core/pyproject.toml",
                    &pyproject(&format!("=={}", python())),
                ),
            ],
        );
        let starts: Vec<&str> = found
            .iter()
            .map(|f| f.split(", ").next().unwrap())
            .collect();
        assert_eq!(
            starts,
            [
                "pyproject.toml:6: pins rotproof 0.0.1",
                "billing/pyproject.toml:6: pins rotproof 0.0.2"
            ],
            "{found:#?}"
        );
        // The same in TypeScript, where the project's own package.json is the one the units share
        let declaration = format!("{TYPESCRIPT}[[unit]]\nname = \"billing\"\npath = \"billing\"\n");
        let package =
            |version: &str| format!("{{\"devDependencies\": {{\"rotproof\": \"{version}\"}}}}");
        let found = said(
            &declaration,
            &[
                ("package.json", &package("0.0.1")),
                ("billing/package.json", &package("0.0.2")),
            ],
        );
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(
            found[0].starts_with("package.json:1: pins rotproof 0.0.1"),
            "{found:?}"
        );
        assert!(
            found[1].starts_with("billing/package.json:1: pins rotproof 0.0.2"),
            "{found:?}"
        );
        // A unit whose root is another directory than its path
        let declaration = format!(
            "{PYTHON}[[unit]]\nname = \"billing\"\npath = \"packages/billing/billing\"\nroot = \"packages/billing\"\n"
        );
        let found = said(
            &declaration,
            &[("packages/billing/pyproject.toml", &pyproject("==0.0.2"))],
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with("packages/billing/pyproject.toml:6: "),
            "{found:?}"
        );
    }

    #[test]
    fn a_run_reads_each_manifest_once_the_one_of_a_unit_from_the_dependencies_check() {
        let declaration = format!("{PYTHON}[[unit]]\nname = \"billing\"\npath = \"billing\"\n");
        let files = [
            ("pyproject.toml", pyproject("==0.0.1")),
            ("billing/pyproject.toml", pyproject("==0.0.2")),
        ];
        let tree = Fake::new(
            &files
                .iter()
                .map(|(p, t)| (*p, t.as_str()))
                .collect::<Vec<_>>(),
        );
        let declared = declared(&declaration);
        let manifests = crate::dependencies::checked(&tree, &Readers, &declared).unwrap();
        let before = tree.reads_of("billing/pyproject.toml");
        assert!(before >= 1);
        assert_eq!(
            tree.reads_of("pyproject.toml"),
            0,
            "the dependencies check reads no manifest but the units'"
        );
        let found = problems(&tree, &Readers, &declared, &manifests.listings).unwrap();
        assert_eq!(found.len(), 2, "{found:?}");
        // The unit's manifest is not read again, and the project's is read here, once
        assert_eq!(tree.reads_of("billing/pyproject.toml"), before);
        assert_eq!(tree.reads_of("pyproject.toml"), 1);
    }

    #[test]
    fn no_pin_at_all_passes_whatever_the_manifest_lists() {
        let manifest = "[project]\nname = \"x\"\ndependencies = [\"requests>=2\"]\n[dependency-groups]\ndev = [\"pytest\"]\n";
        assert!(said(PYTHON, &[("pyproject.toml", manifest)]).is_empty());
        assert!(said(PYTHON, &[]).is_empty());
        assert!(
            said(
                TYPESCRIPT,
                &[(
                    "package.json",
                    "{\"devDependencies\": {\"vitest\": \"^2\"}}"
                )]
            )
            .is_empty()
        );
        assert!(said("stack = \"none\"\nareas = []\n", &[]).is_empty());
        assert!(said("stack = \"rust\"\nareas = []\nui_design = \"none\"\n", &[]).is_empty());
    }

    #[test]
    fn the_workflow_is_read_only_in_a_stack_that_installs_from_the_release_and_only_by_its_key() {
        let workflow = |version: &str| {
            format!(
                "jobs:\n  rotproof:\n    env:\n      ROTPROOF_VERSION: \"{version}\"\n    steps: []\n"
            )
        };
        for stack in [
            "stack = \"none\"\nareas = []\n",
            "stack = \"rust\"\nareas = []\nui_design = \"none\"\n",
        ] {
            let found = said(stack, &[(".github/workflows/ci.yml", &workflow("0.0.1"))]);
            assert_eq!(found.len(), 1, "{stack}: {found:?}");
            assert!(
                found[0].starts_with(&format!(
                    ".github/workflows/ci.yml:4: pins rotproof 0.0.1, and this Rotproof is {VERSION}, which is newer than the pin"
                )),
                "{found:?}"
            );
            assert!(
                found[0].contains(&format!("`ROTPROOF_VERSION: \"{VERSION}\"`")),
                "{found:?}"
            );
            assert!(said(stack, &[(".github/workflows/ci.yml", &workflow(VERSION))]).is_empty());
            // A range or a tag is no one version
            assert!(
                said(stack, &[(".github/workflows/ci.yml", &workflow("latest"))])[0]
                    .contains("not one exact version")
            );
            // A workflow the project wrote again without the key is not followed, and nor is another file
            assert!(
                said(
                    stack,
                    &[(".github/workflows/ci.yml", "name: CI\njobs: {}\n")]
                )
                .is_empty()
            );
            assert!(
                said(
                    stack,
                    &[(".github/workflows/other.yml", &workflow("0.0.1"))]
                )
                .is_empty()
            );
        }
        // The stacks that install from PyPI and npm read their manifest, not the workflow
        assert!(said(PYTHON, &[(".github/workflows/ci.yml", &workflow("0.0.1"))]).is_empty());
        assert!(
            said(
                TYPESCRIPT,
                &[(".github/workflows/ci.yml", &workflow("0.0.1"))]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_is_said_once_by_the_check_that_read_it() {
        // The manifest of the project, which no unit has: the pin check says it cannot be read
        let declaration = format!("{PYTHON}[[unit]]\nname = \"billing\"\npath = \"billing\"\n");
        let found = said(
            &declaration,
            &[
                ("pyproject.toml", "[project\nname = "),
                ("billing/pyproject.toml", &pyproject("==0.0.2")),
            ],
        );
        assert_eq!(found.len(), 2, "{found:#?}");
        assert!(
            found[0].starts_with("pyproject.toml:1: cannot be read as TOML ("),
            "{found:?}"
        );
        assert!(
            found[0].contains("so the pin of Rotproof in it cannot be compared"),
            "{found:?}"
        );
        assert!(
            found[1].starts_with("billing/pyproject.toml:6: pins rotproof 0.0.2"),
            "{found:?}"
        );
        // The manifest of a unit: the dependencies check says it, and this one adds nothing
        let found = said(
            &declaration,
            &[("billing/pyproject.toml", "[project\nname = ")],
        );
        assert!(found.is_empty(), "{found:?}");
        // A package.json that is not JSON
        let found = said(TYPESCRIPT, &[("package.json", "{")]);
        assert!(
            found.is_empty(),
            "the dependencies check says it: {found:?}"
        );
        // A workflow that is not UTF-8
        let tree = Fake::new(&[(".github/workflows/ci.yml", "x")]);
        tree.not_text(".github/workflows/ci.yml");
        let declared = declared("stack = \"none\"\nareas = []\n");
        let found = problems(&tree, &Readers, &declared, &BTreeMap::new()).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("cannot be read as UTF-8, so its pin of Rotproof cannot be read"),
            "{found:?}"
        );
    }
}
