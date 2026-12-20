//! The check of HTML written as a string: no code of a TypeScript project puts a string into the page as HTML.
//!
//! - React escapes what an element holds, and the DOM does when text is set as text. A string put in as HTML is
//!   parsed, and runs whatever it holds; whether it was cleaned first cannot be read from the code, so each of the
//!   forms fails where it is written.
//! - **What counts:** an attribute in [`ATTRIBUTES`], as an attribute of a JSX element and as a key of an object (the
//!   props of `createElement`, an object spread into an element); an assignment to a property in [`ASSIGNED`]
//!   (`el.innerHTML = x`, `+=` and a destructuring too); a call of a method in [`CALLED`]
//!   (`el.insertAdjacentHTML(...)`), or in [`CALLED_WITH`] with the literal string it names as the first argument
//!   (`el.setAttribute("srcdoc", x)`); and a use of the global `document`'s functions in [`DOCUMENT`].
//! - **What does not:** `setHTML`, which cleans the string as it parses it, and `DOMParser`, whose document runs
//!   nothing until its nodes are put into the page, and which reads XML and SVG as often as it reads HTML. jQuery's
//!   `.html(x)` is not seen either: `html` is a method of many other libraries, so its name alone tells nothing. The
//!   document of an `iframe` (`srcDoc`) counts whatever its `sandbox` says: without one it runs as the page does, and
//!   what a `sandbox` allows is not judged.
//! - **The one place:** a project that must write such a string names one file for it, `raw_html` in the
//!   declaration, and approves that file as it is (`rotproof approve`, with how the string is cleaned as the
//!   reason). The approval is keyed by the file and the hash of its text ([`key`]), so any change to the file
//!   leaves it unapproved and the entry matching nothing: what cleans the string sits beside what writes it, and
//!   a line taken out there is seen. Every other file fails as before, and so does the place until it is
//!   approved. It is one path and no list: whether a string is safe is read in one file. The baseline does not
//!   freeze it.
//! - **How it is seen:** by the name alone, as the type of what holds the property is not read: an object of the
//!   project's own with a property called `innerHTML` fails as an element does. `document` is the global, by the
//!   scopes of the file ([`crate::code::Use`]): a parameter called `document` is not. A property named with a literal
//!   (`el["innerHTML"]`) is the property; a name built at run time is not seen, an attribute or a command named by
//!   anything but a literal string is not, and neither is what a package does inside.

use crate::code::Use;
use crate::declaration::DECLARATION;
use crate::follows::content_hash;
use crate::forbidden::{Forbidden, Rule};
use crate::layers::Language;
use crate::text::line_text;

/// React's attribute that sets an element's HTML from a string.
pub const REACT: &str = "dangerouslySetInnerHTML";

/// The attributes of a JSX element that take a string as HTML: React's, and the document of an `iframe`, as React
/// spells it and as HTML does.
pub const ATTRIBUTES: [&str; 3] = [REACT, "srcDoc", "srcdoc"];

/// The properties whose assignment parses the string as HTML: those of an element, and the document of an `iframe`.
pub const ASSIGNED: [&str; 3] = ["innerHTML", "outerHTML", "srcdoc"];

/// The methods that parse a string as HTML with nothing taken out: of an element or a shadow root
/// (`insertAdjacentHTML`, `setHTMLUnsafe`), of a range, whose fragment runs its scripts once it is in the page
/// (`createContextualFragment`), and of `Document` (`parseHTMLUnsafe`).
pub const CALLED: [&str; 4] = [
    "insertAdjacentHTML",
    "setHTMLUnsafe",
    "createContextualFragment",
    "parseHTMLUnsafe",
];

/// The methods that parse a string as HTML when their first argument names what they write, each with that name:
/// the attribute of an element that is the document of an `iframe` (`setAttribute("srcdoc", x)`), and the editing
/// command that puts HTML where the selection is (`execCommand("insertHTML", false, x)`). The name is matched with
/// no regard to ASCII case, as an HTML document folds the name of an attribute and of a command to lower case.
pub const CALLED_WITH: [(&str, &str); 2] =
    [("setAttribute", "srcdoc"), ("execCommand", "insertHTML")];

/// The functions of the global `document` that write a string into the page as HTML.
pub const DOCUMENT: [&str; 2] = ["document.write", "document.writeln"];

const GUIDE_TEXT: &str = include_str!("../../../project/rotproof/raw-html.md.in");

/// What the guide says of this rule in the section on the layers, for a project in `language`: nothing where the
/// language has none of the forms.
pub fn guide(language: Language) -> &'static str {
    match language {
        Language::TypeScript => GUIDE_TEXT,
        Language::Python | Language::Rust => "",
    }
}

/// What starts the key an approval of the one place is kept under, before the hash of the file.
pub const KEY: &str = "raw-html:";

/// The heading a string written as HTML is printed under.
pub fn heading() -> String {
    format!(
        "no code writes a string into the page as HTML (build the elements, whose text is escaped: a string put in \
         as HTML runs whatever it holds; a project that must write one names the one file that does as raw_html in \
         {DECLARATION}, where the string is cleaned first, and approves that file as it is)"
    )
}

/// The key an approval of the one place is kept under, when the text of the file is `source`: any change to the
/// file is another key, as a key of `follows` is pinned ([`content_hash`]).
pub fn key(source: &str) -> String {
    format!("{KEY}{}", content_hash(source))
}

/// The one place, the file at `path` whose text is `source` and which writes HTML in `found`, as what an approval
/// keeps: it fails until the file is approved as it is now.
pub fn place(path: &str, source: &str, found: &[(usize, String)]) -> Forbidden {
    let key = key(source);
    let lines: Vec<String> = found
        .iter()
        .map(|(line, what)| format!("{line}: {what}"))
        .collect();
    Forbidden {
        file: path.to_string(),
        detail: format!(
            "{path}: the one file that writes HTML as a string (raw_html in {DECLARATION}) is not approved as it is \
             now ({}). Read how each string is cleaned before it is written, let the user decide, and run \
             `rotproof approve {path} {key} --reason \"<how the string is cleaned>\"`",
            lines.join(", ")
        ),
        import: key,
        rule: Rule::RawHtml,
    }
}

/// The finding for a declaration that names `path`, when the check read no such file: it is no code of a layer, or
/// is a test.
pub fn not_read(path: &str) -> String {
    format!(
        "{DECLARATION}: raw_html names {path}, which is no code of a layer that the check reads: name one file of a \
         layer, from the root, or take raw_html out"
    )
}

/// The finding for a declaration that names `path`, when the file writes no HTML: the field says what is not so.
pub fn writes_none(path: &str) -> String {
    format!(
        "{DECLARATION}: raw_html names {path}, which writes no string as HTML: take raw_html out"
    )
}

/// The finding for a declaration that names a place in a project whose language has none of the forms.
pub fn not_typescript() -> String {
    format!("{DECLARATION}: raw_html is read in a typescript project only: take it out")
}

/// The finding for an approval of the one place that matches nothing, in the approvals file `approvals`: the
/// file `from` changed since, or is no longer the place.
pub fn stale(approvals: &str, from: &str, import: &str) -> String {
    format!(
        "{approvals}: approved, but {from} is no longer the file that was approved ({import}): it changed, or \
         raw_html in {DECLARATION} no longer names it. Run `rotproof approve --prune`, then read what changed and \
         approve the file as it is now"
    )
}

/// How a file writes the name of a property, for the reader that walks the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// The attribute of a JSX element (`<div name={x} />`)
    Attribute,
    /// The key of an object (`{ name: x }`)
    Key,
    /// The property an assignment writes (`a.name = x`)
    Assigned,
    /// The method a call calls (`a.name(x)`)
    Called,
}

/// What a finding names when a file writes `name` as `form`, if that puts a string in as HTML.
pub fn written(form: Form, name: &str) -> Option<String> {
    match form {
        Form::Attribute | Form::Key => ATTRIBUTES.contains(&name).then(|| name.to_string()),
        Form::Assigned => ASSIGNED.contains(&name).then(|| format!("{name} =")),
        Form::Called => CALLED.contains(&name).then(|| format!("{name}()")),
    }
}

/// What a finding names when a file calls the method `method` with the literal string `first` as its first argument,
/// if that puts a string in as HTML ([`CALLED_WITH`]).
pub fn called_with(method: &str, first: &str) -> Option<String> {
    CALLED_WITH
        .iter()
        .find(|(name, argument)| *name == method && argument.eq_ignore_ascii_case(first))
        .map(|(name, argument)| format!("{name}(\"{argument}\")"))
}

/// Every use of the functions of the global `document` in [`DOCUMENT`], called or taken as a value: the line, and the
/// function.
pub fn in_uses(uses: &[Use]) -> Vec<(usize, String)> {
    uses.iter()
        .filter_map(|used| {
            let function = DOCUMENT.iter().find(|function| {
                used.name
                    .strip_prefix(**function)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })?;
            Some((used.line, function.to_string()))
        })
        .collect()
}

/// Everything a TypeScript file writes as HTML, from what its reader found by form (`written`) and from its `uses`, in
/// the order of the lines. Two findings of one line that say the same are one.
pub fn in_typescript(written: &[(usize, String)], uses: &[Use]) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = written.iter().cloned().chain(in_uses(uses)).collect();
    found.sort();
    found.dedup();
    found
}

/// One finding: the file at `path`, whose text is `source`, writes HTML through `what` on `line`.
pub fn finding(path: &str, source: &str, line: usize, what: &str) -> String {
    let text = line_text(source, line);
    format!("{path}:{line}: {what}\n{text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_form_counts_only_its_own_names() {
        assert_eq!(written(Form::Attribute, REACT).as_deref(), Some(REACT));
        assert_eq!(written(Form::Key, REACT).as_deref(), Some(REACT));
        assert_eq!(
            written(Form::Assigned, "innerHTML").as_deref(),
            Some("innerHTML =")
        );
        assert_eq!(
            written(Form::Called, "insertAdjacentHTML").as_deref(),
            Some("insertAdjacentHTML()")
        );
        // A key or an attribute called `innerHTML` assigns nothing, and `textContent` is text
        for (form, name) in [
            (Form::Key, "innerHTML"),
            (Form::Attribute, "innerHTML"),
            (Form::Assigned, "textContent"),
            (Form::Assigned, REACT),
            (Form::Called, "innerHTML"),
            (Form::Called, "insertAdjacentText"),
            (Form::Called, "setHTML"),
            (Form::Called, "parseFromString"),
            (Form::Assigned, "srcDoc"),
            (Form::Attribute, "src"),
        ] {
            assert_eq!(written(form, name), None, "{form:?} {name}");
        }
    }

    #[test]
    fn a_method_counts_only_with_its_argument_in_any_ascii_case() {
        assert_eq!(
            called_with("setAttribute", "srcdoc").as_deref(),
            Some("setAttribute(\"srcdoc\")")
        );
        assert_eq!(
            called_with("setAttribute", "srcDoc").as_deref(),
            Some("setAttribute(\"srcdoc\")")
        );
        assert_eq!(
            called_with("execCommand", "inserthtml").as_deref(),
            Some("execCommand(\"insertHTML\")")
        );
        // Another attribute or command writes no HTML, and the method's name is matched as it is written
        for (method, first) in [
            ("setAttribute", "src"),
            ("setAttribute", "srcdoc "),
            ("execCommand", "insertText"),
            ("execCommand", "srcdoc"),
            ("setattribute", "srcdoc"),
            ("getAttribute", "srcdoc"),
            ("removeAttribute", "srcdoc"),
        ] {
            assert_eq!(called_with(method, first), None, "{method} {first}");
        }
    }

    #[test]
    fn a_finding_names_the_line_and_shows_it() {
        assert_eq!(
            finding("src/ui/a.tsx", "a\n  el.innerHTML = x;\n", 2, "innerHTML ="),
            "src/ui/a.tsx:2: innerHTML =\nel.innerHTML = x;"
        );
    }
}
