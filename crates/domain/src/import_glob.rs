//! Vite's `import.meta.glob`: the files a call imports are those its patterns match in the tree, each an import of the
//! file that calls it, judged as an import of that file by its relative path is. Here are Vite's rules on a call that
//! the reader gave ([`GlobImport`]): where each pattern starts, the dialect it is matched in, and the import each file
//! it matches makes. The tree is walked by `application`, and the patterns matched by `crate::glob`.
//!
//! As Vite reads a pattern (vite.dev, "Glob Import", and its plugin `importMetaGlob`): `!` first leaves the files it
//! matches out; one written `/...` starts from the root, `./...` and `../...` from the file's directory, or from
//! `base` when the call gives it (`/...` from the root, `./...` and `../...` from the file's directory), the file's
//! directory and the path an alias leads to read as written (`[id]` is no class), and `base` as a pattern; one that
//! starts with `**` from the directory that the patterns that take files share. Any other is an alias, which Vite
//! resolves through `resolve.alias`; Rotproof does not read Vite's config, so it resolves the alias through
//! `compilerOptions.paths`, as an import through an alias is, and one no entry maps cannot be judged. Matched as Vite
//! matches it: in the case written unless `caseSensitive` is `false`, never a name that starts with
//! a dot, nothing in `node_modules` unless `exhaustive` is `true`, and never the file that calls it.
//!
//! What it imports of each file is what `import` names, or the whole module (`*` when `eager`, as `import * as`). The
//! `query` (`?raw`, `?url`) is no part of the path, as for any import, so it changes nothing here.

use crate::code::{Aliases, GlobImport};
use crate::glob::{Dialect, Globs, escaped, written_base};
use crate::paths::{file_name, join, normalize, parent, relative};

/// The patterns of one call, read from the root and ready to be matched.
#[derive(Debug, Clone)]
pub struct Expanding {
    pub globs: Globs,
    /// The patterns that take files, as written and in the order of those of `globs`, to name one that matches none
    pub written: Vec<String>,
}

/// Why the patterns of a call are not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unresolved {
    /// This pattern, as written, starts with an alias that no entry of `compilerOptions.paths` maps
    Unmapped(String),
    /// The call cannot be read: why, as words that follow "whose" or stand alone after a colon, with how to fix it
    Unreadable(String),
}

/// The dialect of a call: the choices Vite makes when it matches the patterns.
pub fn dialect(call: &GlobImport) -> Dialect {
    Dialect {
        case_sensitive: call.case_sensitive,
        skipped: if call.exhaustive {
            Vec::new()
        } else {
            vec!["node_modules".to_string()]
        },
    }
}

/// The patterns of `call`, made in the file at `file` (from the root), read from the root, with `aliases` for those
/// that start with an alias. A pattern that leads above the root is left out, as an import there lands on nothing a
/// check reads.
pub fn resolved(call: &GlobImport, file: &str, aliases: &Aliases) -> Result<Expanding, Unresolved> {
    // The directory of the file is a path of the tree, escaped so that `[id]` is no class, as Vite does; `base` is
    // taken as written, as Vite takes it
    let dir = escaped(parent(file));
    let from = match call.base.as_deref() {
        None => Some(dir),
        Some(base) => match base.strip_prefix('/') {
            Some(from_root) => normalize(from_root),
            None => normalize(&join(&dir, base)),
        },
    };
    let mut take: Vec<(String, String)> = Vec::new();
    let mut leave: Vec<(String, String)> = Vec::new();
    let mut shared_later: Vec<(String, String)> = Vec::new();
    for written in &call.patterns {
        let (leaves, pattern) = match written.strip_prefix('!') {
            Some(pattern) => (true, pattern),
            None => (false, written.as_str()),
        };
        let at = if let Some(from_root) = pattern.strip_prefix('/') {
            normalize(from_root)
        } else if pattern.starts_with("./") || pattern.starts_with("../") {
            from.as_deref()
                .and_then(|from| normalize(&join(from, pattern)))
        } else if pattern.starts_with("**") {
            if !leaves {
                return Err(Unresolved::Unreadable(format!(
                    "pattern {written} starts with **, which Vite reads from the root of the file system: start it \
                     with ./ or /"
                )));
            }
            shared_later.push((pattern.to_string(), written.clone()));
            continue;
        } else {
            match aliases.through_paths(file, pattern) {
                Some(at) => at,
                None => return Err(Unresolved::Unmapped(written.clone())),
            }
        };
        let Some(at) = at else {
            continue;
        };
        if leaves {
            leave.push((at, written.clone()));
        } else {
            take.push((at, written.clone()));
        }
    }
    let shared = shared_base(take.iter().map(|(at, _)| at.as_str()).collect());
    leave.extend(
        shared_later
            .into_iter()
            .map(|(pattern, written)| (join(&escaped(&shared), &pattern), written)),
    );
    let paths = |list: &[(String, String)]| -> Vec<String> {
        list.iter().map(|(at, _)| at.clone()).collect()
    };
    let globs =
        Globs::new(&paths(&take), &paths(&leave), &dialect(call)).map_err(|(pattern, why)| {
            let written = take
                .iter()
                .chain(&leave)
                .find(|(at, _)| *at == pattern)
                .map_or(pattern.as_str(), |(_, written)| written.as_str());
            Unresolved::Unreadable(format!(
                "pattern {written} cannot be read as a glob ({why}): fix it"
            ))
        })?;
    Ok(Expanding {
        globs,
        written: take.into_iter().map(|(_, written)| written).collect(),
    })
}

/// The directory that the patterns `take` (from the root) share, as Vite finds it for a pattern that starts with
/// `**`: the parts before the first that is no name as written, less the last when it holds a dot, as a file's name
/// does; then the parts every one of them starts with. The root when they share none, or there are none.
fn shared_base(take: Vec<&str>) -> String {
    let bases: Vec<Vec<String>> = take
        .iter()
        .map(|pattern| {
            let base = written_base(pattern);
            let base = if file_name(&base).contains('.') {
                parent(&base).to_string()
            } else {
                base
            };
            base.split('/')
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        })
        .collect();
    let Some((first, rest)) = bases.split_first() else {
        return String::new();
    };
    let shared = (0..first.len())
        .take_while(|i| rest.iter().all(|base| base.get(*i) == first.get(*i)))
        .count();
    first[..shared].join("/")
}

/// The specifier of the import a call in the file at `file` makes of the file at `matched` (both from the root): the
/// relative path, as Vite writes it, `./` first when it does not climb.
pub fn specifier(file: &str, matched: &str) -> String {
    let path = relative(parent(file), matched);
    if path.starts_with("../") {
        path
    } else {
        format!("./{path}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::Alias;

    fn call(patterns: &[&str]) -> GlobImport {
        GlobImport {
            patterns: patterns.iter().map(|p| p.to_string()).collect(),
            base: None,
            case_sensitive: true,
            exhaustive: false,
            names: Vec::new(),
        }
    }

    fn matched(call: &GlobImport, file: &str, aliases: &Aliases, tree: &[&str]) -> Vec<String> {
        let tree: Vec<String> = tree.iter().map(|p| p.to_string()).collect();
        resolved(call, file, aliases)
            .unwrap()
            .globs
            .expanded(&tree)
            .matched
    }

    /// In the byte order of the paths, as the walk gives them
    const TREE: [&str; 6] = [
        "node_modules/x/index.ts",
        "src/domain/song.ts",
        "src/ui/app.tsx",
        "src/ui/pages/about.test.tsx",
        "src/ui/pages/about.tsx",
        "src/ui/pages/home.tsx",
    ];

    #[test]
    fn a_pattern_starts_from_the_file_from_the_root_or_from_base() {
        let none = Aliases::default();
        let file = "src/ui/app.tsx";
        let pages = ["src/ui/pages/about.tsx", "src/ui/pages/home.tsx"];
        assert_eq!(
            matched(
                &call(&["./pages/*.tsx", "!**/*.test.tsx"]),
                file,
                &none,
                &TREE
            ),
            pages
        );
        assert_eq!(
            matched(
                &call(&["/src/ui/pages/*.tsx", "!./pages/*.test.tsx"]),
                file,
                &none,
                &TREE
            ),
            pages
        );
        assert_eq!(
            matched(&call(&["../domain/*.ts"]), file, &none, &TREE),
            ["src/domain/song.ts"]
        );
        let mut based = call(&["./*.ts"]);
        based.base = Some("../domain".to_string());
        assert_eq!(matched(&based, file, &none, &TREE), ["src/domain/song.ts"]);
        based.base = Some("/src/domain".to_string());
        assert_eq!(matched(&based, file, &none, &TREE), ["src/domain/song.ts"]);
        // `base` leaves a pattern from the root as it is
        let mut rooted = call(&["/src/domain/*.ts"]);
        rooted.base = Some("./pages".to_string());
        assert_eq!(matched(&rooted, file, &none, &TREE), ["src/domain/song.ts"]);
    }

    #[test]
    fn node_modules_is_matched_only_when_exhaustive() {
        let none = Aliases::default();
        let mut all = call(&["/**/index.ts"]);
        assert!(matched(&all, "src/ui/app.tsx", &none, &TREE).is_empty());
        all.exhaustive = true;
        assert_eq!(
            matched(&all, "src/ui/app.tsx", &none, &TREE),
            ["node_modules/x/index.ts"]
        );
    }

    #[test]
    fn an_alias_is_resolved_through_paths_or_named() {
        let aliases = Aliases {
            paths: vec![Alias::from_entry("@/*", "./src/*", "", "tsconfig.json").unwrap()],
            ..Aliases::default()
        };
        assert_eq!(
            matched(&call(&["@/domain/*.ts"]), "src/ui/app.tsx", &aliases, &TREE),
            ["src/domain/song.ts"]
        );
        // `?` is a wildcard of the pattern, never a query
        assert_eq!(
            matched(
                &call(&["@/domain/s?ng.ts"]),
                "src/ui/app.tsx",
                &aliases,
                &TREE
            ),
            ["src/domain/song.ts"]
        );
        assert_eq!(
            resolved(&call(&["~/domain/*.ts"]), "src/ui/app.tsx", &aliases).unwrap_err(),
            Unresolved::Unmapped("~/domain/*.ts".to_string())
        );
    }

    #[test]
    fn a_pattern_that_starts_with_two_stars_leaves_out_or_cannot_be_read() {
        let none = Aliases::default();
        let Err(Unresolved::Unreadable(why)) = resolved(&call(&["**/*.ts"]), "src/a.ts", &none)
        else {
            panic!("read");
        };
        assert!(why.contains("starts with **"), "{why}");
        // Leaving out, it starts from what the others share
        assert_eq!(
            shared_base(vec!["src/ui/pages/*.tsx", "src/ui/a.ts", "src/ui/b/**"]),
            "src/ui"
        );
        assert_eq!(shared_base(vec!["src/x/*.ts", "lib/*.ts"]), "");
        assert_eq!(shared_base(Vec::new()), "");
    }

    #[test]
    fn a_pattern_above_the_root_is_left_out() {
        let found = resolved(
            &call(&["../../../x/*.ts", "./*.tsx"]),
            "src/ui/app.tsx",
            &Aliases::default(),
        )
        .unwrap();
        assert_eq!(found.written, ["./*.tsx"]);
    }

    #[test]
    fn the_directory_of_the_file_and_of_an_alias_are_read_as_written() {
        let tree = [
            "src/[id]/{a,b}/a.ts",
            "src/[id]/{a,b}/b.ts",
            "src/[id]/{a,b}/n/c.ts",
            "src/i/a/a.ts",
        ];
        let file = "src/[id]/{a,b}/a.ts";
        let none = Aliases::default();
        // The file itself is left out by the walk (`application::code::globbed`), not here
        assert_eq!(
            matched(&call(&["./*.ts"]), file, &none, &tree),
            ["src/[id]/{a,b}/a.ts", "src/[id]/{a,b}/b.ts"]
        );
        assert_eq!(
            matched(&call(&["./n/*.ts", "!**/x.ts"]), file, &none, &tree),
            ["src/[id]/{a,b}/n/c.ts"]
        );
        let aliases = Aliases {
            paths: vec![Alias::from_entry("@id/*", "./src/[id]/*", "", "tsconfig.json").unwrap()],
            ..Aliases::default()
        };
        assert_eq!(
            matched(&call(&["@id/*/n/*.ts"]), "src/x.ts", &aliases, &tree),
            ["src/[id]/{a,b}/n/c.ts"]
        );
        // `base` is a pattern, as Vite takes it
        let mut based = call(&["./*.ts"]);
        based.base = Some("/src/[i]/a".to_string());
        assert_eq!(matched(&based, file, &none, &tree), ["src/i/a/a.ts"]);
    }

    #[test]
    fn a_file_is_imported_by_its_relative_path() {
        assert_eq!(
            specifier("src/ui/app.tsx", "src/ui/pages/home.tsx"),
            "./pages/home.tsx"
        );
        assert_eq!(
            specifier("src/ui/app.tsx", "src/domain/song.ts"),
            "../domain/song.ts"
        );
        assert_eq!(specifier("app.tsx", "pages/home.tsx"), "./pages/home.tsx");
    }
}
