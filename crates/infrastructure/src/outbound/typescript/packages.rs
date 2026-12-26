//! The packages of a TypeScript project's units, from the `package.json` at each unit's `root` (the project's root for
//! the implicit unit), and the `imports` a `#` specifier resolves through, from those and the project's root. Where an
//! import lands through them is the rule of `landing.rs` ([`Aliases::package`](domain::landing::Aliases::package) and
//! [`Aliases::through_imports`](domain::landing::Aliases::through_imports)); this reads the files that say it.
//!
//! As the aliases are, a file that cannot be read is a problem of the [`Aliases`](domain::landing::Aliases), not an
//! error, so the check can name it; an error is a file the tree cannot read at all. A `package.json` that is not there
//! is no problem.
//!
//! The rule: "TypeScript imports" in SPECIFICATION.md.

use std::io;

use serde_json::Value;

use domain::landing::{Package, SubpathImports, Target};
use domain::paths::join;
use domain::tree::with_lf;
use protocol::outbound::Tree;

/// What the `package.json` files say.
#[derive(Debug, Default)]
pub struct Packages {
    /// The packages of the units
    pub packages: Vec<Package>,
    /// The `imports` of every `package.json` read, the project's own too
    pub imports: Vec<SubpathImports>,
    /// What could not be read, each with the file it is in
    pub problems: Vec<String>,
}

/// The packages of the units whose roots are `roots` (from the root of the tree, each read once), and the `imports` of
/// those and of the `package.json` at `home`, the root of the project, which is the package of no unit unless a unit's
/// root is there.
pub fn packages(tree: &dyn Tree, roots: &[String], home: &str) -> io::Result<Packages> {
    let mut found = Packages::default();
    let mut seen: Vec<&str> = Vec::new();
    let home_too = (!roots.iter().any(|root| root == home)).then_some(home);
    for (root, of_unit) in roots
        .iter()
        .map(|root| (root.as_str(), true))
        .chain(home_too.map(|home| (home, false)))
    {
        if seen.contains(&root) {
            continue;
        }
        seen.push(root);
        let config = join(root, "package.json");
        // What is not known when the file cannot be read
        let unknown = if of_unit {
            "the package it names is"
        } else {
            "where its imports lead is"
        };
        // A directory of that name is no manifest, as the dependencies check reads it
        if tree.found(&config) == Some(true) {
            continue;
        }
        let text = match tree.read(&config) {
            Ok(text) => with_lf(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                found.problems.push(format!(
                    "{config}: cannot be read as UTF-8, so {unknown} not known"
                ));
                continue;
            }
            Err(e) => return Err(io::Error::new(e.kind(), format!("{config}: {e}"))),
        };
        let json = match serde_json::from_str::<Value>(&text) {
            Ok(json) => json,
            Err(e) => {
                found.problems.push(format!(
                    "{config}: cannot be read as JSON ({e}), so {unknown} not known"
                ));
                continue;
            }
        };
        if of_unit {
            match package(&json, root, &config) {
                Ok(Some(package)) => found.packages.push(package),
                Ok(None) => {}
                Err(problem) => found.problems.push(problem),
            }
        }
        match imports(&json) {
            Ok(entries) => found.imports.push(SubpathImports {
                root: root.to_string(),
                config,
                entries,
            }),
            Err(why) => found.problems.push(format!(
                "{config}: imports {why}, so where a specifier that starts with # lands is not known"
            )),
        }
    }
    Ok(found)
}

/// The entries of `imports` in one `package.json`, `None` when it has none: a map whose keys all start with `#`. The
/// reason when it is not.
fn imports(json: &Value) -> Result<Option<Vec<(String, Target)>>, String> {
    let map = match json.get("imports") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Object(map)) => map,
        Some(other) => {
            return Err(format!(
                "holds {other}, which is no map of names that start with #"
            ));
        }
    };
    if let Some(key) = map.keys().find(|key| !key.starts_with('#')) {
        return Err(format!("maps {key:?}, which does not start with #"));
    }
    map.iter()
        .map(|(key, value)| Ok((key.clone(), target(value)?)))
        .collect::<Result<_, String>>()
        .map(Some)
}

/// The package one `package.json` says, `None` when it names none, or the problem when Rotproof cannot read how it
/// exports.
fn package(json: &Value, root: &str, config: &str) -> Result<Option<Package>, String> {
    let Some(name) = json.get("name").and_then(Value::as_str) else {
        return Ok(None);
    };
    let text = |key: &str| json.get(key).and_then(Value::as_str).map(str::to_string);
    Ok(Some(Package {
        name: name.to_string(),
        root: root.to_string(),
        config: config.to_string(),
        exports: match json.get("exports") {
            None | Some(Value::Null) => None,
            Some(exports) => Some(entries(exports).map_err(|why| {
                format!("{config}: exports {why}, so the package {name} is not known")
            })?),
        },
        types: text("types").or_else(|| text("typings")),
        main: text("main"),
    }))
}

/// The entries of `exports`: a map whose keys all start with `.` is the subpaths, and anything else (a string, a list,
/// a map of conditions) is the entry `.`. The reason when it is none of these.
fn entries(exports: &Value) -> Result<Vec<(String, Target)>, String> {
    let Value::Object(map) = exports else {
        return Ok(vec![(".".to_string(), target(exports)?)]);
    };
    let dotted = map.keys().filter(|key| key.starts_with('.')).count();
    if dotted == 0 {
        return Ok(vec![(".".to_string(), target(exports)?)]);
    }
    if dotted != map.len() {
        return Err("mixes subpaths (keys that start with `.`) and conditions".to_string());
    }
    map.iter()
        .map(|(key, value)| Ok((key.clone(), target(value)?)))
        .collect()
}

/// What one entry leads to.
fn target(value: &Value) -> Result<Target, String> {
    match value {
        Value::String(path) => Ok(Target::Path(path.clone())),
        Value::Null => Ok(Target::Nothing),
        Value::Array(list) => list
            .iter()
            .map(target)
            .collect::<Result<_, _>>()
            .map(Target::Any),
        Value::Object(map) => map
            .iter()
            .map(|(condition, value)| Ok((condition.clone(), target(value)?)))
            .collect::<Result<_, _>>()
            .map(Target::Conditions),
        other => Err(format!(
            "holds {other}, which is no path, list or conditions"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::landing::Reach;

    fn read(files: &[(&str, &str)], roots: &[&str]) -> (Vec<Package>, Vec<String>) {
        let found = read_in(files, roots, "");
        (found.packages, found.problems)
    }

    fn read_in(files: &[(&str, &str)], roots: &[&str], home: &str) -> Packages {
        let root = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let full = root.path().join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        }
        let roots: Vec<String> = roots.iter().map(|r| r.to_string()).collect();
        packages(&crate::outbound::disk::Disk::new(root.path()), &roots, home).unwrap()
    }

    fn only(exports: &str) -> Package {
        let text = format!("{{ \"name\": \"@acme/billing\", \"exports\": {exports} }}");
        let (mut found, problems) = read(
            &[("packages/billing/package.json", &text)],
            &["packages/billing"],
        );
        assert_eq!(problems, Vec::<String>::new());
        found.pop().unwrap()
    }

    fn at(package: &Package, sub: &str) -> Option<String> {
        match package.reach(sub) {
            Reach::At(path) => path,
            Reach::Unlisted { .. } | Reach::Missing { .. } | Reach::Unmapped { .. } => None,
        }
    }

    #[test]
    fn a_package_json_with_a_name_makes_a_package_at_each_root_once() {
        let (found, problems) = read(
            &[
                (
                    "packages/billing/package.json",
                    "{ \"name\": \"@acme/billing\", \"types\": \"./src/index.ts\", \"main\": \"dist/index.js\" }",
                ),
                ("packages/nameless/package.json", "{ \"private\": true }"),
            ],
            &[
                "packages/billing",
                "packages/billing",
                "packages/nameless",
                "packages/none",
            ],
        );
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "@acme/billing");
        assert_eq!(found[0].config, "packages/billing/package.json");
        assert_eq!(found[0].exports, None);
        assert_eq!(found[0].types.as_deref(), Some("./src/index.ts"));
        assert_eq!(found[0].main.as_deref(), Some("dist/index.js"));
    }

    #[test]
    fn what_cannot_be_read_is_a_problem_once_for_each_file() {
        let (found, problems) = read(
            &[
                ("a/package.json", "{ not json"),
                ("b/package.json", "{ \"name\": \"b\", \"exports\": 3 }"),
                (
                    "c/package.json",
                    "{ \"name\": \"c\", \"exports\": { \".\": \"./x.ts\", \"import\": \"./y.ts\" } }",
                ),
                (
                    "d/package.json",
                    "{ \"name\": \"d\", \"exports\": { \"./x\": { \"import\": 4 } } }",
                ),
            ],
            &["a", "a", "b", "c", "d"],
        );
        assert!(found.is_empty(), "{found:?}");
        assert_eq!(problems.len(), 4, "{problems:#?}");
        assert!(problems[0].starts_with("a/package.json: cannot be read as JSON ("));
        assert!(
            problems[1].starts_with(
                "b/package.json: exports holds 3, which is no path, list or conditions"
            )
        );
        assert!(problems[1].ends_with("so the package b is not known"));
        assert_eq!(
            problems[2],
            "c/package.json: exports mixes subpaths (keys that start with `.`) and conditions, so the package c is not known"
        );
        assert!(problems[3].contains("holds 4"));
    }

    #[test]
    fn a_package_at_the_root_of_the_project_is_read_too() {
        let (found, _) = read(&[("package.json", "{ \"name\": \"acme\" }")], &[""]);
        assert_eq!(found[0].config, "package.json");
        assert_eq!(found[0].reach("src/x"), Reach::At(Some("src/x".into())));
    }

    #[test]
    fn exports_as_a_string_or_conditions_is_the_package_itself() {
        let string = only("\"./src/index.ts\"");
        assert_eq!(
            at(&string, ""),
            Some("packages/billing/src/index.ts".into())
        );
        assert!(matches!(string.reach("domain"), Reach::Unlisted { .. }));
        let conditions =
            only("{ \"node\": \"./n.js\", \"import\": \"./src/i.ts\", \"default\": \"./d.js\" }");
        assert_eq!(
            at(&conditions, ""),
            Some("packages/billing/src/i.ts".into())
        );
        let list = only("[\"./a.ts\", \"./b.ts\"]");
        assert_eq!(at(&list, ""), Some("packages/billing/a.ts".into()));
    }

    #[test]
    fn exports_as_subpaths_lists_exactly_the_subpaths_it_names() {
        let package = only(
            "{ \".\": \"./src/index.ts\", \"./protocol/inbound\": \"./src/protocol/inbound/index.ts\", \
             \"./package.json\": \"./package.json\" }",
        );
        assert_eq!(
            at(&package, ""),
            Some("packages/billing/src/index.ts".into())
        );
        assert_eq!(
            at(&package, "protocol/inbound"),
            Some("packages/billing/src/protocol/inbound/index.ts".into())
        );
        assert_eq!(
            at(&package, "package.json"),
            Some("packages/billing/package.json".into())
        );
        // A subpath that is a directory of one it lists is not listed
        assert_eq!(
            package.reach("protocol/inbound/x"),
            Reach::Unlisted {
                config: "packages/billing/package.json".into()
            }
        );
        assert!(matches!(package.reach("domain"), Reach::Unlisted { .. }));
    }

    #[test]
    fn a_pattern_with_one_star_takes_the_longest_prefix_and_what_the_star_matched() {
        let package = only(
            "{ \"./*\": \"./src/*.ts\", \"./protocol/*\": { \"types\": \"./src/protocol/*/index.ts\", \"default\": \"./x.js\" }, \
             \"./protocol/internal/*\": null, \"./css/*.css\": \"./styles/*.css\" }",
        );
        assert_eq!(
            at(&package, "domain"),
            Some("packages/billing/src/domain.ts".into())
        );
        assert_eq!(
            at(&package, "protocol/inbound"),
            Some("packages/billing/src/protocol/inbound/index.ts".into())
        );
        assert_eq!(
            at(&package, "css/a.css"),
            Some("packages/billing/styles/a.css".into())
        );
        // `null` takes a subpath out, and a star matches at least a character
        assert!(matches!(
            package.reach("protocol/internal/db"),
            Reach::Unlisted { .. }
        ));
        let only_protocol = only("{ \"./protocol/*\": \"./src/protocol/*.ts\" }");
        assert!(matches!(
            only_protocol.reach("protocol/"),
            Reach::Unlisted { .. }
        ));
        assert!(matches!(
            only_protocol.reach("protocol"),
            Reach::Unlisted { .. }
        ));
    }

    #[test]
    fn the_first_of_types_import_and_default_that_leads_to_a_path_is_taken() {
        let package = only(
            "{ \"./a\": { \"default\": \"./a-default.ts\", \"import\": \"./a-import.ts\", \"types\": \"./a-types.ts\" }, \
             \"./b\": { \"require\": \"./b.cjs\", \"import\": { \"node\": \"./n.js\", \"default\": \"./b-import.ts\" } }, \
             \"./c\": { \"require\": \"./c.cjs\", \"node\": \"./c.js\" }, \"./d\": { \"types\": null, \"default\": \"./d.ts\" }, \
             \"./e\": \"src/e.ts\" }",
        );
        assert_eq!(
            at(&package, "a"),
            Some("packages/billing/a-types.ts".into())
        );
        assert_eq!(
            at(&package, "b"),
            Some("packages/billing/b-import.ts".into())
        );
        // Only conditions Rotproof does not take, or a path not written `./...`: no path
        assert!(matches!(package.reach("c"), Reach::Unlisted { .. }));
        assert_eq!(at(&package, "d"), Some("packages/billing/d.ts".into()));
        assert!(matches!(package.reach("e"), Reach::Unlisted { .. }));
    }

    #[test]
    fn without_exports_a_subpath_is_a_path_and_the_package_is_its_types_or_main() {
        let make = |fields: &str| {
            let text = format!("{{ \"name\": \"@acme/billing\"{fields} }}");
            let (mut found, _) = read(
                &[("packages/billing/package.json", &text)],
                &["packages/billing"],
            );
            found.pop().unwrap()
        };
        let plain = make("");
        assert_eq!(
            at(&plain, "src/protocol/inbound"),
            Some("packages/billing/src/protocol/inbound".into())
        );
        assert_eq!(at(&plain, ""), Some("packages/billing".into()));
        assert_eq!(
            at(&make(", \"main\": \"./src/index.js\""), ""),
            Some("packages/billing/src/index.js".into())
        );
        assert_eq!(
            at(
                &make(", \"main\": \"./a.js\", \"types\": \"src/index.d.ts\""),
                ""
            ),
            Some("packages/billing/src/index.d.ts".into())
        );
        assert_eq!(
            at(&make(", \"typings\": \"t.d.ts\""), ""),
            Some("packages/billing/t.d.ts".into())
        );
        // Above the root
        assert_eq!(at(&plain, "../../../x"), None);
    }

    #[test]
    fn a_directory_named_package_json_is_no_package_and_no_error() {
        let (found, problems) = read(&[("package.json/x", "y")], &[""]);
        assert!(
            found.is_empty() && problems.is_empty(),
            "{found:?} {problems:?}"
        );
    }

    #[test]
    fn the_imports_of_every_package_json_read_are_kept_and_what_cannot_be_read_is_a_problem() {
        let found = read_in(
            &[
                (
                    "package.json",
                    r##"{ "name": "app", "exports": "./index.js",
                         "imports": { "#infra/*": "./src/infrastructure/*", "#dep": { "import": "lodash" } } }"##,
                ),
                (
                    "packages/billing/package.json",
                    r#"{ "name": "@acme/billing" }"#,
                ),
                (
                    "packages/bad/package.json",
                    r#"{ "name": "@acme/bad", "imports": { "infra": "./x" } }"#,
                ),
                ("packages/list/package.json", r#"{ "imports": ["./x"] }"#),
            ],
            &[
                "packages/billing",
                "packages/bad",
                "packages/list",
                "packages/none",
            ],
            "",
        );
        // The project's root, read for its imports though it is the root of no unit, is no package
        let named: Vec<&str> = found
            .packages
            .iter()
            .map(|package| package.name.as_str())
            .collect();
        assert_eq!(named, ["@acme/billing", "@acme/bad"]);
        let roots: Vec<(&str, bool)> = found
            .imports
            .iter()
            .map(|scope| (scope.root.as_str(), scope.entries.is_some()))
            .collect();
        assert_eq!(roots, [("packages/billing", false), ("", true)]);
        let root = &found.imports[1];
        assert_eq!(root.config, "package.json");
        assert_eq!(
            root.entries.as_ref().unwrap()[0],
            (
                "#infra/*".to_string(),
                Target::Path("./src/infrastructure/*".into())
            )
        );
        assert_eq!(found.problems.len(), 2, "{:?}", found.problems);
        assert!(
            found.problems[0].starts_with(
                r#"packages/bad/package.json: imports maps "infra", which does not start with #"#
            ),
            "{:?}",
            found.problems
        );
        assert!(
            found.problems[1].starts_with(r#"packages/list/package.json: imports holds ["./x"]"#),
            "{:?}",
            found.problems
        );
        // The project's root as a unit's root is read once, as the unit's package
        let once = read_in(
            &[("package.json", r#"{ "name": "app", "imports": {} }"#)],
            &[""],
            "",
        );
        assert_eq!((once.packages.len(), once.imports.len()), (1, 1));
        // Not JSON at the project's root, which is no unit's, says what is not known of it
        let broken = read_in(&[("package.json", "{ not json")], &["packages/a"], "");
        assert_eq!(broken.problems.len(), 1);
        assert!(
            broken.problems[0].ends_with("so where its imports lead is not known"),
            "{:?}",
            broken.problems
        );
        // A unit's own is the package it would name
        let broken = read_in(
            &[("packages/a/package.json", "{ not json")],
            &["packages/a"],
            "",
        );
        assert_eq!(broken.problems.len(), 1, "{:?}", broken.problems);
        assert!(
            broken.problems[0].starts_with("packages/a/package.json: cannot be read as JSON (")
                && broken.problems[0].ends_with("so the package it names is not known"),
            "{:?}",
            broken.problems
        );
        // Bytes that are not UTF-8, which `read_in` cannot write
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("package.json"), [0xff]).unwrap();
        let disk = crate::outbound::disk::Disk::new(root.path());
        let not_text = packages(&disk, &[String::new()], "").unwrap();
        assert_eq!(
            not_text.problems,
            ["package.json: cannot be read as UTF-8, so the package it names is not known"]
        );
    }
}
