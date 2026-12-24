//! The packages of a workspace, as the package manager of a monorepo lists them: which file lists them in each stack
//! ([`files`]), what it says ([`Members::read`]), and which directories of the project those are ([`Members::dirs`]).
//! `rotproof init` drafts the units of a new declaration from them (`units_draft.rs`).
//!
//! Three dialects are read, each as its tool documents it: `workspaces` of `package.json` (npm, Yarn and Bun: a list,
//! or a table with the list in `packages`), `packages` of `pnpm-workspace.yaml`, which pnpm reads in place of
//! `workspaces`, and `members` and `exclude` of `[tool.uv.workspace]` in `pyproject.toml`. In the first two a pattern
//! that starts with `!` leaves packages out. The workspace of Cargo is not read: its members are the crates of the
//! layers, and a crate with a manifest of its own is no unit.
//!
//! What is read is a start for a person to edit, so two things are simpler than in the tools: a pattern that leaves
//! packages out counts wherever it is in the list (npm lets a later one take them in again), and one that climbs out
//! of the root matches nothing, as nothing there is the project's.

use serde_json::Value;
use yaml_rust2::{Yaml, YamlLoader};

use crate::glob::{Dialect, Globs};
use crate::layers::Language;
use crate::paths::{file_name, parent};

const PNPM: &str = "pnpm-workspace.yaml";
const NPM: &str = "package.json";
const UV: &str = "pyproject.toml";

/// The directory of installed packages, which holds a link to each member: no tool looks for a member in it.
pub const INSTALLED: &str = "node_modules";

/// The files at the root that may list the members of a workspace in `language`: the first that is there decides, as
/// pnpm does not read `package.json` for them. None for a stack whose workspace lists no packages that could be units.
pub fn files(language: Language) -> &'static [&'static str] {
    match language {
        Language::TypeScript => &[PNPM, NPM],
        Language::Python => &[UV],
        Language::Rust => &[],
    }
}

/// The members a workspace lists, as patterns of directories from the root.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Members {
    take: Vec<String>,
    leave: Vec<String>,
}

impl Members {
    /// What `text`, the file `file` of [`files`], says of the members. `None` when it declares no workspace, and `Err`
    /// with why when it cannot be read.
    pub fn read(file: &str, text: &str) -> Result<Option<Members>, String> {
        match file {
            PNPM => pnpm(text),
            NPM => npm(text),
            _ => uv(text),
        }
    }

    /// The directories, in order, that the patterns match and that hold a file named `manifest`, among `files`, the
    /// files of the project. The root is not one of them, whatever a pattern says. `Err` with the pattern that cannot
    /// be read, and why.
    pub fn dirs(&self, files: &[String], manifest: &str) -> Result<Vec<String>, String> {
        let dialect = Dialect {
            case_sensitive: true,
            skipped: vec![INSTALLED.to_string()],
        };
        let globs = Globs::new(&self.take, &self.leave, &dialect)
            .map_err(|(pattern, why)| format!("the pattern {pattern:?}: {why}"))?;
        let packages: Vec<String> = files
            .iter()
            .filter(|path| file_name(path) == manifest && !parent(path).is_empty())
            .map(|path| parent(path).to_string())
            .collect();
        let mut dirs = globs.expanded(&packages).matched;
        dirs.sort();
        Ok(dirs)
    }

    /// The members `patterns` list where one that starts with `!` leaves packages out: twice is not at all, as npm
    /// counts them.
    fn negated(patterns: &[String]) -> Members {
        let mut members = Members::default();
        for pattern in patterns {
            let bare = pattern.trim_start_matches('!');
            let list = if (pattern.len() - bare.len()) % 2 == 1 {
                &mut members.leave
            } else {
                &mut members.take
            };
            list.extend(from_root(bare));
        }
        members
    }
}

/// A pattern as one from the root: without the `./` or `/` it may start with and the `/` it may end with. `None` for
/// the root itself.
fn from_root(pattern: &str) -> Option<String> {
    let parts: Vec<&str> = pattern
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The strings of the list `field`, or why it is no list of them.
fn strings<T>(
    field: &str,
    items: &[T],
    string: impl Fn(&T) -> Option<&str>,
) -> Result<Vec<String>, String> {
    items
        .iter()
        .map(|item| string(item).map(String::from))
        .collect::<Option<_>>()
        .ok_or_else(|| format!("{field} holds something that is no string"))
}

fn npm(text: &str) -> Result<Option<Members>, String> {
    let manifest: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let declared = match manifest.get("workspaces") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Object(table)) => match table.get("packages") {
            None => return Ok(None),
            Some(packages) => packages,
        },
        Some(list) => list,
    };
    let list = declared
        .as_array()
        .ok_or("workspaces is no list of directories")?;
    let patterns = strings("workspaces", list, Value::as_str)?;
    Ok(Some(Members::negated(&patterns)))
}

fn pnpm(text: &str) -> Result<Option<Members>, String> {
    let documents = YamlLoader::load_from_str(text).map_err(|e| e.to_string())?;
    // A file with no `packages` holds settings alone: the root is then the only package
    let Some(packages) = documents
        .first()
        .and_then(Yaml::as_hash)
        .and_then(|table| table.get(&Yaml::String("packages".to_string())))
        .filter(|packages| !packages.is_null())
    else {
        return Ok(None);
    };
    let list = packages
        .as_vec()
        .ok_or("packages is no list of directories")?;
    let patterns = strings("packages", list, Yaml::as_str)?;
    Ok(Some(Members::negated(&patterns)))
}

fn uv(text: &str) -> Result<Option<Members>, String> {
    let manifest: toml::Table = toml::from_str(text).map_err(|e| e.message().to_string())?;
    let Some(workspace) = manifest
        .get("tool")
        .and_then(|tool| tool.get("uv"))
        .and_then(|uv| uv.get("workspace"))
    else {
        return Ok(None);
    };
    let list = |field: &str| -> Result<Vec<String>, String> {
        let Some(value) = workspace.get(field) else {
            return Ok(Vec::new());
        };
        let list = value
            .as_array()
            .ok_or_else(|| format!("{field} of [tool.uv.workspace] is no list of directories"))?;
        let patterns = strings(field, list, toml::Value::as_str)?;
        Ok(patterns.iter().filter_map(|p| from_root(p)).collect())
    };
    Ok(Some(Members {
        take: list("members")?,
        leave: list("exclude")?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn dirs(file: &str, text: &str, files: &[&str], manifest: &str) -> Vec<String> {
        Members::read(file, text)
            .unwrap()
            .expect("a workspace is declared")
            .dirs(&paths(files), manifest)
            .unwrap()
    }

    #[test]
    fn npm_lists_the_directories_that_hold_a_package_json_in_either_shape() {
        let files = [
            "package.json",
            "apps/web/package.json",
            "packages/billing/package.json",
            "packages/billing/fixtures/a/package.json",
            "packages/notes/README.md",
            "tools/x/package.json",
        ];
        for text in [
            r#"{ "workspaces": ["./packages/*", "apps/web/"] }"#,
            r#"{ "workspaces": { "packages": ["/packages/*", "apps/web"], "nohoist": [] } }"#,
        ] {
            assert_eq!(
                dirs(NPM, text, &files, "package.json"),
                ["apps/web", "packages/billing"],
                "{text}"
            );
        }
    }

    #[test]
    fn a_pattern_after_an_exclamation_mark_leaves_packages_out_and_two_marks_do_not() {
        let files = [
            "packages/a/package.json",
            "packages/a/test/fixture/package.json",
            "packages/b/package.json",
        ];
        let npm = r#"{ "workspaces": ["packages/**", "!packages/b", "!!packages/a"] }"#;
        assert_eq!(
            dirs(NPM, npm, &files, "package.json"),
            ["packages/a", "packages/a/test/fixture"]
        );
        let pnpm = "packages:\n  - 'packages/**'\n  # fixtures\n  - '!**/test/**'\n";
        assert_eq!(
            dirs(PNPM, pnpm, &files, "package.json"),
            ["packages/a", "packages/b"]
        );
    }

    #[test]
    fn uv_lists_members_and_excludes_some() {
        let text = "[project]\nname = \"acme\"\n\n[tool.uv.workspace]\nmembers = [\"packages/*\"]\nexclude = [\"packages/seeds\"]\n";
        let files = [
            "pyproject.toml",
            "packages/bird-feeder/pyproject.toml",
            "packages/seeds/pyproject.toml",
        ];
        assert_eq!(
            dirs(UV, text, &files, "pyproject.toml"),
            ["packages/bird-feeder"]
        );
    }

    #[test]
    fn the_root_what_is_outside_it_and_what_is_installed_are_no_members() {
        let text = r#"{ "workspaces": [".", "../other", "*", "**"] }"#;
        let files = [
            "package.json",
            "app/package.json",
            "node_modules/@acme/app/package.json",
            "app/node_modules/x/package.json",
        ];
        assert_eq!(dirs(NPM, text, &files, "package.json"), ["app"]);
    }

    #[test]
    fn a_file_that_declares_no_workspace_is_told_from_one_that_cannot_be_read() {
        for (file, text) in [
            (NPM, r#"{ "name": "x" }"#),
            (NPM, r#"{ "workspaces": null }"#),
            (NPM, r#"{ "workspaces": { "nohoist": ["x"] } }"#),
            (PNPM, ""),
            (PNPM, "catalog:\n  react: 19.0.0\n"),
            (PNPM, "packages:\n"),
            (UV, "[project]\nname = \"x\"\n"),
            (UV, "[tool.uv]\npackage = false\n"),
        ] {
            assert_eq!(Members::read(file, text), Ok(None), "{file}: {text}");
        }
        for (file, text, said) in [
            (NPM, "{", "EOF"),
            (NPM, r#"{ "workspaces": "packages/*" }"#, "no list"),
            (NPM, r#"{ "workspaces": [1] }"#, "no string"),
            (PNPM, "packages: packages/*\n", "no list"),
            (PNPM, "packages: [\n", ""),
            (UV, "[tool.uv.workspace\n", ""),
            (UV, "[tool.uv.workspace]\nmembers = \"x\"\n", "no list"),
            (UV, "[tool.uv.workspace]\nexclude = [1]\n", "no string"),
        ] {
            let why = Members::read(file, text).unwrap_err();
            assert!(!why.is_empty() && why.contains(said), "{file}: {why}");
        }
        let odd = Members::read(NPM, r#"{ "workspaces": ["packages/[a"] }"#)
            .unwrap()
            .unwrap();
        let why = odd.dirs(&[], "package.json").unwrap_err();
        assert!(why.contains(r#""packages/[a""#), "{why}");
    }

    #[test]
    fn a_stack_reads_the_files_of_its_own_tools_and_rust_none() {
        assert_eq!(files(Language::TypeScript), [PNPM, NPM]);
        assert_eq!(files(Language::Python), [UV]);
        assert!(files(Language::Rust).is_empty());
    }
}
