//! The units a new declaration starts from in a monorepo: one for each package of its workspace that holds code
//! ([`drafted`]), which `rotproof init` writes as `[[unit]]` tables in force, for a person to edit.
//!
//! A draft says only what the tree says: the name, where the layers go (`path`), where the manifest is (`root`), and
//! the layout's entry file when it is there. It never says `shared`, which opens a unit to all the others, nor
//! `absent`: both are what a person decides. The rules a unit is read by are not written here again: a package is
//! drafted only when [`declared`] reads the declaration with it, and is left out with what that says otherwise, so a
//! declaration `rotproof init` writes is never one it cannot read.
//!
//! - **In TypeScript** the layers go in the `src/` of the package when it holds code, and in the package itself when
//!   not. The unit is named for the directory of the package.
//! - **In Python** they go in each import package of the package: a directory of its `src/` that holds code, or else a
//!   directory in it that holds an `__init__.py`. A package with neither (an app of a few files) is itself the
//!   directory. A directory that holds a layer already is where the layers sit. The unit is named for that directory,
//!   as Python imports it.
//! - **The root** of the workspace is a package too, but holds code of no package as well (a script, a configuration):
//!   it is drafted only for what sits where a package keeps its code, and `rotproof check` names the rest.

use crate::declaration::{DECLARATION, Entries, UnitDeclaration};
use crate::layers::{Language, Layout, Table};
use crate::paths::{file_name, inside, join, within};
use crate::units::{declared, shown};
use crate::workspace::INSTALLED;

/// The units drafted from the packages of a workspace.
#[derive(Debug, Default)]
pub struct Drafted {
    /// Every unit, the one of the root first, then those of the members in their order. Read together they are a
    /// declaration of units with nothing wrong in it
    pub units: Vec<UnitDeclaration>,
    /// Each directory no unit was drafted for, from the root, and why
    pub left: Vec<(String, String)>,
}

/// The units of the project named `project`, whose workspace has its `members` (directories from the root), read from
/// `files`, every file of the project, for `layout` of the stack `stack`.
pub fn drafted(
    stack: &str,
    layout: &Layout,
    table: &Table,
    project: &str,
    members: &[String],
    files: &[String],
) -> Drafted {
    let code: Vec<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|path| layout.has_comments(file_name(path)))
        .filter(|path| !path.split('/').any(|part| part == INSTALLED))
        .collect();
    let mut found = Drafted::default();
    for package in std::iter::once("").chain(members.iter().map(String::as_str)) {
        let code = own_code(package, members, &code);
        if code.is_empty() {
            if !package.is_empty() {
                let why = format!("holds no code of the {stack} stack");
                found.left.push((package.to_string(), why));
            }
            continue;
        }
        let paths = match layout.language {
            Language::Python => python_paths(layout, table, package, &code),
            _ => vec![source_path(package, &code)],
        };
        // The root's code that sits in no package is no unit, unless the layers of a Python project sit there
        let paths: Vec<String> = paths
            .into_iter()
            .filter(|path| {
                !(package.is_empty() && path.is_empty())
                    || layout.language == Language::Python && holds_layer(layout, table, "", &code)
            })
            .collect();
        for path in &paths {
            let name = match layout.language {
                Language::Python if !path.is_empty() => file_name(path).to_string(),
                _ if package.is_empty() => named(project),
                _ => named(file_name(package)),
            };
            let entry = entries(layout, package, path, paths.len() == 1, &code);
            let unit = UnitDeclaration {
                name,
                path: shown(path).to_string(),
                shared: false,
                entry: Entries::Many(entry),
                root: (path != package).then(|| shown(package).to_string()),
                absent: Vec::new(),
                allowed: Default::default(),
            };
            let mut units = found.units.clone();
            units.push(unit);
            let (_, wrong) = declared(stack, layout, table, "", &units);
            if wrong.is_empty() {
                found.units = units;
            } else {
                let prefix = format!("{DECLARATION}: ");
                let why: Vec<&str> = wrong
                    .iter()
                    .map(|line| line.strip_prefix(&prefix).unwrap_or(line))
                    .collect();
                found.left.push((shown(path).to_string(), why.join("; ")));
            }
        }
    }
    found
}

/// The files of `code` that are of the package in `package`: in it, and in no member inside it.
fn own_code<'a>(package: &str, members: &[String], code: &[&'a str]) -> Vec<&'a str> {
    let inner: Vec<&String> = members
        .iter()
        .filter(|member| *member != package && inside(member, package))
        .collect();
    code.iter()
        .copied()
        .filter(|path| inside(path, package))
        .filter(|path| !inner.iter().any(|member| within(path, member)))
        .collect()
}

/// Where the layers of a TypeScript package go: its `src/` when code is there, or the package itself.
fn source_path(package: &str, code: &[&str]) -> String {
    let src = join(package, "src");
    if code.iter().any(|path| within(path, &src)) {
        src
    } else {
        package.to_string()
    }
}

/// Where the layers of a Python package go: each of its import packages, or the package itself.
fn python_paths(layout: &Layout, table: &Table, package: &str, code: &[&str]) -> Vec<String> {
    let src = join(package, "src");
    let no_layers = layout.not_layers_in(package);
    for holder in [src.as_str(), package] {
        if holds_layer(layout, table, holder, code) {
            return vec![holder.to_string()];
        }
        let packages: Vec<String> = directories(holder, code)
            .into_iter()
            .filter(|dir| {
                // Beside `src/` sit directories of scripts too: only an `__init__.py` says which are imported
                holder == src
                    || (code.contains(&join(dir, "__init__.py").as_str())
                        && !no_layers.contains(dir))
            })
            .collect();
        if !packages.is_empty() {
            return packages;
        }
    }
    vec![package.to_string()]
}

/// The directories directly in `holder` that hold some of `code`, in order.
fn directories(holder: &str, code: &[&str]) -> Vec<String> {
    let start = if holder.is_empty() {
        String::new()
    } else {
        format!("{holder}/")
    };
    let mut found: Vec<String> = code
        .iter()
        .filter_map(|path| path.strip_prefix(&start)?.split_once('/'))
        .map(|(name, _)| join(holder, name))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// Whether a layer sits directly in `holder`, by its name and the code in it.
fn holds_layer(layout: &Layout, table: &Table, holder: &str, code: &[&str]) -> bool {
    let places = layout.places(table);
    directories(holder, code).iter().any(|dir| {
        places
            .iter()
            .any(|place| place.parent.is_none() && file_name(&place.path) == file_name(dir))
    })
}

/// The entry files of the unit at `path`, of the package `package`, that are there: the layout's, where a project of
/// one unit has it, in the package when the unit is its `only` one, and in the unit's own directory.
fn entries(layout: &Layout, package: &str, path: &str, only: bool, code: &[&str]) -> Vec<String> {
    let Some(entry) = &layout.entry else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for at in [
        only.then(|| join(package, entry)),
        Some(join(path, file_name(entry))),
    ]
    .into_iter()
    .flatten()
    {
        if code.contains(&at.as_str()) && !found.contains(&at) {
            found.push(at);
        }
    }
    found
}

/// The name of a directory, or of the project, as a unit is named: in lowercase, every other character than a letter,
/// a digit or `_` an `_`, and none at the ends.
fn named(name: &str) -> String {
    let name: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    name.trim_matches('_').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::{layout, table};

    fn draft(stack: &str, members: &[&str], files: &[&str]) -> Drafted {
        let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        drafted(
            stack,
            &layout(stack, "none").unwrap(),
            &table(),
            "Acme Shop",
            &strings(members),
            &strings(files),
        )
    }

    /// Each unit as `name path root entries`, `-` for a root it does not say
    fn said(found: &Drafted) -> Vec<String> {
        found
            .units
            .iter()
            .map(|unit| {
                assert!(!unit.shared && unit.absent.is_empty() && unit.allowed.is_empty());
                let entry = unit.entry.to_vec().join(",");
                format!(
                    "{} {} {} {entry}",
                    unit.name,
                    unit.path,
                    unit.root.as_deref().unwrap_or("-")
                )
                .trim_end()
                .to_string()
            })
            .collect()
    }

    #[test]
    fn a_typescript_package_is_a_unit_in_its_src_or_in_itself() {
        let found = draft(
            "typescript",
            &[
                "apps/web",
                "packages/flat",
                "packages/tsconfig",
                "packages/ui-kit",
            ],
            &[
                "apps/web/package.json",
                "apps/web/src/App.tsx",
                "apps/web/src/main.tsx",
                "apps/web/vite.config.ts",
                "packages/flat/index.ts",
                "packages/tsconfig/base.json",
                "packages/tsconfig/node_modules/x/index.js",
                "packages/ui-kit/src/Button.tsx",
                "vite.config.ts",
            ],
        );
        assert_eq!(
            said(&found),
            [
                "web apps/web/src apps/web apps/web/src/main.tsx",
                "flat packages/flat -",
                "ui_kit packages/ui-kit/src packages/ui-kit",
            ]
        );
        assert_eq!(
            found.left,
            [(
                "packages/tsconfig".to_string(),
                "holds no code of the typescript stack".to_string()
            )]
        );
    }

    #[test]
    fn a_python_package_is_a_unit_for_each_directory_it_is_imported_as() {
        let found = draft(
            "python",
            &[
                "apps/cli",
                "apps/tool",
                "packages/acme-kernel",
                "packages/flat",
                "packages/two",
            ],
            &[
                "apps/cli/__main__.py",
                "apps/cli/args.py",
                "apps/tool/domain/rules.py",
                "apps/tool/main.py",
                "packages/acme-kernel/src/acme_kernel/__init__.py",
                "packages/acme-kernel/src/acme_kernel/__main__.py",
                "packages/acme-kernel/tests/test_money.py",
                "packages/flat/flat_api/__init__.py",
                "packages/flat/scripts/make.py",
                "packages/flat/tests/__init__.py",
                "packages/two/__main__.py",
                "packages/two/src/one/__init__.py",
                "packages/two/src/other/x.py",
            ],
        );
        assert_eq!(
            said(&found),
            [
                "cli apps/cli - apps/cli/__main__.py",
                "tool apps/tool -",
                "acme_kernel packages/acme-kernel/src/acme_kernel packages/acme-kernel \
                 packages/acme-kernel/src/acme_kernel/__main__.py",
                "flat_api packages/flat/flat_api packages/flat",
                // An entry file of a package that is two units is of neither for certain
                "one packages/two/src/one packages/two",
                "other packages/two/src/other packages/two",
            ]
        );
        assert!(found.left.is_empty(), "{:?}", found.left);
    }

    #[test]
    fn the_root_is_a_unit_only_where_a_package_keeps_its_code() {
        let python = |files: &[&str]| said(&draft("python", &["packages/a"], files));
        let member = "packages/a/src/a/__init__.py";
        assert_eq!(
            python(&[member, "noxfile.py", "scripts/make.py"]),
            ["a packages/a/src/a packages/a"]
        );
        assert_eq!(
            python(&[member, "src/albatross/__init__.py", "__main__.py"]),
            [
                "albatross src/albatross . __main__.py",
                "a packages/a/src/a packages/a"
            ]
        );
        // The layers of a project that was one unit
        assert_eq!(
            python(&[member, "domain/__init__.py"]),
            ["acme_shop . -", "a packages/a/src/a packages/a"]
        );
        let typescript = |files: &[&str]| said(&draft("typescript", &["packages/a"], files));
        let member = "packages/a/src/index.ts";
        // A directory named like a layer beside `src/` is none in TypeScript, whose layers sit in `src/`
        assert_eq!(
            typescript(&[member, "eslint.config.js", "domain/x.ts"]),
            ["a packages/a/src packages/a"]
        );
        assert_eq!(
            typescript(&[member, "src/main.tsx"]),
            [
                "acme_shop src . src/main.tsx",
                "a packages/a/src packages/a"
            ]
        );
    }

    #[test]
    fn code_is_of_the_innermost_member() {
        let found = draft(
            "typescript",
            &["packages/a", "packages/a/src/b"],
            &["packages/a/index.ts", "packages/a/src/b/src/x.ts"],
        );
        assert_eq!(
            said(&found),
            ["a packages/a -", "b packages/a/src/b/src packages/a/src/b"]
        );
    }

    #[test]
    fn a_package_the_rules_of_units_refuse_is_left_out_with_what_they_say() {
        let found = draft(
            "python",
            &["apps/my-cli", "packages/a", "packages/b", "packages/queue"],
            &[
                "apps/my-cli/main.py",
                "packages/a/src/core/__init__.py",
                "packages/b/src/core/__init__.py",
                "packages/queue/src/queue/__init__.py",
            ],
        );
        assert_eq!(said(&found), ["core packages/a/src/core packages/a"]);
        let left = |dir: &str| {
            &found
                .left
                .iter()
                .find(|(at, _)| at == dir)
                .unwrap_or_else(|| panic!("{dir}: {:?}", found.left))
                .1
        };
        assert!(left("apps/my-cli").starts_with("unit name \"my-cli\" is not a name"));
        assert!(left("packages/b/src/core").starts_with("two units are named \"core\"; "));
        assert!(left("packages/queue/src/queue").contains("standard library"));
        // Two packages of one name, and one that starts with a digit
        let found = draft(
            "typescript",
            &["apps/docs", "packages/3d", "packages/docs"],
            &[
                "apps/docs/src/x.ts",
                "packages/3d/src/x.ts",
                "packages/docs/src/x.ts",
            ],
        );
        assert_eq!(said(&found), ["docs apps/docs/src apps/docs"]);
        assert_eq!(found.left.len(), 2);
        assert_eq!(
            found.left[1],
            (
                "packages/docs/src".to_string(),
                "two units are named \"docs\"".to_string()
            )
        );
    }
}
