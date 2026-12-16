//! Patterns of paths expanded over the tree: the walk that gives `domain::glob` the paths to match, from the bases of
//! the patterns alone. Its callers are the readers of a dialect (Vite's `import.meta.glob`, in `code.rs`), each of
//! which resolves its patterns and states its choices before it asks here.

use std::collections::BTreeSet;
use std::io;

use crate::tree::is_dir;
use domain::glob::{Expansion, Globs};
use domain::paths::{inside, parent};
use protocol::outbound::Tree;

/// What a pattern matches: files, as a bundler imports them, or directories, as a workspace lists its members.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entries {
    Files,
    /// Each directory that holds a file the walk yields, below it or in it
    Directories,
}

/// The `entries` of the tree the patterns of `globs` match, but those in `leaving` (from the root, such as the file
/// that asks), with the patterns that match none of the rest. The files are those `Tree::files` yields under each base
/// that is a directory by its exact name: none the project's `.gitignore` files leave out, and none under a name that
/// starts with a dot.
pub fn expand(
    tree: &dyn Tree,
    globs: &Globs,
    entries: Entries,
    leaving: &[&str],
) -> io::Result<Expansion> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    for base in globs.bases() {
        if !base.is_empty() && !is_dir(tree, &base) {
            continue;
        }
        for file in tree.files(&base)? {
            match entries {
                Entries::Files => {
                    found.insert(file);
                }
                Entries::Directories => {
                    let mut dir = parent(&file);
                    while !dir.is_empty() && inside(dir, &base) {
                        found.insert(dir.to_string());
                        dir = parent(dir);
                    }
                }
            }
        }
    }
    let paths: Vec<String> = found
        .into_iter()
        .filter(|path| !leaving.contains(&path.as_str()))
        .collect();
    Ok(globs.expanded(&paths))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::glob::Dialect;

    fn globs(take: &[&str], leave: &[&str]) -> Globs {
        let strings = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let dialect = Dialect {
            case_sensitive: true,
            skipped: Vec::new(),
        };
        Globs::new(&strings(take), &strings(leave), &dialect).unwrap()
    }

    #[test]
    fn files_are_matched_where_the_walk_finds_them() {
        let tree = Fake::new(&[
            ("src/pages/a.tsx", ""),
            ("src/pages/b.tsx", ""),
            ("src/pages/gen.tsx", ""),
            ("lib/c.tsx", ""),
        ]);
        tree.ignore("src/pages/gen.tsx");
        let found = expand(
            &tree,
            &globs(&["src/pages/*.tsx", "gone/*.tsx"], &[]),
            Entries::Files,
            &["src/pages/b.tsx"],
        )
        .unwrap();
        assert_eq!(found.matched, ["src/pages/a.tsx"]);
        assert_eq!(found.unmatched, [1]);
    }

    #[test]
    fn directories_are_those_that_hold_a_file() {
        let tree = Fake::new(&[
            ("packages/a/package.json", ""),
            ("packages/b/src/index.ts", ""),
            ("packages/c/package.json", ""),
            ("apps/web/package.json", ""),
        ]);
        let found = expand(
            &tree,
            &globs(&["packages/*"], &["packages/c"]),
            Entries::Directories,
            &[],
        )
        .unwrap();
        assert_eq!(found.matched, ["packages/a", "packages/b"]);
    }
}
