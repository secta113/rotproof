//! The body of each function of a Rust file, read with the scanner of `rust/scan.rs`: what the check of copies compares
//! ([`crate::bodies`]). A test gives none: a function under `#[test]`, and whatever is under `#[cfg(test)]`.
//!
//! A string is a literal, and a name it takes (`"{name}"`, `"{width:>3}"`) is a name between its pieces, as `format!`
//! and the like read it: a copy whose variable was renamed differs in a name there too, and not in its text. The
//! scanner cannot tell which call reads the string, so every string is read so, a route (`"/items/{id}"`) too: a copy
//! that differs in whether its string holds such a name is not found. A string that `\` carries on in the next line is
//! read without the break and the spaces after it, as Rust reads it: they are as deep as the function stands.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::outline::{functions, raw_identifiers};
use super::{Kind, Token as Scanned, code, spans, test_spans, tokens};
use crate::bodies::{Body, Token, bodies as cut};
use crate::text::line_of;

/// Every body of the file outside its tests. `Err` with the line of what is left open, a string, a comment or a
/// bracket, and what it is: what comes after it cannot be told, and no such file compiles.
pub fn bodies(source: &str) -> Result<Vec<Body>, (usize, String)> {
    let code = code(source);
    if let Some((at, why)) = left_open(source, &code) {
        return Err((line_of(source, at), why.to_string()));
    }
    let tests = test_spans(&code);
    let mut found = functions(source);
    found.retain(|function| {
        !tests
            .iter()
            .any(|(start, end)| *start <= function.start && function.end <= *end)
    });
    Ok(cut(found, &settled(read(source, &code))))
}

/// What `source`, whose code alone is `code`, opens and never closes, or closes and never opened, and where.
fn left_open(source: &str, code: &str) -> Option<(usize, &'static str)> {
    let last = |source: &str| spans(source).last().copied();
    if let Some((kind, start, end)) = last(source)
        && end == source.len()
        // What nothing closes takes in whatever is written after it
        && last(&format!("{source}\n")).is_some_and(|(_, _, after)| after > end)
    {
        let what = match kind {
            Kind::Comment => "a comment opened here is never closed",
            Kind::Literal => "a string opened here is never closed",
        };
        return Some((start, what));
    }
    let mut open: Vec<(usize, u8)> = Vec::new();
    for (at, byte) in code.bytes().enumerate() {
        match byte {
            b'(' => open.push((at, b')')),
            b'[' => open.push((at, b']')),
            b'{' => open.push((at, b'}')),
            b')' | b']' | b'}' => match open.pop() {
                Some((_, closing)) if closing == byte => {}
                Some((opened, _)) => {
                    return Some((opened, "a bracket opened here is closed by another"));
                }
                None => return Some((at, "a bracket closed here was never opened")),
            },
            _ => {}
        }
    }
    open.last()
        .map(|&(at, _)| (at, "a bracket opened here is never closed"))
}

/// The words the language keeps, which no item is named after without `r#`. `self` and `Self` are names here, as the
/// receiver of a copy may become a parameter.
const KEYWORDS: [&str; 36] = [
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while",
];

/// The operators of more than one character, the longest first. `<<` and `>>` are left as two, as `>>` closes two
/// generics as often.
const OPERATORS: [&str; 20] = [
    "..=", "...", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "..", "+=", "-=", "*=", "/=",
    "%=", "^=", "|=", "&=", "::",
];

/// Every token of the source, each with its byte offset, in order: the literals, which the scanner blanks in the code,
/// put back where they are.
fn read(source: &str, code: &str) -> Vec<(usize, Token)> {
    let mut out: Vec<(usize, Token)> = Vec::new();
    let scanned = raw_identifiers(tokens(code));
    let mut i = 0;
    while i < scanned.len() {
        let (at, token) = &scanned[i];
        match token {
            Scanned::Word(word) if word.starts_with(|c: char| c.is_ascii_digit()) => {
                // `1.5` is one number, which the scanner cuts in three
                let mut end = at + word.len();
                if let [(dot, Scanned::Punct('.')), (next, Scanned::Word(rest))] =
                    &scanned[(i + 1).min(scanned.len())..(i + 3).min(scanned.len())]
                    && *dot == end
                    && *next == end + 1
                    && rest.starts_with(|c: char| c.is_ascii_digit())
                {
                    end = next + rest.len();
                    i += 2;
                }
                // `1e-3` is one too, and `1usize-3` is three
                let digits = code[*at..end].trim_end_matches(['e', 'E']);
                if digits.len() + 1 == end - at
                    && digits
                        .bytes()
                        .all(|b| b.is_ascii_digit() || matches!(b, b'_' | b'.'))
                    && let [
                        (sign, Scanned::Punct('-' | '+')),
                        (next, Scanned::Word(power)),
                    ] = &scanned[(i + 1).min(scanned.len())..(i + 3).min(scanned.len())]
                    && *sign == end
                    && *next == end + 1
                    && power.starts_with(|c: char| c.is_ascii_digit())
                {
                    end = next + power.len();
                    i += 2;
                }
                out.push((*at, Token::Literal(code[*at..end].to_string())));
                i += 1;
            }
            Scanned::Word(word) => {
                let token = if KEYWORDS.contains(&word.as_str()) {
                    Token::Mark(word.clone())
                } else {
                    Token::Name(word.clone())
                };
                out.push((*at, token));
                i += 1;
            }
            Scanned::PathSep => {
                out.push((*at, Token::Mark("::".into())));
                i += 1;
            }
            Scanned::Punct(first) => {
                let operator = OPERATORS
                    .iter()
                    .find(|operator| code[*at..].starts_with(**operator))
                    .map_or_else(|| first.to_string(), |operator| (*operator).to_string());
                // The scanner gives a token for each character of an operator but `::`
                i += operator.chars().count();
                out.push((*at, Token::Mark(operator)));
            }
        }
    }
    for (kind, start, end) in spans(source) {
        if kind == Kind::Literal {
            pieces(source, start, end, &mut out);
        }
    }
    out.sort_by_key(|(at, _)| *at);
    out
}

/// The tokens without what rustfmt writes or not by the width of the line, and with the comma of a tuple of one value
/// told from that of a list:
///
/// - `=> { value }` is `=> value,`: the braces of a `match` arm that hold one value, with no `;` of their own;
/// - `|x| { value }` is `|x| value`: those of a closure;
/// - `{ return value; }` is `{ return value }`, and so for `break` and `continue`: rustfmt writes the `;` where it
///   breaks the line of the braces.
fn settled(mut tokens: Vec<(usize, Token)>) -> Vec<(usize, Token)> {
    let mark = |tokens: &[(usize, Token)], i: usize| match tokens.get(i) {
        Some((_, Token::Mark(mark))) => mark.clone(),
        _ => String::new(),
    };
    // Each bracket that is open, with the commas in it
    let mut open: Vec<(usize, usize)> = Vec::new();
    // In their order, as a brace is judged by what became of the one around it
    let mut closing: BTreeMap<usize, usize> = BTreeMap::new();
    // The `;` that each brace holds as its own
    let mut statements: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..tokens.len() {
        match mark(&tokens, i).as_str() {
            "(" | "[" | "{" => open.push((i, 0)),
            "," => {
                if let Some((_, commas)) = open.last_mut() {
                    *commas += 1;
                }
            }
            ";" => {
                if let Some((at, _)) = open.last() {
                    statements.entry(*at).or_default().push(i);
                }
            }
            closed @ (")" | "]" | "}") => {
                let Some((at, commas)) = open.pop() else {
                    continue;
                };
                closing.insert(at, i);
                // What parentheses after a name, a call or a macro hold is a list of arguments
                let called = at.checked_sub(1).is_some_and(|before| {
                    matches!(tokens[before].1, Token::Name(_))
                        || matches!(
                            mark(&tokens, before).as_str(),
                            ")" | "]" | ">" | "!" | "?" | "fn"
                        )
                });
                if closed == ")" && commas == 1 && !called && mark(&tokens, i - 1) == "," {
                    tokens[i - 1].1 = Token::Mark(Token::ONE.to_string());
                }
            }
            _ => {}
        }
    }
    let mut dropped: HashSet<usize> = HashSet::new();
    for (&at, &close) in &closing {
        let before = at
            .checked_sub(1)
            .map(|i| mark(&tokens, i))
            .unwrap_or_default();
        if mark(&tokens, at) != "{" || close == at + 1 {
            continue;
        }
        if let Some(ends) = statements.get(&at) {
            let first = mark(&tokens, at + 1);
            if *ends != [close - 1] || !matches!(first.as_str(), "return" | "break" | "continue") {
                continue;
            }
            dropped.insert(close - 1);
        }
        if !matches!(before.as_str(), "=>" | "|" | "||") {
            continue;
        }
        dropped.insert(at);
        if before == "=>" && mark(&tokens, close + 1) != "," {
            tokens[close].1 = Token::Mark(",".to_string());
        } else {
            dropped.insert(close);
        }
    }
    let mut i = 0;
    tokens.retain(|_| {
        i += 1;
        !dropped.contains(&(i - 1))
    });
    tokens
}

/// The literal of `source` from `start` to `end` in pieces: its text, and each name it takes between them. A character
/// takes none, and the braces of `\u{feff}` hold none.
fn pieces(source: &str, start: usize, end: usize, out: &mut Vec<(usize, Token)>) {
    let text = &source[start..end];
    let mut from = 0;
    let mut i = 0;
    let quote = text.find(['"', '\'']).unwrap_or(0);
    if text[quote..].starts_with('\'') {
        out.push((start, Token::Literal(text.to_string())));
        return;
    }
    let raw = text[..quote].contains('r');
    let said = |piece: &str| {
        Token::Literal(if raw {
            piece.to_string()
        } else {
            carried_on(piece)
        })
    };
    while let Some(open) = text[i..].find('{').map(|n| i + n) {
        let rest = &text[open + 1..];
        let escape = text[..open]
            .strip_suffix('u')
            .is_some_and(|before| (before.len() - before.trim_end_matches('\\').len()) % 2 == 1);
        if escape && !raw {
            i = open + 1;
            continue;
        }
        if rest.starts_with('{') {
            // `{{` writes a brace
            i = open + 2;
            continue;
        }
        let length = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..length];
        let named = name.starts_with(|c: char| c.is_alphabetic() || c == '_')
            && rest[length..].starts_with(['}', ':']);
        if named {
            out.push((start + from, said(&text[from..=open])));
            out.push((start + open + 1, Token::Name(name.to_string())));
            from = open + 1 + length;
            i = from;
        } else {
            i = open + 1;
        }
    }
    out.push((start + from, said(&text[from..])));
}

/// `text`, of a string that is not raw, without each `\` at the end of a line, the break, and the white space it takes
/// along. In `\\` the second one is a character of the string.
fn carried_on(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        let after = &rest[at + 1..];
        out.push_str(&rest[..at]);
        if after.starts_with('\n') || after.starts_with("\r\n") {
            rest = after.trim_start_matches([' ', '\t', '\r', '\n']);
            continue;
        }
        let two = after.chars().next().map_or(0, char::len_utf8);
        out.push_str(&rest[at..at + 1 + two]);
        rest = &after[two..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bodies::DEEPEST;

    /// The tokens of each body, written with a space between them: a literal in `‹›`, a mark after `'`.
    fn written(source: &str) -> Vec<(String, String)> {
        bodies(source)
            .unwrap()
            .into_iter()
            .map(|body| {
                let tokens: Vec<String> = body
                    .tokens
                    .iter()
                    .map(|token| match token {
                        Token::Name(name) => name.clone(),
                        Token::Literal(text) => format!("‹{text}›"),
                        Token::Mark(mark) => format!("'{mark}"),
                        Token::In | Token::Out => unreachable!("a block of Rust is in braces"),
                    })
                    .collect();
                (body.names.join("."), tokens.join(" "))
            })
            .collect()
    }

    #[test]
    fn a_body_is_what_stands_between_the_braces_of_a_function() {
        let source = "/// Doc\nfn f<const N: usize>(x: u8) -> u8 {\n    // why\n    x + 1.5\n}\n\
                      trait T { fn no_body(&self); fn given(&self) { self.no_body() } }\n\
                      struct S;\nimpl S { pub fn m(&self) -> S { S } }\nconst C: u8 = 1;\n";
        assert_eq!(
            written(source),
            [
                ("f".to_string(), "x '+ ‹1.5›".to_string()),
                ("T.given".to_string(), "self '. no_body '( ')".to_string()),
                ("S.m".to_string(), "S".to_string()),
            ]
        );
    }

    #[test]
    fn a_test_gives_no_body() {
        let source = "fn f() { a() }\n#[cfg(test)]\nmod tests {\n    fn helper() { b() }\n}\n";
        assert_eq!(written(source), [("f".into(), "a '( ')".into())]);
        assert_eq!(written("#![cfg(test)]\nfn f() { a() }\n"), []);
    }

    #[test]
    fn a_name_a_string_takes_is_a_name() {
        let source = "fn f() { say!(\"{who}: {n:>3} {{x}} {} {0}\", 'c', b\"{\") }\n";
        assert_eq!(
            written(source),
            [(
                "f".to_string(),
                "say '! '( ‹\"{› who ‹}: {› n ‹:>3} {{x}} {} {0}\"› ', ‹'c'› ', ‹b\"{\"› ')"
                    .to_string()
            )]
        );
    }

    #[test]
    fn an_operator_is_one_token_and_a_keyword_is_no_name() {
        let source = "fn f() { match a::b { 1..=2 if x >= y && z => true, _ => r#type } }\n";
        assert_eq!(
            written(source),
            [(
                "f".to_string(),
                "'match a ':: b '{ ‹1› '..= ‹2› 'if x '>= y '&& z '=> 'true ', _ '=> r#type '}"
                    .to_string()
            )]
        );
    }

    /// The tokens of a function that does `code`.
    fn doing(code: &str) -> String {
        written(&format!("fn f() {{ {code} }}")).remove(0).1
    }

    #[test]
    fn a_function_is_found_wherever_it_is_written() {
        let source = "fn f() { fn g() { a(|| { fn h() {} }) } }\n\
                      mod m { pub(crate) async fn i() {} impl S { fn j() { struct T; impl T { fn k() {} } } } }\n\
                      impl<T> X for [T] { fn l() {} }\nimpl X for (A, B) { const C: u8 = 1; fn m() {} }\n\
                      impl X for ::other::Kind { fn n() {} }\nconst C: u8 = { fn o() -> u8 { 1 } o() };\n\
                      trait Q { fn none(); fn p() {} }\nconst _: () = { impl X for S { fn q() {} } };\n";
        let names: Vec<String> = written(source).into_iter().map(|(name, _)| name).collect();
        assert_eq!(
            names,
            [
                "f",
                "f.g",
                "f.g.h",
                "m.i",
                "m.S.j",
                "m.S.j.T.k",
                "impl.l",
                "impl.m",
                "impl.n",
                "o",
                "Q.p",
                "S.q"
            ]
        );
        let outline: Vec<String> = super::super::outline(source)
            .iter()
            .map(|d| d.names.join("."))
            .collect();
        assert_eq!(
            outline,
            [
                "f", "m", "m.i", "m.S", "m.S.j", "C", "Q", "Q.none", "Q.p", "_"
            ]
        );
    }

    #[test]
    fn a_function_under_any_form_of_test_gives_no_body() {
        for attributes in [
            "#[test]",
            "#[tokio::test]",
            "#[tokio::test(flavor = \"current_thread\")]",
            "#[ignore]\n#[test]",
            "#[cfg(test)]",
            "/// Doc.\n#[cfg(test)]",
            "#[allow(dead_code)]\n#[cfg(test)]\n#[inline]",
        ] {
            let source =
                format!("{attributes}\npub fn t() {{ fn u() {{ b() }} b() }}\nfn f() {{ a() }}\n");
            assert_eq!(
                written(&source),
                [("f".into(), "a '( ')".into())],
                "{attributes}"
            );
        }
        let source = "#[cfg(not(test))]\nfn f() { a() }\n#[testing]\nfn g() { a() }\n";
        assert_eq!(written(source).len(), 2);
    }

    /// The second of each pair is what rustfmt writes when the line is too long for the first.
    #[test]
    fn what_a_formatter_writes_by_the_width_of_a_line_is_no_part_of_a_body() {
        for (short, long) in [
            (
                "match a { B => c(d), E => 1 }",
                "match a { B => {\n c(\n d,\n )\n }\n E => {\n 1\n }\n }",
            ),
            (
                "a(|x| x.b(), || 1)",
                "a(\n |x| {\n x.b()\n },\n || { 1 },\n )",
            ),
            (
                "match a { B => |x| c(x), _ => d }",
                "match a { B => { |x| { c(x) } } _ => d, }",
            ),
            (
                "match a { B => return c(d), C => break 'e, _ => continue }",
                "match a { B => {\n return c(\n d,\n );\n }\n C => {\n break 'e;\n }\n _ => { continue; }\n }",
            ),
            (
                "a! { b, \"c \\\n   d {e} \\\n   f\" }",
                "a! { b, \"c \\\r\n\t\t   d {e} \\\n\n        f\" }",
            ),
            (
                "let Some(a) = b else { return c };",
                "let Some(a) = b else {\n return c;\n };",
            ),
            (
                "a(|x| return b(x), || return)",
                "a(\n |x| {\n return b(x);\n },\n || { return; },\n )",
            ),
        ] {
            assert_eq!(doing(short), doing(long), "{long}");
        }
    }

    #[test]
    fn what_changes_the_value_stays() {
        for (one, other) in [
            (
                "match a { B => { c(); } _ => d }",
                "match a { B => c(), _ => d }",
            ),
            ("match a { B => {} _ => d }", "match a { B => (), _ => d }"),
            ("a(|| { b; })", "a(|| b)"),
            ("a(|| { return b; c })", "a(|| return b)"),
            ("a(|| { b; return c; })", "a(|| { b; return c })"),
            ("if a { b } else { c }", "if a b else c"),
            ("(a,)", "(a)"),
            ("return (a,);", "return (a);"),
            ("b((a,))", "b((a))"),
            ("a(\"b\\\\\n  c\")", "a(\"b\\\\\n c\")"),
            ("a(r\"b\\\n  c\")", "a(r\"b\\\n c\")"),
        ] {
            assert_ne!(doing(one), doing(other), "{one}");
        }
        assert_eq!(doing("b(a,)"), doing("b(a)"));
        assert_eq!(doing("b::<C>(a,)"), doing("b::<C>(a)"));
        assert_eq!(doing("b!(a,)"), doing("b!(a)"));
        // Two that close one after the other, as no `match` writes them, are read one way on every run
        assert_eq!(doing("a!(b => { c => { d } })"), "a '! '( b '=> c '=> d ')");
    }

    #[test]
    fn a_function_deeper_in_others_than_a_person_writes_is_left_out() {
        let deep = DEEPEST + 5;
        let source = format!("{}{}", "fn f() { ".repeat(deep), "}".repeat(deep));
        assert_eq!(bodies(&source).unwrap().len(), DEEPEST);
    }

    #[test]
    fn a_file_that_leaves_something_open_says_where() {
        for (source, line) in [
            ("fn f() {}\nfn g() { a(b }\n", 2),
            ("fn f() {\n    a();\n\nfn g() {}\n", 1),
            ("fn f() {}\n}\n", 2),
            ("fn f() {}\nconst A: &str = \"b;\nfn g() {}\n", 2),
            ("fn f() {}\n/* a\nfn g() {}\n", 2),
            ("fn f() { r#\"a\" }", 1),
        ] {
            assert_eq!(bodies(source).unwrap_err().0, line, "{source}");
        }
        for source in [
            "fn f() {} // {",
            "fn f() {} /* { */",
            "fn f<'a>(b: &'a str) { '{'; b'}'; \"(\"; }",
            "\"a\"",
            "",
        ] {
            assert!(bodies(source).is_ok(), "{source}");
        }
    }

    #[test]
    fn a_number_is_one_literal_and_an_escape_takes_no_name() {
        for (code, tokens) in [
            ("1e-3", "‹1e-3›"),
            ("1.5E+3_f64", "‹1.5E+3_f64›"),
            ("5usize-1", "‹5usize› '- ‹1›"),
            ("0x1e-3", "‹0x1e› '- ‹3›"),
            ("2e", "‹2e›"),
            (r"'\u{feff}'", r"‹'\u{feff}'›"),
            (r#""\u{feff}{a}""#, r#"‹"\u{feff}{› a ‹}"›"#),
            (r##"r#"\u{feff}"#"##, r##"‹r#"\u{› feff ‹}"#›"##),
            ("'{'", "‹'{'›"),
        ] {
            assert_eq!(doing(code), tokens, "{code}");
        }
    }
}
