//! The knowledge documents that pin the units of the declaration as Rotproof hashed them before 2.0.0-rc.5, on how
//! their tables were written, which `rotproof init` pins again as they are hashed now, on what the declaration says of
//! them, when it still says what it said when they were pinned. Only the way of hashing moves: a pin over units that
//! have changed since is left as it is, and the check fails on it until a person reads the document again.

use crate::bundle::Bundle;
use crate::follows::write_pins;
use crate::tree::is_dir;
use domain::bundle::{KNOWLEDGE, in_docs, in_knowledge};
use domain::declaration::{DECLARATION, parse_declaration};
use domain::follows::{Followed, content_hash, followed, table_text, toml_table_text};
use domain::schema::Status;
use protocol::outbound::{Tree, Writer};

/// A knowledge document to pin again: its path from the root, and each key with the hash it pinned and the hash now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub path: String,
    pub pins: Vec<(String, String, String)>,
}

/// The knowledge documents that hold whose `follows` pins the units of the declaration (`::unit`, `::part.unit`) at
/// the hash Rotproof gave them before of `text`, the declaration as it is, and not at the hash it gives them now of
/// `completed`, the declaration as the upgrade completes it, which adds no unit and changes none. Nothing without
/// units written in tables, without `docs/knowledge/`, or when the declaration cannot be read so, and then no document
/// is read; a document that cannot be read is left to the check, as `rotproof follows` leaves it, and so is a
/// deprecated one, which no longer holds.
pub fn due(tree: &dyn Tree, text: &str, completed: &str) -> Result<Vec<Due>, String> {
    // The hash pinned before and the hash now, of each name; none when either cannot be had
    let hashes = |name: &str| -> Option<(String, String)> {
        let before = toml_table_text(DECLARATION, text, name).ok()??;
        let now = table_text(DECLARATION, completed, name).ok()??;
        Some((content_hash(&before), content_hash(&now)))
    };
    let units = hashes("unit");
    let part_units = hashes("part.unit");
    if (units.is_none() && part_units.is_none()) || !is_dir(tree, &in_docs(KNOWLEDGE)) {
        return Ok(Vec::new());
    }
    let Ok(declaration) = parse_declaration(completed) else {
        return Ok(Vec::new());
    };
    let folder = Bundle::new(tree, declaration.areas)
        .read_knowledge()
        .map_err(|e| e.to_string())?;
    let mut due = Vec::new();
    for (name, (doc, _)) in &folder.documents {
        if doc.status == Status::Deprecated {
            continue;
        }
        let pins: Vec<(String, String, String)> = doc
            .follows
            .iter()
            .filter_map(|(key, pinned)| {
                let Ok(Followed::Table { file, name }) = followed(key) else {
                    return None;
                };
                let (before, now) = match (file == DECLARATION, name.as_str()) {
                    (true, "unit") => units.as_ref()?,
                    (true, "part.unit") => part_units.as_ref()?,
                    _ => return None,
                };
                (pinned == before && pinned != now)
                    .then(|| (key.clone(), pinned.clone(), now.clone()))
            })
            .collect();
        if !pins.is_empty() {
            due.push(Due {
                path: in_knowledge(name),
                pins,
            });
        }
    }
    Ok(due)
}

/// Pin each of `due` again through `out`, each document keeping its line endings and its byte order mark: the
/// document and the key of each pin written, in order.
pub fn repin(
    tree: &dyn Tree,
    out: &dyn Writer,
    due: &[Due],
) -> Result<Vec<(String, String)>, String> {
    let mut repinned = Vec::new();
    for Due { path, pins } in due {
        let repins: Vec<(&str, &str, &str)> = pins
            .iter()
            .map(|(key, before, now)| (key.as_str(), before.as_str(), now.as_str()))
            .collect();
        let expected: Vec<(&str, &str)> = pins
            .iter()
            .map(|(key, _, now)| (key.as_str(), now.as_str()))
            .collect();
        write_pins(tree, out, path, &repins, &[], &expected)?;
        repinned.extend(pins.iter().map(|(key, _, _)| (path.clone(), key.clone())));
    }
    Ok(repinned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::follows::hash_now;
    use crate::init::init;
    use crate::tree::fake::Fake;
    use domain::units_doc::{KEY, PART_KEY};
    use domain::version::VERSION;
    use infrastructure::outbound::readers::Readers;
    use protocol::inbound::{Initialized, Upgraded};

    const DOC: &str = "docs/knowledge/why.md";

    /// The declaration of a Python project of two units, `core` (shared) and the app `cli`, whose files are up to the
    /// running version: the UI named by the field `ui_field`, and `absent` the layers `cli` lists.
    fn declaration(ui_field: &str, absent: &str) -> String {
        format!(
            "stack = \"python\"\nareas = [\"design\"]\n{ui_field} = \"none\"\nfiles = \"{VERSION}\"\ndeclined = []\n\n\
             [[unit]]\nname = \"core\"\npath = \"core\"\nshared = true\n\n\
             [[unit]]\nname = \"cli\"\npath = \"cli\"\nentry = [\"cli/main.py\"]\nabsent = {absent}\n"
        )
    }

    const ABSENT: &str = "[\"domain\", \"application\", \"protocol\"]";

    /// A knowledge document that pins `key` at `hash`.
    fn document(key: &str, hash: &str, status: &str) -> String {
        let body = if status == "deprecated" {
            "Resolution"
        } else {
            "Why"
        };
        format!(
            "---\ntype: Knowledge\ntitle: Why\ndescription: D.\ntags: [design]\nstatus: {status}\nfollows:\n  \
             {key}: \"{hash}\"\n---\n\n# {body}\n\nIt is so.\n"
        )
    }

    /// The project `declaration` declares, with the code of its units and the document `doc` at `DOC`.
    fn project(declaration: &str, doc: &str) -> Fake {
        Fake::new(&[
            (DECLARATION, declaration),
            ("core/domain/score.py", ""),
            ("cli/composition/wire.py", "from core.domain import score\n"),
            ("cli/main.py", ""),
            (DOC, doc),
        ])
    }

    /// The hash a Rotproof before 2.0.0-rc.5 gave the units of `text` named `name`, on how their tables are written.
    fn before(text: &str, name: &str) -> String {
        content_hash(&toml_table_text(DECLARATION, text, name).unwrap().unwrap())
    }

    fn upgrade(tree: &Fake) -> Upgraded {
        let Ok(Initialized::Upgraded(upgraded)) = init(tree, tree, None, None, "x", VERSION) else {
            panic!("upgraded");
        };
        *upgraded
    }

    #[test]
    fn a_document_pinned_at_the_units_as_they_were_hashed_before_is_pinned_again_once() {
        let text = declaration("ui_design", ABSENT);
        // What `rotproof follows` of 2.0.0-rc.4 pinned these units at, which no change to how other tables are hashed
        // may move: the documents it pinned hold it
        assert_eq!(before(&text, "unit"), "08e808b1");
        let tree = project(&text, &document(KEY, &before(&text, "unit"), "stable"));
        let upgraded = upgrade(&tree);
        assert_eq!(upgraded.repinned, [(DOC.to_string(), KEY.to_string())]);
        let now = hash_now(&tree, &Readers, KEY).unwrap().unwrap();
        assert_ne!(now, before(&text, "unit"));
        assert_eq!(tree.text(DOC).unwrap(), document(KEY, &now, "stable"));
        // A second run finds it pinned as the units are hashed now, and writes nothing
        assert!(upgrade(&tree).repinned.is_empty());
        assert_eq!(tree.text(DOC).unwrap(), document(KEY, &now, "stable"));
    }

    #[test]
    fn a_declaration_the_upgrade_renames_has_its_units_pinned_again_and_the_document_keeps_how_it_was_written()
     {
        // Named ui, as before 2.0.0-rc.2: the declaration does not read until the upgrade renames the field, and the
        // units are what it says of them all the same
        let text = declaration("ui", ABSENT);
        let written = format!(
            "\u{feff}{}",
            document(KEY, &before(&text, "unit"), "stable").replace('\n', "\r\n")
        );
        let tree = project(&text, &written);
        let upgraded = upgrade(&tree);
        assert_eq!(upgraded.renamed, ["ui to ui_design"]);
        assert_eq!(upgraded.repinned, [(DOC.to_string(), KEY.to_string())]);
        let now = hash_now(&tree, &Readers, KEY).unwrap().unwrap();
        assert_eq!(
            tree.text(DOC).unwrap(),
            format!(
                "\u{feff}{}",
                document(KEY, &now, "stable").replace('\n', "\r\n")
            )
        );
    }

    #[test]
    fn a_pin_over_units_that_changed_since_and_one_already_as_they_are_hashed_now_are_left_as_they_are()
     {
        let text = declaration("ui_design", ABSENT);
        let reviewed = declaration("ui_design", "[\"domain\", \"application\"]");
        let now = {
            let tree = project(&text, "");
            hash_now(&tree, &Readers, KEY).unwrap().unwrap()
        };
        for doc in [
            // Reviewed when cli listed one layer fewer: the check fails on it until it is read again
            document(KEY, &before(&reviewed, "unit"), "stable"),
            // Pinned by this Rotproof already
            document(KEY, &now, "stable"),
            // Deprecated: it no longer holds, so what it followed is not read
            document(KEY, &before(&text, "unit"), "deprecated"),
        ] {
            let tree = project(&text, &doc);
            assert!(upgrade(&tree).repinned.is_empty(), "{doc}");
            assert_eq!(tree.text(DOC).unwrap(), doc);
        }
    }

    #[test]
    fn the_units_of_the_parts_are_pinned_again_as_the_units_are() {
        let text = format!(
            "areas = [\"design\"]\nfiles = \"{VERSION}\"\ndeclined = []\n\n\
             [[part]]\nroot = \"api\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part.unit]]\nname = \"app\"\npath = \"api/app\"\nabsent = [\"protocol\", \"domain\"]\n"
        );
        let tree = Fake::new(&[
            (DECLARATION, text.as_str()),
            ("api/app/application/play.py", ""),
            (
                DOC,
                &document(PART_KEY, &before(&text, "part.unit"), "stable"),
            ),
        ]);
        let upgraded = upgrade(&tree);
        assert_eq!(upgraded.repinned, [(DOC.to_string(), PART_KEY.to_string())]);
        let now = hash_now(&tree, &Readers, PART_KEY).unwrap().unwrap();
        assert_eq!(tree.text(DOC).unwrap(), document(PART_KEY, &now, "stable"));
    }

    #[test]
    fn a_project_without_units_has_no_document_read_for_them() {
        // A document that cannot be read stops nothing the upgrade would not stop without it
        let text = format!(
            "stack = \"none\"\nareas = [\"design\"]\nfiles = \"{VERSION}\"\ndeclined = []\n"
        );
        let tree = Fake::new(&[(DECLARATION, text.as_str()), (DOC, "x")]);
        tree.not_text(DOC);
        assert_eq!(due(&tree, &text, &text), Ok(Vec::new()));
        // With units, it is read, and what stops reading it stops the upgrade, as it stops the index
        let units = format!("{text}\n[[unit]]\nname = \"core\"\npath = \"core\"\n");
        assert!(due(&tree, &units, &units).is_err());
    }

    #[test]
    fn a_document_to_pin_again_behind_a_link_out_of_the_root_stops_the_upgrade_before_anything_is_written()
     {
        let text = declaration("ui", ABSENT);
        let doc = document(KEY, &before(&text, "unit"), "stable");
        let tree = project(&text, &doc);
        // Another document to pin again, which comes first
        let first = "docs/knowledge/a.md";
        tree.write(first, &doc).unwrap();
        tree.link_out(DOC, "/elsewhere/why.md");
        let why = init(&tree, &tree, None, None, "x", VERSION).unwrap_err();
        assert!(why.contains(DOC), "{why}");
        // Not the document that comes first, nor the field the upgrade renames
        assert_eq!(tree.text(first).unwrap(), doc);
        assert_eq!(tree.text(DECLARATION).unwrap(), text);
        assert_eq!(tree.text(DOC).unwrap(), doc);
    }
}
