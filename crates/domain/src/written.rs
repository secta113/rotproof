//! The places Rotproof writes in a project, and what is said of one that a link takes out of the root.
//!
//! - **Rotproof writes nothing outside the root of the project.** A file it would write through a link that leads out
//!   of the root (a directory on the way, the file itself, or a link whose target is not there yet, judged by where it
//!   points) is refused, and a command that writes several files refuses before it writes any: a link checked in
//!   (`.rotproof/AGENTS.md` leading to a file of the person who runs the command) would otherwise have a command
//!   overwrite what git does not keep. A link that lands inside the root is written through. Reading is not judged
//!   here: a link is read as what it leads to. A file `rotproof create` writes once is judged only where it is not
//!   there (a link with no target is not): it writes nothing into one that is, so a link from it to a file outside
//!   the root that is there leads no write out. The file it edits when it is there is judged always, as the places
//!   below are.
//! - **One list for the commands and for `rotproof check`.** [`places`] names every path Rotproof writes at a place
//!   fixed in every project, each with the commands that write it; `application` adds the knowledge documents and the
//!   project's files `rotproof create` writes once, which depend on the tree. Each writing command checks its own
//!   places before it writes, and `rotproof check` fails a link out of the root on any of them, so the two judge the
//!   same paths.

use std::collections::BTreeMap;

use crate::approvals::APPROVALS;
use crate::baseline::BASELINE;
use crate::bundle::{KNOWLEDGE, in_docs, in_knowledge, log_path};
use crate::declaration::DECLARATION;
use crate::guide::{GUIDE, LAYERS};
use crate::paths::within;
use crate::readers::FILE as READERS;
use crate::running::PATH as RUNNING;
use crate::settings::SETTINGS;
use crate::units_doc::FILE as UNITS_DOC;

/// The heading `rotproof check` names a link under that takes a place Rotproof writes out of the root.
pub const HEADING: &str = "no file Rotproof writes lies behind a link out of the root (Rotproof writes nothing outside \
                           the root, so the commands that write through it stop: take the link out, or make it lead \
                           inside the root)";

/// Where writing a path would land, when a link takes it out of the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    /// The link, from the root: a directory on the way to the path, or the path itself
    pub link: String,
    /// Where the link leads, as the operating system names it
    pub to: String,
}

/// A command that writes into a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// `rotproof init`, which on an upgrade also does what `rotproof create` does
    Init,
    /// `rotproof create`
    Create,
    /// `rotproof index`
    Index,
    /// `rotproof log`
    Log,
    /// `rotproof new`
    New,
    /// `rotproof follows`
    Follows,
    /// `rotproof approve`
    Approve,
    /// `rotproof baseline`
    Baseline,
}

/// What `rotproof create` writes, which `rotproof init` writes too on an upgrade.
pub const MADE: &[By] = &[By::Init, By::Create];

/// The places Rotproof writes in every project, from the root, each with the commands that write it: files, and the
/// directory of the knowledge documents, which `rotproof create` makes and `rotproof new` writes a document into.
pub fn places() -> Vec<(String, &'static [By])> {
    vec![
        (DECLARATION.to_string(), MADE),
        (APPROVALS.to_string(), &[By::Approve]),
        (BASELINE.to_string(), &[By::Baseline]),
        (SETTINGS.to_string(), &[By::Init]),
        (GUIDE.to_string(), MADE),
        (LAYERS.to_string(), MADE),
        (RUNNING.to_string(), MADE),
        (READERS.to_string(), &[By::Init, By::Create, By::Index]),
        (log_path(), &[By::Init, By::Create, By::Log]),
        (in_docs("index.md"), &[By::Init, By::Create, By::Index]),
        (in_knowledge("index.md"), &[By::Init, By::Create, By::Index]),
        (in_knowledge("rules.md"), &[By::Init, By::Create, By::Index]),
        (UNITS_DOC.to_string(), &[By::Init]),
        (in_docs(KNOWLEDGE), &[By::Init, By::Create, By::New]),
    ]
}

/// What is said of a path Rotproof would write at `outside`: that it is the link, or lies behind it, and where it
/// leads. Said after the path, as an error of writing it is.
pub fn refused(path: &str, outside: &Outside) -> String {
    let Outside { link, to } = outside;
    if link == path {
        format!(
            "is a link that leads to {to}, outside the root, and Rotproof writes nothing outside the root"
        )
    } else {
        format!(
            "lies behind the link {link}, which leads to {to}, outside the root, and Rotproof writes nothing outside \
             the root"
        )
    }
}

/// One line for each link that takes one of `behind` out of the root, in the order of the links: where it leads, and
/// the paths Rotproof writes through it, in their order. A path inside another of them, or inside the link when the
/// link is one of them, is not named: the directory says it (the knowledge documents behind `docs` are
/// `docs/knowledge`), so a line stays short however many documents there are. When the link itself is all there is
/// to name, Rotproof writes there.
pub fn links_out(behind: &[(String, Outside)]) -> Vec<String> {
    let mut by_link: BTreeMap<&str, (&str, Vec<&str>)> = BTreeMap::new();
    for (path, outside) in behind {
        let (_, paths) = by_link
            .entry(&outside.link)
            .or_insert((&outside.to, Vec::new()));
        if !paths.contains(&path.as_str()) {
            paths.push(path);
        }
    }
    by_link
        .into_iter()
        .map(|(link, (to, paths))| {
            let mut named: Vec<&str> = paths
                .iter()
                .copied()
                .filter(|path| {
                    !paths
                        .iter()
                        .any(|other| other != path && within(path, other))
                })
                .filter(|path| *path != link)
                .collect();
            named.sort_unstable();
            let what = if named.is_empty() {
                "there".to_string()
            } else {
                format!("{} through it", named.join(", "))
            };
            format!("{link} leads to {to}, outside the root, and Rotproof writes {what}")
        })
        .collect()
}

/// What a command says when it stops before writing anything, as one of the places it writes lies behind a link out
/// of the root: each link, as [`links_out`] says it, and how to go on.
pub fn stopped(behind: &[(String, Outside)]) -> String {
    let lines: Vec<String> = links_out(behind)
        .into_iter()
        .map(|line| format!("\n  {line}"))
        .collect();
    format!(
        "Rotproof writes nothing outside the root of the project, and a link leads out of it:{}\nTake the link out, or \
         make it lead inside the root. Nothing was written.",
        lines.concat()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(link: &str, to: &str) -> Outside {
        Outside {
            link: link.to_string(),
            to: to.to_string(),
        }
    }

    #[test]
    fn a_link_is_named_once_with_every_path_written_through_it() {
        let behind = [
            ("docs/log.md".to_string(), out("docs", "/elsewhere/docs")),
            (GUIDE.to_string(), out(GUIDE, "/home/someone/.bashrc")),
            ("docs/index.md".to_string(), out("docs", "/elsewhere/docs")),
            ("docs/log.md".to_string(), out("docs", "/elsewhere/docs")),
        ];
        assert_eq!(
            links_out(&behind),
            [
                ".rotproof/AGENTS.md leads to /home/someone/.bashrc, outside the root, and Rotproof writes there",
                "docs leads to /elsewhere/docs, outside the root, and Rotproof writes docs/index.md, docs/log.md \
                 through it",
            ]
        );
        let said = stopped(&behind);
        assert!(
            said.starts_with("Rotproof writes nothing outside the root"),
            "{said}"
        );
        assert!(said.ends_with("Nothing was written."), "{said}");
        assert_eq!(said.matches("\n  ").count(), 2, "{said}");
    }

    #[test]
    fn what_a_directory_named_holds_is_not_named_again() {
        let docs = |path: &str| (path.to_string(), out("docs", "/x/docs"));
        let knowledge = |path: &str| (path.to_string(), out("docs/knowledge", "/x/k"));
        let mut behind = vec![docs("docs/log.md"), docs("docs/knowledge")];
        let mut more = vec![knowledge("docs/knowledge")];
        for n in 0..40 {
            behind.push(docs(&format!("docs/knowledge/doc{n}.md")));
            more.push(knowledge(&format!("docs/knowledge/doc{n}.md")));
        }
        assert_eq!(
            links_out(&behind),
            [
                "docs leads to /x/docs, outside the root, and Rotproof writes docs/knowledge, docs/log.md through it"
            ]
        );
        assert_eq!(
            links_out(&more),
            ["docs/knowledge leads to /x/k, outside the root, and Rotproof writes there"]
        );
        // Without the directory among them, each is named
        assert_eq!(
            links_out(&[
                knowledge("docs/knowledge/a.md"),
                knowledge("docs/knowledge/b.md")
            ]),
            [
                "docs/knowledge leads to /x/k, outside the root, and Rotproof writes docs/knowledge/a.md, \
              docs/knowledge/b.md through it"
            ]
        );
    }

    #[test]
    fn a_path_is_refused_as_the_link_or_as_behind_it() {
        assert_eq!(
            refused("docs/log.md", &out("docs", "/x/docs")),
            "lies behind the link docs, which leads to /x/docs, outside the root, and Rotproof writes nothing outside \
             the root"
        );
        assert!(refused(GUIDE, &out(GUIDE, "/x")).starts_with("is a link that leads to /x,"));
    }

    #[test]
    fn every_place_is_one_path_from_the_root_named_once() {
        let places = places();
        for (path, by) in &places {
            assert!(crate::paths::miswritten(path).is_none(), "{path}");
            assert!(!by.is_empty(), "{path}");
            assert_eq!(
                places.iter().filter(|(p, _)| p == path).count(),
                1,
                "{path}"
            );
        }
        // Every file Rotproof generates in the bundle is one of them, written by the commands that write the index
        let (generated, _) = crate::bundle::expected(&Default::default(), &[]);
        for (path, _) in generated {
            let (_, by) = places
                .iter()
                .find(|(p, _)| *p == path)
                .unwrap_or_else(|| panic!("{path}"));
            assert!(
                by.contains(&By::Index) && by.contains(&By::Create),
                "{path}"
            );
        }
    }
}
