//! The checks of the comments in the code, read from the tree: every code file walked and read, its comments found by
//! the reader of its language, and judged by the rules in `domain` for markers (`markers.rs`) and for the comments
//! that switch the type checker off (`suppressions.rs`), which read the same files, and, in Rust, for an `unsafe`
//! that does not say why it is sound (`safety.rs`), which reads them whole. The nesting check
//! (`nesting.rs`) judges those files too, by how deep each nests, which the same reader gives.

use std::io;

use crate::tree::{code_files, read_code};
use domain::declaration::Declared;
use domain::layers::Language;
use domain::markers::{Markers, in_file};
use domain::nesting::Deepest;
use domain::suppressions::Effect;
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// What the comments of the code hold.
#[derive(Debug, Default)]
pub struct Comments {
    /// The markers, and every file that could not be read
    pub markers: Markers,
    /// Every comment that switches the type checker off, as `path:line` and the line under it
    pub silenced: Vec<String>,
    /// Every comment that may make the type checker check less, as `silenced` names it: a warning
    pub weakened: Vec<String>,
    /// Every file that nests deeper than a person writes, at the line it goes past the limit (`domain::nesting`)
    pub deep: Vec<String>,
    /// Every `unsafe` of a Rust file that does not say why it is sound, as `path:line: what it lacks` and the line
    /// under it (`domain::safety`)
    pub unsafe_unsaid: Vec<String>,
}

/// Every marker in a comment of the code of `declared`, and every comment that switches the type checker off or may
/// make it check less; every `unsafe` of a Rust file that does not say why it is sound; and every file that nests
/// deeper than a person writes, which the same reading of each file gives. An error is a directory that could not be
/// walked.
pub fn problems(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
) -> io::Result<Comments> {
    let Some(layout) = &declared.layout else {
        // A repository of records only has no code to read
        return Ok(Comments::default());
    };
    let mut found = Comments::default();
    let mut read = 0;
    let mut paths = Vec::new();
    for scope in declared.scopes() {
        paths.extend(code_files(tree, &scope, |name| layout.has_comments(name))?);
    }
    for path in paths {
        if declared.is_not_checked(&path) {
            continue;
        }
        let Some(source) = read_code(tree, &path, "comments", &mut found.markers.found)? else {
            continue;
        };
        read += 1;
        // A Python file is read under its path from the project's root, as every check reads it, so it is read once
        let read_as = match layout.language {
            Language::Python => declared.in_project(&path),
            Language::TypeScript | Language::Rust => &path,
        };
        let (comments, deepest) = whole(parsers, layout.language, &source, read_as);
        found
            .deep
            .extend(domain::nesting::finding(&path, &source, deepest));
        if layout.language == Language::Rust {
            found
                .unsafe_unsaid
                .extend(domain::safety::in_file(&path, &source));
        }
        for line in in_file(&path, &source, &comments, declared.todo_link) {
            found.markers.add(line);
        }
        for (finding, effect) in
            domain::suppressions::in_file(layout.language, &path, &source, &comments)
        {
            match effect {
                Effect::Silences => found.silenced.push(finding),
                Effect::Weakens => found.weakened.push(finding),
            }
        }
    }
    found.markers.floor(declared, read);
    Ok(found)
}

/// What the reader of its language gives of a whole source file: its comments, and how deep it nests.
fn whole(
    parsers: &dyn Parsers,
    language: Language,
    source: &str,
    path: &str,
) -> (Vec<(usize, String)>, Deepest) {
    match language {
        Language::Python => {
            let read = parsers.python(source, path);
            (read.comments, read.deepest)
        }
        Language::TypeScript => {
            let read = parsers.typescript(source, path);
            (read.comments, read.deepest)
        }
        Language::Rust => (
            domain::rust::comments(source),
            domain::nesting::in_rust(source),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::markers::{MARKERS, TodoLink};
    use domain::suppressions::Effect;
    use infrastructure::outbound::readers::Readers;

    /// The comments of a source file, by the reader of its language: offset and text.
    fn comments(
        parsers: &dyn Parsers,
        language: Language,
        source: &str,
        path: &str,
    ) -> Vec<(usize, String)> {
        whole(parsers, language, source, path).0
    }

    /// The lines of a source with a marker in a comment, as the reader of `language` finds its comments, and the
    /// markers on them in order
    fn words(language: Language, source: &str, path: &str) -> (Vec<usize>, Vec<&'static str>) {
        let found = in_file(
            path,
            source,
            &comments(&Readers, language, source, path),
            None,
        );
        let lines = found.iter().map(|line| line.number).collect();
        let markers = found
            .into_iter()
            .flat_map(|line| line.positions)
            .map(|i| MARKERS[i])
            .collect();
        (lines, markers)
    }

    #[test]
    fn every_marker_fails_in_a_comment() {
        for marker in MARKERS {
            assert_eq!(
                words(
                    Language::Python,
                    &format!("x = 1\n# {marker}: later\n"),
                    "x.py"
                ),
                (vec![2], vec![marker]),
                "{marker}"
            );
        }
        // One comment, one finding, with every marker in it
        assert_eq!(
            words(Language::Python, "x = 1  # TODO(me) and NOTE\n", "x.py"),
            (vec![1], vec!["TODO", "NOTE"])
        );
    }

    /// The lines of a source, as the reader of `language` finds its comments, with what they hold under `link`:
    /// the line, the references, and the markers that are none, in order
    fn linked(
        language: Language,
        source: &str,
        path: &str,
        link: TodoLink,
    ) -> Vec<(usize, Vec<String>, Vec<&'static str>)> {
        let comments = comments(&Readers, language, source, path);
        in_file(path, source, &comments, Some(link))
            .into_iter()
            .map(|line| {
                let words = line.positions.iter().map(|&at| MARKERS[at]).collect();
                (line.number, line.linked, words)
            })
            .collect()
    }

    fn refs(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn a_python_comment_with_an_issue_is_linked_and_a_string_is_not_read() {
        let source = "\
x = 1  # TODO(#12): split this
s = \"TODO(#13): in a string\"
\"\"\"TODO(#14): in a docstring\"\"\"
# TODO(#15) no colon
# TODO(#16): and FIXME
# TODO(XXX-1): a key where a number is declared
";
        assert_eq!(
            linked(Language::Python, source, "x.py", TodoLink::Number),
            [
                (1, refs(&["#12"]), vec![]),
                (4, refs(&[]), vec!["TODO"]),
                (5, refs(&["#16"]), vec!["FIXME"]),
                (6, refs(&[]), vec!["TODO", "XXX"]),
            ]
        );
        let source = "# TODO(XXX-1): a key\n# TODO(#2): a number where a key is declared\n";
        assert_eq!(
            linked(Language::Python, source, "x.py", TodoLink::Key),
            [(1, refs(&["XXX-1"]), vec![]), (2, refs(&[]), vec!["TODO"])]
        );
    }

    #[test]
    fn a_typescript_comment_with_an_issue_is_linked_and_jsx_text_is_not_read() {
        let source = "\
const a = 1; // TODO(ABC-12): split this
const view = <p>TODO(ABC-13): in text</p>;
/* TODO(ABC-14): a block
   TODO(ABC-15):
   NOTE(ABC-16): not a form */
";
        assert_eq!(
            linked(Language::TypeScript, source, "src/a.tsx", TodoLink::Key),
            [
                (1, refs(&["ABC-12"]), vec![]),
                (3, refs(&["ABC-14"]), vec![]),
                (4, refs(&[]), vec!["TODO"]),
                (5, refs(&[]), vec!["NOTE"]),
            ]
        );
    }

    #[test]
    fn a_rust_comment_with_an_issue_is_linked_and_a_string_is_not_read() {
        let source = "\
pub const S: &str = \"// TODO(#1): in a string\";
/// TODO(#2): in a doc comment
fn f() {} // TODO(#3): after code
/* TODO(#4):
 */
// TODO(#5): and HACK
";
        assert_eq!(
            linked(Language::Rust, source, "src/lib.rs", TodoLink::Number),
            [
                (2, refs(&["#2"]), vec![]),
                (3, refs(&["#3"]), vec![]),
                (4, refs(&[]), vec!["TODO"]),
                (6, refs(&["#5"]), vec!["HACK"]),
            ]
        );
    }

    #[test]
    fn a_marker_outside_a_comment_or_in_another_word_passes() {
        let source = "\
class Status:
    TODO = 1
    \"\"\"TODO in a docstring is a string.\"\"\"
phone = \"XXX-XXXX\"
note = Status.TODO  # todo in lower case, TODOS and NOTES, NOTE_X and XXXL are other words
";
        assert_eq!(words(Language::Python, source, "x.py"), (vec![], vec![]));
    }

    #[test]
    fn comments_after_a_syntax_error_are_read() {
        assert_eq!(
            words(Language::Python, "def f(:\n    pass\n# FIXME\n", "x.py"),
            (vec![3], vec!["FIXME"])
        );
    }

    /// The comments that switch the checker off and the ones that may make it check less, as the reader of `language`
    /// finds the comments of `source`
    fn effects(language: Language, source: &str, path: &str) -> Vec<(String, Effect)> {
        domain::suppressions::in_file(
            language,
            path,
            source,
            &comments(&Readers, language, source, path),
        )
    }

    #[test]
    fn a_comment_that_switches_the_checker_off_is_read_as_a_comment_only() {
        let source = "\
import json
x = json.loads(s)  # type: ignore[no-any-return]
note = \"# type: ignore\"
\"\"\"# pyright: ignore in a docstring\"\"\"
y = 1  # pyright: basic
";
        assert_eq!(
            effects(Language::Python, source, "x.py"),
            [
                (
                    "x.py:2\nx = json.loads(s)  # type: ignore[no-any-return]".to_string(),
                    Effect::Silences
                ),
                ("x.py:5\ny = 1  # pyright: basic".into(), Effect::Weakens),
            ]
        );
        let source = "\
const s = '// @ts-ignore';
// @ts-expect-error: the test passes a number
f(1);
const view = <p>// @ts-nocheck in text</p>;
";
        assert_eq!(
            effects(Language::TypeScript, source, "src/a.tsx"),
            [(
                "src/a.tsx:2\n// @ts-expect-error: the test passes a number".to_string(),
                Effect::Silences
            )]
        );
    }

    #[test]
    fn typescript_comments_are_read_and_jsx_text_and_strings_are_not() {
        let source = "\
const status = 'TODO';
// TODO: one
const view = <p>NOTE in text, // HACK in text</p>;
/* FIXME
   and XXX on the next line */
const done = Status.TODO; // a plain comment
const empty = <div>{/* NOTE in a JSX comment */}</div>;
";
        assert_eq!(
            words(Language::TypeScript, source, "src/a.tsx"),
            (vec![2, 4, 5, 7], vec!["TODO", "FIXME", "XXX", "NOTE"])
        );
    }

    /// How deep a source nests, as the reader of `language` counts it, and the line it first gets there.
    fn depth(language: Language, source: &str, path: &str) -> (usize, usize) {
        let deepest = whole(&Readers, language, source, path).1;
        (deepest.depth, domain::text::line_of(source, deepest.at))
    }

    #[test]
    fn each_reader_counts_the_levels_of_its_language_and_none_in_text() {
        // Python: a bracket and an indented block; a bracket in a string or a comment is none
        let python = "\
x = '(((('  # ((((
def f():
    if x:
        return [(1, {2})]
";
        assert_eq!(depth(Language::Python, python, "a.py"), (5, 4));
        // The braces of an f-string's expression are code, and the brackets of its text are not
        let formatted = "y = f\"(((( { {3: (4)} } ((((\"\n";
        assert_eq!(depth(Language::Python, formatted, "a.py"), (3, 1));
        // TypeScript: the `${` of a template is no bracket, nor is one in a regular expression, a string or JSX text
        let typescript = "\
const s = `(((( ${ {b: [1]} } ((((`;
const r = /\\(\\(\\(/;
const v = <p>((((</p>;
function f() { return g([h(1)]); }
";
        assert_eq!(depth(Language::TypeScript, typescript, "a.tsx"), (4, 4));
        // Rust, by Rotproof's own scanner
        let rust = "fn f() {\n    let s = \"((((\"; // ((((\n    g([1]);\n}\n";
        assert_eq!(depth(Language::Rust, rust, "a.rs"), (3, 3));
    }
}
