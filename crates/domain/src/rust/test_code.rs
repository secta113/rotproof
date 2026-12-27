//! What of a Rust file is a test: where what `#[cfg(test)]` is written on ends, which is blanked out of the code, and
//! the modules a file declares under it.
//!
//! The rule: "Tests" in SPECIFICATION.md.

#[cfg(doc)]
use super::code;
use super::scan::{blanked, end_of, past_group, past_qualifiers, punct, word};
use super::{Token, is_arrow, scan, tokens};

/// What a test is marked with: the one form `rustfmt` writes.
const CFG_TEST: &str = "#[cfg(test)]";

/// What marks a file, or a module with a body, as a test from inside it.
const INNER_CFG_TEST: &str = "#![cfg(test)]";

/// The code alone ([`code`]) with every test in it ([`test_spans`]) blanked with spaces, its line breaks kept: the
/// same offsets and lines as `code`, without what a test compiles and the program does not.
pub fn without_tests(code: &str) -> String {
    blanked(code, &test_spans(code))
}

/// The byte ranges of the code alone ([`code`]) that are a test, in the order they start: what each `#[cfg(test)]` is
/// written on, from the attribute to its end, what the braces around a `#![cfg(test)]` hold, or the whole of a file
/// that has one outside any braces. What [`without_tests`] blanks.
pub fn test_spans(code: &str) -> Vec<(usize, usize)> {
    // Asked of every file, and most hold neither
    if !code.contains(CFG_TEST) && !code.contains(INNER_CFG_TEST) {
        return Vec::new();
    }
    let read = Read::of(code);
    let mut found = Vec::new();
    for (at, _) in code.match_indices(INNER_CFG_TEST) {
        let Some(open) = read.opener[read.index(at)] else {
            return vec![(0, code.len())];
        };
        let close = read.tokens.get(read.closer[open]);
        found.push((
            end_of(&read.tokens[open]),
            close.map_or(code.len(), |(at, _)| *at),
        ));
    }
    for (at, _) in code.match_indices(CFG_TEST) {
        let last = read.end(read.index(at)) - 1;
        found.push((at, end_of(&read.tokens[last])));
    }
    found.sort_unstable();
    found
}

/// The end of the item that starts at `start` in the code alone ([`code`]), where one under `#[cfg(test)]` would end.
pub fn item_end(code: &str, start: usize) -> usize {
    let read = Read::of(code);
    let i = read.index(start);
    if i == read.tokens.len() {
        return code.len();
    }
    end_of(&read.tokens[read.end(i) - 1])
}

/// The names of the modules a file declares without a body under `#[cfg(test)]` (`#[cfg(test)] mod tests;`), whose
/// files are tests: those outside any braces, as the file of one inside another module is not looked for.
pub fn test_modules(code: &str) -> Vec<String> {
    if !code.contains(CFG_TEST) {
        return Vec::new();
    }
    let read = Read::of(code);
    let tokens = &read.tokens;
    code.match_indices(CFG_TEST)
        .map(|(at, _)| read.index(at))
        .filter(|&i| read.opener[i].is_none())
        .map(|i| past_qualifiers(tokens, read.past_attributes(i)))
        .filter(|&i| word(tokens, i) == Some("mod") && punct(tokens, i + 2, ';'))
        .filter_map(|i| word(tokens, i + 1).map(str::to_string))
        .collect()
}

/// The code alone as tokens, each with the brackets around it.
struct Read {
    tokens: Vec<(usize, Token)>,
    /// The token of the innermost `(`, `[` or `{` around each token, and `None` outside any
    opener: Vec<Option<usize>>,
    /// For each token that opens a bracket, the one that closes it: the number of the tokens when none does
    closer: Vec<usize>,
}

impl Read {
    fn of(code: &str) -> Self {
        let tokens = tokens(code);
        let mut open: Vec<usize> = Vec::new();
        let mut opener = Vec::with_capacity(tokens.len());
        let mut closer = vec![tokens.len(); tokens.len()];
        for (i, (_, token)) in tokens.iter().enumerate() {
            if matches!(token, Token::Punct(')' | ']' | '}'))
                && let Some(opened) = open.pop()
            {
                closer[opened] = i;
            }
            opener.push(open.last().copied());
            if matches!(token, Token::Punct('(' | '[' | '{')) {
                open.push(i);
            }
        }
        Read {
            tokens,
            opener,
            closer,
        }
    }

    /// The token at the offset `at`, where one starts.
    fn index(&self, at: usize) -> usize {
        self.tokens.partition_point(|(start, _)| *start < at)
    }

    fn past_attributes(&self, mut i: usize) -> usize {
        while punct(&self.tokens, i, '#') && punct(&self.tokens, i + 1, '[') {
            i = past_group(&self.tokens, i + 1);
        }
        i
    }

    /// The index after what the attribute at token `i` is written on: an item, a statement, or one of a list (a field,
    /// a variant, a parameter, an arm of a `match`). The bracket that closes what holds it is no part of it. What
    /// cannot be told ends early rather than late: code of a test read as the program's fails and is seen, and code of
    /// the program taken for a test passes unread.
    fn end(&self, i: usize) -> usize {
        let hi = self.opener[i].map_or(self.tokens.len(), |open| self.closer[open]);
        let from = self.past_attributes(i);
        // A field of a tuple struct starts with its type, so with a `fn` or an `unsafe` that is no item
        let listed = self.opener[i].is_some_and(|open| !punct(&self.tokens, open, '{'));
        if listed {
            self.element(from, hi)
        } else {
            self.item(from, hi)
        }
        .min(hi)
    }

    /// The index after the item, the statement, the field, the variant or the arm that starts at token `i`, before
    /// token `hi`.
    fn item(&self, i: usize, hi: usize) -> usize {
        let tokens = &self.tokens;
        // The label of a loop
        let labelled = punct(tokens, i, '\'') && punct(tokens, i + 2, ':');
        let i = past_qualifiers(tokens, if labelled { i + 3 } else { i });
        let braced = punct(tokens, i + 1, '{');
        match word(tokens, i) {
            Some("const" | "move") if braced => past_group(tokens, i + 1),
            Some("const" | "static" | "let" | "type" | "use" | "extern") => {
                scan::item_end(tokens, i, hi, false)
            }
            Some("fn" | "struct" | "enum" | "mod" | "impl" | "trait") => {
                scan::item_end(tokens, i, hi, true)
            }
            // A field may have the name `union`
            Some("union") if word(tokens, i + 1).is_some() => scan::item_end(tokens, i, hi, true),
            Some("macro_rules") if punct(tokens, i + 1, '!') => scan::item_end(tokens, i, hi, true),
            Some("match" | "for" | "while" | "loop") => self.block(i, hi),
            Some("if") => {
                let mut end = self.block(i, hi);
                while word(tokens, end) == Some("else") {
                    end = self.block(end + 1, hi);
                }
                end
            }
            None if punct(tokens, i, '{') => past_group(tokens, i),
            _ => self
                .call_with_braces(i)
                .unwrap_or_else(|| self.element(i, hi)),
        }
    }

    /// The index after the call of a macro with braces whose path starts at token `i` (`thread_local! { .. }`), which
    /// ends with them as an item and as a statement: `None` for anything else.
    fn call_with_braces(&self, mut i: usize) -> Option<usize> {
        let tokens = &self.tokens;
        while word(tokens, i).is_some() && matches!(tokens.get(i + 1), Some((_, Token::PathSep))) {
            i += 2;
        }
        (word(tokens, i).is_some() && punct(tokens, i + 1, '!') && punct(tokens, i + 2, '{'))
            .then(|| past_group(tokens, i + 2))
    }

    /// The index after the block of the expression that starts at token `i` (`match a { .. }`), before token `hi`.
    fn block(&self, mut i: usize, hi: usize) -> usize {
        while i < hi {
            match self.tokens[i].1 {
                Token::Punct('{') => return past_group(&self.tokens, i),
                Token::Punct('(' | '[') => i = past_group(&self.tokens, i),
                _ => i += 1,
            }
        }
        hi
    }

    /// The index after the one of a list that starts at token `i`: past the `,` that ends it, or at token `hi`, which
    /// closes the list. An arm of a `match` ends with the braces that are the whole of it, as it needs no `,` after
    /// them, and a statement that starts as a field does (`a.b();`) with its `;`.
    fn element(&self, mut i: usize, hi: usize) -> usize {
        let tokens = &self.tokens;
        let mut angles = 0usize;
        // The token after the `=>` of an arm, and the end of the last braces after it
        let mut arm: Option<usize> = None;
        let mut braces: Option<usize> = None;
        while i < hi {
            let (at, token) = &tokens[i];
            match token {
                Token::Punct(open @ ('(' | '[' | '{')) => {
                    let end = past_group(tokens, i);
                    if *open == '{' && arm == Some(i) {
                        return if punct(tokens, end, ',') {
                            end + 1
                        } else {
                            end
                        };
                    }
                    if *open == '{' && arm.is_some() {
                        braces = Some(end);
                    }
                    i = end;
                    continue;
                }
                Token::Punct(',') if angles == 0 => return i + 1,
                Token::Punct(';') => return i + 1,
                Token::Punct('=') if tokens.get(i + 1) == Some(&(at + 1, Token::Punct('>'))) => {
                    // The next arm: this one ended with its braces, with no `,` after them
                    if arm.is_some() {
                        return braces.unwrap_or(i);
                    }
                    // Generics do not go on past an arrow, and a guard may compare (`n if n < 3`)
                    angles = 0;
                    arm = Some(i + 2);
                    i += 2;
                    continue;
                }
                Token::Punct('<') if self.opens_generics(i) => angles += 1,
                Token::Punct('>') if !is_arrow(tokens, i) => {
                    // The end of the generics that a parameter of a type is one of
                    if angles == 0 && self.joined(i) && word(tokens, i - 1).is_some() {
                        return i;
                    }
                    angles = angles.saturating_sub(1);
                }
                _ => {}
            }
            i += 1;
        }
        hi
    }

    /// Whether token `i` is written right after the one before it, with no space.
    fn joined(&self, i: usize) -> bool {
        i > 0 && end_of(&self.tokens[i - 1]) == self.tokens[i].0
    }

    /// Whether the `<` at token `i` opens generics where it may also compare: `rustfmt` writes the first right after a
    /// name or a `::` (`Vec<u8>`, `f::<u8>`), and the second between spaces.
    fn opens_generics(&self, i: usize) -> bool {
        self.joined(i) && matches!(self.tokens[i - 1].1, Token::Word(_) | Token::PathSep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rust::code;

    /// What of `source` is a test, each as it is written.
    fn marked(source: &str) -> Vec<&str> {
        test_spans(&code(source))
            .into_iter()
            .map(|(start, end)| &source[start..end])
            .collect()
    }

    #[test]
    fn an_item_ends_at_its_closing_brace_or_its_semicolon_but_not_one_inside_brackets() {
        for item in [
            "#[cfg(test)] fn f(a: [u8; 2]) -> [u8; 4] { [0; 4] }",
            "#[cfg(test)] use std::fs;",
            "#[cfg(test)] use std::{fs, io};",
            "#[cfg(test)] struct S { a: [u8; 2] }",
            "#[cfg(test)] struct S(u8, [u8; 2]);",
            "#[cfg(test)] pub(crate) const unsafe extern \"C\" fn f() {}",
            "#[cfg(test)] unsafe extern \"C\" { fn f(); }",
            "#[cfg(test)] extern crate alloc;",
            "#[cfg(test)] #[derive(Debug)] enum E { A, B(u8) }",
            "#[cfg(test)] impl<T> A for B<T> where T: C, u8: D { fn f() {} }",
            "#[cfg(test)] union U { a: u8 }",
            "#[cfg(test)] macro_rules! m { () => {}; }",
            "#[cfg(test)] macro_rules! m ( () => {} );",
            "#[cfg(test)] std::thread_local! { static A: u8 = 1; }",
            "#[cfg(test)] m!(a, b);",
        ] {
            let source = format!("{item} fn after() {{}}");
            assert_eq!(marked(&source), [item]);
        }
        // One left open runs to the end
        assert_eq!(marked("#[cfg(test)] fn f() {"), ["#[cfg(test)] fn f() {"]);
        // The end of an item with no attribute is the same, from its first word or the space before it
        let source = "fn a() {}\npub trait T<const N: usize = { 3 }> { fn f(); }\ntype B = [u8; 2];\nfn c() {}\n";
        let ends = |item: &str, after: &str| {
            assert_eq!(
                item_end(source, source.find(item).unwrap()),
                source.find(after).unwrap()
            );
        };
        ends("pub trait", "\ntype");
        ends("\npub trait", "\ntype");
        ends("type B", "\nfn c");
        assert_eq!(item_end(source, source.len()), source.len());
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
        ] {
            let source = format!("{item} fn after() {{}}");
            assert_eq!(marked(&source), [item]);
        }
        // The item under `#[cfg(test)]` is blanked whole, so what it does is no code of the program
        let source = "#[cfg(test)]\nfn t<const N: usize = { 3 }>() {\n    std::fs::read(\"x\");\n}\nfn kept() {}\n";
        let blanked = without_tests(&code(source));
        assert!(!blanked.contains("fs"), "{blanked}");
        assert!(blanked.contains("fn kept() {}"), "{blanked}");
    }

    #[test]
    fn a_value_with_braces_ends_at_its_semicolon() {
        for item in [
            "#[cfg(test)] static A: usize = if 1 < 2 { 3 } else { 4 };",
            "#[cfg(test)] pub const X: bool = if cfg!(unix) { true } else { f() };",
            "#[cfg(test)] const S: T = T { a: 1, b: 2 };",
            "#[cfg(test)] type A = B<{ 3 }>;",
        ] {
            assert_eq!(marked(&format!("{item} fn after() {{}}")), [item]);
        }
    }

    #[test]
    fn one_of_a_list_ends_at_its_comma_or_before_the_bracket_that_closes_the_list() {
        // Each `[..]` is what is the test, written between what is not
        for (before, test, after) in [
            // Fields, by name and of a tuple struct, whose type may start with a keyword of an item
            ("struct S { ", "#[cfg(test)] pub a: u8,", " pub b: File }"),
            ("struct S { b: File, ", "#[cfg(test)] a: M<u8, V<u8>>", " }"),
            ("struct S { ", "#[cfg(test)] union: u8,", " b: File }"),
            (
                "struct S { ",
                "#[cfg(test)] pub(crate) default: u8,",
                " b: File }",
            ),
            ("struct S(", "#[cfg(test)] fn(u8, u8) -> u8,", " File);"),
            ("struct S(File, ", "#[cfg(test)] pub u8", ");"),
            // Variants
            ("enum E { ", "#[cfg(test)] A,", " B(File) }"),
            ("enum E { ", "#[cfg(test)] A { a: u8 },", " B(File) }"),
            ("enum E { ", "#[cfg(test)] A = 1 << 3,", " B = g() }"),
            // Parameters, of a function and of a type
            ("fn f(", "#[cfg(test)] a: M<u8, u8>,", " b: File) {}"),
            ("fn f(b: File, ", "#[cfg(test)] a: u8", ") { g() }"),
            ("fn f<", "#[cfg(test)] A: B<u8, u8>,", " C>(b: File) {}"),
            ("fn f<A, ", "#[cfg(test)] C", ">(b: File) { g() }"),
            // The values of a struct and of an array
            ("fn f() { S { ", "#[cfg(test)] a: b < c,", " d: g() } }"),
            ("fn f() { [", "#[cfg(test)] a::<u8, u8>(),", " g()] }"),
        ] {
            let source = format!("{before}{test}{after}");
            assert_eq!(marked(&source), [test], "{source}");
        }
    }

    #[test]
    fn an_arm_of_a_match_ends_with_its_comma_or_its_braces() {
        for test in [
            "#[cfg(test)] A => a(),",
            "#[cfg(test)] A => {}",
            "#[cfg(test)] A => { a(); },",
            "#[cfg(test)] A { b, .. } | C(b) => a(b),",
            // A guard that compares opens no generics
            "#[cfg(test)] n if n < 3 && n > 1 => a::<u8, u8>(n),",
            "#[cfg(test)] n if n >> 2 == 1 => S { a: n },",
            "#[cfg(test)] A => if a { b } else { c },",
            // `rustfmt` writes a `,` here, and the compiler asks for none
            "#[cfg(test)] A => match a { _ => b }",
        ] {
            let source = format!("fn f() {{ match a {{ {test} B => g(), }} }}");
            assert_eq!(marked(&source), [test], "{source}");
        }
        let last = "#[cfg(test)] A => a()";
        assert_eq!(
            marked(&format!("fn f() {{ match a {{ B => g(), {last} }} }}")),
            [last]
        );
    }

    #[test]
    fn a_statement_ends_at_its_semicolon_or_its_braces() {
        for test in [
            "#[cfg(test)] let a = if b { 1 } else { 2 };",
            "#[cfg(test)] let Some(a) = b else { return };",
            "#[cfg(test)] a.b(c, d);",
            "#[cfg(test)] { a(); }",
            "#[cfg(test)] unsafe { a(); }",
            "#[cfg(test)] if a < b { c() } else if d { e() } else { h() }",
            "#[cfg(test)] match a { _ => {} }",
            "#[cfg(test)] 'a: loop { break 'a }",
            "#[cfg(test)] for a in b(S { c }) { d() }",
        ] {
            let source = format!("fn f() {{ {test} g(); }}");
            assert_eq!(marked(&source), [test], "{source}");
        }
        // One left without a `;` ends before the brace of the function
        assert_eq!(
            marked("fn f() { #[cfg(test)] a() } fn g() {}"),
            ["#[cfg(test)] a()"]
        );
    }

    #[test]
    fn an_inner_attribute_marks_what_the_braces_around_it_hold_and_a_whole_file_only_outside_any() {
        let source = "fn a() {}\nmod t {\n    #![cfg(test)]\n    fn b() { c() }\n}\nfn d() {}\n";
        assert_eq!(
            marked(source),
            ["\n    #![cfg(test)]\n    fn b() { c() }\n"]
        );
        let blanked = without_tests(&code(source));
        assert!(
            blanked.contains("fn a() {}\nmod t {\n") && blanked.contains("}\nfn d() {}\n"),
            "{blanked}"
        );
        let whole = "#![allow(dead_code)]\n#![cfg(test)]\nfn a() {}\n";
        assert_eq!(marked(whole), [whole]);
        // A module that nothing closes runs to the end
        assert_eq!(
            marked("mod t { #![cfg(test)] fn a("),
            [" #![cfg(test)] fn a("]
        );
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
        // One inside a module with a body is another file than the one of its name beside this one
        let inside = "mod a {\n    #[cfg(test)]\n    mod tests;\n}\nmod tests;\n";
        assert!(test_modules(&code(inside)).is_empty());
    }
}
