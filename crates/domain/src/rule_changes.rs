//! What an upgrade changed in the rules Rotproof keeps in a project: the rules of the guide and of the page on the
//! layers as they were, against the ones Rotproof writes now, which `rotproof init` says one by one as it rewrites
//! the two files.
//!
//! A project's own documents restate rules ("the app may not import the kernel"), and nothing fails when the rule they
//! restate changes, least of all when it is loosened: `crossing` tells of what the checks fail now and passed before.
//! So every rule that is not as it was is named, whichever way it changed.
//!
//! - **A rule is a list item that starts with a sentence in bold, and that sentence names it.** Its text runs to the
//!   next item, table or heading. A rule whose sentence is worded otherwise is one removed and one added; one that ends
//!   in another mark (`:` for `.`) is not.
//! - **The table of the layers is a rule too,** with a name of its own ([`TABLE`]), as a layer that may import another
//!   now is a rule changed, and the rule it stands under is another one in each stack.
//! - **The rules are the guide's, and their text is the page's.** The guide says the rules the project is held to, each
//!   by its sentence alone, and the page says every rule in full, those of units to a project that declares none too:
//!   such a project is not told of them. A rule that comes into the guide from the page, as those of units do once a
//!   unit is declared, or leaves it for the page, is no rule added or removed: it is Rotproof's as it was.
//! - **Where a rule stands, and how its lines are wrapped, is no change.** In a project of parts a rule is said once
//!   for each stack: its text is that of all of them.

use std::collections::BTreeSet;

use crate::guide::LAYERS;

/// The name of the table of the layers, the one table the two files hold
const TABLE: &str = "The table of the layers, where each lives and what it may import";

/// The guide of a project and the page on the layers beside it, as they are written; no page in a repository of
/// records only, and in a project last written by a Rotproof whose guide said the rules in full.
#[derive(Debug, Clone, Copy)]
pub struct Pages<'a> {
    pub guide: &'a str,
    pub layers: Option<&'a str>,
}

/// The rules that are not as they were, each named by its sentence, on one line, without its bold and the mark it ends
/// in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleChanges {
    /// In the order the pages say them now
    pub added: Vec<String>,
    /// The rules whose sentence is as it was and whose text is not, in the order the pages say them now
    pub changed: Vec<String>,
    /// In the order the pages said them
    pub removed: Vec<String>,
}

/// A rule by its sentence, with its text: that of each stack, when the stacks of the parts say it otherwise.
type Rule = (String, BTreeSet<String>);

/// What changed in the rules from `before` to `now`.
pub fn rule_changes(before: Pages, now: Pages) -> RuleChanges {
    // A guide that sends to a page that is not there (deleted, or never committed) says of the rules of the page no
    // more than their sentences, so what they said is not known; the table it says whole
    let page_gone = before.layers.is_none() && before.guide.contains(LAYERS);
    let on_page = now.layers.map(items).unwrap_or_default();
    let unknown =
        |name: &str| page_gone && name != TABLE && on_page.iter().any(|(said, _)| said == name);
    let (rules_before, rules_now) = (rules(before), rules(now));
    let find = |rules: &[Rule], name: &str| rules.iter().position(|(said, _)| said == name);
    let mut changes = RuleChanges::default();
    for name in held(now) {
        match (find(&rules_before, &name), find(&rules_now, &name)) {
            (None, _) => changes.added.push(name),
            (Some(was), Some(is)) if rules_before[was].1 != rules_now[is].1 && !unknown(&name) => {
                changes.changed.push(name);
            }
            _ => {}
        }
    }
    changes.removed = held(before)
        .into_iter()
        .filter(|name| find(&rules_now, name).is_none())
        .collect();
    changes
}

/// The sentences of the rules `pages` hold the project to, each once: those of the guide.
fn held(pages: Pages) -> Vec<String> {
    let mut held = Vec::new();
    for (name, _) in items(pages.guide) {
        if !held.contains(&name) {
            held.push(name);
        }
    }
    held
}

/// Every rule `pages` say, each once: with the text the page gives it, or the guide where the page has no such rule.
fn rules(pages: Pages) -> Vec<Rule> {
    let mut rules: Vec<Rule> = Vec::new();
    for (name, text) in pages.layers.map(items).unwrap_or_default() {
        match rules.iter_mut().find(|(said, _)| *said == name) {
            Some((_, texts)) => {
                texts.insert(text);
            }
            None => rules.push((name, BTreeSet::from([text]))),
        }
    }
    let on_page = rules.len();
    for (name, text) in items(pages.guide) {
        match rules.iter().position(|(said, _)| *said == name) {
            Some(at) if at < on_page => {}
            Some(at) => {
                rules[at].1.insert(text);
            }
            None => rules.push((name, BTreeSet::from([text]))),
        }
    }
    rules
}

/// Each rule `page` says, by its name, with its text: a list item that starts with a sentence in bold, by the sentence
/// without the mark it ends in, with what follows it to the next item, table or heading; and a table, by [`TABLE`].
/// Every run of white space is one space.
fn items(page: &str) -> Vec<(String, String)> {
    let mut found: Vec<String> = Vec::new();
    // What the last of `found` is, while the lines still belong to it
    let mut open: Option<Open> = None;
    for line in page.lines() {
        let row = line.starts_with('|');
        if let Some(rest) = line.strip_prefix("- **") {
            found.push(rest.to_string());
            open = Some(Open::Item);
            continue;
        }
        if row && open != Some(Open::Table) {
            // Named as an item is, by what comes before `**`
            found.push(format!("{TABLE}**"));
            open = Some(Open::Table);
        } else if line.starts_with('#')
            || line.starts_with("- ")
            || (open == Some(Open::Table) && !row)
        {
            open = None;
        }
        if open.is_some()
            && let Some(text) = found.last_mut()
        {
            text.push('\n');
            text.push_str(line);
        }
    }
    let on_one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    found
        .iter()
        .filter_map(|text| text.split_once("**"))
        .map(|(name, text)| {
            let name = on_one_line(name);
            let name = name.trim_end_matches(['.', ':']);
            (name.to_string(), on_one_line(text))
        })
        .collect()
}

/// What the lines of a page belong to as [`items`] reads them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    Item,
    Table,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::{guide, layers_page};
    use crate::layers::layout;

    const GUIDE: &str = "\
# Rules

- **Read the page.** It says how.

## The layers

Read `.rotproof/layers.md`.

- **Each layer imports what the table
  allows.**

| Layer | May import |
|---|---|
| `domain` | No other layer |

- **No I/O inside.**

## The records

- **Read the index.** Before work.
";

    const PAGE: &str = "\
# In full

## The layers

- **Each layer imports what the table allows.** See it.

| Layer | May import |
|---|---|
| `domain` | No other layer |

- **No I/O inside.** Not in
  `domain`.

### The units

- **A unit imports its own layers.** And no other.
";

    fn pages<'a>(guide: &'a str, layers: &'a str) -> Pages<'a> {
        Pages {
            guide,
            layers: Some(layers),
        }
    }

    /// The sentences added, changed and removed from the pages above to `guide` and `layers`.
    fn from_these(guide: &str, layers: &str) -> [Vec<String>; 3] {
        let changes = rule_changes(pages(GUIDE, PAGE), pages(guide, layers));
        [changes.added, changes.changed, changes.removed]
    }

    fn none() -> Vec<String> {
        Vec::new()
    }

    #[test]
    fn a_rule_is_named_by_its_sentence_when_its_text_on_the_page_changes() {
        assert_eq!(from_these(GUIDE, PAGE), [none(), none(), none()]);
        let page = PAGE.replace("`domain`.\n", "`domain` or `protocol`.\n");
        assert_eq!(
            from_these(GUIDE, &page),
            [none(), vec!["No I/O inside".into()], none()]
        );
        // The table is a rule of its own, and no text of the rule before it
        let table = PAGE.replace("No other layer", "`protocol`");
        assert_eq!(
            from_these(GUIDE, &table),
            [none(), vec![TABLE.into()], none()]
        );
        // A rule the guide alone says, as those of the records
        let guide = GUIDE.replace("Before work.", "After work.");
        assert_eq!(
            from_these(&guide, PAGE),
            [none(), vec!["Read the index".into()], none()]
        );
    }

    #[test]
    fn lines_wrapped_otherwise_and_a_rule_moved_under_another_heading_are_no_change() {
        let item = "- **No I/O inside.** Not in\n  `domain`.\n";
        let moved =
            PAGE.replace(item, "") + "\n### Inside\n\n- **No I/O\n  inside.** Not in `domain`.\n";
        assert!(PAGE.contains(item));
        assert_eq!(from_these(GUIDE, &moved), [none(), none(), none()]);
    }

    #[test]
    fn a_sentence_that_ends_in_another_mark_names_the_same_rule() {
        let guide = GUIDE.replace("No I/O inside.", "No I/O inside:");
        let page = PAGE.replace("No I/O inside.", "No I/O inside:");
        assert_eq!(from_these(&guide, &page), [none(), none(), none()]);
    }

    #[test]
    fn a_rule_added_removed_or_worded_otherwise_is_said_so() {
        let guide = GUIDE.replace("No I/O inside.", "No I/O in the inner layers.");
        let page = PAGE.replace("No I/O inside.", "No I/O in the inner layers.");
        assert_eq!(
            from_these(&guide, &page),
            [
                vec!["No I/O in the inner layers".into()],
                none(),
                vec!["No I/O inside".into()]
            ]
        );
    }

    #[test]
    fn a_rule_the_guide_does_not_say_is_none_of_the_project_and_no_rule_added_when_it_does() {
        let page = PAGE.replace("And no other.", "And a shared one.");
        assert_eq!(from_these(GUIDE, &page), [none(), none(), none()]);
        let guide = GUIDE.replace(
            "## The records",
            "### The units\n\n- **A unit imports its own layers.**\n\n## The records",
        );
        assert_eq!(from_these(&guide, PAGE), [none(), none(), none()]);
        // Said by the guide now, and otherwise than the page said it before
        assert_eq!(
            from_these(&guide, &page),
            [none(), vec!["A unit imports its own layers".into()], none()]
        );
        // Left to the page, as a guide that said every rule leaves those of units: Rotproof keeps it still
        let changes = rule_changes(pages(&guide, PAGE), pages(GUIDE, PAGE));
        assert_eq!(changes, RuleChanges::default());
    }

    #[test]
    fn a_guide_in_full_is_read_without_a_page_and_a_page_gone_says_no_rule_changed() {
        // As a Rotproof before the page wrote it: the guide says every rule in full
        let full = GUIDE
            .replace("Read `.rotproof/layers.md`.\n\n", "")
            .replace("allows.**", "allows.** See it.")
            .replace("No I/O inside.**", "No I/O inside.** Nowhere.");
        let before = Pages {
            guide: &full,
            layers: None,
        };
        let changes = rule_changes(before, pages(GUIDE, PAGE));
        assert_eq!(changes.changed, ["No I/O inside"]);
        assert!(changes.added.is_empty() && changes.removed.is_empty());
        // The page deleted: what the rules of the layers said is not known, what the guide says in full is
        let guide = GUIDE
            .replace("Before work.", "After work.")
            .replace("No other layer", "`protocol`");
        let before = Pages {
            guide: &guide,
            layers: None,
        };
        let changes = rule_changes(before, pages(GUIDE, PAGE));
        assert_eq!(changes.changed, [TABLE, "Read the index"]);
        assert!(changes.added.is_empty() && changes.removed.is_empty());
    }

    #[test]
    fn every_rule_of_the_guide_is_read_with_its_text_in_every_stack() {
        for (stack, ui) in [
            ("python", "atomic"),
            ("typescript", "atomic"),
            ("rust", "none"),
        ] {
            let layout = layout(stack, ui).unwrap();
            let page = layers_page(stack, &layout);
            let guide = guide(stack, Some(&layout), true);
            let read = rules(pages(&guide, &page));
            assert_eq!(read.len(), guide.matches("\n- **").count() + 1, "{stack}");
            // One change of the table of the layers and one of a rule of the units, and nothing else
            let entry = "An entry file imports the `composition` of its own unit alone.";
            let changed = page
                .replace("| `domain` |", "| `the domain` |")
                .replace(&format!("{entry}**"), &format!("{entry}** Or of another."));
            let changes = rule_changes(pages(&guide, &page), pages(&guide, &changed));
            assert_eq!(
                changes.changed,
                [TABLE, entry.trim_end_matches('.')],
                "{stack}"
            );
            assert!(changes.added.is_empty() && changes.removed.is_empty());
        }
    }
}
