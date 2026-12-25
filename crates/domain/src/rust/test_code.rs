//! What of a Rust file is a test: where an item ends, the items under `#[cfg(test)]` blanked out of the code, and
//! the modules a file declares under it.

#[cfg(doc)]
use super::code;
use super::scan::blanked;
use super::{Token, tokens};

/// The end of the item that starts at `start` in the code alone ([`code`]): past the `}` that closes its first `{`, or
/// past the `;` that ends it before any `{`, a `;` inside parentheses or brackets (`[u8; 4]`) not counted. An item left
/// open runs to the end.
///
/// A `{` inside parentheses or brackets, or between the `< >` of generics, is a const argument or a default and no
/// body, as the outline reads it (`rust/outline.rs`): `fn t<const N: usize = { 3 }>() { .. }` ends at its last `}`.
/// The `>` of `->` closes no group.
pub fn item_end(code: &str, start: usize) -> usize {
    let b = code.as_bytes();
    // How deep in the body, in parentheses or brackets, in angle brackets, and in braces that are no body
    let (mut body, mut nested, mut angles, mut value) = (0usize, 0usize, 0usize, 0usize);
    for (i, &c) in b.iter().enumerate().skip(start) {
        if body > 0 {
            match c {
                b'{' => body += 1,
                b'}' => {
                    body -= 1;
                    if body == 0 {
                        return i + 1;
                    }
                }
                _ => {}
            }
            continue;
        }
        if value > 0 {
            match c {
                b'{' => value += 1,
                b'}' => value -= 1,
                _ => {}
            }
            continue;
        }
        match c {
            b'(' | b'[' => nested += 1,
            b')' | b']' => nested = nested.saturating_sub(1),
            b'<' if nested == 0 => angles += 1,
            b'>' if nested == 0 && !(i > start && b[i - 1] == b'-') => {
                angles = angles.saturating_sub(1);
            }
            b';' if nested == 0 => return i + 1,
            b'{' if nested > 0 || angles > 0 => value = 1,
            b'{' => body = 1,
            // A `}` with nothing open closes what holds the item, which ends there
            b'}' => return i + 1,
            _ => {}
        }
    }
    b.len()
}

/// The text a test item is marked with: the one form `rustfmt` writes. `cfg(all(test, ...))` and `cfg(any(test, ...))`
/// are not read as tests.
const CFG_TEST: &str = "#[cfg(test)]";

/// The code alone ([`code`]) with every item under `#[cfg(test)]` blanked with spaces, its line breaks kept (`mod
/// tests { ... }`, a function, a `use`, a `mod tests;`), and the whole of it for a file that starts with
/// `#![cfg(test)]`: what a test compiles and the program does not. The same offsets and lines as `code`.
pub fn without_tests(code: &str) -> String {
    blanked(code, &test_spans(code))
}

/// The byte ranges of the code alone ([`code`]) that are a test: each item under `#[cfg(test)]`, from its attribute to
/// its end, and the whole of a file that starts with `#![cfg(test)]`. What [`without_tests`] blanks.
pub fn test_spans(code: &str) -> Vec<(usize, usize)> {
    if code.contains("#![cfg(test)]") {
        return vec![(0, code.len())];
    }
    code.match_indices(CFG_TEST)
        .map(|(at, _)| (at, item_end(code, at)))
        .collect()
}

/// The names of the modules a file declares without a body under `#[cfg(test)]` (`#[cfg(test)] mod tests;`), whose
/// files are tests.
pub fn test_modules(code: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in code.match_indices(CFG_TEST) {
        let end = item_end(code, at);
        let tokens = tokens(&code[at + CFG_TEST.len()..end]);
        // The depth of each token: a module inside one that has a body is that body's, not this file's
        let mut depth = 0usize;
        let depths: Vec<usize> = tokens
            .iter()
            .map(|(_, token)| {
                match token {
                    Token::Punct('{') => depth += 1,
                    Token::Punct('}') => depth = depth.saturating_sub(1),
                    _ => {}
                }
                depth
            })
            .collect();
        for (i, window) in tokens.windows(3).enumerate() {
            if let [
                (_, Token::Word(keyword)),
                (_, Token::Word(name)),
                (_, Token::Punct(';')),
            ] = window
                && keyword == "mod"
                && depths[i] == 0
            {
                found.push(name.clone());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rust::code;

    #[test]
    fn an_item_ends_at_its_closing_brace_or_its_semicolon_but_not_one_inside_brackets() {
        let source = "#[cfg(test)] fn f(a: [u8; 2]) -> [u8; 4] { [0; 4] } fn g() {}";
        let end = item_end(source, 0);
        assert_eq!(
            &source[..end],
            "#[cfg(test)] fn f(a: [u8; 2]) -> [u8; 4] { [0; 4] }"
        );
        let source = "#[cfg(test)] use std::fs; fn g() {}";
        assert_eq!(&source[..item_end(source, 0)], "#[cfg(test)] use std::fs;");
        let source = "#[cfg(test)] struct S { a: [u8; 2] }\nstruct T;";
        assert_eq!(
            &source[..item_end(source, 0)],
            "#[cfg(test)] struct S { a: [u8; 2] }"
        );
        // One left open runs to the end
        assert_eq!(item_end("fn f() {", 0), 8);
    }

    #[test]
    fn a_brace_among_the_generics_or_the_parameters_of_an_item_is_not_its_body() {
        for item in [
            // A default and an argument of a const parameter
            "#[cfg(test)] fn t<const N: usize = { 3 }>() { std::fs::read(\"x\"); }",
            "#[cfg(test)] impl A<{ 1 + 2 }> for B { fn f() { g(); } }",
            "#[cfg(test)] fn t(a: A<{ N }>) -> A<{ N }> { a }",
            // The `>` of an arrow closes no group
            "#[cfg(test)] fn t<F: Fn() -> u8>(f: F) { f(); }",
            // A value with braces before the `;` that ends the item
            "#[cfg(test)] static A: usize = if 1 < 2 { 3 } else { 4 };",
        ] {
            let source = format!("{item} fn after() {{}}");
            assert_eq!(&source[..item_end(&source, 0)], item);
        }
        // The item under `#[cfg(test)]` is blanked whole, so what it does is no code of the program
        let source = "#[cfg(test)]\nfn t<const N: usize = { 3 }>() {\n    std::fs::read(\"x\");\n}\nfn kept() {}\n";
        let blanked = without_tests(&code(source));
        assert!(!blanked.contains("fs"), "{blanked}");
        assert!(blanked.contains("fn kept() {}"), "{blanked}");
    }

    #[test]
    fn the_items_under_cfg_test_are_blanked_with_the_lines_kept() {
        let source = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n#[cfg(test)]\nuse x::y;\nfn b() {}\n";
        let blanked = without_tests(&code(source));
        assert_eq!(blanked.len(), source.len());
        assert_eq!(blanked.lines().count(), source.lines().count());
        assert!(blanked.contains("fn a() {}") && blanked.contains("fn b() {}"));
        assert!(
            !blanked.contains("tests") && !blanked.contains("x::y") && !blanked.contains("cfg")
        );
        // A file that is a test as a whole, and a `cfg` that is not the one form
        assert!(
            without_tests(&code("#![cfg(test)]\nfn a() {}\n"))
                .trim()
                .is_empty()
        );
        let other = "#[cfg(not(test))]\nfn a() {}\n#[cfg(any(test, unix))]\nfn b() {}\n";
        assert_eq!(without_tests(&code(other)), other);
        // In a string or a comment it is nothing
        let text = "// #[cfg(test)]\nfn a() { let _ = \"#[cfg(test)]\"; }\n";
        assert_eq!(without_tests(&code(text)), code(text));
    }

    #[test]
    fn the_spans_of_the_tests_are_what_without_tests_blanks() {
        let source = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\nfn b() {}\n";
        let code = code(source);
        let spans = test_spans(&code);
        assert_eq!(spans.len(), 1);
        assert_eq!(
            &source[spans[0].0..spans[0].1],
            "#[cfg(test)]\nmod tests {\n    fn t() {}\n}"
        );
        assert_eq!(test_spans("#![cfg(test)]\nfn a() {}\n"), [(0, 24)]);
        assert!(test_spans("fn a() {}\n").is_empty());
    }

    #[test]
    fn the_modules_declared_under_cfg_test_without_a_body_are_named() {
        let source = "\
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod more_tests;
#[cfg(test)]
mod inline { mod inner; }
mod real;
#[cfg(test)]
use x::y;
";
        // An inline one has no file of its own, and a module that is not under `cfg(test)` is code
        assert_eq!(test_modules(&code(source)), ["tests", "more_tests"]);
    }
}
