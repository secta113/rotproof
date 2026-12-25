//! A rule of Rotproof is written once, in `SPECIFICATION.md`, and a comment points to it by its heading. Two things
//! keep it so in every tracked `.rs` file: a heading that a comment names is there ([`pointers`]), and no comment says
//! what the specification says, word for word ([`copies`]). A rule kept in both places drifts apart without a trace,
//! as nothing compares the two texts.
//!
//! A copy is told by a run of words, not by its meaning: a rule said in other words passes.

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::Regex;

/// The words in a row that make a comment a copy. A shorter run is shared by chance: the names of the layers in their
/// order, or a command with a few words around it.
const RUN: usize = 12;

/// The file whose `///` comments are the help of a command: a text for its user, who does not read the specification.
const HELP: &str = "crates/infrastructure/src/inbound/cli.rs";

/// The headings a comment names: one in quotes, or several with commas and `and` between them, then `in` and the name
/// of the file.
static POINTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"((?:"[^"]+"(?:, and |, | and )?)+) in `?SPECIFICATION\.md"#).unwrap()
});

static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]+)""#).unwrap());

/// Comments with nothing but one line break between them, read as one text: a sentence goes on from line to line.
struct Block {
    /// The byte the first comment starts at
    at: usize,
    /// The text without the marks of a comment, on one line
    text: String,
}

/// The blocks of comments of `source`, in order.
fn blocks(source: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut end = 0;
    for (at, comment) in domain::rust::comments(source) {
        let between = &source[end..at];
        let goes_on = between.trim().is_empty() && between.matches('\n').count() <= 1;
        end = at + comment.len();
        let text = comment
            .lines()
            .map(|line| line.trim().trim_start_matches(['/', '!', '*']).trim())
            .collect::<Vec<_>>()
            .join(" ");
        match blocks.last_mut().filter(|_| goes_on) {
            Some(block) => {
                block.text.push(' ');
                block.text.push_str(&text);
            }
            None => blocks.push(Block { at, text }),
        }
    }
    blocks
}

/// The line of `source` the byte `at` is on, from 1.
fn line_at(source: &str, at: usize) -> usize {
    source[..at].matches('\n').count() + 1
}

/// The headings of the specification, as they are written.
fn headings(specification: &str) -> BTreeSet<String> {
    domain::markdown::visible(specification)
        .lines()
        .filter_map(domain::markdown::heading)
        .map(|(_, text)| text.to_string())
        .filter(|text| !text.is_empty())
        .collect()
}

/// The headings of the specification that a comment names.
fn named(comment: &str) -> Vec<&str> {
    POINTER
        .captures_iter(comment)
        .flat_map(|pointer| QUOTED.captures_iter(pointer.get(1).unwrap().as_str()))
        .map(|name| name.get(1).unwrap().as_str())
        .collect()
}

/// Every heading a comment names that is not one of `headings`, as `path:line`, and how many names were read. The
/// comments of the tests are read too.
fn pointers(headings: &BTreeSet<String>, files: &[(String, String)]) -> (Vec<String>, usize) {
    let mut found = Vec::new();
    let mut read = 0;
    for (path, source) in files {
        for block in blocks(source) {
            for name in named(&block.text) {
                read += 1;
                if !headings.contains(name) {
                    let line = line_at(source, block.at);
                    found.push(format!(
                        "{path}:{line}: names \"{name}\", which is no heading of SPECIFICATION.md: name the one the \
                         rule is under now"
                    ));
                }
            }
        }
    }
    (found, read)
}

/// The words of a text, in lowercase, without the marks between them: a copy stays one when its line breaks, its
/// backticks or its commas change.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Every run of [`RUN`] words of the specification, with the line its first word is on.
fn runs(specification: &str) -> HashMap<Vec<String>, usize> {
    let (said, lines): (Vec<String>, Vec<usize>) = specification
        .lines()
        .enumerate()
        .flat_map(|(index, line)| words(line).into_iter().map(move |word| (word, index + 1)))
        .unzip();
    let mut runs = HashMap::new();
    for (window, line) in said.windows(RUN).zip(lines) {
        runs.entry(window.to_vec()).or_insert(line);
    }
    runs
}

/// Every comment outside the tests that shares a run of words with the specification, as `path:line`, with the first
/// such run. A test says which rule it holds, so its comments are left out, and so is the help of the commands. The
/// headings a comment names are no words of it.
fn copies(specification: &str, files: &[(String, String)]) -> Vec<String> {
    let runs = runs(specification);
    let mut found = Vec::new();
    for (path, source) in files {
        if path.starts_with("tests/") {
            continue;
        }
        let tests = domain::rust::test_spans(&domain::rust::code(source));
        for block in blocks(source) {
            if tests
                .iter()
                .any(|(start, end)| (start..end).contains(&&block.at))
                || (path == HELP && source[block.at..].starts_with("///"))
            {
                continue;
            }
            let shared = POINTER.split(&block.text).find_map(|part| {
                let its = words(part);
                its.windows(RUN)
                    .find_map(|window| Some((window.join(" "), runs.get(window)?)))
            });
            if let Some((shared, there)) = shared {
                found.push(format!(
                    "{path}:{}: shares {RUN} words in a row with SPECIFICATION.md:{there} (\"{}\"): say what the code \
                     does, and name the heading of the rule",
                    line_at(source, block.at),
                    shared
                ));
            }
        }
    }
    found
}

/// What [`pointers`] and [`copies`] find in `files` (path, text), with the floor: at least one heading named was read.
pub fn problems(specification: &str, files: &[(String, String)]) -> Vec<String> {
    let (mut found, read) = pointers(&headings(specification), files);
    if read == 0 {
        found.push("no comment that names a heading of SPECIFICATION.md was read".into());
    }
    found.extend(copies(specification, files));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPECIFICATION: &str = "\
# Rules

## Marks

One two three four five six seven
eight nine `ten`, eleven twelve thirteen.

```md
## Fenced
```

## `a` of b
";
    const POINTS: &str = "// \"Marks\" in SPECIFICATION.md\n\n";
    const COPY: &str = "// One two three four five six seven eight nine ten eleven twelve\n";

    fn found(path: &str, source: &str) -> Vec<String> {
        let points = ("points.rs".to_string(), POINTS.to_string());
        problems(SPECIFICATION, &[points, (path.into(), source.into())])
    }

    fn starts(source: &str) -> Vec<String> {
        found("a.rs", source)
            .iter()
            .map(|why| why.split(" SPECIFICATION").next().unwrap().to_string())
            .collect()
    }

    #[test]
    fn a_heading_a_comment_names_is_one_the_specification_has() {
        // Over a line break, several at once, and with the file's name in backticks
        let several = "//! The rules: \"Marks\", \"`a` of\n//! b\" and \"Rules\" in\n//! `SPECIFICATION.md`.\n";
        assert_eq!(starts(several), [""; 0]);
        let gone = "\nfn f() {}\n// a\n/// \"Marks\", \"Gone\" and \"Fenced\" in SPECIFICATION.md\nfn g() {}\n";
        assert_eq!(
            starts(gone),
            [
                "a.rs:3: names \"Gone\", which is no heading of",
                "a.rs:3: names \"Fenced\", which is no heading of"
            ]
        );
    }

    #[test]
    fn a_pointer_in_a_test_is_read_and_one_in_a_string_is_not() {
        let source = r##"const A: &str = r#"// "Gone" in SPECIFICATION.md"#;
#[cfg(test)]
mod tests {
    // "Lost" in SPECIFICATION.md
}
"##;
        assert_eq!(
            starts(source),
            ["a.rs:4: names \"Lost\", which is no heading of"]
        );
    }

    #[test]
    fn a_run_of_words_of_the_specification_is_a_copy_whatever_its_marks() {
        let eleven = "/// Two three four five six seven eight nine ten eleven twelve\nfn f() {}\n";
        assert_eq!(starts(eleven), [""; 0]);
        let twelve = "fn f() {}\n\n/// First: two, three four `five` six\n/// seven eight nine ten\n/// eleven Twelve \
                      THIRTEEN!\nfn g() {}\n";
        assert_eq!(
            starts(twelve),
            ["a.rs:3: shares 12 words in a row with"],
            "{:?}",
            found("a.rs", twelve)
        );
        assert!(found("a.rs", twelve)[0].contains("SPECIFICATION.md:5 (\"two three four five six"));
    }

    #[test]
    fn a_comment_of_a_test_is_no_copy_and_two_comments_apart_are_none() {
        assert_eq!(found("a.rs", COPY).len(), 1);
        assert_eq!(found("tests/cli.rs", COPY), [""; 0]);
        let test = format!("#[cfg(test)]\nmod tests {{\n    {COPY}    fn t() {{}}\n}}\n");
        assert_eq!(starts(&test), [""; 0]);
        let apart = COPY.replace("six ", "six\n\n// ");
        assert_eq!(starts(&apart), [""; 0]);
    }

    #[test]
    fn the_help_of_a_command_and_the_headings_a_comment_names_are_no_copy() {
        let help = format!("/{COPY}struct A;\n\n{COPY}struct B;\n");
        assert_eq!(found("a.rs", &help).len(), 2);
        assert_eq!(found(HELP, &help).len(), 1);
        let long = "One two three four five six seven eight nine ten eleven twelve";
        let specification = format!("# Rules\n\n## {long}\n");
        let copies = |comment: String| problems(&specification, &[("a.rs".into(), comment)]);
        let names = format!("// \"{long}\" and \"Rules\" in SPECIFICATION.md\n");
        assert_eq!(copies(names), [""; 0]);
        let says = format!("// {long}, and \"Rules\" in SPECIFICATION.md\n");
        assert_eq!(copies(says).len(), 1);
    }

    #[test]
    fn nothing_read_fails_by_the_floor() {
        assert_eq!(problems(SPECIFICATION, &[]).len(), 1);
        assert_eq!(
            problems(SPECIFICATION, &[("a.rs".into(), "// short\n".into())]).len(),
            1
        );
    }
}
