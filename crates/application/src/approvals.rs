//! The approvals file, `.config/rotproof-approved.toml`, read from the tree and judged by the rules in `domain`, and
//! `rotproof approve`: an entry added for a forbidden import, or for a copy of a function the project keeps, and the
//! entries that match nothing removed.
//!
//! The reason and the name an entry carries are the command line's to give; these take them as they are. What the
//! project forbids is what the checks of every part found.

use std::collections::BTreeSet;
use std::io;

use crate::copies::Copies;
use crate::direction::Direction;
use crate::inner_io::Judged;
use crate::raw_html::RawHtml;
use crate::raw_types::RawTypes;
use crate::tree::{Named, named_file};
use crate::validated_types::ValidatedTypes;
use domain::approvals::{
    APPROVALS, Approved, Kept, parse, problems, sort, tightened, with_apart, with_kept,
    with_together, without,
};
use domain::copies::{Group, KEY};
use domain::declaration::Declared;
use domain::forbidden::Forbidden;
use domain::kept_copies::{Apart, KeptCopies, Together, of_form, places_together, units_apart};
use domain::tree::Written;
use protocol::inbound::{KeptCopy, PrunedEntry};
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
    /// The copies of a function it keeps
    pub copies: KeptCopies,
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

    /// How many entries `approved_max` counts: the imports, and the copies kept apart. What is said to change together
    /// is not among them: it passes in exchange for being compared, and leaves a person nothing to weigh.
    pub fn count(&self) -> usize {
        self.entries.len() + self.copies.apart.len()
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
    let (entries, copies, problems) = match parse(&text) {
        Ok((entries, copies)) => {
            let mut found = problems(&entries);
            found.extend(domain::kept_copies::problems(&copies));
            (entries, copies, found)
        }
        Err(why) => (Vec::new(), KeptCopies::default(), vec![why]),
    };
    Ok(Approvals {
        text: Some(text),
        was,
        entries,
        copies,
        problems,
    })
}

/// What the checks of the layers found in one view of a project, of those whose forbidden imports an approval or the
/// baseline may keep: all of them but the copies of a function, which are looked for across the parts. What else they
/// found, such as a problem or code no check reads, neither keeps.
pub(crate) struct LayerChecks {
    pub direction: Direction,
    /// The I/O of the inner layers is approved as an import is, by its file and the entry of the table it uses
    pub io: Judged,
    /// So is a raw type of the protocol layer, by its file and what it is
    pub raw: RawTypes,
    /// And a parameter of a port that takes a type of no kind that checks, by its file and the parameter
    pub validated: ValidatedTypes,
    /// So is the one file that writes HTML as a string, by its file and the key of its text
    pub html: RawHtml,
}

impl LayerChecks {
    pub(crate) fn read(
        tree: &dyn Tree,
        parsers: &dyn Parsers,
        view: &Declared,
    ) -> io::Result<Self> {
        Ok(Self {
            direction: crate::direction::read(tree, parsers, view)?,
            io: crate::inner_io::problems(tree, parsers, view)?,
            raw: crate::raw_types::problems(tree, parsers, view)?,
            validated: crate::validated_types::problems(tree, parsers, view)?,
            html: crate::raw_html::problems(tree, parsers, view)?,
        })
    }

    /// What an approval or the baseline may keep of what was found, one check after another.
    pub(crate) fn forbidden(&self) -> impl Iterator<Item = &Forbidden> {
        self.direction
            .forbidden
            .iter()
            .chain(&self.io.forbidden)
            .chain(&self.raw.forbidden)
            .chain(&self.validated.forbidden)
            .chain(&self.html.forbidden)
    }
}

/// What the checks an approval or the baseline answers found in a project.
pub(crate) struct Project {
    /// The declaration they were found by
    pub declared: Declared,
    /// Every import the table forbids, every entry of the table of I/O the inner layers use and every raw type of the
    /// protocol layer, approved or not, and every copy of a function that the project does not keep
    pub forbidden: Vec<Forbidden>,
    /// Every copy of a function, against the ones the project keeps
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
        let checks = LayerChecks::read(tree, parsers, view)?;
        Ok(checks.forbidden().cloned().collect::<Vec<_>>())
    })
    .map_err(|e| e.to_string())?
    {
        found.extend(part);
    }
    // A copy is found across the parts, and no approval of an import covers one
    let kept = read(tree).map_err(|e| e.to_string())?.copies;
    let copies =
        crate::copies::problems(tree, parsers, &declared, &kept).map_err(|e| e.to_string())?;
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

/// The copy whose key is `copy`, with the approvals and every copy of the project, for an entry to keep it. `Err` when
/// there is none, or it is kept already.
fn to_keep(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    copy: &str,
) -> Result<(Approvals, Copies, Group), String> {
    let approvals = read(tree).map_err(|e| e.to_string())?;
    if let Some(why) = approvals.fix_first() {
        return Err(why);
    }
    let copies = project(tree, parsers)?
        .ok_or_else(|| {
            "a repository of records only has no layers, so no copy to keep".to_string()
        })?
        .copies;
    let is = |group: &&Group| group.named.is(copy);
    let Some(group) = copies.groups.iter().find(is).cloned() else {
        let of_two = of_form(&copies.groups, copy);
        if !of_two.is_empty() {
            return Err(format!(
                "{copy} names none now, as more than one copy has its form: name the one meant by its own key, which \
                 is one of {}",
                of_two.join(", ")
            ));
        }
        return Err(format!(
            "no copy {copy:?}: `rotproof approve` keeps only a copy `rotproof check` finds, named as it names it \
             ({KEY}ed67102f)"
        ));
    };
    if !copies.judged.left.iter().any(|left| is(&left)) {
        return Err(format!("{copy} is kept already, in {APPROVALS}"));
    }
    Ok((approvals, copies, group))
}

/// Write the approvals file as `text`, in the form it was in.
fn write(approvals: &Approvals, out: &dyn Writer, text: &str) -> Result<(), String> {
    out.write(APPROVALS, &approvals.was.restore(text))
        .map_err(|e| format!("{APPROVALS}: {e}"))
}

/// What `rotproof check` said of the copy `key` before it was kept, once.
fn said_before(copies: &Copies, key: &str) -> Vec<String> {
    let was: BTreeSet<String> = copies
        .forbidden
        .iter()
        .filter(|f| f.import == key)
        .map(|f| f.detail.clone())
        .collect();
    was.into_iter().collect()
}

/// Keep the copy `copy` apart, for `reason` as `approved` says, in every unit it stands in now: each of its functions
/// may change alone. An entry for that copy is written again with the units it has now. `Err` when it stands twice in
/// one of two units, or when there is such an entry and a file cannot be read.
pub fn keep_apart(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    out: &dyn Writer,
    copy: &str,
    reason: &str,
    approved: Approved,
) -> Result<KeptCopy, String> {
    let (approvals, copies, group) = to_keep(tree, parsers, copy)?;
    let entry = Apart {
        copy: group.key(),
        units: units_apart(
            &copies.functions,
            &group,
            &approvals.copies.apart,
            copies.unread,
        )?,
        reason: reason.to_string(),
        approved,
    };
    write(
        &approvals,
        out,
        &with_apart(approvals.text.as_deref(), &entry, &group.named)?,
    )?;
    Ok(KeptCopy {
        path: APPROVALS.to_string(),
        named: entry.units,
        was: said_before(&copies, &entry.copy),
    })
}

/// Say of the copy `copy`, a function in each of two parts or more, that its functions change together, for `reason`.
/// Every entry that names one of them is written again as this one. `Err` when two are in one part or are not the same,
/// or when such an entry names a function that is there still and not among them.
pub fn keep_together(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    out: &dyn Writer,
    copy: &str,
    reason: &str,
) -> Result<KeptCopy, String> {
    let (approvals, copies, group) = to_keep(tree, parsers, copy)?;
    let entry = Together {
        places: places_together(
            &copies.functions,
            &group,
            &approvals.copies.together,
            copies.unread,
        )?,
        reason: reason.to_string(),
    };
    write(
        &approvals,
        out,
        &with_together(approvals.text.as_deref(), &entry)?,
    )?;
    Ok(KeptCopy {
        path: APPROVALS.to_string(),
        named: entry.places,
        was: said_before(&copies, &group.key()),
    })
}

/// Remove every entry that matches no forbidden import from the approvals file of `tree` through `out`, and every copy
/// kept apart from the units that hold it no more, and return them. It only takes approvals away, so it lets nothing
/// pass that failed before. What changes together is not taken away: a function that is not there, or not the same, is
/// for whoever changed it. No copy leaves a unit while a file of the code cannot be read, as it may be in that one. The
/// file keeps its line endings and its byte order mark.
pub fn prune(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    out: &dyn Writer,
) -> Result<Vec<PrunedEntry>, String> {
    let approvals = read(tree).map_err(|e| e.to_string())?;
    let Some(text) = &approvals.text else {
        return Ok(Vec::new());
    };
    if let Some(why) = approvals.fix_first() {
        return Err(why);
    }
    // A repository of records only forbids nothing, so every entry there is stale
    let (found, loose) = match project(tree, parsers)? {
        Some(project) => (project.forbidden, project.copies.judged.loose),
        None => {
            let all = 0..approvals.copies.apart.len();
            (Vec::new(), all.map(|at| (at, BTreeSet::new())).collect())
        }
    };
    let stale: Vec<&Kept> = sort(&found, &approvals.entries).stale;
    if stale.is_empty() && loose.is_empty() {
        return Ok(Vec::new());
    }
    let loose: Vec<(&Apart, &BTreeSet<String>)> = loose
        .iter()
        .map(|(at, units)| (&approvals.copies.apart[*at], units))
        .collect();
    write(
        &approvals,
        out,
        &tightened(&without(text, &stale)?, &loose)?,
    )?;
    let imports = stale.into_iter().map(|entry| PrunedEntry {
        import: entry.import.clone(),
        from: entry.from.clone(),
    });
    let copies = loose.into_iter().map(|(entry, units)| PrunedEntry {
        import: entry.copy.clone(),
        from: entry
            .units
            .iter()
            .filter(|unit| !units.contains(*unit))
            .cloned()
            .collect::<Vec<_>>()
            .join(", "),
    });
    Ok(imports.chain(copies).collect())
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

    /// A TypeScript function of more than 30 tokens called `name`, which says `text`.
    fn source(name: &str, text: &str) -> String {
        format!(
            "export function {name}(items, limit) {{\n  let total = 0;\n  for (const item of items) {{\n    if (item.price \
             > limit) throw new Error('{text}');\n    total += item.price * item.count;\n  }}\n  return total;\n}}\n"
        )
    }

    fn signed() -> Approved {
        entry().approved
    }

    /// The key of the one copy left in the project of `tree`.
    fn copy_in(tree: &Fake) -> String {
        let project = project(tree, &Readers).unwrap().unwrap();
        assert_eq!(project.copies.judged.left.len(), 1);
        project.copies.judged.left[0].key()
    }

    const UNITS: &str = "stack = \"typescript\"\nareas = []\nui_design = \"none\"\n\n[[unit]]\nname = \"mail\"\npath = \
                         \"mail\"\n\n[[unit]]\nname = \"orders\"\npath = \"orders\"\n\n[[unit]]\nname = \"invoice\"\npath = \
                         \"invoice\"\n";

    const PARTS: &str = "areas = []\n\n[[part]]\nroot = \"ui\"\nstack = \"typescript\"\nui_design = \"none\"\n\n[[part]]\n\
                         root = \"api\"\nstack = \"typescript\"\nui_design = \"none\"\n";

    #[test]
    fn a_copy_kept_apart_is_kept_in_the_units_it_is_in_and_pruned_from_those_it_left() {
        let tree = Fake::new(&[
            (".config/rotproof.toml", UNITS),
            ("mail/domain/a.ts", &source("fee", "a")),
            ("orders/domain/a.ts", &source("cost", "b")),
        ]);
        let key = copy_in(&tree);
        // No approval of an import, and no key of a copy that is not there
        let why = pending(&tree, &Readers, "mail/domain/a.ts", &key).unwrap_err();
        assert!(why.contains("is a copy, not an import"), "{why}");
        let none = "copy:00000000";
        let why = keep_apart(&tree, &Readers, &tree, none, "r", signed()).unwrap_err();
        assert!(why.contains("no copy \"copy:00000000\""), "{why}");
        // Two units of one project call a shared one: nothing there has to change together
        let why = keep_together(&tree, &Readers, &tree, &key, "r").unwrap_err();
        assert!(why.contains("more than once in one part"), "{why}");
        assert!(tree.text(APPROVALS).is_none());

        let kept = keep_apart(&tree, &Readers, &tree, &key, "each its own", signed()).unwrap();
        assert_eq!(kept.named, ["mail", "orders"]);
        assert_eq!(kept.was.len(), 1, "{kept:?}");
        let found = project(&tree, &Readers).unwrap().unwrap();
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        let why = keep_apart(&tree, &Readers, &tree, &key, "again", signed()).unwrap_err();
        assert!(why.contains("kept already"), "{why}");

        // In a third unit it is a copy again, and kept again it names the three in the one entry
        tree.write("invoice/domain/a.ts", &source("price", "c"))
            .unwrap();
        assert_eq!(copy_in(&tree), key);
        let kept = keep_apart(&tree, &Readers, &tree, &key, "all three", signed()).unwrap();
        assert_eq!(kept.named, ["invoice", "mail", "orders"]);
        assert_eq!(read(&tree).unwrap().copies.apart.len(), 1);
        assert_eq!(read(&tree).unwrap().count(), 1);

        // One changes alone, which is what apart says: the entry leaves its unit, and goes with the last two
        tree.write("invoice/domain/a.ts", "export const a = 1;\n")
            .unwrap();
        let removed = prune(&tree, &Readers, &tree).unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(
            (&removed[0].import, removed[0].from.as_str()),
            (&key, "invoice")
        );
        assert_eq!(
            read(&tree).unwrap().copies.apart[0].units,
            ["mail", "orders"]
        );
        assert!(prune(&tree, &Readers, &tree).unwrap().is_empty());
        tree.write("orders/domain/a.ts", "export const a = 1;\n")
            .unwrap();
        let removed = prune(&tree, &Readers, &tree).unwrap();
        assert_eq!(removed[0].from, "mail, orders");
        assert_eq!(read(&tree).unwrap().copies, KeptCopies::default());
    }

    #[test]
    fn a_copy_kept_stays_kept_through_another_of_its_form_that_comes_and_goes() {
        let tree = Fake::new(&[
            (".config/rotproof.toml", UNITS),
            ("mail/domain/a.ts", &source("fee", "a")),
            ("orders/domain/a.ts", &source("cost", "b")),
        ]);
        let key = copy_in(&tree);
        keep_apart(&tree, &Readers, &tree, &key, "each its own", signed()).unwrap();
        let before = tree.text(APPROVALS).unwrap();
        // Other names and another string: of the same form, and no copy of the first
        let other = source("weight", "c").replace("item", "parcel");
        for unit in ["mail", "orders"] {
            tree.write(&format!("{unit}/domain/b.ts"), &other).unwrap();
        }
        let found = project(&tree, &Readers).unwrap().unwrap().copies.judged;
        assert_eq!((found.left.len(), found.of_two.len()), (2, 1), "{found:?}");
        assert!(prune(&tree, &Readers, &tree).unwrap().is_empty());
        assert_eq!(tree.text(APPROVALS).unwrap(), before);
        let why = keep_apart(&tree, &Readers, &tree, &key, "r", signed()).unwrap_err();
        let keys: Vec<String> = found.left.iter().map(Group::key).collect();
        assert!(why.ends_with(&keys.join(", ")), "{why} {keys:?}");
        // The one that came is joined, and nothing has to be said again
        tree.write("orders/domain/b.ts", "export const b = 1;\n")
            .unwrap();
        let found = project(&tree, &Readers).unwrap().unwrap();
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        // Each kept by its own key: the entry of the form goes, and each stays when the other goes
        tree.write("orders/domain/b.ts", &other).unwrap();
        for key in &keys {
            keep_apart(&tree, &Readers, &tree, key, "each its own", signed()).unwrap();
        }
        let removed = prune(&tree, &Readers, &tree).unwrap();
        assert_eq!(removed.len(), 1, "{removed:?}");
        assert_eq!(removed[0].import, key);
        tree.write("orders/domain/b.ts", "export const b = 1;\n")
            .unwrap();
        let removed = prune(&tree, &Readers, &tree).unwrap();
        assert_eq!(removed.len(), 1, "{removed:?}");
        let found = project(&tree, &Readers).unwrap().unwrap();
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        // In one more unit it is said again, and the entry it has is written over with the key it goes by now
        tree.write("invoice/domain/a.ts", &source("price", "a"))
            .unwrap();
        keep_apart(&tree, &Readers, &tree, &key, "all three", signed()).unwrap();
        let copies = read(&tree).unwrap().copies.apart;
        assert_eq!(copies.len(), 1, "{copies:?}");
        assert_eq!((&copies[0].copy, copies[0].units.len()), (&key, 3));
    }

    #[test]
    fn functions_of_two_parts_that_change_together_are_named_and_no_prune_takes_them_away() {
        let tree = Fake::new(&[
            (".config/rotproof.toml", PARTS),
            ("ui/src/domain/a.ts", &source("fee", "a")),
            ("api/src/domain/b.ts", &source("fee", "b")),
        ]);
        let key = copy_in(&tree);
        // Another string is made the same before the two are said to change together
        let why = keep_together(&tree, &Readers, &tree, &key, "r").unwrap_err();
        assert!(why.contains("are not the same"), "{why}");
        tree.write("api/src/domain/b.ts", &source("fee", "a"))
            .unwrap();
        let kept = keep_together(&tree, &Readers, &tree, &key, "two deploys").unwrap();
        assert_eq!(
            kept.named,
            ["ui/src/domain/a.ts::fee", "api/src/domain/b.ts::fee"]
        );
        let found = project(&tree, &Readers).unwrap().unwrap();
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        // It is no approval that a limit counts
        assert_eq!(read(&tree).unwrap().count(), 0);

        // One changes alone, and one moves: a prune leaves both to whoever did it
        for changed in [source("fee", "c"), "export const a = 1;\n".to_string()] {
            tree.write("api/src/domain/b.ts", &changed).unwrap();
            let found = project(&tree, &Readers).unwrap().unwrap();
            assert_eq!(found.copies.judged.differing.len(), 1);
            assert!(prune(&tree, &Readers, &tree).unwrap().is_empty());
        }
        // The function that moved is a copy again, and said again takes the place of the entry
        tree.write("api/src/domain/c.ts", &source("fee", "a"))
            .unwrap();
        let kept = keep_together(&tree, &Readers, &tree, &copy_in(&tree), "two deploys").unwrap();
        assert_eq!(kept.named[1], "api/src/domain/c.ts::fee");
        let copies = read(&tree).unwrap().copies;
        assert_eq!(copies.together.len(), 1, "{copies:?}");
        let found = project(&tree, &Readers).unwrap().unwrap();
        assert!(found.copies.judged.differing.is_empty());
    }

    #[test]
    fn a_function_left_behind_when_another_moved_is_not_dropped_from_its_entry() {
        let three = format!(
            "{PARTS}\n[[part]]\nroot = \"admin\"\nstack = \"typescript\"\nui_design = \"none\"\n"
        );
        let tree = Fake::new(&[
            (".config/rotproof.toml", &three),
            ("ui/src/domain/a.ts", &source("fee", "a")),
            ("api/src/domain/b.ts", &source("fee", "a")),
            ("admin/src/domain/c.ts", &source("fee", "a")),
        ]);
        keep_together(&tree, &Readers, &tree, &copy_in(&tree), "three deploys").unwrap();
        // The one of ui moves, and that of admin is changed alone
        tree.write("ui/src/domain/a.ts", "export const a = 1;\n")
            .unwrap();
        tree.write("ui/src/domain/d.ts", &source("fee", "a"))
            .unwrap();
        let changed = source("fee", "a").replace("total += ", "total -= ");
        tree.write("admin/src/domain/c.ts", &changed).unwrap();
        let before = tree.text(APPROVALS).unwrap();
        let key = copy_in(&tree);
        let why = keep_together(&tree, &Readers, &tree, &key, "again").unwrap_err();
        assert!(
            why.contains("admin/src/domain/c.ts::fee is not as the others are"),
            "{why}"
        );
        assert_eq!(tree.text(APPROVALS).unwrap(), before);
        // Changed as the others are, it is named with them
        tree.write("admin/src/domain/c.ts", &source("fee", "a"))
            .unwrap();
        let kept = keep_together(&tree, &Readers, &tree, &copy_in(&tree), "again").unwrap();
        assert_eq!(kept.named.len(), 3, "{kept:?}");
        assert!(kept.named.contains(&"ui/src/domain/d.ts::fee".to_string()));
        assert_eq!(read(&tree).unwrap().copies.together.len(), 1);
    }

    #[test]
    fn no_copy_kept_is_pruned_while_a_file_cannot_be_read() {
        let tree = Fake::new(&[
            (".config/rotproof.toml", UNITS),
            ("mail/domain/a.ts", &source("fee", "a")),
            ("orders/domain/a.ts", &source("cost", "b")),
        ]);
        let key = copy_in(&tree);
        keep_apart(&tree, &Readers, &tree, &key, "each its own", signed()).unwrap();
        let broken = format!("{}export function (\n", source("cost", "b"));
        tree.write("orders/domain/a.ts", &broken).unwrap();
        let found = project(&tree, &Readers).unwrap().unwrap();
        assert!(found.copies.unread && found.copies.judged.loose.is_empty());
        assert!(prune(&tree, &Readers, &tree).unwrap().is_empty());
        assert_eq!(read(&tree).unwrap().copies.apart.len(), 1);
    }

    #[test]
    fn a_copy_kept_goes_from_a_repository_of_records_and_a_list_written_in_one_value_is_not_edited()
    {
        let entry = [
            "copy = \"copy:ed67102f\"",
            "units = [\"mail\"]",
            "reason = \"r\"",
            "approved = { by = \"someone\", at = \"2026-12-25T09:00:00+09:00\" }",
        ];
        let tree = Fake::new(&[
            (
                ".config/rotproof.toml",
                "stack = \"none\"\nareas = [\"a\"]\n",
            ),
            (
                APPROVALS,
                &format!("# ours\n[[apart]]\n{}\n", entry.join("\n")),
            ),
        ]);
        let removed = prune(&tree, &Readers, &tree).unwrap();
        assert_eq!(removed[0].import, "copy:ed67102f");
        assert_eq!(tree.text(APPROVALS).unwrap(), "# ours\n");
        // What it says is read, and taking an entry out of it would say it was done and leave it there
        let inline = format!("apart = [{{ {} }}]\n", entry.join(", "));
        tree.write(APPROVALS, &inline).unwrap();
        let why = prune(&tree, &Readers, &tree).unwrap_err();
        assert!(
            why.contains("write each as a table of its own, [[apart]]"),
            "{why}"
        );
        assert_eq!(tree.text(APPROVALS).unwrap(), inline);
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
            let pruned = without(&before, &[&parse(KEPT).unwrap().0[0]]).unwrap();
            assert!(!pruned.contains("domain/gone.py") && pruned.starts_with("# our note\n"));
            assert_eq!(
                written,
                as_written(&pruned, crlf, bom),
                "crlf {crlf}, bom {bom}"
            );
        }
    }
}
