//! The check of HTML written as a string, read from the tree: the code of every layer and the entry file of a
//! TypeScript project, read by its reader and judged by the rules in `domain`.

use std::io;

use crate::tree::{entry_files, program_files, read_code};
use domain::declaration::Declared;
use domain::direction::Forbidden;
use domain::layers::{Language, table};
use domain::raw_html::{finding, in_typescript, not_read, not_typescript, place, writes_none};
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// What the check cannot read is named as, in the finding of a file that is no UTF-8.
const WHAT: &str = "HTML written as a string";

/// What the check found.
#[derive(Debug, Default)]
pub struct RawHtml {
    /// What fails whatever is approved: a string written as HTML outside the one place, a declaration that names no
    /// such place, and a file that could not be read
    pub problems: Vec<String>,
    /// The one place, when it writes HTML: it passes once an approval holds its key, as a forbidden import does
    pub forbidden: Vec<Forbidden>,
}

/// Every place the project of `declared` puts a string into the page as HTML. An error is a directory that could not
/// be walked.
pub fn problems(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
) -> io::Result<RawHtml> {
    let mut found = RawHtml::default();
    let Some(layout) = &declared.layout else {
        // A repository of records only has no code to read
        return Ok(found);
    };
    let named = declared.declaration.raw_html.as_deref();
    if layout.language != Language::TypeScript {
        // The forms are those of the DOM and of React
        found.problems.extend(named.map(|_| not_typescript()));
        return Ok(found);
    }
    let mut files = Vec::new();
    // A test is no code of a layer, as in the check of the environment: `program_files` says which files those are
    for layer in declared
        .places
        .iter()
        .filter(|p| p.is_layer() && !declared.is_absent(p))
    {
        files.extend(program_files(
            tree,
            layout,
            layer,
            WHAT,
            &mut found.problems,
        )?);
    }
    for (path, _) in entry_files(tree, &declared.entries(&table())) {
        if let Some(source) = read_code(tree, &path, WHAT, &mut found.problems)? {
            files.push((path, source));
        }
    }
    // In the byte order of the path, as every check that finds file by file lists what it finds
    files.sort();
    let mut seen = false;
    for (path, source) in files {
        let read = parsers.typescript(&source, &path);
        let written = in_typescript(&read.raw_html, &read.uses);
        if named == Some(path.as_str()) {
            seen = true;
            if written.is_empty() {
                found.problems.push(writes_none(&path));
            } else {
                found.forbidden.push(place(&path, &source, &written));
            }
            continue;
        }
        found.problems.extend(
            written
                .into_iter()
                .map(|(line, what)| finding(&path, &source, line, &what)),
        );
    }
    if let Some(path) = named
        && !seen
    {
        found.problems.push(not_read(path));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::raw_html::key;
    use infrastructure::outbound::readers::Readers;

    fn typescript(source: &str) -> Vec<(usize, String)> {
        let read = Readers.typescript(source, "src/ui/a.tsx");
        in_typescript(&read.raw_html, &read.uses)
    }

    const RAW: &str = "export const Raw = (p: { html: string }) => <div dangerouslySetInnerHTML={{ __html: p.html }} />;\n";

    /// What the check finds in a TypeScript project whose declaration ends with `more`, and that holds `files`.
    fn checked(more: &str, files: &[(&str, &str)]) -> RawHtml {
        let declaration = format!(
            "stack = \"typescript\"\nui_design = \"atomic\"\nareas = [\"a\"]\nabsent = []\n{more}"
        );
        let mut all = vec![(".config/rotproof.toml", declaration.as_str())];
        all.extend_from_slice(files);
        let tree = Fake::new(&all);
        let declared = crate::structure::problems(&tree)
            .unwrap()
            .declared
            .expect("the declaration is read");
        problems(&tree, &Readers, &declared).unwrap()
    }

    #[test]
    fn the_forms_and_the_functions_of_the_document_come_in_the_order_of_the_lines() {
        let source = "\
document.write(text);
el.innerHTML = text;
window.document.writeln(text);
const w = document.write;
const x = <b dangerouslySetInnerHTML={html} />;
";
        assert_eq!(
            typescript(source),
            [
                (1, "document.write".to_string()),
                (2, "innerHTML =".into()),
                (3, "document.writeln".into()),
                (4, "document.write".into()),
                (5, "dangerouslySetInnerHTML".into()),
            ]
        );
    }

    #[test]
    fn the_document_of_an_iframe_and_the_parsers_that_clean_nothing_are_found() {
        let source = "\
const a = <iframe srcDoc={html} sandbox=\"\" />;
frame.srcdoc = html;
el.setHTMLUnsafe(html);
root.append(range.createContextualFragment(html));
const d = Document.parseHTMLUnsafe(html);
";
        assert_eq!(
            typescript(source),
            [
                (1, "srcDoc".to_string()),
                (2, "srcdoc =".into()),
                (3, "setHTMLUnsafe()".into()),
                (4, "createContextualFragment()".into()),
                (5, "parseHTMLUnsafe()".into()),
            ]
        );
    }

    #[test]
    fn a_document_of_the_file_and_another_write_pass() {
        let source = "\
el.setHTML(html);
const parsed = new DOMParser().parseFromString(xml, 'text/xml');
const s = <iframe src={url} />;
function f(document: Doc) { document.write(text); }
stream.write(text);
const t = document.title;
";
        assert_eq!(typescript(source), []);
    }

    #[test]
    fn with_no_place_named_every_file_fails_and_nothing_can_be_approved() {
        let found = checked(
            "",
            &[
                ("src/ui/atoms/Raw.tsx", RAW),
                ("src/infrastructure/dom.ts", "el.innerHTML = text;\n"),
                ("src/ui/atoms/Raw.test.tsx", RAW),
            ],
        );
        assert_eq!(found.problems.len(), 2, "{:?}", found.problems);
        assert!(found.problems[1].starts_with("src/ui/atoms/Raw.tsx:1: dangerouslySetInnerHTML\n"));
        assert!(found.problems[0].starts_with("src/infrastructure/dom.ts:1: innerHTML =\n"));
        assert!(found.forbidden.is_empty());
    }

    #[test]
    fn the_place_is_what_an_approval_keeps_and_every_other_file_fails_still() {
        let found = checked(
            "raw_html = \"src/ui/atoms/Raw.tsx\"\n",
            &[
                ("src/ui/atoms/Raw.tsx", RAW),
                ("src/infrastructure/dom.ts", "el.innerHTML = text;\n"),
            ],
        );
        assert_eq!(found.problems.len(), 1, "{:?}", found.problems);
        assert!(found.problems[0].starts_with("src/infrastructure/dom.ts:1: innerHTML =\n"));
        assert_eq!(found.forbidden.len(), 1);
        let place = &found.forbidden[0];
        assert_eq!(place.file, "src/ui/atoms/Raw.tsx");
        assert_eq!(place.import, key(RAW));
        assert!(place.detail.contains("(1: dangerouslySetInnerHTML)"));
        assert!(place.detail.contains(&format!(
            "`rotproof approve src/ui/atoms/Raw.tsx {} --reason",
            key(RAW)
        )));
    }

    #[test]
    fn a_change_to_the_place_is_another_key() {
        let cleaned = RAW.replace("p.html", "clean(p.html)");
        let key_of = |source: &str| {
            checked(
                "raw_html = \"src/ui/atoms/Raw.tsx\"\n",
                &[("src/ui/atoms/Raw.tsx", source)],
            )
            .forbidden[0]
                .import
                .clone()
        };
        assert_ne!(key_of(RAW), key_of(&cleaned));
        // A checkout with CRLF is the same file
        assert_eq!(key_of(RAW), key_of(&RAW.replace('\n', "\r\n")));
    }

    #[test]
    fn a_place_that_is_not_read_or_writes_no_html_fails() {
        let named = "raw_html = \"src/ui/atoms/Raw.tsx\"\n";
        let missing = checked(
            named,
            &[("src/ui/atoms/Other.tsx", "export const a = 1;\n")],
        );
        assert_eq!(missing.problems, [not_read("src/ui/atoms/Raw.tsx")]);
        let clean = checked(named, &[("src/ui/atoms/Raw.tsx", "export const a = 1;\n")]);
        assert_eq!(clean.problems, [writes_none("src/ui/atoms/Raw.tsx")]);
        // A test is no code of a layer, so it is no place
        let test = checked(
            "raw_html = \"src/ui/atoms/Raw.test.tsx\"\n",
            &[("src/ui/atoms/Raw.test.tsx", RAW)],
        );
        assert_eq!(test.problems, [not_read("src/ui/atoms/Raw.test.tsx")]);
        assert!(test.forbidden.is_empty());
    }
}
