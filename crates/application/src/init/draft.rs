//! The knowledge document of the units, `docs/knowledge/units.md`, which `rotproof init` drafts once for a project
//! that declares units, from the imports the direction check reads between them (`domain::units_doc` writes the text).

use crate::bundle::Bundle;
use crate::declaration::declared;
use crate::direction;
use crate::follows::hash_now;
use crate::tree::per_view;
use domain::declaration::DECLARATION;
use domain::guide::units_key;
use domain::units_doc::{self, DOCUMENT, KEY, PART_KEY};
use protocol::inbound::Upgraded;
use protocol::outbound::{Parsers, Tree, Writer};

/// Draft the knowledge document of the units into `upgraded`, once: the project declares units, no document of
/// `docs/knowledge/` follows them (a deprecated one counts, as the person deprecated it on purpose) and none is named
/// `units.md` in any case, so a person's picture is never written over and a second run changes nothing. The draft is
/// tagged with the first of the declared areas and pinned at the declaration's units as they are now, and at the rules
/// of the units on the page on the layers as the upgrade wrote it (of each stack whose parts declare units, in a
/// project of parts), so that it fails when Rotproof changes what a unit may import; its edges are the imports the
/// direction check reads between the units. The index of `docs/knowledge/` is written again with it, so that
/// `rotproof check` passes right after. Nothing for a project that declares no unit, or whose declaration cannot
/// be read (the other checks say why); with no area to tag it with, nothing is written and `not_drafted` says why.
pub fn draft(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    out: &dyn Writer,
    upgraded: &mut Upgraded,
) -> Result<(), String> {
    let Ok(declared) = declared(tree).map_err(|e| e.to_string())? else {
        return Ok(());
    };
    let areas = declared.declaration.areas.clone();
    let units: Vec<_> = declared
        .views()
        .into_iter()
        .flat_map(|view| &view.units)
        .filter(|unit| unit.declared)
        .cloned()
        .collect();
    let file = units_doc::file();
    if units.is_empty() || !declared.has_layers() || tree.found(&file).is_some() {
        return Ok(());
    }
    // The units of a project that declares parts are `[[part.unit]]` tables, which the table of a part holds
    let key = if declared.is_parted() { PART_KEY } else { KEY };
    let folder = Bundle::new(tree, areas.clone())
        .read_knowledge()
        .map_err(|e| e.to_string())?;
    let named = |name: &String| name.eq_ignore_ascii_case(DOCUMENT);
    let followed = folder
        .documents
        .values()
        .any(|(doc, _)| doc.follows.iter().any(|(follows, _)| follows == key));
    if followed
        || folder.documents.keys().any(named)
        || folder.guides.keys().any(named)
        || folder.problems.keys().any(named)
    {
        return Ok(());
    }
    let Some(area) = areas.first() else {
        upgraded.not_drafted = Some(format!(
            "{file} is not drafted: {DECLARATION} declares no areas, and a knowledge document is tagged with one: add \
             an area to areas, then run `rotproof init` again"
        ));
        return Ok(());
    };
    // The key names the units the declaration declares, however their tables are written, and there are some
    let Some(hash) = hash_now(tree, parsers, key)? else {
        return Err(format!(
            "{DECLARATION} declares units, and {key} names none of them"
        ));
    };
    let mut pins = vec![(key.to_string(), hash)];
    // And the rules of the units on the page on the layers, which the upgrade has written already: of each stack whose
    // parts declare units, in a project of parts
    for view in declared.views() {
        if !view.units.iter().any(|unit| unit.declared) {
            continue;
        }
        let stack = declared
            .is_parted()
            .then_some(view.declaration.stack.as_str());
        let rules = units_key(stack);
        if pins.iter().any(|(pinned, _)| *pinned == rules) {
            continue;
        }
        let Some(hash) = hash_now(tree, parsers, &rules)? else {
            return Err(format!(
                "{rules} names no section of the page on the layers, which says the rules of the units"
            ));
        };
        pins.push((rules, hash));
    }
    let mut links = Vec::new();
    for (_, found) in per_view(tree, &declared, |tree, view| {
        direction::read(tree, parsers, view)
    })
    .map_err(|e| e.to_string())?
    {
        links.extend(found.links);
    }
    out.write(&file, &units_doc::draft(&units, &links, area, &pins))
        .map_err(|e| format!("{file}: {e}"))?;
    // The document is in the index now. The upgrade may have written the index already, and a file written twice is
    // said once
    for path in crate::index::index(tree, out)?.written {
        if !upgraded.made.written.contains(&path) {
            upgraded.made.written.push(path);
        }
    }
    upgraded.drafted = Some(file);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::init::init;
    use crate::tree::fake::Fake;
    use infrastructure::outbound::readers::Readers;
    use protocol::inbound::Initialized;

    /// The declaration of a Python project of three units, each in a directory of its name: `core` (shared),
    /// `billing`, and the app `cli`, with `areas` as given (a list in TOML) and, when `files` is up to the running
    /// version, nothing to upgrade.
    fn units_declaration(areas: &str) -> String {
        format!(
            "stack = \"python\"\nareas = {areas}\nui_design = \"none\"\nfiles = \"{}\"\ndeclined = []\n\n\
             [[unit]]\nname = \"core\"\npath = \"core\"\nshared = true\n\n\
             [[unit]]\nname = \"billing\"\npath = \"billing\"\n\n\
             [[unit]]\nname = \"cli\"\npath = \"cli\"\nentry = [\"cli/main.py\"]\n",
            domain::version::VERSION
        )
    }

    /// The code of the units: `billing` imports `core`, and `cli` wires `billing` in its composition.
    const UNIT_CODE: [(&str, &str); 4] = [
        ("core/domain/score.py", ""),
        (
            "billing/application/play.py",
            "from core.domain import score\n",
        ),
        (
            "cli/composition/wire.py",
            "from billing.application import play\n",
        ),
        ("cli/main.py", ""),
    ];

    fn units_project(areas: &str) -> Fake {
        let tree = Fake::new(&UNIT_CODE);
        tree.write(DECLARATION, &units_declaration(areas)).unwrap();
        tree
    }

    /// `rotproof init` on `tree` as the command runs it: the upgrade, then the draft.
    fn upgrade_and_draft(tree: &Fake) -> Upgraded {
        let Ok(Initialized::Upgraded(mut upgraded)) =
            init(tree, tree, None, None, "x", domain::version::VERSION)
        else {
            panic!("upgraded");
        };
        draft(tree, &Readers, tree, &mut upgraded).unwrap();
        *upgraded
    }

    #[test]
    fn the_units_are_drafted_once_with_the_imports_between_them_and_a_second_run_writes_nothing() {
        let file = units_doc::file();
        let tree = units_project("[\"design\", \"ops\"]");
        let upgraded = upgrade_and_draft(&tree);
        assert_eq!(upgraded.drafted.as_deref(), Some(file.as_str()));
        assert_eq!(upgraded.not_drafted, None);
        let text = tree.text(&file).unwrap();
        // Tagged with the first area, pinned at the units as the declaration has them now, the edges the imports found
        assert!(text.contains("\ntags: [\"design\"]\n"), "{text}");
        // and at the rules of the units on the page on the layers the upgrade wrote
        let hash = hash_now(&tree, &Readers, KEY).unwrap().unwrap();
        let rules = units_key(None);
        let of_rules = hash_now(&tree, &Readers, &rules).unwrap().unwrap();
        assert!(
            text.contains(&format!(
                "follows:\n  {KEY}: \"{hash}\"\n  {rules}: \"{of_rules}\"\n---\n"
            )),
            "{text}"
        );
        for edge in ["billing --> core", "cli --> billing"] {
            assert!(text.contains(&format!("\n    {edge}\n")), "{text}");
        }
        assert!(!text.contains("cli --> core"), "{text}");
        for node in [
            "core([\"core (shared)\"])",
            "billing[\"billing\"]",
            "cli[\"cli (app)\"]",
        ] {
            assert!(text.contains(&format!("\n    {node}\n")), "{text}");
        }
        // The index of the knowledge documents is written with it, and lists it
        let index = tree.text("docs/knowledge/index.md").unwrap();
        assert!(index.contains("units.md"), "{index}");
        assert!(
            upgraded
                .made
                .written
                .iter()
                .any(|p| p == "docs/knowledge/index.md"),
            "{:?}",
            upgraded.made.written
        );

        // A second run writes nothing, and a document a person rewrote is left as it is
        let before = tree.text(&file).unwrap();
        let again = upgrade_and_draft(&tree);
        assert_eq!((again.drafted, again.not_drafted), (None, None));
        assert!(again.made.written.is_empty(), "{:?}", again.made.written);
        assert_eq!(tree.text(&file).unwrap(), before);
        let mine = text.replace("_Not written yet", "Written, and not");
        tree.write(&file, &mine).unwrap();
        let again = upgrade_and_draft(&tree);
        assert_eq!(again.drafted, None);
        assert_eq!(tree.text(&file).unwrap(), mine);

        // Taken away, it is drafted again; the index, which the upgrade writes too, is said to be written once
        tree.remove(&file).unwrap();
        let again = upgrade_and_draft(&tree);
        assert_eq!(again.drafted.as_deref(), Some(file.as_str()));
        assert_eq!(
            again
                .made
                .written
                .iter()
                .filter(|p| *p == "docs/knowledge/index.md")
                .count(),
            1,
            "{:?}",
            again.made.written
        );
    }

    #[test]
    fn the_draft_keeps_the_rules_of_the_records_it_is_checked_by() {
        use chrono::DateTime;
        let tree = units_project("[\"design\"]");
        upgrade_and_draft(&tree);
        let now = DateTime::parse_from_rfc3339("2026-11-15T12:00:00+09:00").unwrap();
        let report = crate::check::check(&tree, &Readers, now).unwrap();
        // The layers are not made in this tree, which the structure check says; of the document, not a word
        let of_it: Vec<&str> = report
            .findings
            .iter()
            .map(|f| f.detail.as_str())
            .filter(|detail| detail.contains("units.md") || detail.contains("index.md"))
            .collect();
        assert!(of_it.is_empty(), "{of_it:#?}");
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }

    #[test]
    fn a_document_that_follows_the_units_is_not_written_beside() {
        let file = units_doc::file();
        for status in ["stable", "deprecated"] {
            let tree = units_project("[\"design\"]");
            let closed = if status == "deprecated" {
                "\n# Resolution\n\nReplaced by the code.\n"
            } else {
                ""
            };
            tree.write(
                "docs/knowledge/picture.md",
                &format!(
                    "---\ntype: Knowledge\ntitle: The picture\ndescription: Why the units are as they are.\n\
                     tags: [design]\nstatus: {status}\nfollows:\n  {KEY}: \"0a1b2c3d\"\n---\n{closed}\n# Why\n\nThey are.\n"
                ),
            )
            .unwrap();
            let upgraded = upgrade_and_draft(&tree);
            assert_eq!(
                (upgraded.drafted, upgraded.not_drafted),
                (None, None),
                "{status}"
            );
            assert_eq!(tree.text(&file), None, "{status}");
        }
        // A document that follows something else does not stand in for it
        let tree = units_project("[\"design\"]");
        tree.write(
            "docs/knowledge/other.md",
            "---\ntype: Knowledge\ntitle: Other\ndescription: Another.\ntags: [design]\nstatus: stable\n\
             follows:\n  core/domain/score.py: \"0a1b2c3d\"\n---\n\n# Why\n\nIt is.\n",
        )
        .unwrap();
        assert_eq!(
            upgrade_and_draft(&tree).drafted.as_deref(),
            Some(file.as_str())
        );
    }

    #[test]
    fn a_document_of_that_name_is_never_written_over_in_any_case() {
        let file = units_doc::file();
        for name in ["units.md", "Units.md"] {
            let tree = units_project("[\"design\"]");
            let path = format!("docs/knowledge/{name}");
            // Not a document that follows the units, nor a valid one: it is a person's file
            tree.write(&path, "not a document\n").unwrap();
            let upgraded = upgrade_and_draft(&tree);
            assert_eq!(upgraded.drafted, None, "{name}");
            assert_eq!(tree.text(&path).as_deref(), Some("not a document\n"));
            if name != "units.md" {
                // A file of the same name in another case would not check out on every system
                assert_eq!(tree.text(&file), None, "{name}");
            }
        }
    }

    #[test]
    fn with_no_area_nothing_is_written_and_the_reason_is_said() {
        let file = units_doc::file();
        let tree = units_project("[]");
        let upgraded = upgrade_and_draft(&tree);
        assert_eq!(upgraded.drafted, None);
        assert_eq!(tree.text(&file), None);
        let why = upgraded.not_drafted.unwrap();
        assert!(
            why.contains("declares no areas") && why.contains("add an area"),
            "{why}"
        );
        // Said again on the next run, until there is an area; then it is drafted
        assert!(upgrade_and_draft(&tree).not_drafted.is_some());
        let text = tree.text(DECLARATION).unwrap();
        tree.write(
            DECLARATION,
            &text.replace("areas = []", "areas = [\"design\"]"),
        )
        .unwrap();
        let upgraded = upgrade_and_draft(&tree);
        assert_eq!(upgraded.drafted.as_deref(), Some(file.as_str()));
        assert_eq!(upgraded.not_drafted, None);
    }

    #[test]
    fn units_written_inline_are_the_units_the_key_follows_and_are_drafted() {
        let file = units_doc::file();
        let tree = units_project("[\"design\"]");
        tree.write(
            DECLARATION,
            &format!(
                "stack = \"python\"\nareas = [\"design\"]\nui_design = \"none\"\nfiles = \"{}\"\ndeclined = []\n\
                 unit = [{{ name = \"core\", path = \"core\" }}]\n",
                domain::version::VERSION
            ),
        )
        .unwrap();
        let upgraded = upgrade_and_draft(&tree);
        assert_eq!(upgraded.drafted.as_deref(), Some(file.as_str()));
        assert_eq!(upgraded.not_drafted, None);
        let hash = hash_now(&tree, &Readers, KEY).unwrap().unwrap();
        assert!(
            tree.text(&file)
                .unwrap()
                .contains(&format!("  {KEY}: \"{hash}\"\n"))
        );
    }

    #[test]
    fn a_project_that_declares_no_unit_has_no_draft_and_no_word_about_it() {
        let file = units_doc::file();
        let tree = Fake::new(&UNIT_CODE);
        tree.write(
            DECLARATION,
            &format!(
                "stack = \"python\"\nareas = [\"design\"]\nui_design = \"none\"\nfiles = \"{}\"\ndeclined = []\n",
                domain::version::VERSION
            ),
        )
        .unwrap();
        let upgraded = upgrade_and_draft(&tree);
        assert_eq!((upgraded.drafted, upgraded.not_drafted), (None, None));
        assert_eq!(tree.text(&file), None);
        // Nor one whose declaration cannot be read: the checks say why
        tree.write(DECLARATION, "stack = ").unwrap();
        let mut upgraded = Upgraded::default();
        draft(&tree, &Readers, &tree, &mut upgraded).unwrap();
        assert!(upgraded.drafted.is_none() && upgraded.not_drafted.is_none());
    }
}
