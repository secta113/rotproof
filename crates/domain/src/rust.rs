//! Reading Rust source with a small scanner of Rotproof's own: its comments, and the code alone.
//!
//! - **Its comments:** `//` to the end of the line, and `/* */`, which nest. Doc comments (`///`, `//!`, `/** */`) are
//!   comments too: Rust writes them as comments, and the text in them is read as text.
//! - **What is not a comment:** what sits in a string (`"..."`, `b"..."`, `c"..."`, and the raw forms `r#"..."#`,
//!   `br"..."`, `cr"..."`) or a character literal (`'/'`, `b'"'`, `'\''`), which the scanner skips. A `'` that starts
//!   no character literal starts a lifetime or a label (`'a`, `'static`).
//!
//! A string or a comment left open runs to the end of the file. Rust itself fails on such a file, so it is not reported
//! here.
//!
//! [`outline`] reads the definitions of a file from its tokens, for a knowledge document that follows one.

use std::collections::BTreeMap;

mod bodies;
mod outline;
mod resolve;

pub use bodies::bodies;
pub use outline::{nested_impls, outline};
pub(crate) use resolve::join;
pub use resolve::{Names, Resolved, Source, inline_chains, module_at};

/// Whether a file name is Rust source. Case does not count: Windows compiles `LIB.RS` for `mod lib`.
pub fn is_source(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".rs")
}

/// Every comment of a source: its byte offset, and its text with its delimiters.
pub fn comments(source: &str) -> Vec<(usize, String)> {
    spans(source)
        .into_iter()
        .filter(|(kind, _, _)| *kind == Kind::Comment)
        .map(|(_, start, end)| (start, source[start..end].to_string()))
        .collect()
}

/// The source with every comment and every string or character literal blanked with spaces, its line breaks kept: the
/// code alone, at the same byte offsets and on the same lines.
pub fn code(source: &str) -> String {
    let ranges: Vec<(usize, usize)> = spans(source)
        .into_iter()
        .map(|(_, start, end)| (start, end))
        .collect();
    blanked(source, &ranges)
}

/// One token of the code alone, as [`code`] leaves it: an identifier or a keyword, `::`, or any other byte that is not
/// space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Word(String),
    PathSep,
    Punct(char),
}

/// The tokens of the code alone ([`code`]), each with its byte offset.
pub fn tokens(code: &str) -> Vec<(usize, Token)> {
    let b = code.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if is_identifier(c) {
            let end = i + b[i..].iter().take_while(|&&c| is_identifier(c)).count();
            out.push((i, Token::Word(code[i..end].to_string())));
            i = end;
        } else if c == b':' && b.get(i + 1) == Some(&b':') {
            out.push((i, Token::PathSep));
            i += 2;
        } else {
            out.push((i, Token::Punct(c as char)));
            i += 1;
        }
    }
    out
}

/// Whether the `>` at token `j` of `tokens` ends `->`, which closes no angle group.
pub(crate) fn is_arrow(tokens: &[(usize, Token)], j: usize) -> bool {
    j > 0 && tokens[j - 1].1 == Token::Punct('-') && tokens[j - 1].0 + 1 == tokens[j].0
}

/// Every path the code alone ([`code`]) names from one of the words `starts` (such as `crate`, `super`, `self` or the
/// name of a dependency), as its segments, with the offset where it starts: in `use`, in an expression or a type, and
/// in the tokens of a macro alike. A `::` before the first word (`::protocol::x`) names the crate as the bare path
/// does, and is read as it, so `::std::env::var` is `std::env::var`. A `use` group is spread into a path per item
/// (`crate::{a, b::c}` is `crate::a` and `crate::b::c`), `self` in a group stays a segment of its own, a glob ends in
/// `*`, and a rename (`as x`) is dropped (what it binds is read by [`renames`]).
pub fn paths(code: &str, starts: &[&str]) -> Vec<(usize, Vec<String>)> {
    let tokens = tokens(code);
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let starts = matches!(&tokens[i].1, Token::Word(w) if starts.contains(&w.as_str()))
            && (i == 0 || tokens[i - 1].1 != Token::PathSep || is_leading(&tokens, i - 1))
            && tokens.get(i + 1).map(|(_, t)| t) == Some(&Token::PathSep);
        if !starts {
            i += 1;
            continue;
        }
        let at = tokens[i].0;
        let mut found = Vec::new();
        i = path_tree(&tokens, i, Vec::new(), &mut found);
        out.extend(found.into_iter().map(|(segments, _)| (at, segments)));
    }
    out
}

/// Whether the `::` at token `at` starts a path (`::protocol::x`) and is not one inside a path. It is inside one when
/// a name stands before it (`a::b`, `crate::b`, `Self::B`), or the `>` that closes generics (`Vec<u8>::new`,
/// `<T as Tr>::X`). Anything else before it makes it a start: a keyword (`as`, `impl`, `dyn`, `return`, `in`), the
/// name of a lifetime (`&'a ::x::T`), a `->` or `=>`, or a token that ends no path (`(`, `,`, `=`, `<`, `;`, `}`).
fn is_leading(tokens: &[(usize, Token)], at: usize) -> bool {
    let Some(before) = at.checked_sub(1) else {
        return true;
    };
    let (offset, token) = &tokens[before];
    match token {
        Token::Word(word) => {
            let lifetime = before
                .checked_sub(1)
                .is_some_and(|b| tokens[b].1 == Token::Punct('\'') && tokens[b].0 + 1 == *offset);
            // Only a word that names a place can be followed by `::` inside a path
            lifetime || is_keyword(word)
        }
        // `->` and `=>` are no generics closed; any other `>` is
        Token::Punct('>') => before.checked_sub(1).is_some_and(|b| {
            matches!(tokens[b].1, Token::Punct('-' | '=')) && tokens[b].0 + 1 == *offset
        }),
        _ => true,
    }
}

/// Whether a word is a keyword of Rust (2024, strict and reserved) that names no place in a path: `crate`, `self`,
/// `super` and `Self` do, and are not in it.
fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "gen"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "static"
            | "struct"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    )
}

/// Every name the code alone ([`code`]) binds to a path with `as`, in a `use` (`use protocol as p;`, `use a::{b as c,
/// self as d};`) or an `extern crate` (`extern crate protocol as p;`): the offset of the statement, the name, and the
/// path it renames, with a `self` that ends it dropped (`use a::{self as d}` renames `a`). `extern crate self as me;`
/// renames the crate itself, so its path is `crate`, as that of `use crate as me;` is: `self` there is no module.
/// `as _` binds no name. A path that starts with `::` is read as if it did not.
pub fn renames(code: &str) -> Vec<(usize, String, Vec<String>)> {
    let tokens = tokens(code);
    let word = |i: usize, w: &str| matches!(tokens.get(i), Some((_, Token::Word(x))) if x == w);
    let mut out = Vec::new();
    for (i, (at, _)) in tokens.iter().enumerate() {
        let mut start = if word(i, "use") {
            i + 1
        } else if word(i, "extern") && word(i + 1, "crate") {
            if word(i + 2, "self") && word(i + 3, "as") {
                if let Some((_, Token::Word(name))) = tokens.get(i + 4)
                    && name != "_"
                {
                    out.push((*at, name.clone(), vec!["crate".to_string()]));
                }
                continue;
            }
            i + 2
        } else {
            continue;
        };
        if tokens.get(start).map(|(_, t)| t) == Some(&Token::PathSep) {
            start += 1;
        }
        let mut found = Vec::new();
        path_tree(&tokens, start, Vec::new(), &mut found);
        for (mut segments, alias) in found {
            if segments.len() > 1 && segments.last().map(String::as_str) == Some("self") {
                segments.pop();
            }
            if let Some(name) = alias {
                out.push((*at, name, segments));
            }
        }
    }
    out
}

/// Every name a `use` of the code alone ([`code`]) binds to a path, with the offset of the statement: `use a::b;`
/// binds `b` to `a::b`, and `use a::{c as d, self}` binds `d` to `a::c` and `a` to `a`. A glob (`use a::*;`) binds no
/// name: it is `None`, with the path of the module it takes the names of. A path that starts with `::` is read as if it
/// did not. The paths are as written, so `self`, `super` and `crate` start some.
pub fn bindings(code: &str) -> Vec<(usize, Option<String>, Vec<String>)> {
    let tokens = tokens(code);
    let mut out = Vec::new();
    for (i, (at, token)) in tokens.iter().enumerate() {
        if !matches!(token, Token::Word(w) if w == "use") {
            continue;
        }
        let mut start = i + 1;
        if tokens.get(start).map(|(_, t)| t) == Some(&Token::PathSep) {
            start += 1;
        }
        let mut found = Vec::new();
        path_tree(&tokens, start, Vec::new(), &mut found);
        for (mut segments, alias) in found {
            if segments.last().map(String::as_str) == Some("*") {
                segments.pop();
                out.push((*at, None, segments));
                continue;
            }
            if segments.len() > 1 && segments.last().map(String::as_str) == Some("self") {
                segments.pop();
            }
            if let Some(name) = alias.or_else(|| segments.last().cloned()) {
                out.push((*at, Some(name), segments));
            }
        }
    }
    out
}

/// Every `type` alias of the code alone ([`code`]) whose type has a path: the offset of its keyword, its name, and the
/// path, without generic arguments and with a reference before it passed (`type K = &'a a::Kind<T>;` is `K` and
/// `a::Kind`). An associated type with no value, and an alias of a type with no path (`[T]`, `(A, B)`), are left out.
pub fn aliases(code: &str) -> Vec<(usize, String, Vec<String>)> {
    let tokens = tokens(code);
    tokens
        .iter()
        .enumerate()
        .filter(|(_, (_, token))| matches!(token, Token::Word(w) if w == "type"))
        .filter_map(|(i, (at, _))| alias_of(&tokens, i).map(|(name, path)| (*at, name, path)))
        .collect()
}

/// The name and the path of the type alias whose `type` keyword is at token `i`: `K` and `a::Kind` for `type K<T> =
/// a::Kind<T>;`. `None` for what is no alias with a type that has a path, such as an associated type with no value.
fn alias_of(tokens: &[(usize, Token)], i: usize) -> Option<(String, Vec<String>)> {
    let Some((_, Token::Word(name))) = tokens.get(i + 1) else {
        return None;
    };
    let mut j = i + 2;
    if tokens.get(j).map(|(_, t)| t) == Some(&Token::Punct('<')) {
        let mut depth = 0usize;
        while let Some((_, token)) = tokens.get(j) {
            match token {
                Token::Punct('<') => depth += 1,
                Token::Punct('>') if !is_arrow(tokens, j) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        j += 1;
                        break;
                    }
                }
                Token::Punct(';' | '{') => return None,
                _ => {}
            }
            j += 1;
        }
    }
    if tokens.get(j).map(|(_, t)| t) != Some(&Token::Punct('=')) {
        return None;
    }
    Some((name.clone(), type_path(tokens, j + 1, tokens.len(), true)?))
}

/// The path of the type that starts at token `j`, before token `end`, without its generic arguments: past what comes
/// before a path (`&'a mut dyn`, `*const`, `!`, `const`, and a leading `::` when `leading` says to pass it), each name
/// of it. `None` when what stands there is no path (`[T]`, `(A, B)`).
pub(crate) fn type_path(
    tokens: &[(usize, Token)],
    mut j: usize,
    end: usize,
    leading: bool,
) -> Option<Vec<String>> {
    let end = end.min(tokens.len());
    while j < end {
        match &tokens[j].1 {
            Token::Word(w) if matches!(w.as_str(), "mut" | "dyn" | "const" | "unsafe") => j += 1,
            Token::Punct('&' | '*' | '\'' | '!') => j += 1,
            Token::PathSep if leading => j += 1,
            // A lifetime is a `'` and a name
            Token::Word(_) if j > 0 && tokens[j - 1].1 == Token::Punct('\'') => j += 1,
            Token::Word(w) => {
                let mut path = vec![w.clone()];
                j += 1;
                // `::Name`, until what ends the path: its arguments open with `<`
                while j < end && tokens[j].1 == Token::PathSep {
                    if let Some((_, Token::Word(next))) = tokens.get(j + 1) {
                        path.push(next.clone());
                    }
                    j += 2;
                }
                return Some(path);
            }
            _ => return None,
        }
    }
    None
}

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
        let mut depth = 0usize;
        let mut holds = false;
        for (_, inner) in &t[i + 2..] {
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
        if holds {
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
        let mut depth = 0usize;
        let mut holds = false;
        for (_, inner) in &t[i + 3..] {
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
        if holds {
            out.push((*at, name.clone()));
        }
    }
    out
}

/// The paths of one path, or of one item of a `use` group, that starts at token `i` after `prefix`, into `out`, each
/// with the name a rename (`as x`) gives it. Where the tokens after it start.
fn path_tree(
    t: &[(usize, Token)],
    mut i: usize,
    prefix: Vec<String>,
    out: &mut Vec<(Vec<String>, Option<String>)>,
) -> usize {
    let mut segments = prefix;
    loop {
        match t.get(i).map(|(_, token)| token) {
            Some(Token::Word(word)) => {
                segments.push(word.clone());
                i += 1;
                if t.get(i).map(|(_, token)| token) != Some(&Token::PathSep) {
                    // A rename names nothing more, and binds a name unless it is `_`
                    let mut alias = None;
                    if matches!(t.get(i).map(|(_, token)| token), Some(Token::Word(w)) if w == "as")
                    {
                        if let Some((_, Token::Word(name))) = t.get(i + 1) {
                            alias = (name != "_").then(|| name.clone());
                        }
                        i += 2;
                    }
                    out.push((segments, alias));
                    return i;
                }
                i += 1;
            }
            Some(Token::Punct('*')) => {
                segments.push("*".into());
                out.push((segments, None));
                return i + 1;
            }
            Some(Token::Punct('{')) => {
                i += 1;
                loop {
                    match t.get(i).map(|(_, token)| token) {
                        None => return i,
                        Some(Token::Punct('}')) => return i + 1,
                        Some(Token::Punct(',')) => i += 1,
                        Some(_) => {
                            let before = i;
                            i = path_tree(t, i, segments.clone(), out);
                            // A token no item starts with is passed, so a group never stops the reading
                            if i == before {
                                i += 1;
                            }
                        }
                    }
                }
            }
            // `crate::` before a generic or nothing names what is read so far
            _ => {
                if !segments.is_empty() {
                    out.push((segments, None));
                }
                return i;
            }
        }
    }
}

/// What the code names of a module: an item of it, or every item of it or of a module above it at once.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    /// The item that follows the module in the path, wherever the path goes on after it: `Command` for
    /// `std::process::Command::new` and for `std::process::Command`
    Named(String),
    /// A glob (`use std::process::*;`) of the module, or of a module above it (`use std::*;`), which brings in names
    /// the scanner cannot tell. The path it is of.
    Glob(Vec<String>),
}

/// Every item of the module at `module` (`["std", "env"]`) the code alone ([`code`]) names, with the offset where the
/// path starts, in order. A path names an item of the module when it goes through the module and on to a name:
///
/// - by its whole path, in an expression, a type or a `use` (`std::env::var`, `std::process::Command::new`, `use
///   std::env::{self, var}`), from `::` too;
/// - through a name a `use` binds to the module or to a module above it (`use std::env;` or `use std::{env, fs}`, then
///   `env::var`);
/// - through a rename of the module or of a module above it, and a rename of a rename (`use std::env as e;`, `use std
///   as s;` then `s::env::var`, `use std::{self as s, env as e}`, `extern crate std as s;`).
///
/// A glob of the module or of a module above it (`use std::env::*;`, `use std::*;`) is an [`Item::Glob`], whatever it
/// is used for. What is not followed: a name bound in one file and used through another (`pub use std::env;` in one
/// module, `reexport::env::var` in the next), a path a macro builds from pieces, and a name that stands for another
/// module where it is bound a second time: a file is one scope, so a name bound twice stands for both.
pub fn items(code: &str, module: &[&str]) -> Vec<(usize, Item)> {
    let Some(first) = module.first() else {
        return Vec::new();
    };
    let module: Vec<String> = module.iter().map(|s| s.to_string()).collect();
    let names = names_for(code, &module);
    let mut starts = vec![*first];
    starts.extend(names.keys().map(String::as_str));
    let mut found = Vec::new();
    for (at, segments) in paths(code, &starts) {
        let mut roots = names.get(&segments[0]).cloned().unwrap_or_default();
        if segments[0] == module[0] && !roots.contains(&module[..1].to_vec()) {
            roots.push(module[..1].to_vec());
        }
        for root in roots {
            let full: Vec<String> = root
                .into_iter()
                .chain(segments[1..].iter().cloned())
                .collect();
            if let Some(item) = reach(&full, &module) {
                found.push((at, item));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// What the path `full`, written from the start of the crate's dependencies, names of `module`, if it goes through it.
fn reach(full: &[String], module: &[String]) -> Option<Item> {
    let n = module.len();
    if full.len() > n && full[..n] == *module {
        return match full[n].as_str() {
            // `use std::env::self` binds the module and names no item of it
            "self" => None,
            "*" => Some(Item::Glob(module.to_vec())),
            name => Some(Item::Named(name.to_string())),
        };
    }
    match full.split_last() {
        Some((last, parent)) if last == "*" && !parent.is_empty() && parent.len() < n => module
            .starts_with(parent)
            .then(|| Item::Glob(parent.to_vec())),
        _ => None,
    }
}

/// The names the code alone ([`code`]) binds to the item at `item` itself (`["std", "time", "UNIX_EPOCH"]`), which a
/// use with no `::` after it names: by a `use` that names it (`use std::time::UNIX_EPOCH;` binds `UNIX_EPOCH`), and by
/// a rename of it or of a name that stands for it (`use std::time::UNIX_EPOCH as E;`). A name that stands for a module
/// above the item (`use std::time;`) is no name of the item: [`items`] reads what is reached through it. The name a
/// rename leaves (`UNIX_EPOCH` of `UNIX_EPOCH as E`) is read as bound as well, which is the side that fails.
pub fn bound_names(code: &str, item: &[&str]) -> Vec<String> {
    if item.is_empty() {
        return Vec::new();
    }
    let item: Vec<String> = item.iter().map(|s| s.to_string()).collect();
    names_for(code, &item)
        .into_iter()
        .filter(|(_, paths)| paths.contains(&item))
        .map(|(name, _)| name)
        .collect()
}

/// The names the code alone binds to the module, or to a module above it (a prefix of `module`, the whole of it
/// included), with every path each stands for: by a `use` that names it (`use std::env;` binds `env`), by a rename
/// (`use std::env as e;`), and by a rename of a name bound so (`use std as s;`, `use s::env as e;`).
fn names_for(code: &str, module: &[String]) -> BTreeMap<String, Vec<Vec<String>>> {
    let mut names: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    let is_above = |path: &[String]| path.len() <= module.len() && module.starts_with(path);
    for (_, mut segments) in paths(code, &[module[0].as_str()]) {
        if segments.len() > 1 && segments.last().map(String::as_str) == Some("self") {
            segments.pop();
        }
        if is_above(&segments) {
            let entry = names
                .entry(segments[segments.len() - 1].clone())
                .or_default();
            if !entry.contains(&segments) {
                entry.push(segments);
            }
        }
    }
    let renamed = renames(code);
    // A chain of renames (`use s::env as e;`) is followed one link a round
    for _ in 0..=renamed.len() {
        let mut changed = false;
        for (_, name, target) in &renamed {
            let mut roots = names.get(&target[0]).cloned().unwrap_or_default();
            if target[0] == module[0] {
                roots.push(module[..1].to_vec());
            }
            for root in roots {
                let full: Vec<String> = root
                    .into_iter()
                    .chain(target[1..].iter().cloned())
                    .collect();
                let entry = names.entry(name.clone()).or_default();
                if is_above(&full) && !entry.contains(&full) {
                    entry.push(full);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    names.retain(|_, paths| !paths.is_empty());
    names
}

/// Every module the code alone ([`code`]) declares with a body (`mod tests { ... }`): its name, and the offsets of its
/// opening and closing braces. One left open runs to the end.
pub fn inline_modules(code: &str) -> Vec<(String, usize, usize)> {
    let tokens = tokens(code);
    let mut out = Vec::new();
    for (i, window) in tokens.windows(3).enumerate() {
        let [
            (_, Token::Word(keyword)),
            (_, Token::Word(name)),
            (open, Token::Punct('{')),
        ] = window
        else {
            continue;
        };
        if keyword != "mod" {
            continue;
        }
        let mut depth = 0;
        let mut close = code.len();
        for (at, token) in &tokens[i + 2..] {
            match token {
                Token::Punct('{') => depth += 1,
                Token::Punct('}') => {
                    depth -= 1;
                    if depth == 0 {
                        close = *at;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.push((name.clone(), *open, close));
    }
    out
}

/// Every module the code alone ([`code`]) declares without a body (`mod x;`, `pub mod x;`), each with the offset of its
/// keyword and the names that lead to its file from the directory of the file's own module: the modules with a body it
/// sits in, then its own name. `mod b;` in `mod a { .. }` is `a`, `b`: the file `a/b.rs`.
pub fn declared_modules(code: &str) -> Vec<(usize, Vec<String>)> {
    let tokens = tokens(code);
    let bodies = inline_modules(code);
    let mut found = Vec::new();
    for window in tokens.windows(3) {
        let [
            (at, Token::Word(keyword)),
            (_, Token::Word(name)),
            (_, Token::Punct(';')),
        ] = window
        else {
            continue;
        };
        if keyword != "mod" {
            continue;
        }
        let mut inside: Vec<(usize, &String)> = bodies
            .iter()
            .filter(|(_, open, close)| open < at && at < close)
            .map(|(module, open, _)| (*open, module))
            .collect();
        inside.sort();
        let mut names: Vec<String> = inside
            .into_iter()
            .map(|(_, module)| module.clone())
            .collect();
        names.push(name.clone());
        found.push((*at, names));
    }
    found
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

/// `code` with each byte range of `ranges` blanked with spaces, its line breaks kept.
fn blanked(code: &str, ranges: &[(usize, usize)]) -> String {
    let mut bytes = code.as_bytes().to_vec();
    for &(start, end) in ranges {
        for byte in &mut bytes[start..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(bytes).expect("only whole characters are blanked, each byte with a space")
}

/// What the scanner sets apart from the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Comment,
    /// A string or a character literal, prefixed forms and raw strings included
    Literal,
}

/// Every comment and literal of a source, in order: its kind and its byte range.
fn spans(source: &str) -> Vec<(Kind, usize, usize)> {
    let b = source.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let (kind, end) = match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let end = b[i..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(b.len(), |n| i + n);
                (Some(Kind::Comment), end)
            }
            b'/' if b.get(i + 1) == Some(&b'*') => (Some(Kind::Comment), block_comment_end(b, i)),
            b'"' => (Some(Kind::Literal), string_end(b, i + 1)),
            // Only the `'` itself when it starts a lifetime or a label
            b'\'' => {
                let end = quote_end(b, i);
                ((end > i + 1).then_some(Kind::Literal), end)
            }
            // An identifier, or the prefix of the literal it runs into
            c if is_identifier(c) => {
                let end = after_identifier(b, i);
                let literal = b[i..end].iter().any(|&c| c == b'"' || c == b'\'');
                (literal.then_some(Kind::Literal), end)
            }
            _ => (None, i + 1),
        };
        if let Some(kind) = kind {
            found.push((kind, i, end));
        }
        i = end;
    }
    found
}

/// Whether a byte belongs to an identifier: ASCII letters, digits, `_`, and every byte of a character beyond ASCII.
fn is_identifier(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

/// The end of the block comment that starts at `start`, nested ones inside it included.
fn block_comment_end(b: &[u8], start: usize) -> usize {
    let mut depth = 0;
    let mut i = start;
    while i + 1 < b.len() {
        match (b[i], b[i + 1]) {
            (b'/', b'*') => {
                depth += 1;
                i += 2;
            }
            (b'*', b'/') => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return i;
                }
            }
            _ => i += 1,
        }
    }
    b.len()
}

/// The end of a string whose text starts at `i`, after its opening `"`: `\` escapes the byte after it.
fn string_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    b.len()
}

/// The end of what a `'` at `start` opens: a character literal (`'a'`, `'é'`, `'\''`, `'\u{1F600}'`), or only the
/// `'` of a lifetime or a label.
fn quote_end(b: &[u8], start: usize) -> usize {
    let Some(&first) = b.get(start + 1) else {
        return b.len();
    };
    if first == b'\\' {
        // The escaped byte, then up to the closing quote
        let after = start + 3;
        return b[after.min(b.len())..]
            .iter()
            .position(|&c| c == b'\'')
            .map_or(b.len(), |n| after + n + 1);
    }
    // One character, whose length its first byte gives in UTF-8
    let length = match first {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    };
    if b.get(start + 1 + length) == Some(&b'\'') {
        start + 2 + length
    } else {
        start + 1
    }
}

/// Past the identifier that starts at `start`, or past the string or character literal it prefixes (`b"`, `r#"`,
/// `br"`, `c"`, `b'`). `r#type` is a raw identifier, not a string.
fn after_identifier(b: &[u8], start: usize) -> usize {
    let mut i = start;
    if matches!(b[i], b'b' | b'c') {
        i += 1;
    }
    if b.get(i) == Some(&b'r') {
        let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
        let open = i + 1 + hashes;
        if b.get(open) == Some(&b'"') {
            return raw_string_end(b, open + 1, hashes);
        }
    } else if i > start {
        match b.get(i) {
            Some(b'"') => return string_end(b, i + 1),
            Some(b'\'') if b[start] == b'b' => return quote_end(b, i),
            _ => {}
        }
    }
    start
        + b[start..]
            .iter()
            .take_while(|&&c| is_identifier(c))
            .count()
            .max(1)
}

/// The end of a raw string whose text starts at `i`: the first `"` followed by `hashes` of `#`.
fn raw_string_end(b: &[u8], mut i: usize, hashes: usize) -> usize {
    while i < b.len() {
        if b[i] == b'"'
            && b[i + 1..]
                .iter()
                .take(hashes)
                .filter(|&&c| c == b'#')
                .count()
                == hashes
        {
            return i + 1 + hashes;
        }
        i += 1;
    }
    b.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_items_of_a_module_are_named_by_path_and_through_use() {
        let named = code(
            "\
fn a() { std::env::var(\"A\"); }
use std::env;
fn b() { env::args(); }
use std::env::{self as _, vars};
mod m { pub fn x() {} }
fn c() { m::x(); std::fs::read(\"f\"); }
",
        );
        assert_eq!(named_in(&named, &["std", "env"]), ["var", "args", "vars"]);
        // Without a `use` of the module, its last name is the file's own
        assert!(
            items(
                &code("mod env { pub fn var() {} }\nfn a() { env::var(); }\n"),
                &["std", "env"]
            )
            .is_empty()
        );
    }

    /// What a source names of `module`, as text: an item by its name, a glob as the path it is of and `::*`
    fn named_in(source: &str, module: &[&str]) -> Vec<String> {
        items(&code(source), module)
            .into_iter()
            .map(|(_, item)| match item {
                Item::Named(name) => name,
                Item::Glob(path) => format!("{}::*", path.join("::")),
            })
            .collect()
    }

    #[test]
    fn an_item_is_named_wherever_the_path_goes_on_after_it() {
        let source = "\
fn a() { std::process::Command::new(\"x\").arg(\"y\"); }
use std::process;
fn b(_: process::Child) { process::Command::new(\"x\"); process::exit(1); }
fn c() { ::std::process::Stdio::piped(); }
use std::process::{ExitCode, self as q};
";
        assert_eq!(
            named_in(source, &["std", "process"]),
            ["Command", "Child", "Command", "exit", "Stdio", "ExitCode"]
        );
        // The module's own name, bound and not followed by anything, names no item
        assert!(
            named_in(
                "use std::process;\nuse std::process::self;\n",
                &["std", "process"]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_rename_of_the_module_or_of_a_module_above_it_is_followed() {
        let source = "\
use std::io as sio;
fn a() { sio::stdin(); }
use std as s;
fn b() { s::io::stdout(); }
use std::{self as t, fs};
fn c() { t::io::stderr(); }
use std::{io::{self as u}};
fn d() { u::Stdin::new(); }
extern crate std as v;
fn e() { v::io::empty(); }
";
        assert_eq!(
            named_in(source, &["std", "io"]),
            ["stdin", "stdout", "stderr", "Stdin", "empty"]
        );
    }

    #[test]
    fn the_names_that_stand_for_an_item_itself_are_the_ones_a_use_or_a_rename_binds() {
        let names = |source: &str| {
            let mut found = bound_names(&code(source), &["std", "time", "UNIX_EPOCH"]);
            found.sort();
            found
        };
        assert_eq!(names("use std::time::UNIX_EPOCH;"), ["UNIX_EPOCH"]);
        // The name a rename leaves is read as bound too, which is the side that fails
        assert_eq!(
            names("use std::time::{self, UNIX_EPOCH as E};"),
            ["E", "UNIX_EPOCH"]
        );
        assert_eq!(names("use std as s;\nuse s::time::UNIX_EPOCH as e;"), ["e"]);
        // A module above it is no name of the item, nor is another item
        assert!(names("use std::time;\nuse std::time::Instant;").is_empty());
        assert!(bound_names("", &[]).is_empty());
    }

    #[test]
    fn a_rename_of_a_rename_is_followed_in_any_order_of_the_file() {
        let source = "\
fn a() { e::stdin(); }
use s::io as e;
use std as s;
use std::fs as f;
fn b() { f::read(\"x\"); g::read(\"y\"); }
";
        assert_eq!(named_in(source, &["std", "io"]), ["stdin"]);
        assert_eq!(named_in(source, &["std", "fs"]), ["read"]);
    }

    #[test]
    fn a_module_of_three_names_is_followed_through_each_of_its_parents() {
        let source = "\
use std::os::unix as u;
use std::os;
fn a() { u::fs::symlink(); os::unix::process::exit(); std::os::unix::io::x(); }
use std::os::windows as w;
fn b() { w::fs::symlink(); }
";
        assert_eq!(
            named_in(source, &["std", "os", "unix"]),
            ["fs", "process", "io"]
        );
    }

    #[test]
    fn a_glob_of_the_module_or_of_a_module_above_it_is_named_as_a_glob() {
        let source = "\
use std::io::*;
use std::{io::*, fs::*};
use std as s;
use s::io::*;
use std::*;
use std::process::*;
use std::io as e;
use e::*;
";
        assert_eq!(
            named_in(source, &["std", "io"]),
            [
                "std::io::*",
                "std::io::*",
                "std::io::*",
                "std::*",
                "std::io::*"
            ]
        );
    }

    #[test]
    fn what_stands_for_another_module_or_is_not_code_is_not_named() {
        let source = "\
use std::io::Read;
use my::io;
use other as o;
// std::io::stdin();
fn a() { let _ = \"std::io::stdin()\"; o::io::stdin(); crate::io::stdin(); a::std::io::stdin(); }
use std::fs as f;
use std::io::{Read as _};
fn b() { f::read(\"x\"); }
";
        assert_eq!(named_in(source, &["std", "io"]), ["Read", "Read"]);
    }

    fn texts(source: &str) -> Vec<String> {
        comments(source).into_iter().map(|(_, text)| text).collect()
    }

    #[test]
    fn every_comment_is_read_with_where_it_starts() {
        let source =
            "fn f() {} // one\n/// two\n//! three\n/* four /* nested */ still four */ let x = 1;\n";
        assert_eq!(
            comments(source),
            vec![
                (10, "// one".to_string()),
                (17, "/// two".to_string()),
                (25, "//! three".to_string()),
                (35, "/* four /* nested */ still four */".to_string()),
            ]
        );
    }

    #[test]
    fn what_sits_in_a_string_or_a_character_is_not_a_comment() {
        let source = r####"
let a = "// not";
let b = "a \" // not";
let c = r#"" // not "#;
let d = r##"a "# // not"##;
let e = br"// not";
let f = b"\" // not";
let g = c"// not";
let h = '"'; // one
let i = '\''; // two
let j = b'"'; // three
let k = '/'; let l = 'é'; let m = '\u{2F}'; // four
"####;
        assert_eq!(texts(source), ["// one", "// two", "// three", "// four"]);
    }

    #[test]
    fn a_lifetime_or_a_label_is_not_a_character() {
        let source = "fn f<'a>(x: &'a str) -> &'static str { 'outer: loop {} } // one\nstruct S<'b>; // two\n";
        assert_eq!(texts(source), ["// one", "// two"]);
    }

    #[test]
    fn a_prefix_inside_an_identifier_starts_no_string() {
        // `for"..."` is the keyword and a string, not a raw string `r"..."` whose escape would end it early
        let source =
            "let r#type = 1; // one\nfor\"x\\\" // not\" in y {} // two\nlet abc = 1; // three\n";
        assert_eq!(texts(source), ["// one", "// two", "// three"]);
    }

    #[test]
    fn what_is_left_open_runs_to_the_end() {
        assert_eq!(
            texts("/* open /* nested */ // not\n"),
            ["/* open /* nested */ // not\n"]
        );
        assert_eq!(texts("let s = \"open // not\n"), Vec::<String>::new());
        assert_eq!(texts("let c = '\\"), Vec::<String>::new());
    }

    #[test]
    fn the_code_alone_keeps_its_offsets_and_lines() {
        let source = "let s = \"{x} é\"; // a {\nlet c = '}'; let l: &'a str = r#\"}\"#; /* b\n */ f(b'{');\n";
        let code = code(source);
        assert_eq!(code.len(), source.len());
        assert_eq!(
            code,
            "let s =         ;       \nlet c =    ; let l: &'a str =       ;     \n    f(    );\n"
        );
    }

    fn named(source: &str) -> Vec<String> {
        paths(&code(source), &["crate", "super", "self"])
            .into_iter()
            .map(|(_, segments)| segments.join("::"))
            .collect()
    }

    #[test]
    fn every_path_from_the_crate_is_read_wherever_it_is_written() {
        let source = "use crate::outbound::db::Db;\nuse super::{self, inner::{a, b as c}, *};\n\
                      fn f() { let x = crate::outbound::Db::new(); let y: self::T = todo!(); }\n\
                      pub(crate) fn g() {}\nm!(crate::outbound::x);\nuse std::io;\n\
                      let s = \"crate::outbound\"; // crate::outbound\nlet v = crate::Repo::<u8>::new();\n";
        assert_eq!(
            named(source),
            [
                "crate::outbound::db::Db",
                "super::self",
                "super::inner::a",
                "super::inner::b",
                "super::*",
                "crate::outbound::Db::new",
                "self::T",
                "crate::outbound::x",
                "crate::Repo",
            ]
        );
        // Each with where it starts
        assert_eq!(paths(&code("use crate::a;"), &["crate"])[0].0, 4);
        // From the name of a dependency, and not from one inside a path
        assert_eq!(
            paths(
                &code("use domain::x;\nlet y = a::domain::z;\n"),
                &["domain"]
            ),
            [(4, vec!["domain".to_string(), "x".to_string()])]
        );
    }

    #[test]
    fn a_path_from_a_leading_colons_is_read_as_the_path_without_them() {
        let source = "use ::protocol::outbound::Port;\nuse ::{protocol::outbound, other::x};\n\
                      fn f(_: ::protocol::a::A) -> ::protocol::b::B { ::protocol::c(); }\n\
                      let x: &'a ::protocol::d::D = <T as ::protocol::E>::f();\n\
                      impl ::protocol::F for X { fn g() { match v { _ => ::protocol::h() } } }\n\
                      let y = Vec::<u8>::new(); let z = a::protocol::i::I; let w = <T as Tr>::protocol::j();\n\
                      let s = \"::protocol::k\"; // ::protocol::l\n";
        let read: Vec<String> = paths(&code(source), &["protocol"])
            .into_iter()
            .map(|(_, segments)| segments.join("::"))
            .collect();
        assert_eq!(
            read,
            [
                "protocol::outbound::Port",
                "protocol::outbound",
                "protocol::a::A",
                "protocol::b::B",
                "protocol::c",
                "protocol::d::D",
                "protocol::E",
                "protocol::F",
                "protocol::h",
            ]
        );
        // Where it starts is the word, not the colons
        assert_eq!(paths(&code("f(::a::b);"), &["a"])[0].0, 4);
    }

    #[test]
    fn a_name_bound_with_as_is_read_from_a_use_or_an_extern_crate_alone() {
        let source = "use a as b;\npub use ::c::{self as d, e::f as _, g::{h as i}};\nextern crate j as k;\n\
                      use {l::m as n};\nlet x = o::P as u8;\nuse q::r;\n// use s as t;\n\
                      extern crate self as me;\nextern crate self as _;\n";
        let bound: Vec<(String, String)> = renames(&code(source))
            .into_iter()
            .map(|(_, name, target)| (name, target.join("::")))
            .collect();
        // `extern crate self` renames the crate, as `use crate as` does
        let expected = [
            ("b", "a"),
            ("d", "c"),
            ("i", "c::g::h"),
            ("k", "j"),
            ("n", "l::m"),
            ("me", "crate"),
        ];
        assert_eq!(
            bound,
            expected.map(|(name, target)| (name.to_string(), target.to_string()))
        );
    }

    #[test]
    fn a_module_with_a_body_is_read_with_its_braces() {
        let source = "mod a;\nmod tests {\n    fn f() { {} }\n}\nfn g() {}\n";
        let modules = inline_modules(&code(source));
        assert_eq!(modules.len(), 1);
        let (name, open, close) = &modules[0];
        assert_eq!(name, "tests");
        assert_eq!(&source[*open..=*open], "{");
        assert_eq!(*close, source.find("}\nfn").unwrap());
    }

    #[test]
    fn a_module_without_a_body_is_read_with_the_modules_with_a_body_it_sits_in() {
        let source =
            "pub mod a;\nmod b { mod c; mod d { pub(crate) mod e; } }\nmod f {}\n// mod g;\n";
        let found: Vec<String> = declared_modules(&code(source))
            .into_iter()
            .map(|(_, names)| names.join("::"))
            .collect();
        assert_eq!(found, ["a", "b::c", "b::d::e"]);
    }

    #[test]
    fn an_attribute_is_found_by_its_name_outer_or_inner() {
        let source = "#[path = \"x.rs\"]\nmod a;\n#![path = \"y\"]\n#[cfg(test)]\n// #[path]\n";
        assert_eq!(
            attributes(&code(source), "path"),
            [0, source.find("#![").unwrap()]
        );
    }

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

    #[test]
    fn rust_source_is_named_by_its_extension_in_any_case() {
        assert!(is_source("lib.rs") && is_source("LIB.RS"));
        assert!(!is_source("Cargo.toml") && !is_source("rs") && !is_source("x.rsx"));
    }
}
