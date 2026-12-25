//! A record split into its YAML frontmatter and the text under each `# heading` of its body.
//!
//! The rule: "The format of a knowledge document" in SPECIFICATION.md.

use std::collections::BTreeMap;

use yaml_rust2::yaml::Hash;
use yaml_rust2::{Yaml, YamlLoader};

use crate::markdown::{heading, visible};

/// Body heading of the first level -> the visible text ([`visible`]) under it, trimmed, whatever the number of its
/// occurrences.
pub type Sections = BTreeMap<String, String>;

/// The YAML of the frontmatter of `text` and the body after its closing line, or `None` when `text` has no
/// frontmatter. The body is `None` when the text ends on the closing line.
///
/// Found by searching for the closing line, not by a regular expression: one that captures the body runs over the
/// whole text with the slow engines that capture.
fn front_matter(text: &str) -> Option<(&str, Option<&str>)> {
    let rest = text.strip_prefix("---\n")?;
    let mut from = 0;
    while let Some(at) = rest[from..].find("\n---") {
        let close = from + at;
        let after = close + "\n---".len();
        match rest.as_bytes().get(after) {
            None => return Some((&rest[..close], None)),
            Some(b'\n') => return Some((&rest[..close], Some(&rest[after + 1..]))),
            Some(_) => from = close + 1,
        }
    }
    None
}

/// The frontmatter, and the text under each `# heading` of the body, of `text` as [`with_lf`](crate::tree::with_lf)
/// reads a file: every line ending is `\n`.
///
/// A date or a datetime in the frontmatter is a string here, quoted or not, which the schema parses.
pub fn split(text: &str) -> Result<(Hash, Sections), String> {
    let (yaml, body) =
        front_matter(text).ok_or("no frontmatter (a YAML block between `---` lines)")?;
    let docs = YamlLoader::load_from_str(yaml)
        .map_err(|e| format!("frontmatter is not valid YAML: {e}"))?;
    if let Some(line) = comment_line(yaml, &docs) {
        // The frontmatter starts on the line after the opening `---`
        return Err(format!(
            "line {}: the frontmatter holds a YAML comment, which is read as nothing: a `#` after a space or at the \
             start of a line starts one, so quote a value that holds one",
            line + 1
        ));
    }
    let Some(Yaml::Hash(meta)) = docs.into_iter().next() else {
        return Err("frontmatter is not a mapping".into());
    };
    let mut lines: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut current: Option<String> = None;
    let body = visible(body.unwrap_or(""));
    for line in body.split('\n') {
        if let Some((1, heading)) = heading(line) {
            let name = heading.to_string();
            lines.entry(name.clone()).or_default();
            current = Some(name);
        } else if let Some(name) = &current {
            lines.get_mut(name).unwrap().push(line);
        }
    }
    let sections = lines
        .into_iter()
        .map(|(name, lines)| (name, lines.join("\n").trim().to_string()))
        .collect();
    Ok((meta, sections))
}

/// The line of the first `#` in `yaml` that starts a comment, counted from 1, or `None` when none does; `docs` is
/// `yaml` read.
///
/// Whether a `#` starts a comment is left to the YAML reader: with that `#` alone replaced by a character `yaml` does
/// not hold, `yaml` reads as `docs` once the character is changed back, unless the `#` started a comment. One inside a
/// quoted or a block value, or inside a word, is text either way.
fn comment_line(yaml: &str, docs: &[Yaml]) -> Option<usize> {
    let stand_in = ('\u{E000}'..='\u{F8FF}').find(|c| !yaml.contains(*c))?;
    yaml.match_indices('#').find_map(|(at, _)| {
        let probe = format!("{}{stand_in}{}", &yaml[..at], &yaml[at + 1..]);
        let same = YamlLoader::load_from_str(&probe).is_ok_and(|probed| {
            probed.len() == docs.len()
                && probed
                    .into_iter()
                    .zip(docs)
                    .all(|(probed, doc)| restored(probed, stand_in) == *doc)
        });
        (!same).then(|| yaml[..at].matches('\n').count() + 1)
    })
}

/// `value` with `stand_in` changed back to `#` in every text, keys included
fn restored(value: Yaml, stand_in: char) -> Yaml {
    match value {
        Yaml::String(text) => Yaml::String(text.replace(stand_in, "#")),
        Yaml::Array(items) => Yaml::Array(
            items
                .into_iter()
                .map(|item| restored(item, stand_in))
                .collect(),
        ),
        Yaml::Hash(hash) => Yaml::Hash(
            hash.into_iter()
                .map(|(key, value)| (restored(key, stand_in), restored(value, stand_in)))
                .collect(),
        ),
        other => other,
    }
}

/// The first heading of the body that a reader of the rendered page sees, at any level, with its level. `None` when
/// the text has no frontmatter, or its body no heading. `text` is read as [`split`] reads it.
pub fn first_heading(text: &str) -> Option<(usize, String)> {
    let (_, body) = front_matter(text)?;
    let body = visible(body.unwrap_or(""));
    body.split('\n')
        .find_map(|line| heading(line).map(|(level, heading)| (level, heading.to_string())))
}

/// `text` as a YAML scalar in double quotes, with `\` and `"` escaped, which YAML reads back as it is.
pub fn yaml_quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The regular expression the frontmatter was found by, before it was found by a search: the search finds what it
    /// found, on texts made of the pieces that matter to either
    #[test]
    fn the_frontmatter_is_found_where_the_regular_expression_found_it() {
        let regex = regex::Regex::new(r"(?s)\A---\n(.*?)\n---(?:\n(.*))?\z").unwrap();
        let pieces = [
            "---", "\n", "-", "a", "\n---", "\n---\n", "---\n", " ", "#", "\n----", "\n--", "é",
        ];
        let mut seed: u64 = 87;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize
        };
        let mut found = 0;
        for round in 0..50_000 {
            let mut text = if round % 2 == 0 {
                "---\n".to_string()
            } else {
                String::new()
            };
            for _ in 0..next() % 10 {
                text.push_str(pieces[next() % pieces.len()]);
            }
            let expected = regex.captures(&text).map(|caps| {
                (
                    caps.get(1).unwrap().as_str(),
                    caps.get(2).map(|body| body.as_str()),
                )
            });
            found += usize::from(expected.is_some());
            assert_eq!(front_matter(&text), expected, "{text:?}");
        }
        // Enough of the texts hold a frontmatter for the comparison to say something
        assert!(found > 5_000, "{found}");
        for (text, expected) in [
            ("---\n---\n", None),
            ("---\n\n---", Some(("", None))),
            ("---\n\n---\n", Some(("", Some("")))),
            (
                "---\na: 1\n----\nb: 2\n---\nbody",
                Some(("a: 1\n----\nb: 2", Some("body"))),
            ),
            ("---\na: 1\n--- \n---\n", Some(("a: 1\n--- ", Some("")))),
            ("--- \na: 1\n---\n", None),
        ] {
            assert_eq!(front_matter(text), expected, "{text:?}");
        }
    }

    #[test]
    fn sections_are_split_by_heading() {
        let text = "---\ntype: X\n---\n\nignored\n# A\n\n one \n\n## sub\n# B\n# A\nagain\n";
        let (meta, sections) = split(text).unwrap();
        assert_eq!(meta[&Yaml::String("type".into())], Yaml::String("X".into()));
        assert_eq!(sections["A"], "one \n\n## sub\nagain");
        assert_eq!(sections["B"], "");
        assert_eq!(sections.len(), 2);
    }

    #[test]
    fn sections_hold_only_what_is_shown() {
        let text =
            "---\ntype: X\n---\n# A\n\nshown <!-- not shown -->\n\n```\n# B\n```\n<!--\n# C\n-->\n";
        let (_, sections) = split(text).unwrap();
        assert_eq!(sections.keys().collect::<Vec<_>>(), ["A"]);
        assert_eq!(sections["A"], "shown");
    }

    #[test]
    fn an_indented_heading_starts_a_section() {
        let (_, sections) =
            split("---\ntype: X\n---\n  # A\nx\n   # B ##\ny\n    # code\n").unwrap();
        assert_eq!(sections.keys().collect::<Vec<_>>(), ["A", "B"]);
        assert_eq!(sections["B"], "y\n    # code");
    }

    #[test]
    fn a_file_that_ends_at_the_closing_line_has_frontmatter() {
        let (meta, sections) = split("---\ntype: X\n---").unwrap();
        assert_eq!(meta[&Yaml::String("type".into())], Yaml::String("X".into()));
        assert!(sections.is_empty());
    }

    #[test]
    fn the_first_heading_is_the_first_one_shown() {
        let text =
            "---\ntype: X\n---\n<!--\n# Hidden\n-->\n```\n# Code\n```\n# Resolution\nx\n# Goals\n";
        assert_eq!(first_heading(text), Some((1, "Resolution".into())));
        // A heading of any level counts: a `## Sub` above it is the first
        let text = "---\ntype: X\n---\n## Sub\n# Resolution\nx\n";
        assert_eq!(first_heading(text), Some((2, "Sub".into())));
        assert_eq!(first_heading("---\ntype: X\n---\ntext only\n"), None);
        assert_eq!(first_heading("# no frontmatter\n"), None);
    }

    #[test]
    fn a_bad_frontmatter_is_caught() {
        let bad = [
            "# no frontmatter\n",
            "---\n---\n",
            // The closing line is `---` alone, not the start of a longer line
            "---\ntype: X\n----\n",
            "---\ntype: X\n---x",
            "---\n- a list\n---\n",
            "---\njust text\n---\n",
            // In YAML, a colon followed by a space starts a mapping, so an unquoted one breaks a text field
            "---\ndescription: how to measure: count\n---\n",
        ];
        for text in bad {
            assert!(split(text).is_err(), "{text:?} passed");
        }
    }

    #[test]
    fn a_comment_in_the_frontmatter_is_caught_with_its_line() {
        let comments = [
            // The value would be cut to `PR`
            ("---\ntype: X\ntitle: PR #1 merged\n---\n", 3),
            ("---\n# a note\ntype: X\n---\n", 2),
            ("---\ntype: X\ntags: [a, b] # c\n---\n", 3),
            ("---\ntype: X\nverified: # when\n  by: me\n---\n", 3),
            ("---\ntype: X\ntitle: 'a # b' # c\n---\n", 3),
            // Only the `#` that starts the comment counts, not the ones inside words before and in it
            ("---\ntype: X\ntitle: a#b\n  c#d # e#f\n---\n", 4),
            ("---\ntype: X\n---\n", 0),
            ("---\ntype: X\ndescription: |\n  # text\n# a note\n---\n", 5),
        ];
        for (text, line) in comments {
            let read = split(text);
            if line == 0 {
                assert!(read.is_ok(), "{text:?}: {read:?}");
            } else {
                let why = read.expect_err(text);
                assert!(
                    why.starts_with(&format!("line {line}: ")),
                    "{text:?}: {why}"
                );
            }
        }
    }

    #[test]
    fn a_hash_that_starts_no_comment_is_text() {
        let texts = [
            ("title: 'PR #1'", "PR #1"),
            ("title: \"PR #1\"", "PR #1"),
            ("title: C# and F#", "C# and F#"),
            ("title: |\n  # one\n  ## two", "# one\n## two\n"),
        ];
        for (yaml, title) in texts {
            let text = format!("---\ntype: X\n{yaml}\n---\n");
            let (meta, _) = split(&text).unwrap_or_else(|why| panic!("{yaml:?}: {why}"));
            assert_eq!(
                meta[&Yaml::String("title".into())].as_str(),
                Some(title),
                "{yaml:?}"
            );
        }
    }

    #[test]
    fn the_frontmatter_a_reader_copies_reads() {
        // The work item the README showed once failed as YAML (an unquoted `: ` in its description), and its comments
        // would now fail too: an example is copied, so it is read as a document is
        let rules = include_str!("../../../records/knowledge-rules.md");
        let follows = rules
            .split_once("```yaml\n")
            .expect("the knowledge rules show follows")
            .1;
        // The README's tutorial and the specification's example are each a whole frontmatter, so they keep the
        // knowledge format too
        for (name, text) in [
            ("README", include_str!("../../../README.md")),
            ("specification", include_str!("../../../SPECIFICATION.md")),
        ] {
            let document = text
                .split_once("```markdown\n---\n")
                .unwrap_or_else(|| panic!("the {name} shows a knowledge document"))
                .1;
            let document = format!("---\n{}\n---\n", document.split_once("\n---\n").unwrap().0);
            assert!(
                crate::schema::knowledge_doc(&document).is_ok(),
                "{name}: {document}: {:?}",
                crate::schema::knowledge_doc(&document).err()
            );
        }
        // The block is indented under a list item. It is the field of a document, so it is read in one
        let follows = follows
            .split_once("```")
            .unwrap()
            .0
            .lines()
            .map(|line| line.strip_prefix("  ").unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n");
        let document = format!(
            "---\ntype: Knowledge\ntitle: T\ndescription: D.\ntags: [a]\nstatus: stable\n\
             {follows}\n---\n"
        );
        let Ok(crate::schema::KnowledgeDoc::Knowledge(doc, _)) =
            crate::schema::knowledge_doc(&document)
        else {
            panic!(
                "{document}: {:?}",
                crate::schema::knowledge_doc(&document).err()
            );
        };
        assert_eq!(
            doc.follows
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            [
                "src/api/routes.py",
                "src/api/routes.py::create_user",
                "src/api/routes.py::Router.add",
                "src/api/",
            ]
        );
    }
}
