//! Reading a crate's `Cargo.toml` with toml_edit: the dependencies it declares that can name a path, and what it says
//! about its workspace.
//!
//! - **The dependencies read:** `[dependencies]` and `[build-dependencies]`, and both under `[target.<cfg>]`, in every
//!   form TOML writes a table in (`name = { path = ... }`, `[dependencies.name]`, dotted keys). The forms with `_`
//!   (`build_dependencies`), which Cargo accepts before edition 2024, are read too. `[dev-dependencies]` serve the
//!   tests, which may import every layer, so they are not read.
//! - **Where a dependency comes from:** its `path`, or its workspace's entry of the same name when it says
//!   `workspace = true`. One from a registry or git names no place in the project. A dependency renamed with `package`
//!   is found by its path all the same.
//! - **Its workspace:** `[package] workspace` when set, whether the manifest declares `[workspace]`, and the entries
//!   of `[workspace.dependencies]`; and whether it declares a `[package]`, which a manifest of a virtual workspace does
//!   not.
//!
//! [`listing`] reads the same file for the dependencies check: every dependency of every kind, from a registry, git or
//! a path alike, by the name the code uses, with the line it is written on.
//!
//! Not read: `[patch]` and `[replace]`, which can point a dependency from a registry to a path, and source files
//! taken from another crate's directory (`#[path]`, `include!`, `[lib] path`).

use toml_edit::{Item, TableLike};

use super::toml_read::{key_line, parse, table};
use domain::code::{Dependency, Manifest, Origin};
use domain::dependencies::rust::normalize;
use domain::dependencies::{Dep, Kind, Listing, Requirement};

/// The tables of dependencies, at the top or under `[target.<cfg>]`, with the kind each lists: the build dependencies
/// are optional, as only a build script uses them, which the check does not read. [`read`] reads the ones that are not
/// for development, which serve the tests.
const LISTED: [(&str, Kind); 5] = [
    ("dependencies", Kind::Runtime),
    ("build-dependencies", Kind::Optional),
    ("build_dependencies", Kind::Optional),
    ("dev-dependencies", Kind::Development),
    ("dev_dependencies", Kind::Development),
];

/// Every dependency a manifest lists, by the name its crate's code uses (`serde-json` is `serde_json`), and the name of
/// its package. `Err` with the line of the first error and what the parser says. A `[workspace.dependencies]` entry
/// is no dependency of a crate, and is not listed.
pub fn listing(source: &str) -> Result<Listing, (usize, String)> {
    let document = parse(source)?;
    let top = document.as_table();
    let mut deps = Vec::new();
    for scope in scopes(top) {
        for (name, kind) in LISTED {
            let Some(entries) = table(scope.get(name)) else {
                continue;
            };
            for (name, item) in entries.iter() {
                deps.push(Dep {
                    name: normalize(name),
                    shown: name.to_string(),
                    line: key_line(source, entries, name, item),
                    kind,
                    group: String::new(),
                    requirement: Requirement::Unread,
                });
            }
        }
    }
    let name = top
        .get("package")
        .and_then(Item::as_table_like)
        .and_then(|package| package.get("name"))
        .and_then(Item::as_str)
        .map(normalize);
    Ok(Listing { name, deps })
}

/// The top table of a manifest, and each table under `[target.<cfg>]`: the scopes a table of dependencies sits in.
fn scopes(top: &dyn TableLike) -> Vec<&dyn TableLike> {
    let mut scopes = vec![top];
    if let Some(targets) = table(top.get("target")) {
        scopes.extend(targets.iter().filter_map(|(_, target)| table(Some(target))));
    }
    scopes
}

/// Read one manifest, or `Err` with the line of the first error and what the parser says.
pub fn read(source: &str) -> Result<Manifest, (usize, String)> {
    let document = parse(source)?;
    let top = document.as_table();
    let mut dependencies = Vec::new();
    for scope in scopes(top) {
        for (name, _) in LISTED
            .iter()
            .filter(|(_, kind)| matches!(kind, Kind::Runtime | Kind::Optional))
        {
            let Some(deps) = table(scope.get(name)) else {
                continue;
            };
            for (name, item) in deps.iter() {
                let Some(origin) = origin(item) else {
                    continue;
                };
                dependencies.push(Dependency {
                    line: key_line(source, deps, name, item),
                    name: name.to_string(),
                    origin,
                });
            }
        }
    }
    let workspace = table(top.get("workspace"));
    let workspace_dependencies = workspace
        .and_then(|w| table(w.get("dependencies")))
        .map(|deps| {
            deps.iter()
                .map(|(name, item)| {
                    let path = match origin(item) {
                        Some(Origin::Path(path)) => Some(path),
                        _ => None,
                    };
                    (name.to_string(), path)
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Manifest {
        dependencies,
        is_package: table(top.get("package")).is_some(),
        workspace: table(top.get("package"))
            .and_then(|p| p.get("workspace"))
            .and_then(Item::as_str)
            .map(String::from),
        is_workspace: workspace.is_some(),
        workspace_dependencies,
    })
}

/// Where one dependency comes from, or `None` for a registry or git.
fn origin(item: &Item) -> Option<Origin> {
    let entry = item.as_table_like()?;
    if let Some(path) = entry.get("path").and_then(Item::as_str) {
        return Some(Origin::Path(path.to_string()));
    }
    (entry.get("workspace").and_then(Item::as_bool) == Some(true)).then_some(Origin::Workspace)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn read_names(source: &str) -> Vec<(usize, String, Origin)> {
        read(source)
            .unwrap()
            .dependencies
            .into_iter()
            .map(|d| (d.line, d.name, d.origin))
            .collect()
    }

    #[test]
    fn every_form_of_a_dependency_is_read_with_its_line() {
        let source = "\
[package]
name = \"application\"

[dependencies]
serde = \"1\"
domain = { path = \"../domain\" }
git = { git = \"https://example.com/x\" }
utils.workspace = true
core = { path = \"../domain\", package = \"domain\" }

[dependencies.infrastructure]
path = \"../infrastructure\"

[build-dependencies]
handler = { path = \"../handler\" }

[build_dependencies]
old = { path = \"../old\" }

[dev-dependencies]
tests_only = { path = \"../handler\" }

[target.'cfg(unix)'.dependencies]
unix = { path = \"../unix\" }

[target.'cfg(unix)'.dev-dependencies]
unix_tests = { path = \"../unix\" }
";
        let path = |p: &str| Origin::Path(p.into());
        assert_eq!(
            read_names(source),
            vec![
                (6, "domain".into(), path("../domain")),
                (8, "utils".into(), Origin::Workspace),
                (9, "core".into(), path("../domain")),
                (11, "infrastructure".into(), path("../infrastructure")),
                (15, "handler".into(), path("../handler")),
                (18, "old".into(), path("../old")),
                (24, "unix".into(), path("../unix")),
            ]
        );
    }

    #[test]
    fn dotted_keys_at_the_top_are_read() {
        assert_eq!(
            read_names("dependencies.domain.path = \"../domain\"\n"),
            vec![(1, "domain".into(), Origin::Path("../domain".into()))]
        );
    }

    #[test]
    fn the_workspace_is_read() {
        let manifest = read(
            "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.dependencies]\ndomain = { path = \"crates/domain\" }\n\
             serde = \"1\"\n",
        )
        .unwrap();
        assert!(manifest.is_workspace && !manifest.is_package);
        assert_eq!(manifest.workspace, None);
        assert_eq!(
            manifest.workspace_dependencies,
            BTreeMap::from([
                ("domain".into(), Some("crates/domain".into())),
                ("serde".into(), None),
            ])
        );
        let member = read("[package]\nname = \"a\"\nworkspace = \"../..\"\n").unwrap();
        assert!(!member.is_workspace && member.is_package);
        assert_eq!(member.workspace.as_deref(), Some("../.."));
    }

    #[test]
    fn a_manifest_that_is_not_toml_says_where() {
        let (line, why) = read("[package]\nname = \"a\"\n[dependencies\n").unwrap_err();
        assert_eq!(line, 3);
        assert!(!why.is_empty() && !why.contains('\n'), "{why}");
    }
}
