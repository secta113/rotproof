//! The scanner of a Rust file: its comments and its string and character literals told apart from the code, as Rust's
//! lexer tells them apart, and the code alone read into tokens. A string or a comment left open runs to the end of the
//! file: Rust itself fails on such a file, so it is not reported here.
//!
//! The rule: "Markers in comments" in SPECIFICATION.md.

use super::is_keyword;

/// Every comment of a source: its byte offset, and its text with its delimiters.
pub fn comments(source: &str) -> Vec<(usize, String)> {
    spans(source)
        .into_iter()
        .filter(|(kind, _, _)| *kind == Kind::Comment)
        .map(|(_, start, end)| (start, source[start..end].to_string()))
        .collect()
}

/// The source with every comment and every string or character literal blanked with spaces, its line breaks kept: the
/// code alone, at the same byte offsets and on the same lines. So is the `r#` of a raw identifier that is no keyword
/// (`r#env`), which is the same name without it; `r#type` keeps it, as `type` alone starts an item.
pub fn code(source: &str) -> String {
    let ranges: Vec<(usize, usize)> = spans(source)
        .into_iter()
        .map(|(_, start, end)| (start, end))
        .collect();
    let code = blanked(source, &ranges);
    let raw = raw_prefixes(&code);
    if raw.is_empty() {
        return code;
    }
    blanked(&code, &raw)
}

/// Where the `r#` of each raw identifier that is no keyword stands in `code`, its literals blanked.
fn raw_prefixes(code: &str) -> Vec<(usize, usize)> {
    let b = code.as_bytes();
    code.match_indices("r#")
        .map(|(at, prefix)| (at, at + prefix.len()))
        .filter(|&(at, name)| {
            let end = name + b[name..].iter().take_while(|&&c| is_identifier(c)).count();
            !(at > 0 && is_identifier(b[at - 1])) && end > name && !is_keyword(&code[name..end])
        })
        .collect()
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

/// The word at token `i`, or `None` for any other token and past the last one.
pub(super) fn word(tokens: &[(usize, Token)], i: usize) -> Option<&str> {
    match tokens.get(i) {
        Some((_, Token::Word(word))) => Some(word),
        _ => None,
    }
}

/// Whether token `i` is `c`.
pub(super) fn punct(tokens: &[(usize, Token)], i: usize, c: char) -> bool {
    matches!(tokens.get(i), Some((_, Token::Punct(p))) if *p == c)
}

/// Where `token` ends.
pub(super) fn end_of((at, token): &(usize, Token)) -> usize {
    at + match token {
        Token::Word(word) => word.len(),
        Token::PathSep => 2,
        Token::Punct(_) => 1,
    }
}

/// The index after the group that opens at token `i` (`(`, `[` or `{`), or the end when it is not closed.
pub(super) fn past_group(tokens: &[(usize, Token)], i: usize) -> usize {
    let mut depth = 0;
    for (j, (_, token)) in tokens.iter().enumerate().skip(i) {
        match token {
            Token::Punct('(' | '[' | '{') => depth += 1,
            Token::Punct(')' | ']' | '}') => {
                depth -= 1;
                if depth <= 0 {
                    return j + 1;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

/// The index after the visibility and the qualifiers (`pub(crate) const unsafe`) of the item whose head starts at token
/// `i`: the one of its keyword.
pub(super) fn past_qualifiers(tokens: &[(usize, Token)], mut i: usize) -> usize {
    if word(tokens, i) == Some("pub") {
        i += 1;
        if punct(tokens, i, '(') {
            i = past_group(tokens, i);
        }
    }
    // Qualifiers, which `const` is only when a `fn` or another qualifier follows it
    loop {
        match word(tokens, i) {
            Some("async" | "unsafe" | "safe" | "default" | "auto") => i += 1,
            Some("const")
                if matches!(
                    word(tokens, i + 1),
                    Some("fn" | "unsafe" | "async" | "extern")
                ) =>
            {
                i += 1
            }
            Some("extern") if word(tokens, i + 1) != Some("crate") => i += 1,
            _ => break,
        }
    }
    i
}

/// The index after the item whose head ends at token `from`: past the first `;` outside any group, or, when
/// `brace_ends`, past the first `{ }` group outside any other (a body ends the item; a braced value does not).
/// The `< >` of generics are a group too: a `{` between them is a const argument or a default, not a body. In a
/// head every `<` opens generics, as an expression there is only inside braces, and a `>` closes them unless it
/// ends `->`.
pub(super) fn item_end(
    tokens: &[(usize, Token)],
    from: usize,
    hi: usize,
    brace_ends: bool,
) -> usize {
    let mut j = from;
    let mut angles = 0usize;
    while j < hi {
        match tokens[j].1 {
            Token::Punct('(' | '[') => j = past_group(tokens, j),
            Token::Punct('<') => {
                angles += 1;
                j += 1;
            }
            Token::Punct('>') if !is_arrow(tokens, j) => {
                angles = angles.saturating_sub(1);
                j += 1;
            }
            Token::Punct('{') => {
                j = past_group(tokens, j);
                if brace_ends && angles == 0 {
                    return j.min(hi);
                }
            }
            Token::Punct(';') => return j + 1,
            _ => j += 1,
        }
    }
    hi
}

/// `code` with each byte range of `ranges` blanked with spaces, its line breaks kept.
pub(super) fn blanked(code: &str, ranges: &[(usize, usize)]) -> String {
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
pub(super) enum Kind {
    Comment,
    /// A string or a character literal, prefixed forms and raw strings included
    Literal,
}

/// Every comment and literal of a source, in order: its kind and its byte range.
pub(super) fn spans(source: &str) -> Vec<(Kind, usize, usize)> {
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
    fn a_raw_identifier_that_is_no_keyword_is_the_name_without_its_prefix() {
        let source = "use r#std::r#env; fn r#match(r#a: r#u8) { br#x; r#\"r#b\"#; r#dyn }";
        assert_eq!(
            code(source),
            "use   std::  env; fn r#match(  a:   u8) { br#x;         ; r#dyn }"
        );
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
}
