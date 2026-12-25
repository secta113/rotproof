//! The macros and the attributes of a Rust file: the derives of its enums, where a macro is invoked, the macros whose
//! calls or bodies hold a word, and where an attribute stands.

#[cfg(doc)]
use super::code;
use super::{Token, path_tree, tokens};

/// Every `enum` of the code alone ([`code`]) that has a derive, with the offset of its keyword, its name, and the
/// path of each trait it derives: `#[derive(Debug, a::Rank)]`, and the `derive` inside another attribute
/// (`#[cfg_attr(test, derive(Rank))]`), on an item that is an `enum`. Enums with no derive are left out.
pub fn derives(code: &str) -> Vec<(usize, String, Vec<Vec<String>>)> {
    let t = tokens(code);
    let punct = |i: usize, c: char| matches!(t.get(i), Some((_, Token::Punct(p))) if *p == c);
    let word = |i: usize| match t.get(i) {
        Some((_, Token::Word(w))) => Some(w.as_str()),
        _ => None,
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let first = i;
        let mut traits: Vec<Vec<String>> = Vec::new();
        while punct(i, '#') && punct(i + 1, '[') {
            // To the bracket that closes the attribute
            let mut depth = 0usize;
            let mut end = i + 1;
            while end < t.len() {
                match t[end].1 {
                    Token::Punct('[') => depth += 1,
                    Token::Punct(']') => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                end += 1;
            }
            derived(&t, i + 2, end, &mut traits);
            i = end + 1;
        }
        if i == first {
            i += 1;
            continue;
        }
        let mut j = i;
        if word(j) == Some("pub") {
            j += 1;
            if punct(j, '(') {
                while j < t.len() && !punct(j, ')') {
                    j += 1;
                }
                j += 1;
            }
        }
        if word(j) == Some("enum")
            && !traits.is_empty()
            && let Some(name) = word(j + 1)
        {
            out.push((t[j].0, name.to_string(), traits));
        }
    }
    out
}

/// The calls of a macro in the code alone ([`code`]), `name!(..)`, `name![..]` or `name!{..}` with any delimiter, whose
/// arguments hold the word `word`, at any depth: the offset of each and its name. The arguments of a call are no code
/// that can be read, so a rule that needs to know what they write reads the call. A `macro_rules!` is no call, and a
/// `!=` is none.
pub fn calls_holding(code: &str, word: &str) -> Vec<(usize, String)> {
    let t = tokens(code);
    let mut out = Vec::new();
    for (i, (at, token)) in t.iter().enumerate() {
        let Token::Word(name) = token else {
            continue;
        };
        if name == "macro_rules"
            || t.get(i + 1).map(|(_, next)| next) != Some(&Token::Punct('!'))
            || !matches!(t.get(i + 2), Some((_, Token::Punct('{' | '(' | '['))))
        {
            continue;
        }
        if holds(&t, i + 2, word) {
            out.push((*at, name.clone()));
        }
    }
    out
}

/// The traits that the tokens `lo` to `hi` of an attribute derive, into `out`: the path of each item in the parentheses
/// of every `derive(...)` among them.
fn derived(t: &[(usize, Token)], lo: usize, hi: usize, out: &mut Vec<Vec<String>>) {
    let mut k = lo;
    while k < hi.min(t.len()) {
        let derive = matches!(&t[k].1, Token::Word(w) if w == "derive")
            && t.get(k + 1).map(|(_, token)| token) == Some(&Token::Punct('('));
        if !derive {
            k += 1;
            continue;
        }
        k += 2;
        while k < hi.min(t.len()) && t[k].1 != Token::Punct(')') {
            if t[k].1 == Token::Punct(',') {
                k += 1;
                continue;
            }
            let before = k;
            let mut found = Vec::new();
            k = path_tree(t, k, Vec::new(), &mut found);
            out.extend(found.into_iter().map(|(segments, _)| segments));
            if k == before {
                k += 1;
            }
        }
    }
}

/// The offsets of every `name!` the code alone ([`code`]) invokes, written alone or after a path (`include!(...)`,
/// `std::include!`).
pub fn invocations(code: &str, name: &str) -> Vec<usize> {
    let t = tokens(code);
    let mut out = Vec::new();
    for (i, (at, token)) in t.iter().enumerate() {
        if matches!(token, Token::Word(w) if w == name)
            && t.get(i + 1).map(|(_, token)| token) == Some(&Token::Punct('!'))
            && t.get(i + 2).map(|(_, token)| token) != Some(&Token::Punct('='))
        {
            out.push(*at);
        }
    }
    out
}

/// The macros the code alone ([`code`]) defines with `macro_rules!` whose body holds the word `word`: the offset of
/// each and its name.
pub fn macros_holding(code: &str, word: &str) -> Vec<(usize, String)> {
    let t = tokens(code);
    let mut out = Vec::new();
    for (i, (at, token)) in t.iter().enumerate() {
        if !matches!(token, Token::Word(w) if w == "macro_rules") {
            continue;
        }
        let (
            Some((_, Token::Punct('!'))),
            Some((_, Token::Word(name))),
            Some((_, Token::Punct('{' | '(' | '['))),
        ) = (t.get(i + 1), t.get(i + 2), t.get(i + 3))
        else {
            continue;
        };
        if holds(&t, i + 3, word) {
            out.push((*at, name.clone()));
        }
    }
    out
}

/// Whether the group that opens at token `open` holds the word `word`, at any depth. One left open runs to the end.
fn holds(tokens: &[(usize, Token)], open: usize, word: &str) -> bool {
    let mut depth = 0usize;
    let mut holds = false;
    for (_, inner) in &tokens[open..] {
        match inner {
            Token::Punct('{' | '(' | '[') => depth += 1,
            Token::Punct('}' | ')' | ']') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            Token::Word(w) if w == word => holds = true,
            _ => {}
        }
    }
    holds
}

/// The offsets of every attribute named `name` in the code alone ([`code`]), outer (`#[name]`) or inner (`#![name]`).
pub fn attributes(code: &str, name: &str) -> Vec<usize> {
    let tokens = tokens(code);
    let mut out = Vec::new();
    for (i, (at, token)) in tokens.iter().enumerate() {
        if token != &Token::Punct('#') {
            continue;
        }
        let mut j = i + 1;
        if tokens.get(j).map(|(_, t)| t) == Some(&Token::Punct('!')) {
            j += 1;
        }
        if tokens.get(j).map(|(_, t)| t) == Some(&Token::Punct('['))
            && matches!(tokens.get(j + 1).map(|(_, t)| t), Some(Token::Word(w)) if w == name)
        {
            out.push(*at);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rust::code;

    #[test]
    fn an_attribute_is_found_by_its_name_outer_or_inner() {
        let source = "#[path = \"x.rs\"]\nmod a;\n#![path = \"y\"]\n#[cfg(test)]\n// #[path]\n";
        assert_eq!(
            attributes(&code(source), "path"),
            [0, source.find("#![").unwrap()]
        );
    }
}
