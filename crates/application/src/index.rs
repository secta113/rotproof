//! `rotproof index`: every index file written from the frontmatter.

use crate::bundle::Bundle;
use crate::declaration::areas;
use crate::tree::{Lookup, lookup, read_text, spelled};
use protocol::inbound::Indexed;
use protocol::outbound::{Tree, Writer};

/// Write each index file of the bundle in `tree` that is not what is written from the documents as they are now,
/// through `out`; the others are left as they are, and not named. `Err` is a declaration that cannot be read, or a file
/// that cannot be read or written.
pub fn index(tree: &dyn Tree, out: &dyn Writer) -> Result<Indexed, String> {
    let areas = areas(tree).map_err(|e| e.to_string())??;
    write_out_of_date(tree, out, &Bundle::new(tree, areas))
}

/// Write each file of `bundle` that is not as Rotproof writes it: the files written, and the documents left out. None
/// is written when one is there only under another spelling. `Err` is a file that cannot be read or written.
pub(crate) fn write_out_of_date(
    tree: &dyn Tree,
    out: &dyn Writer,
    bundle: &Bundle,
) -> Result<Indexed, String> {
    let (files, problems) = bundle.expected().map_err(|e| e.to_string())?;
    spelled_as_written(tree, files.iter().map(|(path, _)| path.as_str()))?;
    let mut indexed = Indexed::default();
    for (path, text) in files {
        // As `rotproof create` and the check of the generated files compare: by the text as Rotproof reads it
        if read_text(tree, &path).ok().as_ref() == Some(&text) {
            continue;
        }
        out.write(&path, &text)
            .map_err(|e| format!("{path}: {e}"))?;
        indexed.written.push(path);
    }
    indexed.left_out = problems.into_iter().collect();
    Ok(indexed)
}

/// `Err` when one of `paths`, the files Rotproof generates in `docs/`, is there only under another spelling
/// (`Index.md`), before any of them is written. Windows would write into that file and leave its name, so `rotproof
/// check`, which compares names exactly, would ask for `rotproof index` without end. It is refused on every machine,
/// so that the command answers the same everywhere.
fn spelled_as_written<'a>(
    tree: &dyn Tree,
    paths: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    let otherwise: Vec<String> = paths
        .filter_map(|path| match lookup(tree, "", path) {
            Lookup::Spelled(on_disk) => Some(format!("\n  {path} ({})", spelled(&on_disk))),
            _ => None,
        })
        .collect();
    if otherwise.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the index files are not written: one is there under another spelling, rename it and run the command again{}",
        otherwise.concat()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;

    #[test]
    fn every_index_file_is_written_through_the_port() {
        let tree = Fake::new(&[
            (
                ".config/rotproof.toml",
                "stack = \"none\"\nareas = [\"a\"]\n",
            ),
            ("docs/log.md", "# Log\n"),
            // The directory of the bundle, with rules that are about to be rewritten
            ("docs/knowledge/rules.md", ""),
            // A project's own records, which Rotproof no longer writes into
            ("docs/work/rules.md", "ours"),
        ]);
        let indexed = index(&tree, &tree).unwrap();
        assert_eq!(
            indexed.written,
            [
                "docs/index.md",
                "docs/knowledge/rules.md",
                "docs/knowledge/index.md"
            ]
        );
        for path in &indexed.written {
            assert!(tree.text(path).is_some(), "{path}");
        }
        assert_eq!(tree.text("docs/work/rules.md").as_deref(), Some("ours"));
        assert_eq!(tree.found("docs/work/index.md"), None);
        assert!(indexed.left_out.is_empty());
        // Run again, nothing has changed: no file is written, and none is named
        let again = index(&tree, &tree).unwrap();
        assert!(again.written.is_empty(), "{:?}", again.written);
        // One that differs is written alone
        tree.write("docs/knowledge/index.md", "stale\n").unwrap();
        let again = index(&tree, &tree).unwrap();
        assert_eq!(again.written, ["docs/knowledge/index.md"]);
        let without = Fake::new(&[("docs/log.md", "# Log\n")]);
        assert!(index(&without, &without).is_err());
    }

    #[test]
    fn an_index_file_that_is_there_under_another_spelling_is_said_and_nothing_is_written() {
        let tree = Fake::new(&[
            (
                ".config/rotproof.toml",
                "stack = \"none\"\nareas = [\"a\"]\n",
            ),
            ("docs/log.md", "# Log\n"),
            ("docs/knowledge/rules.md", ""),
            ("docs/knowledge/Index.md", "stale\n"),
        ]);
        let said = index(&tree, &tree).unwrap_err();
        assert!(
            said.starts_with("the index files are not written: "),
            "{said}"
        );
        assert!(
            said.contains(
                "\n  docs/knowledge/index.md (docs/knowledge/Index.md is there: names are compared exactly"
            ),
            "{said}"
        );
        // Not the file under the other spelling, and none of the others
        assert_eq!(
            tree.text("docs/knowledge/Index.md").as_deref(),
            Some("stale\n")
        );
        assert_eq!(tree.text("docs/knowledge/rules.md").as_deref(), Some(""));
        assert_eq!(tree.found("docs/index.md"), None);
    }
}
