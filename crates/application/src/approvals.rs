//! The approvals file, `.config/rotproof-approved.toml`, read from the tree and judged by the rules in `domain`, and
//! `rotproof approve`: an entry added for a forbidden import, and the entries that match nothing removed.
//!
//! The reason and the name an entry carries are the command line's to give; these take them as they are. What the
//! project forbids is what the checks of every part found.

use std::io;

use crate::copies::Copies;
use crate::tree::{Named, named_file};
use domain::approvals::{APPROVALS, Kept, parse, problems, sort, with_kept, without};
use domain::declaration::Declared;
use domain::forbidden::Forbidden;
use domain::tree::Written;
use protocol::outbound::Parsers;
use protocol::outbound::{Tree, Writer};

/// What the approvals file holds.
#[derive(Debug, Default)]
pub struct Approvals {
    /// Its text, with every line ending as `\n` and no byte order mark: `None` when there is no file
    pub text: Option<String>,
    /// How the file was written, for the text written back to go through [`Written::restore`]
    pub was: Written,
    pub entries: Vec<Kept>,
    /// What is wrong with it: a name spelled otherwise, a file that is not TOML, an entry broken
    pub problems: Vec<String>,
}

impl Approvals {
    /// What to say when the file has a problem, which is to fix it first: `None` when it has none.
    pub fn fix_first(&self) -> Option<String> {
        self.problems
            .first()
            .map(|why| format!("fix the approvals file first: {why}"))
    }
}

/// The approvals of the project `tree` holds. An error is a file that is there and could not be read.
pub fn read(tree: &dyn Tree) -> io::Result<Approvals> {
    // An approvals file Linux would not find approves nothing there, so it approves nothing anywhere
    let (text, was) = match named_file(tree, APPROVALS, "approvals")? {
        Named::Text { text, was } => (text, was),
        Named::Problem(why) => {
            return Ok(Approvals {
                problems: vec![why],
                ..Approvals::default()
            });
        }
        Named::Missing => return Ok(Approvals::default()),
    };
    let (entries, problems) = match parse(&text) {
        Ok(entries) => {
            let found = problems(&entries);
            (entries, found)
        }
        Err(why) => (Vec::new(), vec![why]),
    };
    Ok(Approvals {
        text: Some(text),
        was,
        entries,
        problems,
    })
}

/// What the checks an approval or the baseline answers found in a project.
pub(crate) struct Project {
    /// The declaration they were found by
    pub declared: Declared,
    /// Every import the table forbids, every entry of the table of I/O the inner layers use and every raw type of the
    /// protocol layer, approved or not, and every copy of a function
    pub forbidden: Vec<Forbidden>,
    /// Every copy of a function
    pub copies: Copies,
}

/// What the project holds that an approval or the baseline may keep: `None` for a repository of records only, which has
/// no layers. `Err` when the declaration cannot be read.
pub(crate) fn project(tree: &dyn Tree, parsers: &dyn Parsers) -> Result<Option<Project>, String> {
    let structure = crate::structure::problems(tree).map_err(|e| e.to_string())?;
    let Some(declared) = structure.declared else {
        return Err(structure
            .found
            .first()
            .cloned()
            .unwrap_or_else(|| "the declaration cannot be read".into()));
    };
    if !declared.has_layers() {
        return Ok(None);
    }
    let mut found = Vec::new();
    for (_, part) in crate::tree::per_view(tree, &declared, |tree, view| {
        let mut found = crate::direction::read(tree, parsers, view)?.forbidden;
        // The I/O of the inner layers is approved as an import is, by its file and the entry of the table it uses
        found.extend(crate::inner_io::problems(tree, parsers, view)?.forbidden);
        // So is a raw type of the protocol layer, by its file and what it is
        found.extend(crate::raw_types::problems(tree, parsers, view)?.forbidden);
        // And a parameter of a port that takes a type of no kind that checks, by its file and the parameter
        found.extend(crate::validated_types::problems(tree, parsers, view)?.forbidden);
        // So is the one file that writes HTML as a string, by its file and the key of its text
        found.extend(crate::raw_html::problems(tree, parsers, view)?.forbidden);
        Ok(found)
    })
    .map_err(|e| e.to_string())?
    {
        found.extend(part);
    }
    // A copy is found across the parts, and is the baseline's alone to keep
    let copies = crate::copies::problems(tree, parsers, &declared).map_err(|e| e.to_string())?;
    found.extend(copies.forbidden.iter().cloned());
    Ok(Some(Project {
        declared,
        forbidden: found,
        copies,
    }))
}

/// Every import the table forbids in the project, as [`project`] finds them: `None` for a repository of records only.
fn forbidden(tree: &dyn Tree, parsers: &dyn Parsers) -> Result<Option<Vec<Forbidden>>, String> {
    Ok(project(tree, parsers)?.map(|project| project.forbidden))
}

/// The forbidden imports of `import` by `file` that no entry approves yet, for the person to see before approving.
/// `Err` when there is none: `rotproof approve` approves only what the check forbids, and once.
pub fn pending(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    file: &str,
    import: &str,
) -> Result<Vec<Forbidden>, String> {
    if import.starts_with(domain::copies::KEY) {
        return Err(domain::copies::not_approved(import));
    }
    let found = forbidden(tree, parsers)?.ok_or_else(|| {
        "a repository of records only has no layers, so no import to approve".to_string()
    })?;
    let approvals = read(tree).map_err(|e| e.to_string())?;
    if let Some(why) = approvals.fix_first() {
        return Err(why);
    }
    let sorted = sort(&found, &approvals.entries);
    if sorted
        .approved
        .iter()
        .any(|(f, _)| f.file == file && f.import == import)
    {
        return Err(format!(
            "{import} in {file} is approved already, in {APPROVALS}"
        ));
    }
    let pending: Vec<Forbidden> = sorted
        .forbidden
        .into_iter()
        .filter(|f| f.file == file && f.import == import)
        .cloned()
        .collect();
    if pending.is_empty() {
        return Err(format!(
            "no forbidden import of {import} in {file}: `rotproof approve` approves only what `rotproof check` \
             forbids, named as it names them (the file from the root, and the import as the check writes it)"
        ));
    }
    Ok(pending)
}

/// Add `entries` to the approvals file of `tree` through `out`, in their order and in one write, and return the file's
/// path. The file keeps its line endings and its byte order mark.
pub fn approve(
    tree: &dyn Tree,
    out: &dyn Writer,
    entries: &[Kept],
) -> Result<&'static str, String> {
    if entries.is_empty() {
        return Err("no import to approve".to_string());
    }
    let approvals = read(tree).map_err(|e| e.to_string())?;
    if let Some(why) = approvals.fix_first() {
        return Err(why);
    }
    // A file not there yet is started by the first entry, and the next ones go after it
    let mut text = approvals.text;
    for entry in entries {
        text = Some(with_kept(text.as_deref(), entry)?);
    }
    let text = text.ok_or_else(|| "no import to approve".to_string())?;
    out.write(APPROVALS, &approvals.was.restore(&text))
        .map_err(|e| format!("{APPROVALS}: {e}"))?;
    Ok(APPROVALS)
}

/// Remove every entry that matches no forbidden import from the approvals file of `tree` through `out`, and return
/// them. It only takes approvals away, so it lets nothing pass that failed before. The file keeps its line endings and
/// its byte order mark.
pub fn prune(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    out: &dyn Writer,
) -> Result<Vec<Kept>, String> {
    let approvals = read(tree).map_err(|e| e.to_string())?;
    let Some(text) = &approvals.text else {
        return Ok(Vec::new());
    };
    if let Some(why) = approvals.fix_first() {
        return Err(why);
    }
    // A repository of records only forbids nothing, so every entry there is stale
    let found = forbidden(tree, parsers)?.unwrap_or_default();
    let stale: Vec<&Kept> = sort(&found, &approvals.entries).stale;
    if stale.is_empty() {
        return Ok(Vec::new());
    }
    out.write(APPROVALS, &approvals.was.restore(&without(text, &stale)?))
        .map_err(|e| format!("{APPROVALS}: {e}"))?;
    Ok(stale.into_iter().cloned().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::approvals::Approved;
    use infrastructure::outbound::readers::Readers;

    const KEPT: &str = "[[kept]]\nfrom = \"domain/gone.py\"\nimport = \"infrastructure.db\"\nreason = \"r\"\n\
                        approved = { by = \"someone\", at = \"2026-10-06T09:00:00+09:00\" }\n";

    fn entry() -> Kept {
        Kept {
            from: "domain/new.py".into(),
            import: "infrastructure.db".into(),
            reason: "a reason".into(),
            approved: Approved {
                by: "someone".into(),
                at: "2026-10-07T09:00:00+09:00".into(),
            },
        }
    }

    /// `text` as a file of that form is written: every line ending as `\r\n` for `crlf`, after a byte order mark for
    /// `bom`
    fn as_written(text: &str, crlf: bool, bom: bool) -> String {
        let text = if crlf {
            text.replace('\n', "\r\n")
        } else {
            text.to_string()
        };
        if bom { format!("\u{feff}{text}") } else { text }
    }

    const FORMS: [(bool, bool); 4] = [(true, true), (true, false), (false, true), (false, false)];

    #[test]
    fn approve_keeps_the_line_endings_and_the_byte_order_mark() {
        let before = format!("# our note\n{KEPT}");
        for (crlf, bom) in FORMS {
            let tree = Fake::new(&[(APPROVALS, &as_written(&before, crlf, bom))]);
            approve(&tree, &tree, &[entry()]).unwrap();
            let written = tree.text(APPROVALS).unwrap();
            // Only the entry was added: the file as read is what with_kept gives, and every line ends as before
            let added = with_kept(Some(&before), &entry()).unwrap();
            assert!(added.contains("domain/new.py") && added.starts_with(&before));
            assert_eq!(
                written,
                as_written(&added, crlf, bom),
                "crlf {crlf}, bom {bom}"
            );
        }
    }

    #[test]
    fn a_raw_type_is_approved_by_the_name_the_check_prints_and_by_no_other() {
        let tree = Fake::new(&[
            (
                ".config/rotproof.toml",
                "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n",
            ),
            ("package.json", "{\"name\":\"x\"}\n"),
            (
                "src/protocol/inbound/a.ts",
                "export type T = Array<any>;\nexport type U = any;\n",
            ),
        ]);
        let found = pending(&tree, &Readers, "src/protocol/inbound/a.ts", "any").unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].rule, domain::forbidden::Rule::RawType);
        assert!(
            found[0]
                .detail
                .starts_with("src/protocol/inbound/a.ts:1: any, on lines 1, 2\n"),
            "{}",
            found[0].detail
        );
        let why = pending(&tree, &Readers, "src/protocol/inbound/a.ts", "unknown").unwrap_err();
        assert!(why.contains("no forbidden import of unknown"), "{why}");
        // The domain layer is not judged, so nothing is there to approve
        tree.write("src/domain/a.ts", "export type T = any;\n")
            .unwrap();
        let why = pending(&tree, &Readers, "src/domain/a.ts", "any").unwrap_err();
        assert!(why.contains("no forbidden import of any"), "{why}");
    }

    #[test]
    fn a_parameter_of_a_port_is_approved_by_the_key_the_check_prints() {
        let tree = Fake::new(&[
            (
                ".config/rotproof.toml",
                "stack = \"python\"\nareas = []\nui_design = \"none\"\n",
            ),
            (
                "protocol/inbound/a.py",
                "from typing import Protocol\nclass P(Protocol):\n    def f(self, limit: int) -> None: ...\n",
            ),
        ]);
        let found = pending(
            &tree,
            &Readers,
            "protocol/inbound/a.py",
            "parameter limit of P.f",
        )
        .unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].rule, domain::forbidden::Rule::ValidatedType);
        assert!(
            found[0].detail.starts_with(
                "protocol/inbound/a.py:3: parameter limit of P.f takes int, which is of no kind validated_types names\n"
            ),
            "{}",
            found[0].detail
        );
    }

    #[test]
    fn prune_keeps_the_line_endings_and_the_byte_order_mark() {
        let before = format!("# our note\n{KEPT}");
        for (crlf, bom) in FORMS {
            // A repository of records only forbids nothing, so every entry is stale
            let tree = Fake::new(&[
                (
                    ".config/rotproof.toml",
                    "stack = \"none\"\nareas = [\"a\"]\n",
                ),
                (APPROVALS, &as_written(&before, crlf, bom)),
            ]);
            let removed = prune(&tree, &Readers, &tree).unwrap();
            assert_eq!(removed.len(), 1);
            let written = tree.text(APPROVALS).unwrap();
            let pruned = without(&before, &[&removed[0]]).unwrap();
            assert!(!pruned.contains("domain/gone.py") && pruned.starts_with("# our note\n"));
            assert_eq!(
                written,
                as_written(&pruned, crlf, bom),
                "crlf {crlf}, bom {bom}"
            );
        }
    }
}
