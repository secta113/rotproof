//! The check of `unsafe` in Rust: every `unsafe` the code writes says, beside it, why it is sound.
//!
//! - **What uses `unsafe` says why it is sound in a `// SAFETY:` comment:** an `unsafe` block, an `unsafe impl`, an
//!   `unsafe extern` block and an unsafe attribute (`#[unsafe(no_mangle)]`), and any other `unsafe` this does not
//!   tell. The comment stands on the lines just above the line the `unsafe` is on (above the attribute it is in),
//!   with nothing but comments and attributes between them, or, for a block, first inside it. A line of it starts
//!   with `SAFETY:` (in any case), and a reason follows, on that line or the lines of the comment after it: an empty
//!   `// SAFETY:` gives none.
//! - **What declares `unsafe` says what its caller must keep in a `# Safety` section of its doc:** an `unsafe fn` and
//!   an `unsafe trait`, a heading of any level in a `///` or `/** */` comment above it, with text under it. A method
//!   of an `impl` of a trait keeps the trait's section and is not read, and an item of an `extern` block is covered by
//!   the block's comment.
//! - **Not read:** a function pointer type (`unsafe fn(u8)`, `unsafe extern "C" fn(u8)`), which names a type and
//!   claims nothing; an `unsafe` in a string or a comment; and a raw identifier (`r#unsafe`).
//!
//! The files are those the marker check reads (`markers.rs`), tests included. A comment is the reason, so no approval
//! and no baseline covers a finding: the way out is to write it.

use crate::layers::Language;
use crate::rust::{Token, code, comments, tokens};
use crate::text::{line_of, line_text};

/// The heading an `unsafe` that does not say why it is sound is printed under.
pub const HEADING: &str = "every unsafe says why it is sound (`// SAFETY:` and the reason just above an unsafe \
                           block, an unsafe impl, an unsafe extern block or an unsafe attribute; a `# Safety` section \
                           in the doc of an unsafe fn or an unsafe trait, which says what its caller must keep)";

const GUIDE_RUST: &str = include_str!("../../../project/rotproof/safety-rust.md.in");

/// What the guide says of this rule in the section on the layers, for a project in `language`: the rule is Rust's.
pub fn guide(language: Language) -> &'static str {
    match language {
        Language::Rust => GUIDE_RUST,
        Language::Python | Language::TypeScript => "",
    }
}

/// What an `unsafe` needs beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// A `// SAFETY:` comment with the reason: it uses `unsafe`
    Reason,
    /// A `# Safety` section in its doc: it declares what a caller must keep
    Section,
}

/// What a brace opens, as far as this check asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opens {
    /// The body of an `impl` of a trait, whose methods keep the trait's section
    TraitImpl,
    /// An `extern` block, whose items its comment covers
    Extern,
    Other,
}

/// One line of a comment, as the check reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    /// The line's text without the comment's delimiters, trimmed
    text: String,
    /// Whether it is a line of an outer doc comment (`///`, `/** */`)
    doc: bool,
}

/// Each `unsafe` of a Rust source that does not say why it is sound, as `path:line: what it lacks` and the line under
/// it.
pub fn in_file(path: &str, source: &str) -> Vec<String> {
    let code = code(source);
    let tokens = tokens(&code);
    let lines = Lines::new(source, &code, &tokens);
    let mut found = Vec::new();
    let mut opened: Vec<Opens> = Vec::new();
    let mut said = Vec::new();
    for (i, (at, token)) in tokens.iter().enumerate() {
        match token {
            Token::Punct('{') => opened.push(opens(&tokens, i)),
            Token::Punct('}') => {
                opened.pop();
            }
            Token::Word(word) if word == "unsafe" && !is_raw(&tokens, i) => {
                if opened.contains(&Opens::Extern) {
                    continue;
                }
                let Some(need) = need(&tokens, i, opened.last() == Some(&Opens::TraitImpl)) else {
                    continue;
                };
                let line = lines.start_of(*at);
                let says = match need {
                    Need::Reason => {
                        lines.above(line).iter().any(|group| has_reason(group))
                            || has_reason(&lines.inside(&tokens, i))
                    }
                    Need::Section => has_section(&lines.above(line).concat()),
                };
                // Two `unsafe` on one line are said once, as one comment above the line covers both
                if !says && !said.contains(&(line, need)) {
                    said.push((line, need));
                    let number = line + 1;
                    let lacks = match need {
                        Need::Reason => "no `// SAFETY:` comment with the reason just above it",
                        Need::Section => "no `# Safety` section in its doc",
                    };
                    found.push(format!(
                        "{path}:{number}: {lacks}\n{}",
                        line_text(source, number)
                    ));
                }
            }
            _ => {}
        }
    }
    found
}

/// Whether the `unsafe` at token `i` is the raw identifier `r#unsafe`, which is a name.
fn is_raw(tokens: &[(usize, Token)], i: usize) -> bool {
    i >= 2
        && tokens[i - 1].1 == Token::Punct('#')
        && tokens[i - 1].0 + 1 == tokens[i].0
        && tokens[i - 2].1 == Token::Word("r".into())
        && tokens[i - 2].0 + 1 == tokens[i - 1].0
}

/// What the `{` at token `i` opens, from what stands before it since the last `;`, `{` or `}`: an `extern` block when
/// `extern` is right before it (the ABI's string is blanked), the body of an `impl` of a trait when that holds `impl`
/// and a `for` that starts no bound of a lifetime (`for<'a>`), and anything else otherwise.
fn opens(tokens: &[(usize, Token)], i: usize) -> Opens {
    let start = tokens[..i]
        .iter()
        .rposition(|(_, t)| matches!(t, Token::Punct(';' | '{' | '}')))
        .map_or(0, |p| p + 1);
    let head = &tokens[start..i];
    let word = |j: usize, w: &str| matches!(&head[j].1, Token::Word(x) if x == w);
    if !head.is_empty() && word(head.len() - 1, "extern") {
        return Opens::Extern;
    }
    let has_impl = (0..head.len()).any(|j| word(j, "impl"));
    let has_for = (0..head.len())
        .any(|j| word(j, "for") && head.get(j + 1).map(|t| &t.1) != Some(&Token::Punct('<')));
    if has_impl && has_for {
        Opens::TraitImpl
    } else {
        Opens::Other
    }
}

/// What the `unsafe` at token `i` needs, from the tokens after it; `None` for a function pointer type and for a method
/// of an `impl` of a trait (`in_trait_impl`).
fn need(tokens: &[(usize, Token)], i: usize, in_trait_impl: bool) -> Option<Need> {
    let word =
        |j: usize, w: &str| matches!(tokens.get(j).map(|t| &t.1), Some(Token::Word(x)) if x == w);
    let punct = |j: usize, c: char| tokens.get(j).map(|t| &t.1) == Some(&Token::Punct(c));
    // `unsafe fn` and `unsafe extern "C" fn`: a declaration, or a type when `(` follows `fn`
    let function = if word(i + 1, "fn") {
        Some(i + 2)
    } else if word(i + 1, "extern") && word(i + 2, "fn") {
        Some(i + 3)
    } else {
        None
    };
    if let Some(after) = function {
        if punct(after, '(') || in_trait_impl {
            return None;
        }
        return Some(Need::Section);
    }
    if word(i + 1, "trait") || (word(i + 1, "auto") && word(i + 2, "trait")) {
        return Some(Need::Section);
    }
    // A block, an `impl`, an `extern` block, an attribute (`unsafe(..)`), and whatever else this does not tell
    Some(Need::Reason)
}

/// Whether a run of comment lines says why something is sound: a line that starts with `SAFETY:`, in any case, and
/// a reason after it, on that line or a later one of the run.
fn has_reason(pieces: &[Piece]) -> bool {
    pieces.iter().enumerate().any(|(j, piece)| {
        let text = &piece.text;
        let starts = text.len() >= 7
            && text.is_char_boundary(7)
            && text[..7].eq_ignore_ascii_case("SAFETY:");
        starts
            && (!text[7..].trim().is_empty() || pieces[j + 1..].iter().any(|p| !p.text.is_empty()))
    })
}

/// Whether the doc lines among `pieces` hold a `# Safety` section (a heading of any level, in any case) with text
/// under it before the next heading.
fn has_section(pieces: &[Piece]) -> bool {
    let doc: Vec<&str> = pieces
        .iter()
        .filter(|p| p.doc)
        .map(|p| p.text.as_str())
        .collect();
    doc.iter().enumerate().any(|(j, text)| {
        heading(text).is_some_and(|title| title.eq_ignore_ascii_case("safety"))
            && doc[j + 1..]
                .iter()
                .take_while(|text| heading(text).is_none())
                .any(|text| !text.is_empty())
    })
}

/// The title of a markdown heading (`# Safety`, `## Safety`), or `None` when the line is no heading.
fn heading(text: &str) -> Option<&str> {
    let title = text.trim_start_matches('#');
    (title.len() < text.len() && (title.is_empty() || title.starts_with([' ', '\t'])))
        .then(|| title.trim())
}

/// The lines of a source, as the check walks them up from an `unsafe`.
struct Lines {
    /// The byte offset each line starts at
    starts: Vec<usize>,
    /// What each line is
    kinds: Vec<Kind>,
    /// The comment lines on each line
    pieces: Vec<Vec<Piece>>,
    /// The comments of the source, each with its byte offset and text
    comments: Vec<(usize, String)>,
    /// The byte ranges of the attributes of the code
    attributes: Vec<(usize, usize)>,
}

/// What a line holds, as the walk up from an `unsafe` reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Only comments
    Comment,
    /// Only attributes, and comments after them
    Attribute,
    /// Code, or nothing: the walk stops
    Other,
}

impl Lines {
    fn new(source: &str, code: &str, tokens: &[(usize, Token)]) -> Self {
        let mut starts = vec![0];
        starts.extend(source.match_indices('\n').map(|(at, _)| at + 1));
        let comments = comments(source);
        let mut pieces = vec![Vec::new(); starts.len()];
        for (at, text) in &comments {
            let first = line_of(source, *at) - 1;
            for (j, piece) in split(text).into_iter().enumerate() {
                if let Some(on) = pieces.get_mut(first + j) {
                    on.push(piece);
                }
            }
        }
        let attributes = attributes(tokens);
        let kinds = (0..starts.len())
            .map(|k| {
                let end = starts.get(k + 1).map_or(code.len(), |&next| next - 1);
                let line = &code[starts[k]..end];
                if line.trim().is_empty() {
                    if pieces[k].is_empty() {
                        Kind::Other
                    } else {
                        Kind::Comment
                    }
                } else {
                    let all =
                        line.char_indices()
                            .filter(|(_, c)| !c.is_whitespace())
                            .all(|(at, _)| {
                                attributes
                                    .iter()
                                    .any(|&(lo, hi)| (lo..hi).contains(&(starts[k] + at)))
                            });
                    if all { Kind::Attribute } else { Kind::Other }
                }
            })
            .collect();
        Lines {
            starts,
            kinds,
            pieces,
            comments,
            attributes,
        }
    }

    /// The line (from 0) an `unsafe` at `at` is read from: the line of the attribute it stands in, or its own.
    fn start_of(&self, at: usize) -> usize {
        let at = self
            .attributes
            .iter()
            .find(|&&(lo, hi)| (lo..hi).contains(&at))
            .map_or(at, |&(lo, _)| lo);
        self.starts.partition_point(|&start| start <= at) - 1
    }

    /// The comment lines just above line `line` (from 0), up to the first line that is neither comments nor attributes,
    /// in the order of the source: one group for each run of comment lines, which an attribute line ends, and one for
    /// the comment after an attribute.
    fn above(&self, line: usize) -> Vec<Vec<Piece>> {
        let mut groups: Vec<Vec<Piece>> = Vec::new();
        let mut run: Vec<Piece> = Vec::new();
        for k in (0..line).rev() {
            match self.kinds[k] {
                Kind::Comment => {
                    for piece in self.pieces[k].iter().rev() {
                        run.push(piece.clone());
                    }
                }
                Kind::Attribute => {
                    groups.push(std::mem::take(&mut run));
                    groups.push(self.pieces[k].clone());
                }
                Kind::Other => break,
            }
        }
        groups.push(run);
        for group in &mut groups {
            group.reverse();
        }
        groups.reverse();
        groups.retain(|group| !group.is_empty());
        groups
    }

    /// The comment lines first inside the block the `unsafe` at token `i` opens, before its first token: none when no
    /// `{` follows it.
    fn inside(&self, tokens: &[(usize, Token)], i: usize) -> Vec<Piece> {
        let Some((open, Token::Punct('{'))) = tokens.get(i + 1) else {
            return Vec::new();
        };
        let until = tokens.get(i + 2).map_or(usize::MAX, |(at, _)| *at);
        self.comments
            .iter()
            .filter(|(at, _)| (*open..until).contains(at))
            .flat_map(|(_, text)| split(text))
            .collect()
    }
}

/// The byte ranges of the attributes of the code (`#[..]`, `#![..]`), each from its `#` to past its `]`.
fn attributes(tokens: &[(usize, Token)]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let open = match (
            tokens.get(i + 1).map(|t| &t.1),
            tokens.get(i + 2).map(|t| &t.1),
        ) {
            (Some(Token::Punct('[')), _) => Some(i + 1),
            (Some(Token::Punct('!')), Some(Token::Punct('['))) => Some(i + 2),
            _ => None,
        };
        let (Token::Punct('#'), Some(open)) = (&tokens[i].1, open) else {
            i += 1;
            continue;
        };
        let mut depth = 0usize;
        let mut end = tokens.len();
        for (j, (_, token)) in tokens.iter().enumerate().skip(open) {
            match token {
                Token::Punct('[') => depth += 1,
                Token::Punct(']') => {
                    depth -= 1;
                    if depth == 0 {
                        end = j;
                        break;
                    }
                }
                _ => {}
            }
        }
        let hi = tokens.get(end).map_or(usize::MAX, |(at, _)| at + 1);
        found.push((tokens[i].0, hi));
        i = end + 1;
    }
    found
}

/// The lines of one comment, each without the comment's delimiters: `//`, `///` and `//!`, `/*`, `/**` and `/*!`
/// with `*/`, and the `*` a line inside a block comment starts with.
fn split(comment: &str) -> Vec<Piece> {
    let doc = (comment.starts_with("///") && !comment.starts_with("////"))
        || (comment.starts_with("/**") && !comment.starts_with("/***") && comment != "/**/");
    let block = comment.starts_with("/*");
    let count = comment.lines().count();
    comment
        .lines()
        .enumerate()
        .map(|(j, line)| {
            let mut text = line.trim();
            if j == 0 {
                for opener in ["///", "//!", "//", "/**", "/*!", "/*"] {
                    if let Some(rest) = text.strip_prefix(opener) {
                        text = rest;
                        break;
                    }
                }
            } else if block {
                text = text
                    .strip_prefix('*')
                    .filter(|rest| !rest.starts_with('/'))
                    .unwrap_or(text);
            }
            if block && j + 1 == count {
                text = text.strip_suffix("*/").unwrap_or(text);
            }
            Piece {
                text: text.trim().to_string(),
                doc,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines of `source` that fail, with what each lacks: `R` for the reason, `S` for the section.
    fn failing(source: &str) -> Vec<(usize, char)> {
        in_file("a.rs", source)
            .iter()
            .map(|found| {
                let (head, _) = found.split_once('\n').unwrap();
                let rest = head.strip_prefix("a.rs:").unwrap();
                let (line, lacks) = rest.split_once(": ").unwrap();
                let kind = if lacks.contains("SAFETY") { 'R' } else { 'S' };
                (line.parse().unwrap(), kind)
            })
            .collect()
    }

    #[test]
    fn a_block_with_a_reason_just_above_or_first_inside_passes() {
        let source = "\
fn f(p: *const u8) -> u8 {
    // SAFETY: p points to a live byte
    let a = unsafe { *p };
    let b = unsafe {
        // SAFETY: as above
        *p
    };
    let c = unsafe { /* SAFETY: as above */ *p };
    // safety:
    // in any case, and with the reason on the next line
    unsafe { *p }
}
";
        assert_eq!(failing(source), []);
    }

    #[test]
    fn a_block_without_a_reason_fails_once_for_its_line() {
        let source = "\
fn f(p: *const u8) -> u8 {
    let a = unsafe { *p };
    // SAFETY:
    let b = unsafe { *p };
    // SAFETY: p is live

    let c = unsafe { *p };
    // SAFETY: above the statement, not the line the unsafe is on
    let d = g(
        unsafe { *p },
    );
    // SAFETY: two on one line take one comment
    let e = unsafe { *p } + unsafe { *p };
    let f = unsafe { *p } + unsafe { *p };
    let s = \"unsafe { }\"; // SAFETY: after code, and unsafe in a string or a comment is none
    let g = unsafe { *p };
    a
}
";
        // None, an empty `SAFETY:`, a blank line between, one above the statement, and one after code all fail
        assert_eq!(
            failing(source),
            [
                (2, 'R'),
                (4, 'R'),
                (7, 'R'),
                (10, 'R'),
                (14, 'R'),
                (16, 'R')
            ]
        );
    }

    #[test]
    fn an_impl_an_extern_block_and_an_attribute_need_a_reason_and_attributes_may_stand_between() {
        let source = "\
// SAFETY: the counter is atomic
unsafe impl Sync for Counter {}
unsafe impl Send for Counter {}
// SAFETY: the signatures are those of libm
unsafe extern \"C\" {
    pub unsafe fn sqrt(x: f64) -> f64;
    pub safe fn cos(x: f64) -> f64;
}
unsafe extern \"C\" {}
/// Exported for C.
///
/// # Safety
/// `p` is a live byte.
// SAFETY: no other symbol has this name
#[unsafe(no_mangle)]
pub unsafe extern \"C\" fn read(p: *const u8) -> u8 {
    // SAFETY: the caller's promise
    unsafe { *p }
}
/// Exported too, without the reason for its name.
#[unsafe(export_name = \"other\")]
#[inline]
pub extern \"C\" fn other() {}
// SAFETY: one comment above two attributes covers both
#[unsafe(no_mangle)]
#[unsafe(link_section = \".x\")]
pub extern \"C\" fn third() {}
";
        assert_eq!(failing(source), [(3, 'R'), (9, 'R'), (21, 'R')]);
    }

    #[test]
    fn a_declaration_needs_a_safety_section_in_its_doc() {
        let source = "\
/// Reads a byte.
///
/// # Safety
///
/// `p` points to a live byte.
#[inline]
pub unsafe fn read(p: *const u8) -> u8 {
    // SAFETY: the caller's promise
    unsafe { *p }
}
/// # Safety
pub unsafe fn empty() {}
// # Safety
// not a doc comment
pub const unsafe fn plain() {}
/** ## SAFETY
 * The implementor keeps the counter atomic.
 */
pub unsafe trait Counted {
    /// Reads the count.
    unsafe fn count(&self) -> u8;
}
unsafe auto trait Marker {}
";
        // An empty section, a section in a plain comment, a method of a trait without its own, and an auto trait
        assert_eq!(
            failing(source),
            [(12, 'S'), (15, 'S'), (21, 'S'), (23, 'S')]
        );
    }

    #[test]
    fn a_method_of_a_trait_impl_a_pointer_type_and_a_raw_name_are_not_read() {
        let source = "\
// SAFETY: Counting hands every call to System
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's layout
        unsafe { System.alloc(layout) }
    }
}
impl<F> Holder<F> where F: for<'a> Fn(&'a u8) {
    pub unsafe fn inherent(&self) {}
}
type Callback = unsafe extern \"system\" fn(u32) -> i32;
type Plain = unsafe fn(u8);
fn r#unsafe() {}
";
        // The method of an inherent impl is read, though its bound has a `for`
        assert_eq!(failing(source), [(9, 'S')]);
    }

    #[test]
    fn a_finding_names_the_line_and_shows_it() {
        assert_eq!(
            in_file("src/a.rs", "fn f() {\n    unsafe { g() }\n}\n"),
            ["src/a.rs:2: no `// SAFETY:` comment with the reason just above it\nunsafe { g() }"]
        );
    }

    #[test]
    fn the_guide_speaks_of_rust_alone() {
        assert!(guide(Language::Rust).contains("SAFETY:"));
        assert_eq!(guide(Language::Python), "");
        assert_eq!(guide(Language::TypeScript), "");
    }
}
