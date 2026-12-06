//! Reading what a `pyproject.toml` lists as dependencies, with toml_edit, and the name of its package.
//!
//! - **Runtime:** `[project] dependencies`, each a PEP 508 string whose distribution is cut out
//!   ([`domain::dependencies::python::requirement_name`]), and, for a project that uses Poetry, the keys of
//!   `[tool.poetry.dependencies]` but `python`.
//! - **Optional:** each list of `[project.optional-dependencies]`, the extras the package offers.
//! - **Development:** each group of `[dependency-groups]` (PEP 735; an entry that is a table,
//!   `{ include-group = ... }`, names no distribution), `[tool.uv] dev-dependencies`, each group of
//!   `[tool.pdm.dev-dependencies]`, and Poetry's `[tool.poetry.dev-dependencies]` and
//!   `[tool.poetry.group.<name>.dependencies]`.
//! - **The name:** `[project] name`, or `[tool.poetry] name`.
//!
//! A requirement that names no distribution (a path, a URL) is left out. Names are compared as PEP 508 and PEP 503
//! say, and the line is the one the requirement is written on. What a dependency asks of the version is kept as written
//! ([`Requirement`]): what follows the name of a PEP 508 string, and, for Poetry, the string of its table or the
//! `version` of its inline table, or the source that stands for a version (`git`, `path`, `url`).

use toml_edit::{Item, TableLike};

use super::toml_read::{key_line, parse, table};
use domain::dependencies::python::{normalize, requirement_name};
use domain::dependencies::{Dep, Kind, Listing, Requirement};
use domain::text::line_of;

/// Read one `pyproject.toml`, or `Err` with the line of the first error and what the parser says.
pub fn read(source: &str) -> Result<Listing, (usize, String)> {
    let document = parse(source)?;
    let top = document.as_table();
    let at = |path: &[&str]| -> Option<&Item> {
        let mut item = top.get(path[0])?;
        for key in &path[1..] {
            item = item.as_table_like()?.get(key)?;
        }
        Some(item)
    };
    let mut reader = Reader {
        source,
        deps: Vec::new(),
    };
    let project = table(at(&["project"]));
    let poetry = table(at(&["tool", "poetry"]));
    let name = project
        .and_then(|p| p.get("name"))
        .or_else(|| poetry.and_then(|p| p.get("name")))
        .and_then(Item::as_str)
        .map(normalize);
    if let Some(list) = project.and_then(|p| p.get("dependencies")) {
        reader.requirements(list, Kind::Runtime, "");
    }
    if let Some(extras) = table(project.and_then(|p| p.get("optional-dependencies"))) {
        for (extra, list) in extras.iter() {
            reader.requirements(list, Kind::Optional, extra);
        }
    }
    if let Some(groups) = table(at(&["dependency-groups"])) {
        for (group, list) in groups.iter() {
            reader.requirements(list, Kind::Development, group);
        }
    }
    if let Some(list) = at(&["tool", "uv", "dev-dependencies"]) {
        reader.requirements(list, Kind::Development, "dev");
    }
    if let Some(groups) = table(at(&["tool", "pdm", "dev-dependencies"])) {
        for (group, list) in groups.iter() {
            reader.requirements(list, Kind::Development, group);
        }
    }
    if let Some(poetry) = poetry {
        if let Some(keys) = table(poetry.get("dependencies")) {
            reader.keys(keys, Kind::Runtime, "");
        }
        if let Some(keys) = table(poetry.get("dev-dependencies")) {
            reader.keys(keys, Kind::Development, "dev");
        }
        if let Some(groups) = table(poetry.get("group")) {
            for (group, body) in groups.iter() {
                if let Some(keys) = table(body.as_table_like().and_then(|b| b.get("dependencies")))
                {
                    reader.keys(keys, Kind::Development, group);
                }
            }
        }
    }
    Ok(Listing {
        name,
        deps: reader.deps,
    })
}

struct Reader<'s> {
    source: &'s str,
    deps: Vec<Dep>,
}

impl Reader<'_> {
    /// The distributions of a list of PEP 508 strings.
    fn requirements(&mut self, list: &Item, kind: Kind, group: &str) {
        let Some(array) = list.as_array() else {
            return;
        };
        for value in array {
            let Some(text) = value.as_str() else { continue };
            let Some(shown) = requirement_name(text) else {
                continue;
            };
            let line = value
                .span()
                .map_or(0, |span| line_of(self.source, span.start));
            // The name is ASCII and starts the trimmed text, so its length cuts what follows it
            let rest = text.trim()[shown.len()..].to_string();
            self.push(shown, line, kind, group, Requirement::Pep508(rest));
        }
    }

    /// The keys of a table of Poetry's, but `python`, which is the interpreter.
    fn keys(&mut self, keys: &dyn TableLike, kind: Kind, group: &str) {
        for (name, item) in keys.iter() {
            if name == "python" {
                continue;
            }
            let line = key_line(self.source, keys, name, item);
            self.push(name.to_string(), line, kind, group, poetry(item));
        }
    }

    fn push(
        &mut self,
        shown: String,
        line: usize,
        kind: Kind,
        group: &str,
        requirement: Requirement,
    ) {
        self.deps.push(Dep {
            name: normalize(&shown),
            shown,
            line,
            kind,
            group: group.to_string(),
            requirement,
        });
    }
}

/// What a dependency of Poetry's asks of the version: its string, the `version` of its table, or the source the table
/// names in place of one (`git`, `path`, `url`); a list of tables is several requirements, which no one version is.
fn poetry(item: &Item) -> Requirement {
    if let Some(text) = item.as_str() {
        return Requirement::Poetry(text.to_string());
    }
    if item.is_array() || item.is_array_of_tables() {
        return Requirement::Source("a list of requirements".to_string());
    }
    let Some(own) = item.as_table_like() else {
        return Requirement::Source("no version".to_string());
    };
    if let Some(version) = own.get("version").and_then(Item::as_str) {
        return Requirement::Poetry(version.to_string());
    }
    let source = ["git", "path", "url"]
        .into_iter()
        .find(|key| own.contains_key(key))
        .unwrap_or("no version");
    Requirement::Source(source.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(source: &str) -> Vec<(String, usize, Kind, String)> {
        read(source)
            .unwrap()
            .deps
            .into_iter()
            .map(|d| (d.name, d.line, d.kind, d.group))
            .collect()
    }

    #[test]
    fn the_dependencies_of_a_project_table_and_its_groups_are_read_with_their_lines() {
        let source = "\
[project]
name = \"Shop_Core\"
dependencies = [
    \"Requests[socks]>=2.31\",
    \"python-dotenv\",
    \"git+https://example.com/x.git\",
]

[project.optional-dependencies]
plot = [\"matplotlib\"]

[dependency-groups]
dev = [\"pytest>=8\", { include-group = \"lint\" }]
lint = [\"ruff\"]
";
        let listing = read(source).unwrap();
        assert_eq!(listing.name.as_deref(), Some("shop-core"));
        let dep = |n: &str, l, k, g: &str| (n.to_string(), l, k, g.to_string());
        assert_eq!(
            names(source),
            [
                dep("requests", 4, Kind::Runtime, ""),
                dep("python-dotenv", 5, Kind::Runtime, ""),
                dep("matplotlib", 10, Kind::Optional, "plot"),
                dep("pytest", 13, Kind::Development, "dev"),
                dep("ruff", 14, Kind::Development, "lint"),
            ]
        );
        // The name is kept as written for a message
        assert_eq!(listing.deps[0].shown, "Requests");
    }

    #[test]
    fn the_tools_that_keep_their_own_tables_are_read_too() {
        let source = "\
[tool.poetry]
name = \"app\"

[tool.poetry.dependencies]
python = \"^3.12\"
httpx = \"^0.27\"

[tool.poetry.group.test.dependencies]
pytest = \"*\"

[tool.uv]
dev-dependencies = [\"mypy\"]

[tool.pdm.dev-dependencies]
docs = [\"mkdocs\"]
";
        let kinds: Vec<(String, Kind)> = names(source)
            .into_iter()
            .map(|(name, _, kind, _)| (name, kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("mypy".to_string(), Kind::Development),
                ("mkdocs".to_string(), Kind::Development),
                ("httpx".to_string(), Kind::Runtime),
                ("pytest".to_string(), Kind::Development),
            ]
        );
    }

    #[test]
    fn what_a_dependency_asks_of_the_version_is_kept_as_written() {
        let source = "\
[project]
name = \"x\"
dependencies = [
    \"rotproof[extra] == 2.0.0rc3 ; python_version >= '3.10'\",
    \"requests\",
    \"rotproof @ https://example.com/rotproof.whl\",
]

[tool.poetry.dependencies]
python = \"^3.12\"
a = \"^2\"
b = { version = \"2.0.0rc3\", extras = [\"x\"] }
c = { git = \"https://example.com/c.git\" }
d = { path = \"../d\" }
e = { url = \"https://example.com/e.whl\" }
f = [{ version = \"1\", python = \"<3.12\" }, { version = \"2\", python = \">=3.12\" }]
g = { extras = [\"x\"] }
";
        let kept: Vec<(String, Requirement)> = read(source)
            .unwrap()
            .deps
            .into_iter()
            .map(|dep| (dep.name, dep.requirement))
            .collect();
        let pep508 = |rest: &str| Requirement::Pep508(rest.to_string());
        let poetry = |text: &str| Requirement::Poetry(text.to_string());
        let source = |what: &str| Requirement::Source(what.to_string());
        assert_eq!(
            kept,
            [
                (
                    "rotproof".to_string(),
                    pep508("[extra] == 2.0.0rc3 ; python_version >= '3.10'")
                ),
                ("requests".to_string(), pep508("")),
                (
                    "rotproof".to_string(),
                    pep508(" @ https://example.com/rotproof.whl")
                ),
                ("a".to_string(), poetry("^2")),
                ("b".to_string(), poetry("2.0.0rc3")),
                ("c".to_string(), source("git")),
                ("d".to_string(), source("path")),
                ("e".to_string(), source("url")),
                ("f".to_string(), source("a list of requirements")),
                ("g".to_string(), source("no version")),
            ]
        );
    }

    #[test]
    fn a_file_that_is_not_toml_is_an_error_with_its_line() {
        let (line, _) = read("[project]\nname = \n").unwrap_err();
        assert_eq!(line, 2);
    }

    #[test]
    fn a_file_with_no_dependencies_lists_none() {
        let listing = read("[build-system]\nrequires = [\"hatchling\"]\n").unwrap();
        assert_eq!(listing, Listing::default());
    }
}
