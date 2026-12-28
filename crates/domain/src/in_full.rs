//! Where the page on the layers, `.rotproof/layers.md`, says a rule in full: the lines `rotproof check` names after
//! what a check of the layers found. They are counted in the page this version writes, on every run, and never written
//! down. A rule is looked up by the words it starts with ([`Said::starts`]), and named by its sentence as the page has
//! it.
//!
//! The rule: "The order of the findings, and the warnings" in SPECIFICATION.md.

use crate::guide::LAYERS;

/// A rule of the page that a check of the layers fails on, or a section of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    Structure,
    Table,
    Ports,
    Entry,
    Approvals,
    Baseline,
    InnerIo,
    Packages,
    Environment,
    Suppressions,
    Safety,
    RawHtml,
    RawTypes,
    ValidatedTypes,
    Copies,
    Dependencies,
    Locked,
    Parts,
    /// The section of the rules of the units
    Units,
}

impl Said {
    /// Every rule a check names.
    #[cfg(test)]
    const ALL: [Self; 19] = [
        Self::Structure,
        Self::Table,
        Self::Ports,
        Self::Entry,
        Self::Approvals,
        Self::Baseline,
        Self::InnerIo,
        Self::Packages,
        Self::Environment,
        Self::Suppressions,
        Self::Safety,
        Self::RawHtml,
        Self::RawTypes,
        Self::ValidatedTypes,
        Self::Copies,
        Self::Dependencies,
        Self::Locked,
        Self::Parts,
        Self::Units,
    ];

    /// The words the line starts with that opens the rule on the page, in each stack that has it: one for a rule every
    /// stack says alike. They only find the line: what is printed is the page's.
    const fn starts(self) -> &'static [&'static str] {
        match self {
            Self::Structure => &["- **The structure is declared in"],
            Self::Table => &["- **Each layer imports only what this table allows"],
            Self::Ports => &["- **`application` and `infrastructure` meet only in"],
            Self::Entry => &["- **No code imports an entry file"],
            Self::Approvals => &["- **A new import the table forbids passes only as an approval"],
            Self::Baseline => &["- **A baseline is written once"],
            Self::InnerIo => &["- **The inner layers do no I/O"],
            Self::Packages => &["- **The inner layers import only the packages"],
            Self::Environment => &["- **Only `infrastructure` reads or writes the environment"],
            Self::Suppressions => &["- **Never switch the type checker off"],
            Self::Safety => &["- **Say beside every `unsafe`"],
            Self::RawHtml => &["- **Never put a string into the page as HTML"],
            Self::RawTypes => &["- **The `protocol` layer and its levels write no raw type"],
            Self::ValidatedTypes => &["- **A port of `protocol.inbound` takes only types"],
            Self::Copies => &["- **No function is a copy of another"],
            Self::Dependencies => &[
                "- **`pyproject.toml` lists what the code imports",
                "- **`package.json` lists what the code imports",
                "- **A crate's `Cargo.toml` lists nothing its code does not name",
            ],
            Self::Locked => &["- **A Python project is locked"],
            Self::Parts => &["- **This project declares parts"],
            Self::Units => &["### The units"],
        }
    }
}

/// A rule as the page has it.
struct Found {
    /// Its sentence, on one line, without its bold and the mark it ends in
    name: String,
    /// Its first and last lines, counted from 1
    lines: (usize, usize),
    /// Whose the section it stands in is, as its heading says after "The layers": "" in a project that declares no
    /// part, " of the python parts" in one that does
    whose: String,
}

/// Where `page` says the rules `said`, one line for each rule, in the order of `said`: its lines, and its sentence. A
/// rule that is on the page once for each stack of the parts has one line with all of its places, each saying whose it
/// is. A rule the page does not have, as the stack has none, has no line.
pub fn in_full(page: &str, said: &[Said]) -> Vec<String> {
    said.iter()
        .filter_map(|rule| {
            let found = places(page, *rule);
            let name = &found.first()?.name;
            let places: Vec<String> = found
                .iter()
                .map(|place| {
                    let (first, last) = place.lines;
                    let whose = if found.len() > 1 {
                        format!(" ({})", place.whose.trim_start().trim_start_matches("of "))
                    } else {
                        String::new()
                    };
                    format!("{first}-{last}{whose}")
                })
                .collect();
            Some(format!(
                "before you fix or approve it, read lines {} of {LAYERS}: {name}",
                places.join(" or ")
            ))
        })
        .collect()
}

/// Every place `page` says `rule` at, in its order.
fn places(page: &str, rule: Said) -> Vec<Found> {
    let lines: Vec<&str> = page.lines().collect();
    let mut whose = "";
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if let Some(rest) = line.strip_prefix("## The layers") {
            whose = rest;
        }
        if !rule.starts().iter().any(|start| line.starts_with(start)) {
            continue;
        }
        let section = line.starts_with('#');
        // A section runs to the next heading; an item to the next item, table or heading
        let ends = |line: &&str| {
            line.starts_with('#') || !section && (line.starts_with("- ") || line.starts_with('|'))
        };
        let mut end = lines[at + 1..]
            .iter()
            .position(ends)
            .map_or(lines.len(), |after| at + 1 + after);
        while lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        // The heading of a section says whose it is, which the place says beside its lines
        let name = name(&lines[at..end], section);
        found.push(Found {
            name: name.strip_suffix(whose).unwrap_or(&name).to_string(),
            lines: (at + 1, end),
            whose: whose.to_string(),
        });
    }
    found
}

/// The name of the rule `lines` hold: the text of the heading, for a section, and the sentence in bold for an item.
fn name(lines: &[&str], section: bool) -> String {
    let text = lines.join("\n");
    let said = if section {
        lines[0].trim_start_matches('#')
    } else {
        text.trim_start_matches("- **")
            .split("**")
            .next()
            .unwrap_or_default()
    };
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    said.trim_end_matches(['.', ':']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration::Declared;
    use crate::guide::{layers_page, layers_page_of};
    use crate::layers::{STACKS, layout, uis};

    /// The page of every stack, with every UI.
    fn pages() -> Vec<(&'static str, String)> {
        STACKS
            .iter()
            .flat_map(|(stack, _)| {
                uis(stack)
                    .unwrap()
                    .into_iter()
                    .map(move |ui| (*stack, layers_page(stack, &layout(stack, &ui).unwrap())))
            })
            .collect()
    }

    #[test]
    fn every_rule_a_check_names_is_on_the_page_once_in_the_stacks_that_check_it() {
        let only = |rule: Said| match rule {
            Said::Entry | Said::Packages | Said::Suppressions => vec!["python", "typescript"],
            Said::RawHtml => vec!["typescript"],
            Said::Safety => vec!["rust"],
            Said::Locked | Said::ValidatedTypes => vec!["python"],
            // Said to a project of parts alone
            Said::Parts => vec![],
            _ => vec!["python", "typescript", "rust"],
        };
        for (stack, page) in pages() {
            for rule in Said::ALL {
                assert_eq!(
                    places(&page, rule).len(),
                    usize::from(only(rule).contains(&stack)),
                    "{stack}: {rule:?}"
                );
            }
        }
    }

    #[test]
    fn a_rule_is_named_by_its_sentence_with_the_lines_that_hold_all_of_it_and_no_other_rule() {
        for (stack, page) in pages() {
            let lines: Vec<&str> = page.lines().collect();
            for rule in Said::ALL {
                for found in places(&page, rule) {
                    let (first, last) = found.lines;
                    let held = &lines[first - 1..last];
                    assert!(!held.last().unwrap().trim().is_empty(), "{stack}: {rule:?}");
                    let opened = held.iter().filter(|line| line.starts_with("- **")).count();
                    if rule == Said::Units {
                        assert!(opened > 5, "{stack}: {opened}");
                        assert!(lines[last..].iter().all(|line| line.is_empty()), "{stack}");
                    } else {
                        assert_eq!(opened, 1, "{stack}: {rule:?}");
                    }
                    // What comes after is another rule, a table, a heading or the end
                    if let Some(next) = lines[last..].iter().find(|line| !line.trim().is_empty()) {
                        assert!(
                            next.starts_with("- ")
                                || next.starts_with('|')
                                || next.starts_with('#'),
                            "{stack}: {rule:?} stops before {next:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_line_says_what_to_read_and_when_and_a_sentence_over_two_lines_is_said_on_one() {
        let page = "# T\n\n## The layers\n\n- **The inner layers do no I/O.** Fix it so.\n  - a list\n\n\
                    - **A baseline is written once, when the\n  user asks.** More.\n| a | b |\n";
        assert_eq!(
            in_full(page, &[Said::Baseline, Said::InnerIo, Said::Locked]),
            [
                "before you fix or approve it, read lines 8-9 of .rotproof/layers.md: A baseline is written once, \
                 when the user asks",
                "before you fix or approve it, read lines 5-6 of .rotproof/layers.md: The inner layers do no I/O",
            ]
        );
    }

    #[test]
    fn a_rule_of_the_parts_of_two_stacks_has_one_line_with_both_places() {
        let declaration = "areas = []\n[[part]]\nroot = \"api\"\nstack = \"python\"\nui_design = \"none\"\n\
                           [[part]]\nroot = \"app\"\nstack = \"rust\"\nui_design = \"none\"\n";
        let declaration = crate::declaration::parse_declaration(declaration).unwrap();
        let declared = Declared::new(declaration).unwrap();
        let page = layers_page_of(&declared).unwrap();
        let said = in_full(
            &page,
            &[Said::InnerIo, Said::Units, Said::Parts, Said::Locked],
        );
        assert_eq!(said.len(), 4, "{said:?}");
        for (line, name) in [
            (&said[0], "The inner layers do no I/O"),
            (&said[1], "The units"),
        ] {
            assert!(
                line.contains(" (the python parts) or ")
                    && line.contains(&format!(" (the rust parts) of {LAYERS}: "))
                    && line.ends_with(name),
                "{line}"
            );
        }
        // What stands on the page once says no more than its lines
        assert!(
            said[2..].iter().all(|line| !line.contains(" parts)")),
            "{said:?}"
        );
    }
}
