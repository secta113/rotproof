//! Patterns of paths (globs) matched against the paths of a project: the core that a reader of any dialect expands
//! its patterns with, such as Vite's `import.meta.glob` (`import_glob.rs`) or the members of a workspace.
//!
//! The dialects differ in where a pattern starts, in its negation, in its case and in the directories it skips, so the
//! caller resolves each pattern to a path from the root, sorts them into those that take a path and those that leave
//! it out (`!` in Vite and pnpm, `exclude` in uv), and states the rest of its choices in a [`Dialect`]. What is shared
//! is the matching, here, and the walk of the tree that gives the paths to match, `application::glob`, which takes the
//! bases ([`Globs::bases`]) and gives the files there, or the directories that hold them.
//!
//! The syntax is that of `globset`: `*` and `?` within one part of the path, `**` as a part of its own for any number
//! of parts (and as `*` anywhere else, as picomatch reads it), `[ab]`, `[!ab]` and `[^ab]`, `{a,b}` with an empty
//! choice allowed and braces inside braces, and `\` before a character to take it as written. A path of the tree is
//! joined into a pattern by [`escaped`], so that a directory named `[id]` is no class. Not read as the other dialects
//! read them: a range in braces (`{1..3}`) and the extended forms (`@(a|b)`, `(a|b)`).
//!
//! A path that holds a name starting with a dot is never matched, whatever the pattern says, as no check reads one
//! (`Tree::files` does not yield it): Vite's default, but for a pattern that writes the dot itself. A file the
//! project's `.gitignore` files leave out is not matched either, as the walk does not yield it, so that a pattern
//! matches the same files on every machine, built or not.

use globset::{GlobBuilder, GlobMatcher};

/// What a dialect chooses beyond the syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialect {
    /// Whether a letter matches only in its own case
    pub case_sensitive: bool,
    /// The names of the directories whose paths no pattern matches, wherever they are and whatever the pattern says
    /// (Vite's `node_modules`)
    pub skipped: Vec<String>,
}

/// The patterns of one expansion, from the root: those that take a path, and those that leave a path out.
#[derive(Debug, Clone)]
pub struct Globs {
    take: Vec<Pattern>,
    leave: Vec<Pattern>,
    case_sensitive: bool,
    skipped: Vec<String>,
}

#[derive(Debug, Clone)]
struct Pattern {
    /// The pattern from the root
    path: String,
    matcher: GlobMatcher,
}

/// The paths an expansion matched, and the patterns that matched none of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expansion {
    /// Every path some pattern takes and none leaves out, in the order of the paths given
    pub matched: Vec<String>,
    /// The index, among those that take a path, of each pattern that took none of `matched`
    pub unmatched: Vec<usize>,
}

/// The characters a pattern reads as something other than themselves, which [`escaped`] takes as written.
const SPECIAL: [char; 7] = ['*', '?', '[', ']', '{', '}', '\\'];

/// `path` written as a pattern that matches it alone, `\` before each character a pattern reads otherwise
/// (`src/[id]` is `src/\[id\]`): what a caller joins a directory of the tree into a pattern with, as Vite does with
/// the directory of the file that calls `import.meta.glob`.
pub fn escaped(path: &str) -> String {
    let mut pattern = String::with_capacity(path.len());
    for c in path.chars() {
        if SPECIAL.contains(&c) {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern
}

/// The name one part of a pattern matches alone, its escapes taken off; `None` when it holds a character a pattern
/// reads otherwise.
fn name_of(part: &str) -> Option<String> {
    let mut name = String::new();
    let mut chars = part.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => name.push(chars.next()?),
            c if SPECIAL.contains(&c) => return None,
            c => name.push(c),
        }
    }
    Some(name)
}

/// The names of the parts of a pattern before its first part that is no name as written.
fn written_parts(pattern: &str) -> Vec<String> {
    pattern.split('/').map_while(name_of).collect()
}

impl Globs {
    /// The patterns `take` and `leave`, each a path from the root, read in `dialect`. `Err` with the first pattern
    /// that cannot be read, and why.
    pub fn new(
        take: &[String],
        leave: &[String],
        dialect: &Dialect,
    ) -> Result<Globs, (String, String)> {
        let compiled = |patterns: &[String]| -> Result<Vec<Pattern>, (String, String)> {
            patterns
                .iter()
                .map(|path| {
                    GlobBuilder::new(path)
                        .literal_separator(true)
                        .backslash_escape(true)
                        .empty_alternates(true)
                        .case_insensitive(!dialect.case_sensitive)
                        .build()
                        .map(|glob| Pattern {
                            path: path.clone(),
                            matcher: glob.compile_matcher(),
                        })
                        .map_err(|error| (path.clone(), error.kind().to_string()))
                })
                .collect()
        };
        Ok(Globs {
            take: compiled(take)?,
            leave: compiled(leave)?,
            case_sensitive: dialect.case_sensitive,
            skipped: dialect.skipped.clone(),
        })
    }

    /// The directories, from the root ("" for the root), whose files and directories are all a walk needs to give:
    /// the parts of each pattern that takes a path before its first part that is no name as written, none inside
    /// another. When the case does not count, a part with a letter is no name as written either, as the tree holds it
    /// in one case.
    pub fn bases(&self) -> Vec<String> {
        let mut bases: Vec<String> = Vec::new();
        for pattern in &self.take {
            let base = self.base(&pattern.path);
            if bases.iter().any(|other| inside(&base, other)) {
                continue;
            }
            bases.retain(|other| !inside(other, &base));
            bases.push(base);
        }
        bases.sort();
        bases
    }

    fn base(&self, pattern: &str) -> String {
        let mut parts = written_parts(pattern);
        // A pattern written out whole names a file: its directory is walked
        if parts.len() == pattern.split('/').count() {
            parts.pop();
        }
        if !self.case_sensitive {
            let cased = parts
                .iter()
                .position(|part| part.chars().any(char::is_alphabetic));
            parts.truncate(cased.unwrap_or(parts.len()));
        }
        parts.join("/")
    }

    /// The paths among `paths` that the patterns match, and the patterns that match none of them. A path is matched
    /// when a pattern that takes paths matches it whole, no pattern that leaves paths out does, and no part of it is a
    /// skipped directory or a name that starts with a dot.
    pub fn expanded(&self, paths: &[String]) -> Expansion {
        let mut matched = Vec::new();
        let mut used = vec![false; self.take.len()];
        for path in paths {
            let skipped = path
                .split('/')
                .any(|part| part.starts_with('.') || self.skipped.iter().any(|name| name == part));
            if skipped
                || self
                    .leave
                    .iter()
                    .any(|pattern| pattern.matcher.is_match(path))
            {
                continue;
            }
            let mut taken = false;
            for (i, pattern) in self.take.iter().enumerate() {
                if pattern.matcher.is_match(path) {
                    used[i] = true;
                    taken = true;
                }
            }
            if taken {
                matched.push(path.clone());
            }
        }
        Expansion {
            matched,
            unmatched: (0..used.len()).filter(|i| !used[*i]).collect(),
        }
    }
}

/// Whether `path` is `dir` or below it, "" holding every path.
fn inside(path: &str, dir: &str) -> bool {
    dir.is_empty() || path == dir || path.starts_with(&format!("{dir}/"))
}

/// The directory a pattern from the root names before its first part that is no name as written, its escapes taken
/// off (the whole pattern for one written out whole), for a reader that relates patterns by where they start (Vite
/// reads a pattern that starts with `**` from the directory the others share): `src/pages` for `src/pages/*.tsx`,
/// `src/a.ts` for itself, `src/[id]` for `src/\[id\]/*.ts`. Not a pattern: [`escaped`] makes it one again.
pub fn written_base(pattern: &str) -> String {
    written_parts(pattern).join("/")
}

/// Whether every part of a pattern is a name as written: the pattern names one file, and [`written_base`] is it.
pub fn written_whole(pattern: &str) -> bool {
    written_parts(pattern).len() == pattern.split('/').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn globs(take: &[&str], leave: &[&str], case_sensitive: bool) -> Globs {
        let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let dialect = Dialect {
            case_sensitive,
            skipped: vec!["node_modules".to_string()],
        };
        Globs::new(&strings(take), &strings(leave), &dialect).unwrap()
    }

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_star_stays_in_its_part_and_two_cross_any_number_of_parts() {
        let tree = paths(&[
            "src/pages/a.tsx",
            "src/pages/b.ts",
            "src/pages/nested/c.tsx",
            "src/pages/node_modules/d.tsx",
            "src/pages/.hidden/e.tsx",
            "src/pages/.f.tsx",
        ]);
        let one = globs(&["src/pages/*.tsx"], &[], true).expanded(&tree);
        assert_eq!(one.matched, ["src/pages/a.tsx"]);
        let any = globs(&["src/pages/**/*.tsx"], &[], true).expanded(&tree);
        assert_eq!(any.matched, ["src/pages/a.tsx", "src/pages/nested/c.tsx"]);
        let braces = globs(&["src/pages/*.{ts,tsx}"], &[], true).expanded(&tree);
        assert_eq!(braces.matched, ["src/pages/a.tsx", "src/pages/b.ts"]);
        // `**` inside a part is `*`, as picomatch reads it
        let inside = globs(&["src/pages/a**"], &[], true).expanded(&tree);
        assert_eq!(inside.matched, ["src/pages/a.tsx"]);
    }

    #[test]
    fn a_pattern_that_leaves_paths_out_wins_and_each_pattern_that_takes_none_is_named() {
        let tree = paths(&["src/a.ts", "src/b.ts", "lib/c.ts"]);
        let found = globs(
            &["src/*.ts", "gone/*.ts", "lib/c.ts"],
            &["src/b.ts", "lib/**"],
            true,
        )
        .expanded(&tree);
        assert_eq!(found.matched, ["src/a.ts"]);
        assert_eq!(found.unmatched, [1, 2]);
    }

    #[test]
    fn the_case_counts_unless_the_dialect_says_it_does_not() {
        let tree = paths(&["src/Pages/Home.tsx"]);
        assert!(
            globs(&["src/pages/*.tsx"], &[], true)
                .expanded(&tree)
                .matched
                .is_empty()
        );
        assert_eq!(
            globs(&["src/pages/*.tsx"], &[], false)
                .expanded(&tree)
                .matched,
            ["src/Pages/Home.tsx"]
        );
    }

    #[test]
    fn the_walk_starts_where_the_patterns_stop_naming_parts_as_written() {
        let found = globs(
            &["src/pages/*.tsx", "src/pages/admin/**", "lib/a.ts"],
            &[],
            true,
        );
        assert_eq!(found.bases(), ["lib", "src/pages"]);
        // A pattern whose first part is a wildcard is walked from the root, which holds every other
        let found = globs(&["src/pages/*.tsx", "x*/y.ts"], &[], true);
        assert_eq!(found.bases(), [""]);
        // A letter is no name as written when the case does not count
        let found = globs(&["src/pages/*.tsx", "1/x.ts"], &[], false);
        assert_eq!(found.bases(), [""]);
        let found = globs(&["1/2/*.ts"], &[], false);
        assert_eq!(found.bases(), ["1/2"]);
    }

    #[test]
    fn a_pattern_that_cannot_be_read_is_named() {
        let dialect = Dialect {
            case_sensitive: true,
            skipped: Vec::new(),
        };
        let (pattern, why) = Globs::new(&["src/[a.ts".to_string()], &[], &dialect).unwrap_err();
        assert_eq!(pattern, "src/[a.ts");
        assert!(!why.is_empty());
    }

    #[test]
    fn the_base_a_pattern_is_written_from() {
        assert_eq!(written_base("src/pages/*.tsx"), "src/pages");
        assert_eq!(written_base("src/a.ts"), "src/a.ts");
        assert_eq!(written_base("*.ts"), "");
        assert_eq!(written_base("src/**/x.ts"), "src");
        assert_eq!(written_base(r"src/\[id\]/*.ts"), "src/[id]");
    }

    #[test]
    fn an_escaped_path_matches_itself_alone_and_is_walked_from_where_it_is() {
        let dir = "src/[id]/{a,b}";
        assert_eq!(escaped(dir), r"src/\[id\]/\{a,b\}");
        let tree = paths(&["src/[id]/{a,b}/x.ts", "src/d/b/x.ts", "src/i/a/x.ts"]);
        let pattern = format!("{}/*.ts", escaped(dir));
        let found = globs(&[&pattern], &[], true);
        assert_eq!(found.expanded(&tree).matched, ["src/[id]/{a,b}/x.ts"]);
        assert_eq!(found.bases(), ["src/[id]/{a,b}"]);
    }

    #[test]
    fn braces_inside_braces_are_read() {
        let tree = paths(&["a.ts", "ab.ts", "b.ts", "c.ts"]);
        let found = globs(&["{a,{b,ab}}.ts"], &[], true).expanded(&tree);
        assert_eq!(found.matched, ["a.ts", "ab.ts", "b.ts"]);
    }
}
