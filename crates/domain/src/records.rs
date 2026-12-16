//! The rules of the records that `rotproof check` runs on what it has read: the files under `docs/knowledge/` Rotproof
//! would not read, the knowledge documents that are due, the days of `verified` that have not come, and the floor of
//! the bundle. The rules of the log are in `log.rs`.

use std::collections::BTreeMap;

use crate::bundle::{KNOWLEDGE, LOG_FILE, in_docs, in_knowledge};
use crate::log::latest_day;
use crate::paths::{file_name, parent};
use crate::schema::{Knowledge, Stamp, Status, Time};

/// Path -> why, for the files under `docs/knowledge/` (paths relative to `docs/`) that a reader takes for knowledge
/// and Rotproof would not read.
///
/// Rotproof reads the documents directly in `docs/knowledge/`, so a markdown file in a directory under it would pass
/// unchecked. A reserved name (OKF 0.2, section 3.1) is read only where Rotproof writes it, `index.md`; a `log.md`
/// there would follow the structure of a log, and nothing would check that. A markdown file whose extension is not
/// `.md` in lowercase (`.MD`) is shown by GitHub, but not read as a document, so a broken one would pass.
pub fn unread_paths(paths: &[String]) -> BTreeMap<String, String> {
    let mut bad = BTreeMap::new();
    for path in paths {
        let name = file_name(path);
        let markdown = name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("md"));
        if parent(path) != KNOWLEDGE {
            if markdown {
                bad.insert(
                    path.clone(),
                    format!(
                        "in a directory under docs/{KNOWLEDGE}/, which Rotproof does not read: put a knowledge \
                         document directly in docs/{KNOWLEDGE}/"
                    ),
                );
            }
        } else if name == LOG_FILE {
            bad.insert(
                path.clone(),
                format!(
                    "a reserved name where Rotproof neither writes nor reads it (index.md in docs/{KNOWLEDGE}/, \
                     log.md in docs/)"
                ),
            );
        } else if markdown && !name.ends_with(".md") {
            bad.insert(
                path.clone(),
                "a markdown file is named with .md, in lowercase".into(),
            );
        }
    }
    bad
}

/// The directories and files `docs/` has to hold for the checks of the records to see anything (paths from the root):
/// if a move or a rename makes the scan come back empty, the checks see nothing and pass.
pub fn floor() -> Vec<String> {
    [
        in_docs(KNOWLEDGE),
        in_docs("index.md"),
        in_knowledge("rules.md"),
    ]
    .into()
}

/// The heading the knowledge documents that are due are printed under.
pub const DUE_HEADING: &str = "to look at again, past their stale_after";

/// The knowledge documents that hold, of `documents` (name -> document), whose `stale_after` has come on the day of
/// `now` in its own zone, the zone of the machine that runs the check, each with what to do. A warning, never a broken
/// rule: time alone turns no check from green to red, and a line on every run is enough for whoever reads the check to
/// look again. Unlike the log's days it is not compared with [`latest_day`](crate::log::latest_day): that bound keeps
/// a failure from depending on where CI runs, and a warning that fails nothing needs no such bound.
pub fn due(documents: &BTreeMap<String, Knowledge>, now: Time) -> Vec<String> {
    let today = now.date_naive();
    documents
        .iter()
        .filter(|(_, doc)| doc.status == Status::Stable)
        .filter_map(|(name, doc)| Some((name, doc.stale_after?)))
        .filter(|(_, day)| *day <= today)
        .map(|(name, day)| {
            format!(
                "knowledge/{name}: stale_after {day} has come: measure again what it says of outside the code, then \
                 write the day in verified and the next day to look again in stale_after"
            )
        })
        .collect()
}

/// The heading the days of `verified` that have not come are printed under.
pub const VERIFIED_HEADING: &str = "no day in verified is later than today";

/// Each day of `verified` in `documents` (the name of a document in `docs/knowledge/` and its stamps) that has not come
/// anywhere at `now`, as a day of the log is judged ([`latest_day`]): who verified a document wrote the day they did,
/// read from the clock, so a day still to come was guessed. A deprecated document and a guide are judged too: the day
/// is a record of when someone looked, whatever the document says now. `stale_after` is not judged: it is a day to
/// come on purpose.
pub fn verified_to_come(documents: &[(&str, &[Stamp])], now: Time) -> Vec<String> {
    let today = latest_day(now);
    let shown = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    documents
        .iter()
        .flat_map(|(name, stamps)| stamps.iter().map(move |stamp| (name, stamp)))
        .filter(|(_, stamp)| stamp.at > today)
        .map(|(name, stamp)| {
            format!(
                "{KNOWLEDGE}/{name}: verified by {} at {}, a day that has not come anywhere yet (now {shown}): write \
                 the day it was verified on, read from the clock",
                stamp.by, stamp.at
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, TimeZone};

    use super::*;

    #[test]
    fn a_knowledge_document_is_due_from_its_stale_after_and_a_deprecated_one_never() {
        let doc = |stale_after: &str, status: &str| {
            let heading = if status == "deprecated" {
                "Resolution"
            } else {
                "Why"
            };
            let text = format!(
                "---\ntype: Knowledge\ntitle: T\ndescription: D.\ntags: [a]\nstatus: {status}\n{stale_after}---\n\n# {heading}\n\nBecause.\n"
            );
            match crate::schema::knowledge_doc(&text).unwrap() {
                crate::schema::KnowledgeDoc::Knowledge(doc, _) => doc,
                _ => panic!("not knowledge: {text}"),
            }
        };
        let documents: BTreeMap<String, Knowledge> = [
            ("past.md", doc("stale_after: 2026-10-27\n", "stable")),
            ("today.md", doc("stale_after: 2026-10-28\n", "stable")),
            ("tomorrow.md", doc("stale_after: 2026-10-29\n", "stable")),
            ("never set.md", doc("", "stable")),
            (
                "deprecated.md",
                doc("stale_after: 2026-01-01\n", "deprecated"),
            ),
        ]
        .into_iter()
        .map(|(name, doc)| (name.to_string(), doc))
        .collect();
        let tokyo = FixedOffset::east_opt(9 * 3600).unwrap();
        // 23:00 in Tokyo on 10-28 is already 10-29 in UTC+14, and the day where the check runs is what counts
        let late = tokyo.with_ymd_and_hms(2026, 10, 28, 23, 0, 0).unwrap();
        let found = due(&documents, late);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].starts_with("knowledge/past.md: stale_after 2026-10-27 has come"));
        assert!(found[1].starts_with("knowledge/today.md: stale_after 2026-10-28 has come"));
        // 08:00 in Tokyo on 10-28 is still 10-27 in UTC: the same instant is a day earlier where CI runs
        let morning = tokyo.with_ymd_and_hms(2026, 10, 28, 8, 0, 0).unwrap();
        assert_eq!(due(&documents, morning).len(), 2);
        let found = due(
            &documents,
            morning.with_timezone(&chrono::Utc).fixed_offset(),
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("knowledge/past.md"));
    }

    #[test]
    fn a_day_of_verified_fails_once_it_is_later_than_the_latest_day_anywhere() {
        let stamp = |at: &str| Stamp {
            by: "human:someone".into(),
            at: chrono::NaiveDate::parse_from_str(at, "%Y-%m-%d").unwrap(),
        };
        let one = [stamp("2026-10-28")];
        let two = [stamp("2026-10-01"), stamp("2026-10-29")];
        let documents: [(&str, &[Stamp]); 3] = [("a.md", &one), ("b.md", &two), ("none.md", &[])];
        let tokyo = FixedOffset::east_opt(9 * 3600).unwrap();
        // 18:59 in Tokyo on 10-28 is 10-28 in UTC+14 too: the next day has not come anywhere
        let evening = tokyo.with_ymd_and_hms(2026, 10, 28, 18, 59, 0).unwrap();
        assert_eq!(
            verified_to_come(&documents, evening),
            [
                "knowledge/b.md: verified by human:someone at 2026-10-29, a day that has not come anywhere yet (now \
                 2026-10-28T18:59:00+09:00): write the day it was verified on, read from the clock"
            ]
        );
        // 19:00 in Tokyo on 10-28 is 10-29 in UTC+14, as for a heading of the log
        let later = tokyo.with_ymd_and_hms(2026, 10, 28, 19, 0, 0).unwrap();
        assert!(verified_to_come(&documents, later).is_empty());
        let before = tokyo.with_ymd_and_hms(2026, 10, 27, 9, 0, 0).unwrap();
        assert_eq!(verified_to_come(&documents, before).len(), 2);
    }

    #[test]
    fn a_reserved_name_a_capital_extension_or_a_deeper_document_is_not_read() {
        let paths: Vec<String> = [
            "knowledge/index.md",
            "knowledge/a.md",
            "knowledge/diagram.png",
            "knowledge/assets/diagram.png",
            "knowledge/log.md",
            "knowledge/b.MD",
            "knowledge/deeper/c.md",
            "knowledge/deeper/index.md",
        ]
        .map(String::from)
        .into();
        let found = unread_paths(&paths);
        assert_eq!(
            found.keys().collect::<Vec<_>>(),
            [
                "knowledge/b.MD",
                "knowledge/deeper/c.md",
                "knowledge/deeper/index.md",
                "knowledge/log.md"
            ]
        );
    }

    #[test]
    fn the_floor_is_the_directory_of_knowledge_the_root_index_and_the_rules() {
        assert_eq!(
            floor(),
            ["docs/knowledge", "docs/index.md", "docs/knowledge/rules.md"]
        );
    }
}
