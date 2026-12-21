//! Checks that what the repository says about itself agrees with the repository. Both drifted silently before: the map
//! in `AGENTS.md` once named 6 of the tracked top-level paths, and the toolchain version is written in three files.

use std::collections::{BTreeMap, BTreeSet};

use domain::markdown;

/// Fewer table rows than this in either file of the map means its format changed and nothing was read, not that the
/// repository shrank
pub const MIN_ROWS: usize = 10;

/// The file of the map that holds the module tables, from the root. Every agent loads `AGENTS.md` by itself; this one
/// is opened only when wanted, so the tables of modules, which grow with the code, are kept out of every session.
pub const MAP_MD: &str = "MAP.md";

/// The longest a row of a table of the map may be, in characters, with its `|`: a row says what a path or a module is
/// and where to look, and what more there is to say is kept in its doc or in `SPECIFICATION.md`. What it keeps down is
/// the tokens a session spends reading the map, not a number: it is raised as the modules grow, when a row that says
/// no more than that no longer fits
pub const MAX_ROW: usize = 313;

/// The file whose base image names the toolchain version, from the root.
pub const DOCKERFILE: &str = "Dockerfile";

/// The CI workflow, from the root, whose container names the toolchain version.
pub const CI_WORKFLOW: &str = ".github/workflows/ci.yml";

/// The map of the repository: the top-level paths in the `## Map` section of `AGENTS.md`, and the modules in `MAP.md`.
#[derive(Debug, Default)]
pub struct Map {
    /// Top-level paths: the first column of the path table of `AGENTS.md`, and the names in the prose under it
    pub paths: BTreeSet<String>,
    /// Source directory -> its modules: the first column of each table of `MAP.md` whose header names a source
    /// directory (`src/`, a crate's `crates/<name>/src/`, or a directory of modules below either, `src/domain/`)
    pub modules: BTreeMap<String, BTreeSet<String>>,
    /// Table rows read in `AGENTS.md`, headers and separators excluded
    pub path_rows: usize,
    /// Table rows read in `MAP.md`, headers and separators excluded
    pub module_rows: usize,
    /// A table in the file it does not belong in: a module table in `AGENTS.md`, a table of paths in `MAP.md`
    pub misplaced: Vec<String>,
}

fn backticked(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split('`')
        .skip(1)
        .step_by(2)
        .map(|n| n.trim_end_matches('/').to_string())
}

/// A table of the map: the source directory its header names, if any, and the names in the first column of its rows
struct Table {
    dir: Option<String>,
    names: Vec<String>,
    rows: usize,
}

/// The tables in `lines`, and the names in backticks in the lines outside them
fn tables<'a>(lines: impl Iterator<Item = &'a str>) -> (Vec<Table>, Vec<String>) {
    let (mut found, mut prose) = (Vec::<Table>::new(), Vec::new());
    let mut header = true;
    for line in lines {
        let Some(row) = line.trim_start().strip_prefix('|') else {
            header = true;
            prose.extend(backticked(line));
            continue;
        };
        let first = row.split('|').next().unwrap_or_default();
        if first.trim().starts_with("---") {
            continue;
        }
        if header {
            let dir = backticked(first).find(|n| is_source_dir(n));
            found.push(Table {
                dir,
                names: Vec::new(),
                rows: 0,
            });
            header = false;
            continue;
        }
        if let Some(table) = found.last_mut() {
            table.rows += 1;
            table.names.extend(backticked(first));
        }
    }
    (found, prose)
}

/// The map, from the text of `AGENTS.md` (only its `## Map` section is read) and the text of `MAP.md` (all of it, its
/// tables alone)
pub fn read_map(agents_md: &str, map_md: &str) -> Map {
    let mut map = Map::default();
    let mut in_map = false;
    let section = agents_md
        .lines()
        .filter(|line| match line.strip_prefix("## ") {
            Some(heading) => {
                in_map = heading.trim() == "Map";
                false
            }
            None => in_map,
        });
    let (found, prose) = tables(section);
    map.paths.extend(prose);
    for table in found {
        map.path_rows += table.rows;
        match table.dir {
            Some(dir) => map.misplaced.push(format!(
                "the map in AGENTS.md has the module table of {dir}/: module tables go in {MAP_MD}"
            )),
            None => map.paths.extend(table.names),
        }
    }
    let (found, _) = tables(map_md.lines());
    for table in found {
        map.module_rows += table.rows;
        match table.dir {
            Some(dir) => map.modules.entry(dir).or_default().extend(table.names),
            None => map.misplaced.push(format!(
                "{MAP_MD} has a table whose header names no directory of modules: the top-level paths go in the map \
                 in AGENTS.md"
            )),
        }
    }
    map
}

/// Whether a directory holds modules of a crate: `src` or `crates/<name>/src`, or a directory of modules below either
/// (`src/domain`), which has a table of its own.
fn is_source_dir(dir: &str) -> bool {
    let in_crate = match dir.strip_prefix("crates/") {
        Some(rest) => match rest.split_once('/') {
            Some((name, in_crate)) if !name.is_empty() => in_crate,
            _ => return false,
        },
        None => dir,
    };
    in_crate == "src" || in_crate.starts_with("src/")
}

/// Where the map and the tracked files (`git ls-files`, `/`-separated) disagree.
pub fn map_problems(map: &Map, tracked: &[String]) -> Vec<String> {
    let top: BTreeSet<String> = tracked
        .iter()
        .filter_map(|f| f.split('/').next())
        .map(str::to_string)
        .collect();
    let mut modules: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for file in tracked {
        if let Some((dir, name)) = file.rsplit_once('/')
            && is_source_dir(dir)
            && name.ends_with(".rs")
        {
            modules
                .entry(dir.to_string())
                .or_default()
                .insert(name.to_string());
        }
    }
    let mut found = Vec::new();
    for (file, rows) in [
        ("the map in AGENTS.md", map.path_rows),
        (MAP_MD, map.module_rows),
    ] {
        if rows < MIN_ROWS {
            found.push(format!(
                "{file} has {rows} table rows, fewer than {MIN_ROWS}: did its format change?"
            ));
        }
    }
    found.extend(map.misplaced.iter().cloned());
    for p in top.difference(&map.paths) {
        found.push(format!("{p} is tracked but not in the map in AGENTS.md"));
    }
    for p in map.paths.difference(&top) {
        found.push(format!("{p} is in the map in AGENTS.md but not tracked"));
    }
    let none = BTreeSet::new();
    let dirs: BTreeSet<&String> = modules.keys().chain(map.modules.keys()).collect();
    for dir in dirs {
        let (tracked, mapped) = (
            modules.get(dir).unwrap_or(&none),
            map.modules.get(dir).unwrap_or(&none),
        );
        for m in tracked.difference(mapped) {
            found.push(format!(
                "{dir}/{m} is tracked but not in the module table in {MAP_MD}"
            ));
        }
        for m in mapped.difference(tracked) {
            found.push(format!(
                "{dir}/{m} is in the module table in {MAP_MD} but not tracked"
            ));
        }
    }
    found
}

/// The rows of the map longer than [`MAX_ROW`]: in `AGENTS.md` those of its `## Map` section, in `MAP.md` every row.
/// Without a limit the rows grew into a summary of the specification, 2,808 characters at the longest, and the map was
/// read by no one as a map.
pub fn wide_rows(agents_md: &str, map_md: &str) -> Vec<String> {
    let mut in_map = false;
    let agents = agents_md
        .lines()
        .enumerate()
        .filter(|(_, line)| match line.strip_prefix("## ") {
            Some(heading) => {
                in_map = heading.trim() == "Map";
                false
            }
            None => in_map,
        });
    let agents = agents.map(|(i, line)| ("AGENTS.md", i, line));
    let map = map_md
        .lines()
        .enumerate()
        .map(|(i, line)| (MAP_MD, i, line));
    agents
        .chain(map)
        .filter(|(_, _, line)| line.trim_start().starts_with('|'))
        .filter_map(|(file, i, line)| {
            let width = line.chars().count();
            (width > MAX_ROW).then(|| {
                let name = line.split('`').nth(1).unwrap_or_default();
                format!(
                    "{file}:{}: the row of `{name}` is {width} characters, more than {MAX_ROW}: say what it is and \
                     where to look, and keep the rest in its doc or in SPECIFICATION.md",
                    i + 1
                )
            })
        })
        .collect()
}

/// Where the toolchain version differs between `rust-toolchain.toml`, the base image of the `Dockerfile` and the
/// container of the CI workflow. A file where the version cannot be found is a problem too: the check would otherwise
/// pass with nothing compared.
pub fn toolchain_problems(toolchain: &str, dockerfile: &str, ci: &str) -> Vec<String> {
    let Some(channel) = toolchain.lines().find_map(|l| {
        let (key, value) = l.split_once('=')?;
        (key.trim() == "channel").then(|| value.trim().trim_matches('"').to_string())
    }) else {
        return vec!["rust-toolchain.toml names no channel".into()];
    };
    let images = |text: &str, prefix: &str| -> Vec<String> {
        text.lines()
            .filter_map(|l| l.trim().strip_prefix(prefix))
            .filter_map(|rest| rest.split_whitespace().next())
            .map(str::to_string)
            .collect()
    };
    let mut found = Vec::new();
    for (file, versions) in [
        (DOCKERFILE, images(dockerfile, "FROM rust:")),
        (CI_WORKFLOW, images(ci, "container: rust:")),
    ] {
        if versions.is_empty() {
            found.push(format!("{file} names no rust image"));
        }
        for v in versions.iter().filter(|v| **v != channel) {
            found.push(format!(
                "{file} uses rust:{v}, but rust-toolchain.toml names {channel}"
            ));
        }
    }
    found
}

/// Where a version the README or the specification installs (`pip install rotproof==<version>`,
/// `npm install -D -E rotproof@<version>`) differs from the one in `Cargo.toml`. The README is the page on PyPI and on
/// npm, so a version left behind would tell every reader to install an old Rotproof. A README that names no version for
/// one of them is a problem too. `files` are the README first, then the files that may install it as well, each with
/// its name and text.
pub fn install_problems(cargo_toml: &str, files: &[(&str, &str)]) -> Vec<String> {
    // The version every crate of the workspace takes, written once under [workspace.package]
    let mut in_workspace_package = false;
    let version = cargo_toml.lines().find_map(|l| {
        if l.starts_with('[') {
            in_workspace_package = l.trim() == "[workspace.package]";
            return None;
        }
        let (key, value) = l.split_once('=')?;
        (in_workspace_package && key.trim() == "version")
            .then(|| value.trim().trim_matches('"').to_string())
    });
    let Some(version) = version else {
        return vec!["Cargo.toml names no version under [workspace.package]".into()];
    };
    // Each command the README installs Rotproof with, and how it names the package with its version. The README is
    // the page on npm too
    let commands = [
        ("pip install rotproof==", "rotproof=="),
        ("npm install -D -E rotproof@", "rotproof@"),
    ];
    let mut problems = Vec::new();
    for (command, package) in commands {
        for (n, (name, text)) in files.iter().enumerate() {
            let installed: Vec<&str> = text
                .split(command)
                .skip(1)
                .filter_map(|rest| {
                    rest.split(|c: char| !(c.is_ascii_alphanumeric() || ".-+".contains(c)))
                        .next()
                })
                .collect();
            if n == 0 && installed.is_empty() {
                problems.push(format!("{name} installs no version ({command}<version>)"));
            }
            problems.extend(
                installed.iter().filter(|v| **v != version).map(|v| {
                    format!("{name} installs {package}{v}, but Cargo.toml names {version}")
                }),
            );
        }
    }
    problems
}

/// What a link from the README to a file of this repository on GitHub starts with. A full URL, since the README is the
/// page on PyPI and on npm, which take it as it is
const BLOB: &str = "https://github.com/secta113/rotproof/blob/main/";

/// Where a link in the README or the specification fails. A link in the README to another file that is not a full URL
/// breaks on PyPI and on npm, where a relative one points nowhere. A link inside the page (`#heading`) works on both,
/// which give the headings the anchors GitHub gives them (PyPI's renderer was run, and a page on npm was tried), so it
/// passes in either file when it names a heading of that file. In either file, a link into this repository names a
/// tracked file, and its `#anchor` names a heading of a file among `files` (the README first, then the specification,
/// each with its name and text).
pub fn link_problems(tracked: &[String], files: &[(&str, &str)]) -> Vec<String> {
    let mut found = Vec::new();
    for (n, (name, text)) in files.iter().enumerate() {
        for (_, target) in markdown::links(text) {
            if let Some(anchor) = target.strip_prefix('#') {
                if !markdown::anchors(text).contains(anchor) {
                    found.push(format!(
                        "{name} links to #{anchor}, which is no heading of it"
                    ));
                }
                continue;
            }
            if n == 0 && !target.starts_with("https://") && !target.starts_with("mailto:") {
                found.push(format!(
                    "{name} links to {target}, which breaks on PyPI and npm: write a full URL"
                ));
            }
            let Some(rest) = target.strip_prefix(BLOB) else {
                continue;
            };
            let (path, anchor) = rest
                .split_once('#')
                .map_or((rest, None), |(path, anchor)| (path, Some(anchor)));
            if !tracked.iter().any(|file| file == path) {
                found.push(format!("{name} links to {path}, which is not tracked"));
                continue;
            }
            let Some(anchor) = anchor else {
                continue;
            };
            match files.iter().find(|(file, _)| *file == path) {
                Some((_, text)) if markdown::anchors(text).contains(anchor) => {}
                Some(_) => found.push(format!(
                    "{name} links to {path}#{anchor}, which is no heading of it"
                )),
                None => found.push(format!(
                    "{name} links to {path}#{anchor}, a file whose headings this check does not read"
                )),
            }
        }
    }
    found
}

/// What the line of a translation that pins the README starts with, before the hash
pub const TRANSLATED: &str = "Translated from README.md at ";

/// Where a translation of the README was left behind: it names the hash of the README it was translated from (the hash
/// of `follows`, on the text with every line ending as `\n` and no byte order mark), and fails once the README is
/// another text. The hash says only that the README changed: whether the translation still says the same is read by
/// whoever pins it again. A translation that names no hash is a problem too, so that it cannot pass unpinned.
pub fn translation_problems(readme: &str, name: &str, translation: &str) -> Vec<String> {
    let now =
        domain::follows::content_hash(&readme.trim_start_matches('\u{feff}').replace("\r\n", "\n"));
    let pinned = translation.split(TRANSLATED).nth(1).map(|rest| {
        rest.chars()
            .take_while(char::is_ascii_hexdigit)
            .collect::<String>()
    });
    match pinned {
        Some(pinned) if pinned == now => Vec::new(),
        Some(pinned) if !pinned.is_empty() => vec![format!(
            "{name} was translated from README.md at {pinned}, and README.md is now {now}: bring its text to the \
             README's, then write {now} in that line"
        )],
        _ => vec![format!(
            "{name} does not say which README.md it was translated from: write `{TRANSLATED}{now}` in a comment, \
             once its text says what the README says"
        )],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENTS: &str = "\
# AGENTS.md

## Map

| Path | Content |
|---|---|
| `src/` | The tool |
| `a.toml`, `b.toml` | Two files |

Also tracked: `c`, and `MAP.md`.

## Rules

- `not-a-path` is outside the map
";

    const MAP: &str = "\
# MAP.md

The modules, as `AGENTS.md` names the paths.

| Module of `src/` | Content |
|---|---|
| `main.rs` | The command line |
| `lib.rs` | The library |
";

    fn tracked(files: &[&str]) -> Vec<String> {
        files.iter().map(|f| f.to_string()).collect()
    }

    fn problems(agents: &str, map: &str, files: &[&str]) -> Vec<String> {
        let map = read_map(agents, map);
        map_problems(&map, &tracked(files))
            .into_iter()
            .filter(|p| !p.contains("table rows"))
            .collect()
    }

    const TREE: &[&str] = &[
        "src/main.rs",
        "src/lib.rs",
        "a.toml",
        "b.toml",
        "c",
        "MAP.md",
    ];

    /// `MAP` with a table added at its end
    fn map_with(table: &str) -> String {
        format!("{MAP}\n{table}")
    }

    #[test]
    fn reads_the_paths_from_agents_and_the_modules_from_the_map_only() {
        let map = read_map(AGENTS, MAP);
        assert_eq!(
            map.paths,
            ["MAP.md", "a.toml", "b.toml", "c", "src"]
                .map(String::from)
                .into()
        );
        assert_eq!(
            map.modules,
            BTreeMap::from([(
                "src".to_string(),
                ["lib.rs", "main.rs"].map(String::from).into()
            )])
        );
        assert_eq!((map.path_rows, map.module_rows), (2, 2));
        assert!(map.misplaced.is_empty(), "{:?}", map.misplaced);
    }

    #[test]
    fn a_map_that_matches_the_tree_passes() {
        assert_eq!(problems(AGENTS, MAP, TREE), Vec::<String>::new());
    }

    #[test]
    fn a_tracked_path_missing_from_the_map_fails() {
        let found = problems(AGENTS, MAP, &[TREE, &["Dockerfile"]].concat());
        assert_eq!(
            found,
            ["Dockerfile is tracked but not in the map in AGENTS.md"]
        );
    }

    #[test]
    fn a_row_for_a_path_that_is_gone_fails() {
        let found = problems(
            AGENTS,
            MAP,
            &["src/main.rs", "src/lib.rs", "a.toml", "c", "MAP.md"],
        );
        assert_eq!(found, ["b.toml is in the map in AGENTS.md but not tracked"]);
    }

    #[test]
    fn a_module_missing_from_the_table_fails_and_so_does_a_row_for_a_gone_module() {
        let found = problems(
            AGENTS,
            MAP,
            &[
                "src/main.rs",
                "src/new.rs",
                "a.toml",
                "b.toml",
                "c",
                "MAP.md",
            ],
        );
        assert_eq!(
            found,
            [
                "src/new.rs is tracked but not in the module table in MAP.md",
                "src/lib.rs is in the module table in MAP.md but not tracked",
            ]
        );
    }

    #[test]
    fn each_crate_has_a_module_table_of_its_own() {
        let map = map_with(
            "| Module of `crates/utils/src/` | Content |\n|---|---|\n| `lib.rs` | The parts |\n",
        );
        let agents = AGENTS.replace(
            "| `a.toml`, `b.toml` | Two files |",
            "| `a.toml`, `b.toml` | Two files |\n| `crates/` | The layers |",
        );
        let crates = &["crates/utils/src/lib.rs", "crates/utils/Cargo.toml"];
        assert_eq!(
            problems(&agents, &map, &[TREE, crates].concat()),
            Vec::<String>::new()
        );
        // A module of a crate is not a top-level path, and a crate without a table fails
        let found = problems(
            &agents,
            &map,
            &[
                TREE,
                crates,
                &["crates/utils/src/new.rs", "crates/domain/src/lib.rs"],
            ]
            .concat(),
        );
        assert_eq!(
            found,
            [
                "crates/domain/src/lib.rs is tracked but not in the module table in MAP.md",
                "crates/utils/src/new.rs is tracked but not in the module table in MAP.md",
            ]
        );
    }

    #[test]
    fn a_directory_of_modules_has_a_table_of_its_own() {
        let map = map_with(
            "| Module of `src/domain/` | Content |\n|---|---|\n| `mod.rs` | The rules |\n",
        );
        let domain = &["src/domain/mod.rs"];
        assert_eq!(
            problems(AGENTS, &map, &[TREE, domain].concat()),
            Vec::<String>::new()
        );
        // Neither in the table of `src/` nor unchecked: deeper too, and in a crate
        let found = problems(
            AGENTS,
            &map,
            &[
                TREE,
                domain,
                &[
                    "src/domain/tree.rs",
                    "src/application/mod.rs",
                    "crates/utils/src/text/mod.rs",
                ],
            ]
            .concat(),
        );
        assert_eq!(
            found,
            [
                "crates is tracked but not in the map in AGENTS.md",
                "crates/utils/src/text/mod.rs is tracked but not in the module table in MAP.md",
                "src/application/mod.rs is tracked but not in the module table in MAP.md",
                "src/domain/tree.rs is tracked but not in the module table in MAP.md",
            ]
        );
    }

    #[test]
    fn a_module_table_in_agents_fails_even_when_it_matches_the_tree() {
        // AGENTS.md is loaded by every agent: a module table that grows back there fails, though the map is complete
        let agents = AGENTS.replace(
            "\n## Rules",
            "\n| Module of `src/` | Content |\n|---|---|\n| `main.rs` | The command line |\n\n## Rules",
        );
        assert_eq!(
            problems(&agents, MAP, TREE),
            ["the map in AGENTS.md has the module table of src/: module tables go in MAP.md"]
        );
    }

    #[test]
    fn a_table_of_paths_in_the_map_file_fails() {
        let map = map_with("| Path | Content |\n|---|---|\n| `d` | A path |\n");
        assert_eq!(
            problems(AGENTS, &map, TREE),
            [
                "MAP.md has a table whose header names no directory of modules: the top-level paths go in the map in \
                 AGENTS.md"
            ]
        );
    }

    #[test]
    fn a_map_read_as_empty_fails_by_its_floor_in_each_file() {
        let map = read_map("# AGENTS.md\n\nNo map here.\n", "# MAP.md\n");
        let found = map_problems(&map, &tracked(TREE));
        assert!(found[0].contains("AGENTS.md has 0 table rows"), "{found:?}");
        assert!(found[1].contains("MAP.md has 0 table rows"), "{found:?}");
    }

    /// A row of `width` characters for `name`, padded with `·`, two bytes in UTF-8, so a count of bytes would fail it
    fn row(name: &str, width: usize) -> String {
        let start = format!("| `{name}` | ");
        let pad = width - start.chars().count() - 2;
        format!("{start}{} |", "·".repeat(pad))
    }

    #[test]
    fn a_row_of_the_limit_passes_and_one_longer_fails_in_either_file() {
        let (fits, wide) = (row("a.toml", MAX_ROW), row("lib.rs", MAX_ROW + 1));
        assert_eq!(fits.chars().count(), MAX_ROW);
        let agents = AGENTS.replace("| `a.toml`, `b.toml` | Two files |", &fits);
        let map = MAP.replace("| `lib.rs` | The library |", &wide);
        let found = wide_rows(&agents, &map);
        assert_eq!(found.len(), 1, "{found:?}");
        let said = format!(
            "MAP.md:8: the row of `lib.rs` is {} characters, more than {MAX_ROW}",
            MAX_ROW + 1
        );
        assert!(found[0].starts_with(&said), "{found:?}");
        let agents = AGENTS.replace(
            "| `a.toml`, `b.toml` | Two files |",
            &row("a.toml", MAX_ROW + 1),
        );
        let found = wide_rows(&agents, MAP);
        assert!(
            found[0].starts_with("AGENTS.md:8: the row of `a.toml`"),
            "{found:?}"
        );
    }

    #[test]
    fn only_the_map_section_of_agents_is_held_to_the_limit() {
        let agents = AGENTS.replace(
            "- `not-a-path` is outside the map",
            &format!("{}\n", row("elsewhere", MAX_ROW + 50)),
        );
        assert_eq!(wide_rows(&agents, MAP), Vec::<String>::new());
    }

    const TOOLCHAIN: &str = "[toolchain]\nchannel = \"1.98.1\"\n";

    #[test]
    fn the_same_version_everywhere_passes() {
        let found = toolchain_problems(
            TOOLCHAIN,
            "FROM rust:1.98.1\n",
            "    container: rust:1.98.1\n",
        );
        assert_eq!(found, Vec::<String>::new());
    }

    #[test]
    fn a_different_version_in_the_dockerfile_or_the_workflow_fails() {
        let found = toolchain_problems(
            TOOLCHAIN,
            "FROM rust:1.97.0 AS build\n",
            "    container: rust:1.99.0\n",
        );
        assert_eq!(
            found,
            [
                "Dockerfile uses rust:1.97.0, but rust-toolchain.toml names 1.98.1",
                ".github/workflows/ci.yml uses rust:1.99.0, but rust-toolchain.toml names 1.98.1",
            ]
        );
    }

    #[test]
    fn a_version_that_cannot_be_found_fails() {
        assert_eq!(
            toolchain_problems("[toolchain]\n", "", ""),
            ["rust-toolchain.toml names no channel"]
        );
        assert_eq!(
            toolchain_problems(TOOLCHAIN, "FROM debian\n", "runs-on: ubuntu-latest\n"),
            [
                "Dockerfile names no rust image",
                ".github/workflows/ci.yml names no rust image",
            ]
        );
    }

    const CARGO: &str = "[package]\nname = \"rotproof\"\nversion.workspace = true\n\n[dependencies]\nfoo = { version = \
                         \"1\" }\n\n[workspace.package]\nversion = \"0.2.0\"\n";

    #[test]
    fn the_version_the_readme_installs_is_the_one_in_cargo_toml() {
        let readme = "```sh\npip install rotproof==0.2.0\nnpm install -D -E rotproof@0.2.0\n```\n";
        assert_eq!(
            install_problems(CARGO, &[("README.md", readme)]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn an_old_version_in_the_specification_fails_but_it_need_not_install() {
        let readme = "pip install rotproof==0.2.0\nnpm install -D -E rotproof@0.2.0\n";
        let files = |specification| [("README.md", readme), ("SPECIFICATION.md", specification)];
        assert_eq!(
            install_problems(CARGO, &files("no command here\n")),
            Vec::<String>::new()
        );
        assert_eq!(
            install_problems(CARGO, &files("npm install -D -E rotproof@0.2.0\n")),
            Vec::<String>::new()
        );
        assert_eq!(
            install_problems(
                CARGO,
                &files("then `npm install -D -E rotproof@0.1.0` there\n")
            ),
            ["SPECIFICATION.md installs rotproof@0.1.0, but Cargo.toml names 0.2.0"]
        );
    }

    #[test]
    fn an_old_version_in_the_readme_fails() {
        let readme = "pip install rotproof==0.2.0\n\nor `pip install rotproof==0.1.0`\n\n\
                      `npm install -D -E rotproof@0.1.0-rc.1`, and npm install -D -E rotproof@0.2.0\n";
        assert_eq!(
            install_problems(CARGO, &[("README.md", readme)]),
            [
                "README.md installs rotproof==0.1.0, but Cargo.toml names 0.2.0",
                "README.md installs rotproof@0.1.0-rc.1, but Cargo.toml names 0.2.0"
            ]
        );
    }

    #[test]
    fn a_version_that_cannot_be_found_fails_too() {
        assert_eq!(
            install_problems(
                CARGO,
                &[(
                    "README.md",
                    "pip install rotproof\nnpm install -D -E rotproof@0.2.0\n"
                )]
            ),
            ["README.md installs no version (pip install rotproof==<version>)"]
        );
        assert_eq!(
            install_problems(
                CARGO,
                &[(
                    "README.md",
                    "pip install rotproof==0.2.0\nnpm install rotproof\n"
                )]
            ),
            ["README.md installs no version (npm install -D -E rotproof@<version>)"]
        );
        assert_eq!(
            // A version of the package alone, or one under [workspace], is not the one every crate takes
            install_problems(
                "[package]\nversion = \"1\"\n\n[workspace]\nversion = \"1\"\n",
                &[("README.md", "pip install rotproof==1\n")]
            ),
            ["Cargo.toml names no version under [workspace.package]"]
        );
    }

    #[test]
    fn a_translation_pinned_at_the_readme_as_it_is_passes_whatever_the_line_endings() {
        let hash = domain::follows::content_hash("# R\n\ntext\n");
        let japanese = format!("# R\n\n<!-- {TRANSLATED}{hash}. -->\n");
        for readme in [
            "# R\n\ntext\n",
            "# R\r\n\r\ntext\r\n",
            "\u{feff}# R\n\ntext\n",
        ] {
            assert_eq!(
                translation_problems(readme, "README.ja.md", &japanese),
                Vec::<String>::new()
            );
        }
    }

    #[test]
    fn a_translation_left_behind_fails_with_both_hashes() {
        let (old, now) = (
            domain::follows::content_hash("# R\n\ntext\n"),
            domain::follows::content_hash("# R\n\nanother text\n"),
        );
        let japanese = format!("<!-- {TRANSLATED}{old}. -->\n");
        assert_eq!(
            translation_problems("# R\n\nanother text\n", "README.ja.md", &japanese),
            [format!(
                "README.ja.md was translated from README.md at {old}, and README.md is now {now}: bring its text to \
                 the README's, then write {now} in that line"
            )]
        );
    }

    #[test]
    fn a_translation_that_names_no_hash_fails() {
        for japanese in ["# R\n", "<!-- Translated from README.md at . -->\n"] {
            let found = translation_problems("# R\n", "README.ja.md", japanese);
            assert_eq!(found.len(), 1, "{japanese}");
            assert!(
                found[0].starts_with(
                    "README.ja.md does not say which README.md it was translated from"
                ),
                "{found:?}"
            );
        }
    }

    const SPEC_URL: &str = "https://github.com/secta113/rotproof/blob/main/SPECIFICATION.md";

    fn links(readme: &str, specification: &str) -> Vec<String> {
        let tracked = tracked(&["README.md", "SPECIFICATION.md", "LICENSE-MIT"]);
        link_problems(
            &tracked,
            &[("README.md", readme), ("SPECIFICATION.md", specification)],
        )
    }

    #[test]
    fn a_full_url_to_a_file_and_a_heading_of_this_repository_passes() {
        let readme = format!(
            "[a]({SPEC_URL}#the-layers), [b][c], [d](https://github.com/secta113/rotproof/blob/main/LICENSE-MIT) and \
             [e](https://rustup.rs/)\n\n[c]: {SPEC_URL}#what-rotproof-check-checks\n"
        );
        let specification =
            "# Title\n\n## The layers\n\n## What `rotproof check` checks\n\nsee [x](#the-layers)\n";
        assert_eq!(links(&readme, specification), Vec::<String>::new());
    }

    #[test]
    fn a_relative_link_in_the_readme_fails_but_not_in_the_specification() {
        let found = links(
            "[a](SPECIFICATION.md) and ![c](x.png)\n",
            "[d](README.md)\n",
        );
        assert_eq!(
            found,
            [
                "README.md links to SPECIFICATION.md, which breaks on PyPI and npm: write a full URL",
                "README.md links to x.png, which breaks on PyPI and npm: write a full URL",
            ]
        );
    }

    #[test]
    fn a_link_inside_the_page_passes_when_it_names_a_heading_of_that_file() {
        let found = links(
            "## Install\n\n[a](#install) and [b](#the-layers)\n",
            "## The layers\n\n[c](#the-layers) and [d](#install)\n",
        );
        assert_eq!(
            found,
            [
                "README.md links to #the-layers, which is no heading of it",
                "SPECIFICATION.md links to #install, which is no heading of it",
            ]
        );
    }

    #[test]
    fn a_link_to_a_file_that_is_not_tracked_or_a_heading_that_is_not_there_fails() {
        let readme = format!(
            "[a]({SPEC_URL}#gone) [b](https://github.com/secta113/rotproof/blob/main/NOPE.md) \
             [c](https://github.com/secta113/rotproof/blob/main/LICENSE-MIT#x)\n"
        );
        assert_eq!(
            links(&readme, "## Here\n"),
            [
                "README.md links to SPECIFICATION.md#gone, which is no heading of it",
                "README.md links to NOPE.md, which is not tracked",
                "README.md links to LICENSE-MIT#x, a file whose headings this check does not read",
            ]
        );
    }
}
