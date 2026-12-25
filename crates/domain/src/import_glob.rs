//! Vite's `import.meta.glob`: the files a call imports are those its patterns match in the tree, each an import of the
//! file that calls it, judged as an import of that file by its relative path is. Here are Vite's rules on a call that
//! the reader gave ([`GlobImport`]): where each pattern starts, the dialect it is matched in, and the import each file
//! it matches makes. The tree is walked by `application`, and the patterns matched by `crate::glob`.
//!
//! As Vite reads a pattern (vite.dev, "Glob Import", and its plugin `importMetaGlob`): `!` first leaves the files it
//! matches out; one written `/...` starts from Vite's root, `./...` and `../...` from the file's directory, or from
//! `base` when the call gives it (`/...` from Vite's root, `./...` and `../...` from the file's directory), the
//! file's directory and the path an alias leads to read as written (`[id]` is no class), and `base` as a pattern.
//! Rotproof does not read Vite's config either, so Vite's root is the root of the part the file is in (a part is read
//! as a project of its stack that starts at its root), or the root of the repository where there is no part, and a
//! unit's own root is not taken for it, as Rotproof cannot know it. One that
//! starts with `**` from the directory that the patterns that take files share. Any other is an alias, which Vite
//! resolves through `resolve.alias`; Rotproof does not read Vite's config, so it resolves the alias through
//! `compilerOptions.paths`, as an import through an alias is, and one no entry maps cannot be judged. One that starts
//! with `#` Vite resolves through the `imports` of `package.json` too, and so is it here when `paths` does not map it,
//! as an import is, and one `imports` do not map cannot be judged either. Matched as Vite
//! matches it: in the case written unless `caseSensitive` is `false`, never a name that starts with
//! a dot, nothing in `node_modules` unless `exhaustive` is `true`, and never the file that calls it.
//!
//! Where a pattern starts ([`Expanding::starts`]) is what `application` imports when the pattern matches no file, git
//! ignores that place (code a build generates, which the walk yields none of) and the pattern names code
//! ([`names_code`]), which its last part tells and the name of the place cannot.
//!
//! What it imports of each file is what `import` names, or the whole module (`*` when `eager`, as `import * as`). The
//! `query` (`?raw`, `?url`) is no part of the path, as for any import, so it changes nothing here.

use crate::code::{GlobImport, is_source};
use crate::glob::{Dialect, Globs, escaped, written_base, written_whole};
use crate::landing::{Aliases, Through};
use crate::paths::{file_name, join, normalize, parent, relative};

/// The patterns of one call, read from the root and ready to be matched.
#[derive(Debug, Clone)]
pub struct Expanding {
    pub globs: Globs,
    /// The patterns that take files, as written and in the order of those of `globs`, to name one that matches none
    pub written: Vec<String>,
    /// Where each of those patterns starts and what it names there, in the same order. A pattern that matches none,
    /// from a place git ignores, is an import of that place if it names code
    pub starts: Vec<Start>,
}

/// Where a pattern that takes files starts, and whether it names code there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// From the root: the pattern's parts before the first that is no name as written ([`written_base`]), so
    /// `src/pages` for `src/pages/*.tsx`, and the file itself for a pattern written out whole
    pub at: String,
    /// Whether the pattern is written out whole, so that `at` is a file and no directory
    pub whole: bool,
    /// Whether the pattern names code ([`names_code`]): what is told by its last part, never by the name of `at`
    pub code: bool,
}

/// Why the patterns of a call are not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unresolved {
    /// This pattern, as written, starts with an alias that no entry of `compilerOptions.paths` maps
    Unmapped(String),
    /// This pattern, as written, starts with `#` and the `imports` of the nearest `package.json` do not map it to a
    /// path of the project (it is absent, `null`, a package's specifier, a path Node refuses): why, as words that
    /// follow "which"
    Subpath { pattern: String, why: String },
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
/// that start with an alias. `root` is the directory, from the root of the repository, that Vite reads a pattern or a
/// `base` that starts with `/` from: the root of the part the file is in, "" in a project of one stack and in a unit
/// of one. A pattern that leads above that directory, or above the root, is left out, as an import there lands on
/// nothing a check reads.
pub fn resolved(
    call: &GlobImport,
    file: &str,
    root: &str,
    aliases: &Aliases,
) -> Result<Expanding, Unresolved> {
    // The directory of the file is a path of the tree, escaped so that `[id]` is no class, as Vite does; `base` is
    // taken as written, as Vite takes it
    let dir = escaped(parent(file));
    // A path that starts with `/`, `rest` without it, from the root of the repository
    let from_root = |rest: &str| -> Option<String> {
        let rest = normalize(rest)?;
        Some(match (root.is_empty(), rest.is_empty()) {
            (true, _) => rest,
            (false, true) => escaped(root),
            (false, false) => join(&escaped(root), &rest),
        })
    };
    let from = match call.base.as_deref() {
        None => Some(dir),
        Some(base) => match base.strip_prefix('/') {
            Some(rest) => from_root(rest),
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
        let at = if let Some(rest) = pattern.strip_prefix('/') {
            from_root(rest)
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
                // A `#name`, as Vite resolves it (`isSubImportsPattern`): through `imports`, which tsc tries after
                // `paths`
                None if pattern.starts_with('#') => {
                    let subpath = |why: String| Unresolved::Subpath {
                        pattern: written.clone(),
                        why,
                    };
                    match aliases.through_imports_pattern(file, pattern) {
                        Some(Through::Path(at)) => normalize(&at),
                        Some(Through::Specifier(package)) => {
                            return Err(subpath(format!(
                                "the imports of the nearest package.json map to the package {package}, which is no \
                                 file of the project"
                            )));
                        }
                        Some(Through::Unmapped(why)) => return Err(subpath(why)),
                        None => return Err(Unresolved::Unmapped(written.clone())),
                    }
                }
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
        starts: take
            .iter()
            .map(|(at, _)| Start {
                at: written_base(at),
                whole: written_whole(at),
                code: names_code(at),
            })
            .collect(),
        written: take.into_iter().map(|(_, written)| written).collect(),
    })
}

/// Whether the pattern `pattern` (from the root) names code, by its last part alone: the part after the last `/`. The
/// braces of the part are expanded (`*.{ts,tsx}` is `*.ts` and `*.tsx`, nested ones too, at most 64 choices), and
/// each choice is read by its extension, the text after its last `.` (a `\.` is a dot too): one with a literal
/// extension names code when it is one that `is_source` reads (`ts`, `tsx`, `mts`, `cts`, `js`, `jsx`, `mjs`, `cjs`,
/// in any case), and no code otherwise (`svg`, `css`); a choice with no `.`, an empty extension, or an extension that
/// holds a character a pattern reads otherwise (`*`, `?`, `[`, `]`, `{`, `}`: `*.*`, `*.t?`, `*.[jt]s`) is not told,
/// nor is a part whose braces cannot be expanded. The pattern names no code only when every choice has a literal
/// extension that is none: `*.svg`, `*.{png,svg}`. A mixed part (`*.{ts,svg}`) and one that is not told (`*`, `**`,
/// `*.*`) name code, so that what cannot be told is judged and never passes in silence.
pub fn names_code(pattern: &str) -> bool {
    let last = pattern.rsplit('/').next().unwrap_or(pattern);
    let Some(choices) = expand_braces(last, 64) else {
        return true;
    };
    !choices.iter().all(|choice| {
        let Some((_, extension)) = choice.rsplit_once('.') else {
            return false;
        };
        let literal = !extension.is_empty() && name_has_no_special(extension);
        literal && !is_source(&format!("x.{}", extension.replace('\\', "")))
    })
}

/// Whether `text` holds no character a pattern reads otherwise, but after a `\`.
fn name_has_no_special(text: &str) -> bool {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '*' | '?' | '[' | ']' | '{' | '}' => return false,
            _ => {}
        }
    }
    true
}

/// The choices of `part` with its braces expanded, in the order written: `a.{b,c{d,e}}` is `a.b`, `a.cd` and `a.ce`; a
/// `\` takes the next character as written. `None` when a brace is not closed, or there are more than `limit` choices.
fn expand_braces(part: &str, limit: usize) -> Option<Vec<String>> {
    let chars: Vec<char> = part.chars().collect();
    let mut open = None;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 1,
            '{' => {
                open = Some(i);
                break;
            }
            _ => {}
        }
        i += 1;
    }
    let Some(open) = open else {
        return Some(vec![part.to_string()]);
    };
    // The matching brace, and the commas of the first level between
    let mut depth = 0;
    let mut commas = Vec::new();
    let mut close = None;
    let mut i = open;
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 1,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            ',' if depth == 1 => commas.push(i),
            _ => {}
        }
        i += 1;
    }
    let close = close?;
    let before: String = chars[..open].iter().collect();
    let after: String = chars[close + 1..].iter().collect();
    let mut bounds = vec![open];
    bounds.extend(commas);
    bounds.push(close);
    let mut choices = Vec::new();
    for pair in bounds.windows(2) {
        let inner: String = chars[pair[0] + 1..pair[1]].iter().collect();
        choices.extend(expand_braces(&format!("{before}{inner}{after}"), limit)?);
        if choices.len() > limit {
            return None;
        }
    }
    Some(choices)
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
    use crate::landing::{Alias, SubpathImports, Target};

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
        resolved(call, file, "", aliases)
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
    fn in_a_part_a_pattern_and_a_base_that_start_with_a_slash_start_from_the_root_of_the_part() {
        let none = Aliases::default();
        let tree: Vec<String> = [
            "src/infrastructure/outbound/other.ts",
            "ui/src/domain/x.ts",
            "ui/src/infrastructure/outbound/db.ts",
            "ui[1]/src/a.ts",
            "ui[1]/src/b.ts",
        ]
        .iter()
        .map(|p| p.to_string())
        .collect();
        let found = |call: &GlobImport, file: &str, root: &str| {
            resolved(call, file, root, &none)
                .unwrap()
                .globs
                .expanded(&tree)
                .matched
        };
        let file = "ui/src/domain/x.ts";
        let pattern = "/src/infrastructure/outbound/*.ts";
        let db = ["ui/src/infrastructure/outbound/db.ts"];
        // From the part's root, and from the root of the repository where the file is in no part
        assert_eq!(found(&call(&[pattern]), file, "ui"), db);
        assert_eq!(
            found(&call(&[pattern]), file, ""),
            ["src/infrastructure/outbound/other.ts"]
        );
        // What the repository's root names does not exist from the part's
        let from_repository = "/ui/src/infrastructure/outbound/*.ts";
        assert!(found(&call(&[from_repository]), file, "ui").is_empty());
        assert_eq!(found(&call(&[from_repository]), file, ""), db);
        // `base` too, for the patterns that start from it, and a pattern from the root stays from the root of the part
        let mut based = call(&["./*.ts"]);
        based.base = Some("/src/infrastructure/outbound".to_string());
        assert_eq!(found(&based, file, "ui"), db);
        based.patterns = vec![pattern.to_string()];
        assert_eq!(found(&based, file, "ui"), db);
        // The part's root is a path of the tree, read as written, and a pattern does not climb out of it
        assert_eq!(
            found(&call(&["/src/[ab].ts"]), "ui[1]/src/x.ts", "ui[1]"),
            ["ui[1]/src/a.ts", "ui[1]/src/b.ts"]
        );
        let above = resolved(&call(&["/../src/*.ts", "/*.ts"]), file, "ui", &none).unwrap();
        assert_eq!(above.written, ["/*.ts"]);
        assert_eq!(above.starts[0].at, "ui");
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
            resolved(&call(&["~/domain/*.ts"]), "src/ui/app.tsx", "", &aliases).unwrap_err(),
            Unresolved::Unmapped("~/domain/*.ts".to_string())
        );
    }

    #[test]
    fn a_hash_pattern_is_resolved_through_paths_then_through_imports_or_named() {
        let path = |p: &str| Target::Path(p.to_string());
        let aliases = Aliases {
            paths: vec![Alias::from_entry("#mapped/*", "./lib/*", "", "tsconfig.json").unwrap()],
            imports: vec![SubpathImports {
                root: "apps/web".into(),
                config: "apps/web/package.json".into(),
                entries: Some(vec![
                    ("#infra/*".into(), path("./src/infrastructure/*")),
                    ("#mapped/*".into(), path("./src/elsewhere/*")),
                    ("#ids/*".into(), path("./src/[id]/*")),
                    ("#helper".into(), path("./libs/helper.ts")),
                    ("#dep".into(), path("lodash")),
                    ("#off".into(), Target::Nothing),
                    ("#bad/*".into(), path("./src/*/..")),
                ]),
            }],
            ..Aliases::default()
        };
        let tree = [
            "apps/web/libs/helper.ts",
            "apps/web/src/infrastructure/db.ts",
            "apps/web/src/infrastructure/net.ts",
            "apps/web/src/infrastructure/sub/deep.ts",
            "apps/web/src/[id]/a.ts",
            "apps/web/src/i/a.ts",
            "lib/m.ts",
        ];
        let file = "apps/web/src/ui/app.tsx";
        let found = |pattern: &str| matched(&call(&[pattern]), file, &aliases, &tree);
        assert_eq!(
            found("#infra/*.ts"),
            [
                "apps/web/src/infrastructure/db.ts",
                "apps/web/src/infrastructure/net.ts"
            ]
        );
        // The `*` of the entry is whatever the pattern writes after the prefix: classes, braces and `**` stay patterns,
        // and `?` is a wildcard, no query
        assert_eq!(
            found("#infra/**/d?*.ts"),
            [
                "apps/web/src/infrastructure/db.ts",
                "apps/web/src/infrastructure/sub/deep.ts"
            ]
        );
        assert_eq!(
            found("#infra/{db,net}.ts"),
            [
                "apps/web/src/infrastructure/db.ts",
                "apps/web/src/infrastructure/net.ts"
            ]
        );
        // What the entry writes as a path is read as written (`[id]` is no class), and an exact key is the file
        assert_eq!(found("#ids/*.ts"), ["apps/web/src/[id]/a.ts"]);
        assert_eq!(found("#helper"), ["apps/web/libs/helper.ts"]);
        // `paths` first, as tsc tries it
        assert_eq!(found("#mapped/*.ts"), ["lib/m.ts"]);
        // A pattern that leaves files out is read the same way
        assert_eq!(
            matched(
                &call(&["#infra/*.ts", "!#infra/net.ts"]),
                file,
                &aliases,
                &tree
            ),
            ["apps/web/src/infrastructure/db.ts"]
        );
        // What `imports` do not map is named, with why, as an import of it is
        let why = |pattern: &str| match resolved(&call(&[pattern]), file, "", &aliases) {
            Err(Unresolved::Subpath {
                pattern: named,
                why,
            }) => {
                assert_eq!(named, pattern);
                why
            }
            other => panic!("{pattern}: {other:?}"),
        };
        assert!(
            why("#gone/*.ts").contains("do not map"),
            "{}",
            why("#gone/*.ts")
        );
        assert!(why("#off").contains("do not map"));
        assert!(why("#bad/x").contains("a path Node refuses"));
        assert!(why("#dep").contains("the package lodash"));
        // None above the file's package.json at all
        let none = Aliases::default();
        assert!(matches!(
            resolved(&call(&["#infra/*.ts"]), file, "", &none),
            Err(Unresolved::Subpath { .. })
        ));
        // And an alias that is no `#name` is named as before
        assert_eq!(
            resolved(&call(&["~/x/*.ts"]), file, "", &aliases).unwrap_err(),
            Unresolved::Unmapped("~/x/*.ts".to_string())
        );
    }

    #[test]
    fn a_pattern_that_starts_with_two_stars_leaves_out_or_cannot_be_read() {
        let none = Aliases::default();
        let Err(Unresolved::Unreadable(why)) = resolved(&call(&["**/*.ts"]), "src/a.ts", "", &none)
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
            "",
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
    fn a_pattern_starts_where_its_parts_are_names_as_written() {
        let aliases = Aliases {
            paths: vec![Alias::from_entry("@id/*", "./src/[id]/*", "", "tsconfig.json").unwrap()],
            ..Aliases::default()
        };
        let starts = |patterns: &[&str], base: Option<&str>| {
            let mut call = call(patterns);
            call.base = base.map(str::to_string);
            resolved(&call, "src/ui/app.tsx", "", &aliases)
                .unwrap()
                .starts
                .into_iter()
                .map(|start| start.at)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            starts(
                &["../../generated/*.ts", "./pages/**/*.tsx", "/lib/a?.ts"],
                None
            ),
            ["generated", "src/ui/pages", "lib"]
        );
        // Written out whole, a pattern names a file, which is where it starts; the parts of a directory read as written
        assert_eq!(
            starts(&["../domain/song.ts", "@id/*/a.ts", "./[ab]/x.ts"], None),
            ["src/domain/song.ts", "src/[id]", "src/ui"]
        );
        assert_eq!(starts(&["./*.ts", "!./a.ts"], Some("../gen")), ["src/gen"]);
        // Where no part is a name, the root
        assert_eq!(starts(&["/*.ts"], None), [""]);
    }

    #[test]
    fn a_pattern_names_code_by_its_last_part_alone() {
        let code = |pattern: &str, whole: bool| {
            let found =
                resolved(&call(&[pattern]), "src/ui/app.tsx", "", &Aliases::default()).unwrap();
            assert_eq!(found.starts[0].whole, whole, "{pattern}");
            found.starts[0].code
        };
        // A source extension, whatever the name of the place holds, and whatever the parts before it
        for pattern in [
            "../gen.v2/*.ts",
            "./gen.v2/**/*.tsx",
            "./a/*.{ts,tsx}",
            "./a/{b,c}/*.MJS",
            "./a/*.d.ts",
            "./a/s?ng.js",
            "./a/[ab].cts",
            "./a/*\\.ts",
        ] {
            assert!(code(pattern, false), "{pattern}");
        }
        // Only extensions that are no code
        for pattern in [
            "./icons/*.svg",
            "./icons.v2/**/*.css",
            "./a/*.{png,svg}",
            "./a/{b,c}/*.{png,{svg,gif}}",
            "./a/s?ng.SVG",
            "./a/*.min.map",
        ] {
            assert!(!code(pattern, false), "{pattern}");
        }
        // A mix, and what no extension tells, is code, so that it is judged and not passed in silence
        for pattern in [
            "./a/*",
            "./a/**",
            "./a/*.*",
            "./a/*.{ts,svg}",
            "./a/*.t?",
            "./a/*.[jt]s",
            "./a/*.",
            "./a/*.{ts,}",
            "./a/{a,b}*",
        ] {
            assert!(code(pattern, false), "{pattern}");
        }
        // A brace left open cannot be expanded, which is not told either (and no glob matches it)
        assert!(names_code("a/*.{ts"));
        assert!(names_code("a/*.{svg"));
        // Written out whole, the file names it
        assert!(code("../domain/song.ts", true));
        assert!(!code("../domain/logo.svg", true));
        // Too many choices to expand are not told
        let many = format!("./a/*.{{{}}}", vec!["svg"; 70].join(","));
        assert!(code(&many, false));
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
