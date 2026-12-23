//! The places Rotproof writes in a project, read from the tree, and whether a link takes one out of the root: each
//! writing command checks its own before it writes anything ([`refuse`]), and `rotproof check` fails a link out of the
//! root on any of them ([`links_out`]), so the two judge the same paths. The places fixed in every project, and the
//! words, are `domain::written`'s; this adds the knowledge documents there are and the project's files `rotproof
//! create` writes once, those not there (it writes nothing into one that is) and the one it edits when it is.

use crate::create::{edited_when_there, written_once};
use domain::bundle::{KNOWLEDGE, in_docs};
use domain::declaration::Declared;
use domain::written::{By, MADE, Outside, links_out as said, places as fixed, stopped};
use protocol::outbound::Tree;

/// Every place Rotproof writes in the project `tree` holds, from the root, with the commands that write it: those of
/// every project, each knowledge document there is (which `rotproof follows` writes) when `documents` asks for them,
/// and the project's files `rotproof create` writes once, for the project `declared` (none without it: a declaration
/// that cannot be read, or a command that writes none of them and reads no declaration). A file written once is a
/// place only while it is not there, a link with no target counting as not there; the one `rotproof create` edits
/// when it is there (the Rust workspace's manifest) is a place always.
pub fn places(
    tree: &dyn Tree,
    declared: Option<&Declared>,
    documents: bool,
) -> Vec<(String, &'static [By])> {
    let mut places = fixed();
    if documents {
        let found = tree.files(&in_docs(KNOWLEDGE)).unwrap_or_default();
        for document in found.into_iter().filter(|path| path.ends_with(".md")) {
            if !places.iter().any(|(path, _)| *path == document) {
                places.push((document, &[By::Follows]));
            }
        }
    }
    if let Some(declared) = declared {
        let edited = edited_when_there(declared);
        for path in written_once(declared) {
            // Rotproof writes nothing into a file that is there, so a link to one cannot make it overwrite a file
            // outside the root; and once the link's target goes away, the path is judged again as one not there. A
            // dangling link is not there. The file it edits when it is there is a place either way.
            if tree.found(&path).is_some() && !edited.contains(&path) {
                continue;
            }
            if !places.iter().any(|(place, _)| *place == path) {
                places.push((path, MADE));
            }
        }
    }
    places
}

/// The places `by` writes (every one, for `None`) that a link takes out of the root, each with where it lands. The
/// knowledge documents are walked for only when `by` may write them.
fn behind(tree: &dyn Tree, by: Option<By>, declared: Option<&Declared>) -> Vec<(String, Outside)> {
    let documents = by.is_none_or(|by| by == By::Follows);
    places(tree, declared, documents)
        .into_iter()
        .filter(|(_, writers)| by.is_none_or(|by| writers.contains(&by)))
        .filter_map(|(path, _)| {
            let outside = tree.outside(&path)?;
            Some((path, outside))
        })
        .collect()
}

/// `Err` when a place the command `by` writes, or a path of `making` (what this run writes that is no place of `by`:
/// the code `rotproof create` makes, the knowledge documents `rotproof init` pins again), lies behind a link out of the
/// root, before it writes anything: what
/// `domain::written::stopped` says. `declared` is the project's, which `rotproof create` and `rotproof init` pass for
/// the files they write once. A path neither names (a new knowledge document, the one `rotproof follows` pins) is
/// refused by the writer itself when it comes to it.
pub fn refuse(
    tree: &dyn Tree,
    by: By,
    declared: Option<&Declared>,
    making: &[String],
) -> Result<(), String> {
    let mut behind = behind(tree, Some(by), declared);
    for path in making {
        if let Some(outside) = tree.outside(path) {
            behind.push((path.clone(), outside));
        }
    }
    if behind.is_empty() {
        Ok(())
    } else {
        Err(stopped(&behind))
    }
}

/// What `rotproof check` says of the links that take a place Rotproof writes out of the root, for the project
/// `declared` (`None` when its declaration cannot be read): one line for each link. The code of the layers is no place:
/// a link that brings code into a layer is read as the layer's.
pub fn links_out(tree: &dyn Tree, declared: Option<&Declared>) -> Vec<String> {
    said(&behind(tree, None, declared))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::declaration::DECLARATION;
    use domain::guide::GUIDE;
    use protocol::outbound::Writer;

    fn project() -> Fake {
        Fake::new(&[
            (DECLARATION, "stack = \"none\"\nareas = [\"a\"]\n"),
            ("docs/log.md", "# Log\n"),
            ("docs/knowledge/one.md", "x\n"),
            ("docs/knowledge/sub/two.md", "x\n"),
            ("docs/knowledge/image.png", "x\n"),
        ])
    }

    /// The paths of the places of `tree`, with the files written once of the project it declares.
    fn places_of(tree: &Fake) -> Vec<String> {
        let declared = crate::declaration::declared(tree).unwrap().unwrap();
        places(tree, Some(&declared), true)
            .into_iter()
            .map(|(p, _)| p)
            .collect()
    }

    #[test]
    fn the_places_are_the_fixed_ones_the_knowledge_documents_and_the_files_written_once() {
        let places = places_of(&project());
        for path in [
            DECLARATION,
            GUIDE,
            "docs/log.md",
            "docs/knowledge",
            "docs/knowledge/one.md",
            "docs/knowledge/sub/two.md",
            "README.md",
            ".gitignore",
        ] {
            assert!(places.contains(&path.to_string()), "{path}: {places:?}");
        }
        assert!(!places.contains(&"docs/knowledge/image.png".to_string()));
        // A Rust project's workspace is written once too, and edited by `rotproof create`
        let rust = Fake::new(&[(
            DECLARATION,
            "stack = \"rust\"\nareas = []\nui_design = \"none\"\n",
        )]);
        let places = places_of(&rust);
        assert!(places.contains(&"Cargo.toml".to_string()), "{places:?}");
        // Its entry file is code, which a link may bring in
        assert!(!places.contains(&"src/main.rs".to_string()), "{places:?}");
        // A project that declares parts has the README and the workflow written once, whatever it installs from
        let parted = Fake::new(&[(
            DECLARATION,
            "areas = []\n\n[[part]]\nroot = \".\"\nstack = \"rust\"\nui_design = \"none\"\n\n[[part]]\nroot = \
             \"web\"\nstack = \"typescript\"\nui_design = \"none\"\n",
        )]);
        let places = places_of(&parted);
        for path in ["README.md", ".github/workflows/ci.yml", "Cargo.toml"] {
            assert!(places.contains(&path.to_string()), "{path}: {places:?}");
        }
        // Without the declaration, only the places of every project and the documents there are
        let without: Vec<String> = super::places(&project(), None, true)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert!(!without.contains(&"README.md".to_string()));
        assert!(without.contains(&"docs/knowledge/one.md".to_string()));
    }

    #[test]
    fn a_file_written_once_is_a_place_only_where_it_is_not_there() {
        let tree = project();
        tree.write("README.md", "mine\n").unwrap();
        tree.link_out("README.md", "/elsewhere/README.md");
        let declared = crate::declaration::declared(&tree).unwrap().unwrap();
        // There, it is never written, so the link leads nowhere Rotproof writes
        assert!(!places_of(&tree).contains(&"README.md".to_string()));
        assert_eq!(refuse(&tree, By::Create, Some(&declared), &[]), Ok(()));
        assert_eq!(refuse(&tree, By::Init, Some(&declared), &[]), Ok(()));
        assert!(links_out(&tree, Some(&declared)).is_empty());
        // A link whose target is not there is not there: Rotproof would write through it
        let dangling = project();
        dangling.link_out("README.md", "/elsewhere/README.md");
        assert!(places_of(&dangling).contains(&"README.md".to_string()));
        let said = refuse(&dangling, By::Create, Some(&declared), &[]).unwrap_err();
        assert!(
            said.contains("README.md leads to /elsewhere/README.md"),
            "{said}"
        );
        assert_eq!(
            links_out(&dangling, Some(&declared)),
            [
                "README.md leads to /elsewhere/README.md, outside the root, and Rotproof writes there"
            ]
        );
        // A fixed place is judged where it is there
        let fixed = project();
        fixed.link_out("docs/log.md", "/elsewhere/log.md");
        assert!(refuse(&fixed, By::Log, Some(&declared), &[]).is_err());
    }

    #[test]
    fn the_file_create_edits_when_it_is_there_is_a_place_where_it_is_there() {
        let rust = Fake::new(&[
            (
                DECLARATION,
                "stack = \"rust\"\nareas = []\nui_design = \"none\"\n",
            ),
            ("Cargo.toml", "[workspace]\nmembers = []\n"),
            ("README.md", "mine\n"),
        ]);
        let places = places_of(&rust);
        assert!(places.contains(&"Cargo.toml".to_string()), "{places:?}");
        assert!(!places.contains(&"README.md".to_string()), "{places:?}");
        rust.link_out("Cargo.toml", "/elsewhere/Cargo.toml");
        let declared = crate::declaration::declared(&rust).unwrap().unwrap();
        let said = refuse(&rust, By::Create, Some(&declared), &[]).unwrap_err();
        assert!(
            said.contains("Cargo.toml leads to /elsewhere/Cargo.toml"),
            "{said}"
        );
        assert!(!links_out(&rust, Some(&declared)).is_empty());
    }

    #[test]
    fn a_command_refuses_only_the_links_out_of_the_places_it_writes() {
        let tree = project();
        assert_eq!(refuse(&tree, By::Create, None, &[]), Ok(()));
        tree.link_out(".config/rotproof-approved.toml", "/elsewhere/approved.toml");
        // `rotproof approve` writes the approvals; `rotproof create` and `rotproof log` do not
        let said = refuse(&tree, By::Approve, None, &[]).unwrap_err();
        assert!(
            said.contains(".config/rotproof-approved.toml leads to /elsewhere/approved.toml"),
            "{said}"
        );
        assert_eq!(refuse(&tree, By::Create, None, &[]), Ok(()));
        assert_eq!(refuse(&tree, By::Log, None, &[]), Ok(()));
        tree.link_out("docs", "/elsewhere/docs");
        for by in [
            By::Init,
            By::Create,
            By::Index,
            By::Log,
            By::New,
            By::Follows,
        ] {
            let said = refuse(&tree, by, None, &[]).unwrap_err();
            assert!(
                said.contains("docs leads to /elsewhere/docs"),
                "{by:?}: {said}"
            );
            assert!(said.ends_with("Nothing was written."), "{said}");
        }
        assert_eq!(refuse(&tree, By::Baseline, None, &[]), Ok(()));
        // The check names each link once, whatever command writes through it
        assert_eq!(
            links_out(&tree, None),
            [
                ".config/rotproof-approved.toml leads to /elsewhere/approved.toml, outside the root, and Rotproof \
                 writes there",
                "docs leads to /elsewhere/docs, outside the root, and Rotproof writes docs/index.md, docs/knowledge, \
                 docs/log.md through it",
            ]
        );
        // A document that is a link of its own is named by itself
        let tree = project();
        tree.link_out("docs/knowledge/one.md", "/elsewhere/one.md");
        assert!(
            links_out(&tree, None).contains(
                &"docs/knowledge/one.md leads to /elsewhere/one.md, outside the root, and Rotproof writes there"
                    .to_string()
            ),
            "{:?}",
            links_out(&tree, None)
        );
    }

    #[test]
    fn a_link_out_of_the_root_elsewhere_than_a_place_is_not_named() {
        let tree = project();
        tree.link_out("src/vendor", "/elsewhere/vendor");
        assert!(links_out(&tree, None).is_empty());
        assert_eq!(refuse(&tree, By::Init, None, &[]), Ok(()));
        // Unless the run makes code there
        let said = refuse(&tree, By::Create, None, &["src/vendor/a.py".to_string()]).unwrap_err();
        assert!(
            said.contains("src/vendor leads to /elsewhere/vendor"),
            "{said}"
        );
    }

    #[test]
    fn every_file_an_update_of_init_changes_is_a_place_init_checks() {
        let places = places(&project(), None, false);
        for update in domain::upgrade::UPDATES {
            assert!(
                places
                    .iter()
                    .any(|(path, by)| path == update.file() && by.contains(&By::Init)),
                "{}",
                update.file()
            );
        }
    }
}
