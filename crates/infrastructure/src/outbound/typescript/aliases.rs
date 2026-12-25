//! The aliases of a TypeScript project: `compilerOptions.paths` and `baseUrl` of the `tsconfig*.json` files at the
//! root and at the root of each unit, and the local files they extend. Where an import lands through them is the
//! rule of `landing.rs` ([`Aliases::resolve`](domain::landing::Aliases::resolve)); this reads the files that say it.
//!
//! No parser of oxc is in it: a config is JSON with comments, made into JSON by [`strip_jsonc`] and read with
//! `serde_json`. What cannot be read is a problem of the [`Aliases`] and not an error, so the check can name it; an
//! error is a config the tree cannot read at all.

use std::io;

use serde_json::Value;

use domain::landing::{Alias, Aliases, UnitAliases};
use domain::paths::{join, normalize, parent};
use domain::tree::with_lf;
use protocol::outbound::Tree;

/// What one config says, its `extends` followed.
#[derive(Debug, Default, Clone)]
struct Options {
    /// From the root
    base_url: Option<String>,
    /// Pattern -> target, and the directory (from the root) the targets resolve against when there is no `baseUrl`
    paths: Option<(Vec<(String, String)>, String)>,
}

/// The aliases of the project in `tree`, which starts at its root. An error is a config that cannot be read at all.
#[cfg(test)]
pub fn aliases(tree: &dyn Tree) -> io::Result<Aliases> {
    aliases_in(tree, "")
}

/// The aliases of the project in `tree` that starts at the directory `home`, from the root: a part of a repository.
/// The paths they name are from the root of the tree. An error is a config that cannot be read at all.
pub fn aliases_in(tree: &dyn Tree, home: &str) -> io::Result<Aliases> {
    let mut aliases = Aliases::default();
    for name in config_names(tree, home)? {
        let mut seen = Vec::new();
        let Some(options) = load(tree, &name, &mut seen, &mut aliases.problems)? else {
            continue;
        };
        if let Some(base) = &options.base_url {
            aliases.base_urls.insert(base.clone());
        }
        let Some((paths, dir)) = options.paths else {
            continue;
        };
        let base = options.base_url.unwrap_or(dir);
        for (pattern, target) in paths {
            match alias_of(&name, &base, &pattern, &target) {
                Ok(alias) => add(&mut aliases, alias, &pattern),
                Err(problem) => aliases.problems.push(problem),
            }
        }
    }
    Ok(aliases)
}

/// The aliases of the units whose roots are `roots` (from the root of the tree), each from the `tsconfig*.json` files
/// at its root, for the project at `home`, whose own are read apart ([`aliases_in`]): a unit at `home` has none of its
/// own. A unit whose configs give no alias is left out. What cannot be read is added to `problems`, as the configs of
/// the unit name it. An error is a config that cannot be read at all.
pub fn units(
    tree: &dyn Tree,
    home: &str,
    roots: &[String],
    problems: &mut Vec<String>,
) -> io::Result<Vec<UnitAliases>> {
    let mut units: Vec<UnitAliases> = Vec::new();
    let mut read_roots: Vec<&str> = Vec::new();
    for root in roots {
        if root == home || read_roots.contains(&root.as_str()) {
            continue;
        }
        read_roots.push(root);
        let read = aliases_in(tree, root)?;
        problems.extend(read.problems);
        if !read.paths.is_empty() || !read.base_urls.is_empty() {
            units.push(UnitAliases {
                root: root.clone(),
                paths: read.paths,
                base_urls: read.base_urls,
            });
        }
    }
    Ok(units)
}

/// The `tsconfig*.json` files at the root of the project, which is at `home`, in the order they are read.
fn config_names(tree: &dyn Tree, home: &str) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    // A part whose root is not made yet has none
    let entries = match tree.entries(home) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        found => found?,
    };
    for (name, is_dir) in entries {
        if name.starts_with("tsconfig") && name.ends_with(".json") && !is_dir {
            names.push(name);
        }
    }
    names.sort();
    Ok(names.into_iter().map(|name| join(home, &name)).collect())
}

/// The alias one entry of `paths` in the config `name` makes ([`Alias::from_entry`]), its target resolved against
/// `base`; the problem when Rotproof cannot read the entry.
fn alias_of(name: &str, base: &str, pattern: &str, target: &str) -> Result<Alias, String> {
    Alias::from_entry(pattern, target, base, name).ok_or_else(|| {
        format!(
            "{name}: paths maps {pattern:?} to {target:?}, which Rotproof cannot read: one * at most, on both sides"
        )
    })
}

/// `alias`, made from the entry `pattern`, among the aliases found so far. A pattern an earlier config maps already
/// is kept as it was when both give the same path, however each spells it ([`Alias::same_target`]): a config at the
/// root is read again through `./tsconfig.json` by one that extends it. It is a problem when they give two: which a
/// file uses is not known.
fn add(aliases: &mut Aliases, alias: Alias, pattern: &str) {
    match aliases
        .paths
        .iter()
        .find(|a| a.prefix == alias.prefix && a.suffix == alias.suffix)
    {
        Some(other) if !other.same_target(&alias) => aliases.problems.push(format!(
            "{} and {} map {pattern:?} to different paths, so Rotproof does not know which a file uses",
            other.config, alias.config
        )),
        Some(_) => {}
        None => aliases.paths.push(alias),
    }
}

/// The most configs one chain of `extends` may hold. No real chain comes near it: it ends the ones that name a new
/// path at every step and so never repeat one, which a spelling that climbs above the root and a link back into the
/// project both make.
const MAX_CHAIN: usize = 64;

/// The options of the config at `name` (from the root), its local `extends` followed: a field it sets wins over the
/// configs it extends, and a later one in `extends` over an earlier one. `None`, with a problem, when it cannot be
/// read.
///
/// `seen` holds the configs on the way here, each by the path it names with its `.` and `..` folded (`./a.json`,
/// `a.json` and `x/../a.json` are one config), and a cycle is found on that. `name` itself stays as it was written, so
/// that the problems about a config say what they said before and the file is read through the name it was given. A
/// path that climbs above the root cannot be folded and is compared as written: the configs there are read as before
/// (a monorepo's base config beside the project), and `MAX_CHAIN` ends a cycle that reaches them under a new spelling
/// each time. Names are compared exactly, as everywhere in Rotproof, so `TSCONFIG.json` is another config than
/// `tsconfig.json` even where the file system opens one for the other: the cycle is found a step later, since the
/// configs hold only so many spellings.
fn load(
    tree: &dyn Tree,
    name: &str,
    seen: &mut Vec<String>,
    problems: &mut Vec<String>,
) -> io::Result<Option<Options>> {
    let key = normalize(name).unwrap_or_else(|| name.to_string());
    if seen.contains(&key) {
        problems.push(format!("{key}: extends itself through {}", seen.join(", ")));
        return Ok(None);
    }
    if seen.len() >= MAX_CHAIN {
        // The config the chain starts at is named: the one it is cut at has a path as long as the chain
        problems.push(format!(
            "{}: extends more than {MAX_CHAIN} configs in a row, which Rotproof takes for a cycle, so its paths are not \
             known",
            seen[0]
        ));
        return Ok(None);
    }
    seen.push(key);
    let options = load_one(tree, name, seen, problems);
    seen.pop();
    options
}

/// [`load`] for one config, while `seen` holds it and the configs that extend it.
fn load_one(
    tree: &dyn Tree,
    name: &str,
    seen: &mut Vec<String>,
    problems: &mut Vec<String>,
) -> io::Result<Option<Options>> {
    let text = match tree.read(name).map(|text| with_lf(&text)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            problems.push(format!("{name}: extended by {}, and not there", seen[0]));
            return Ok(None);
        }
        Err(e) => return Err(io::Error::new(e.kind(), format!("{name}: {e}"))),
    };
    let json: Value = match serde_json::from_str(&strip_jsonc(&text)) {
        Ok(json) => json,
        Err(e) => {
            problems.push(format!(
                "{name}: cannot be read as JSON with comments ({e}), so its paths are not known"
            ));
            return Ok(None);
        }
    };
    let dir = parent(name).to_string();
    let mut options = Options::default();
    let extends: Vec<&str> = match json.get("extends") {
        Some(Value::String(one)) => vec![one.as_str()],
        Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    // A package's config (`@tsconfig/strictest`) resolves its paths inside the package: no layer is there
    for extended in extends.iter().filter(|e| e.starts_with('.')) {
        let mut path = join(&dir, extended);
        if !path.ends_with(".json") {
            path.push_str(".json");
        }
        if let Some(parent) = load(tree, &path, seen, problems)? {
            options.base_url = parent.base_url.or(options.base_url);
            options.paths = parent.paths.or(options.paths);
        }
    }
    let compiler = json.get("compilerOptions");
    if let Some(base) = compiler.and_then(|c| c.get("baseUrl")) {
        match base.as_str() {
            Some(base) => options.base_url = Some(join(&dir, base)),
            None => problems.push(format!("{name}: baseUrl is not a string")),
        }
    }
    if let Some(paths) = compiler.and_then(|c| c.get("paths")) {
        let Some(map) = paths.as_object() else {
            problems.push(format!("{name}: paths is not an object"));
            return Ok(Some(options));
        };
        let mut entries = Vec::new();
        for (pattern, targets) in map {
            match targets
                .as_array()
                .and_then(|t| t.first())
                .and_then(Value::as_str)
            {
                Some(target) => entries.push((pattern.clone(), target.to_string())),
                None => problems.push(format!(
                    "{name}: paths maps {pattern:?} to {targets}, not to a list of paths"
                )),
            }
        }
        options.paths = Some((entries, dir));
    }
    Ok(Some(options))
}

/// JSON with comments, as tsconfig files are written, made into JSON: `//` and `/* */` comments and the commas before
/// a closing bracket go, and strings are kept as they are.
fn strip_jsonc(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                out.push(chars[i]);
                if chars[i] == '\\' && i + 1 < chars.len() {
                    out.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                i += 1;
                if chars[i - 1] == '"' {
                    break;
                }
            }
        } else if let Some(end) = skip_comment(&chars, i) {
            i = end;
        } else if c == ',' {
            if !matches!(next_token(&chars, i + 1), Some('}' | ']')) {
                out.push(c);
            }
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// The first character from `i` on that is neither white space nor in a comment.
fn next_token(chars: &[char], mut i: usize) -> Option<char> {
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
        } else if let Some(end) = skip_comment(chars, i) {
            i = end;
        } else {
            return Some(chars[i]);
        }
    }
    None
}

/// Where the text goes on when a comment starts at `i`: after a `//` comment's last character (at its line break, which
/// is not in it), and after a `/* */` comment's closing `*/`. Past the end of `chars` when the comment is left open,
/// which ends the text. `None` when none starts at `i`.
fn skip_comment(chars: &[char], mut i: usize) -> Option<usize> {
    match (chars.get(i)?, chars.get(i + 1)) {
        ('/', Some('/')) => {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            Some(i)
        }
        ('/', Some('*')) => {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            Some(i + 2)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::outbound::disk::Disk;
    use domain::landing::SpecifierLanding;

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let full = root.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, text).unwrap();
        }
        root
    }

    #[test]
    fn paths_and_base_url_resolve_through_every_config_and_what_they_extend() {
        let root = project(&[
            (
                "tsconfig.json",
                "{\n  // the root config\n  \"files\": [],\n  \"extends\": \"./configs/base.json\",\n}\n",
            ),
            (
                "configs/base.json",
                "{ \"compilerOptions\": { /* from here */ \"baseUrl\": \"../src\", \"paths\": { \"@/*\": [\"./*\"], \"#theme\": [\"ui/atoms/theme\"], } } }",
            ),
            (
                "tsconfig.app.json",
                "{ \"compilerOptions\": { \"paths\": { \"~/*\": [\"src/*\"] } } }",
            ),
            ("src/domain/song.ts", ""),
        ]);
        let tree = Disk::new(root.path());
        let aliases = aliases(&tree).unwrap();
        assert_eq!(aliases.problems, Vec::<String>::new());
        let at = |s: &str| aliases.resolve("src/ui/pages/home.tsx", s);
        let at_path = |path: &str| SpecifierLanding::At(Some(path.into()));
        assert_eq!(at("@/domain/song"), at_path("src/domain/song"));
        assert_eq!(at("#theme"), at_path("src/ui/atoms/theme"));
        assert_eq!(at("~/application/play"), at_path("src/application/play"));
        // Through baseUrl when a module is there, which the caller asks the tree
        assert_eq!(
            at("domain/song"),
            SpecifierLanding::UnderBaseUrl(vec!["src/domain/song".into()])
        );
    }

    #[test]
    fn what_cannot_be_read_is_a_problem() {
        let root = project(&[
            (
                "tsconfig.json",
                "{ \"compilerOptions\": { \"paths\": { \"*/*\": [\"src/*\"], \"a\": \"src/a\" } } }",
            ),
            ("tsconfig.node.json", "{ not json"),
            ("tsconfig.app.json", "{ \"extends\": \"./missing.json\" }"),
        ]);
        let problems = aliases(&Disk::new(root.path())).unwrap().problems;
        assert_eq!(problems.len(), 4, "{problems:#?}");
        assert!(problems.iter().any(|p| p.contains("\"*/*\"")));
        assert!(
            problems
                .iter()
                .any(|p| p.contains("not to a list of paths"))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.starts_with("tsconfig.node.json: cannot be read"))
        );
        assert!(
            problems
                .iter()
                .any(|p| p.contains("missing.json: extended by tsconfig.app.json"))
        );
    }

    #[test]
    fn a_unit_with_configs_at_its_root_gets_their_aliases_and_their_problems() {
        let root = project(&[
            ("tsconfig.base.json", "{ \"extends\": \"./gone.json\" }"),
            (
                "tsconfig.json",
                "{ \"extends\": \"./tsconfig.base.json\", \"compilerOptions\": { \"paths\": { \"@/*\": [\"src/*\"] } } }",
            ),
            (
                "packages/billing/tsconfig.json",
                "{\n  // the unit's own\n  \"compilerOptions\": { \"baseUrl\": \".\", \"paths\": { \"@/*\": [\"./src/*\"] } },\n}\n",
            ),
            (
                "packages/billing/tsconfig.build.json",
                "{ \"extends\": \"../../tsconfig.base.json\" }",
            ),
            ("packages/plain/package.json", "{}"),
        ]);
        let tree = Disk::new(root.path());
        let mut problems = Vec::new();
        let roots = [
            "packages/billing".to_string(),
            "packages/plain".to_string(),
            "packages/billing".to_string(),
            "packages/gone".to_string(),
            String::new(),
        ];
        let units = units(&tree, "", &roots, &mut problems).unwrap();
        // The unit at the project's root, a unit with no config, a unit not there yet and a root named twice give none
        assert_eq!(units.len(), 1, "{units:?}");
        assert_eq!(units[0].root, "packages/billing");
        assert_eq!(units[0].paths.len(), 1);
        assert_eq!(
            normalize(&units[0].paths[0].target).as_deref(),
            Some("packages/billing/src/*")
        );
        assert_eq!(units[0].paths[0].config, "packages/billing/tsconfig.json");
        let bases: Vec<_> = units[0]
            .base_urls
            .iter()
            .filter_map(|b| normalize(b))
            .collect();
        assert_eq!(bases, ["packages/billing"]);
        // A config of the unit that extends one that is not there, through the root's
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("gone.json"), "{problems:?}");
    }

    fn problems_of(files: &[(&str, &str)]) -> Vec<String> {
        let root = project(files);
        aliases(&Disk::new(root.path())).unwrap().problems
    }

    #[test]
    fn a_config_that_extends_itself_is_a_problem_however_the_path_is_spelled() {
        // Itself, with `./`
        assert_eq!(
            problems_of(&[("tsconfig.json", "{ \"extends\": \"./tsconfig.json\" }")]),
            ["tsconfig.json: extends itself through tsconfig.json"]
        );
        // Two that extend each other with `./`: each root config finds the cycle from where it starts
        assert_eq!(
            problems_of(&[
                ("tsconfig.json", "{ \"extends\": \"./tsconfig.app.json\" }"),
                ("tsconfig.app.json", "{ \"extends\": \"./tsconfig.json\" }"),
            ]),
            [
                "tsconfig.app.json: extends itself through tsconfig.app.json, tsconfig.json",
                "tsconfig.json: extends itself through tsconfig.json, tsconfig.app.json",
            ]
        );
        // In a directory, back to itself through `..`, a `.` and a part that is left again
        assert_eq!(
            problems_of(&[
                ("tsconfig.json", "{ \"extends\": \"./configs/a.json\" }"),
                ("configs/a.json", "{ \"extends\": \"../configs/./a.json\" }"),
            ]),
            ["configs/a.json: extends itself through tsconfig.json, configs/a.json"]
        );
        // A longer chain, with the `.json` left off, and the first config met again as `x/../a.json` from another
        // spelling of its directory
        assert_eq!(
            problems_of(&[
                ("tsconfig.json", "{ \"extends\": \"./configs/a\" }"),
                ("configs/a.json", "{ \"extends\": \"../configs/b.json\" }"),
                ("configs/b.json", "{ \"extends\": \"./x/../a.json\" }"),
            ]),
            [
                "configs/a.json: extends itself through tsconfig.json, configs/a.json, configs/b.json"
            ]
        );
    }

    #[test]
    fn one_config_extended_twice_by_different_spellings_is_no_cycle() {
        let aliases = |root: &tempfile::TempDir| aliases(&Disk::new(root.path())).unwrap();
        let root = project(&[
            (
                "tsconfig.json",
                "{ \"extends\": [\"./configs/a.json\", \"./x/../configs/a\"] }",
            ),
            (
                "configs/a.json",
                "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"src/*\"] } } }",
            ),
            // The config is read as it is written: Linux opens `x/../configs/a.json` only when `x` is there, where
            // Windows folds the path before it looks
            ("x/kept", ""),
        ]);
        let aliases = aliases(&root);
        assert_eq!(aliases.problems, Vec::<String>::new());
        assert_eq!(aliases.paths.len(), 1);
    }

    #[test]
    fn a_cycle_through_another_letter_case_is_found_or_the_config_is_not_there() {
        let root = project(&[("tsconfig.json", "{ \"extends\": \"./TSCONFIG.json\" }")]);
        let problems = aliases(&Disk::new(root.path())).unwrap().problems;
        if root.path().join("TSCONFIG.json").exists() {
            assert_eq!(
                problems,
                ["TSCONFIG.json: extends itself through tsconfig.json, TSCONFIG.json"]
            );
        } else {
            assert_eq!(
                problems,
                ["./TSCONFIG.json: extended by tsconfig.json, and not there"]
            );
        }
    }

    #[test]
    fn a_config_above_the_root_is_read_and_a_cycle_reaching_it_ends_in_a_problem() {
        let outer = tempfile::tempdir().unwrap();
        fs::create_dir(outer.path().join("proj")).unwrap();
        let config = |text: &str, path: &str| fs::write(outer.path().join(path), text).unwrap();
        let aliases = |root: &str| aliases(&Disk::new(&outer.path().join(root))).unwrap();
        // The base config of a monorepo, beside the project
        config(
            "{ \"compilerOptions\": { \"baseUrl\": \"src\" } }",
            "base.json",
        );
        config("{ \"extends\": \"../base.json\" }", "proj/tsconfig.json");
        let found = aliases("proj");
        assert_eq!(found.problems, Vec::<String>::new());
        assert!(found.base_urls.contains("../src"), "{:?}", found.base_urls);
        // Not there
        config("{ \"extends\": \"../gone.json\" }", "proj/tsconfig.json");
        assert_eq!(
            aliases("proj").problems,
            ["../gone.json: extended by tsconfig.json, and not there"]
        );
        // Back into the project by its own name: every step names a longer path, and none can be folded
        config(
            "{ \"extends\": \"../proj/tsconfig.json\" }",
            "proj/tsconfig.json",
        );
        let too_long = [
            "tsconfig.json: extends more than 64 configs in a row, which Rotproof takes for a cycle, so its paths are \
             not known",
        ];
        assert_eq!(aliases("proj").problems, too_long);
        // Two configs above the root that extend each other: `./` is no part to fold there either
        config("{ \"extends\": \"./other.json\" }", "base.json");
        config("{ \"extends\": \"./base.json\" }", "other.json");
        config("{ \"extends\": \"../base.json\" }", "proj/tsconfig.json");
        assert_eq!(aliases("proj").problems, too_long);
    }

    #[test]
    fn two_configs_that_map_a_pattern_to_different_paths_are_a_problem_and_to_the_same_path_are_not()
     {
        let config = |target: &str| {
            format!("{{ \"compilerOptions\": {{ \"paths\": {{ \"@/*\": [\"{target}\"] }} }} }}")
        };
        let root = project(&[
            ("tsconfig.a.json", &config("src/*")),
            ("tsconfig.b.json", &config("lib/*")),
            ("tsconfig.c.json", &config("src/*")),
        ]);
        let aliases = aliases(&Disk::new(root.path())).unwrap();
        assert_eq!(
            aliases.problems,
            [
                "tsconfig.a.json and tsconfig.b.json map \"@/*\" to different paths, so Rotproof does not know which a \
                 file uses"
            ]
        );
        // The first config's alias stays
        assert_eq!(aliases.paths.len(), 1);
        assert_eq!(aliases.paths[0].target, "src/*");
    }

    #[test]
    fn one_path_spelled_two_ways_by_two_configs_is_no_problem() {
        let found = |files: &[(&str, &str)]| {
            let root = project(files);
            aliases(&Disk::new(root.path())).unwrap()
        };
        // The root config, read again through `./tsconfig.json` by the one that extends it, with `baseUrl` `.`
        let extended = found(&[
            (
                "tsconfig.json",
                "{ \"compilerOptions\": { \"baseUrl\": \".\", \"paths\": { \"@/*\": [\"src/*\"] } } }",
            ),
            (
                "tsconfig.build.json",
                "{ \"extends\": \"./tsconfig.json\", \"exclude\": [\"**/*.spec.ts\"] }",
            ),
        ]);
        assert_eq!(extended.problems, Vec::<String>::new());
        assert_eq!(extended.paths.len(), 1);
        // `./src/*` with `baseUrl` `.` in one, and without it in the other
        let based = found(&[
            (
                "tsconfig.json",
                "{ \"compilerOptions\": { \"baseUrl\": \".\", \"paths\": { \"@/*\": [\"./src/*\"] } } }",
            ),
            (
                "tsconfig.app.json",
                "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"src/*\"] } } }",
            ),
        ]);
        assert_eq!(based.problems, Vec::<String>::new());
        assert_eq!(
            based.resolve("src/ui/a.ts", "@/domain/song"),
            SpecifierLanding::At(Some("src/domain/song".into()))
        );
    }

    #[test]
    fn jsonc_loses_its_comments_and_trailing_commas_and_keeps_its_strings() {
        let text =
            "{ \"a\": \"// not a comment, /* nor this */\", // gone\n \"b\": [1, 2,], /* gone */ }";
        let json: Value = serde_json::from_str(&strip_jsonc(text)).unwrap();
        assert_eq!(json["a"], "// not a comment, /* nor this */");
        assert_eq!(json["b"], serde_json::json!([1, 2]));
    }

    #[test]
    fn a_comment_ends_where_the_text_goes_on_and_one_left_open_ends_the_text() {
        let chars = |text: &str| text.chars().collect::<Vec<char>>();
        // A line comment stops at the line break, which is not in it; a block comment after its closing `*/`
        assert_eq!(skip_comment(&chars("// a\nb"), 0), Some(4));
        assert_eq!(skip_comment(&chars("x/* a */b"), 1), Some(8));
        // Left open, both run to the end of the text
        assert!(skip_comment(&chars("// open"), 0).unwrap() >= 7);
        assert!(skip_comment(&chars("/* open"), 0).unwrap() >= 7);
        // A lone `/`, another character, and the end of the text start none
        for (text, at) in [("/", 0), ("a/", 1), ("a", 0), ("", 0)] {
            assert_eq!(skip_comment(&chars(text), at), None, "{text:?}");
        }
        assert_eq!(strip_jsonc("{} // open"), "{} ");
        assert_eq!(strip_jsonc("{} /* open"), "{} ");
        assert_eq!(strip_jsonc("[1, // c\n]"), "[1 \n]");
        assert_eq!(next_token(&chars("  /* a */ // b\n ]"), 0), Some(']'));
        assert_eq!(next_token(&chars(" /* open"), 0), None);
    }
}
