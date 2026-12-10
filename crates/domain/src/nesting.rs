//! The nesting check: no file of code nests deeper than a person writes.
//!
//! - **What a level is:** an open bracket, `(`, `[` or `{`, that is not closed yet, and in Python an indented block as
//!   well, as Python writes a block with its indentation where the other languages write it in braces. A bracket in a
//!   string or a comment is no level. The readers give the levels as the language's tokens show them, each with its
//!   byte offset ([`Step`]), and [`deepest`] counts them: Python's from Ruff's tokens, TypeScript's from oxc's, and
//!   Rust's from Rotproof's own scanner ([`in_rust`]).
//! - **Fails:** a file whose code goes more than [`LIMIT`] levels deep, at the first place it does. A person writes
//!   code some twenty levels deep at most, and a tool writes it deeper: such a file is generated or minified code,
//!   which belongs where no check reads it, or code to split. It is read all the same, and every other check judges
//!   it.
//! - The files are those the marker check reads (`markers.rs`): the code of the layers and of the entry files, and
//!   none that `unchecked` or `moving` lists.

use crate::text::line_of;

/// The deepest a file of code may nest. Measured on 2026-12-11: hand-written code nested 21 levels at most in 23,366
/// files of projects on one machine, and 30 in 15,350 files of Rust crates; generated and minified code in
/// `node_modules` reached 87 in 60,671 files.
pub const LIMIT: usize = 50;

/// The heading a file nested too deep is printed under.
pub fn heading() -> String {
    format!(
        "no file of code nests deeper than a person writes (more than {LIMIT} levels of brackets, and of indented \
         blocks in Python)"
    )
}

/// One step of a nesting: a level opened or closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    In,
    Out,
}

/// How deep a file nests, and where.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Deepest {
    /// The most levels open at once
    pub depth: usize,
    /// The byte offset of the step that first opened that many
    pub at: usize,
}

/// How deep the `steps` of a file, in the order of the file, each with its byte offset, nest. A level closed that was
/// never opened (a stray bracket a parser recovers from) closes nothing.
pub fn deepest(steps: &[(usize, Step)]) -> Deepest {
    let mut open = 0usize;
    let mut found = Deepest::default();
    for &(at, step) in steps {
        match step {
            Step::In => {
                open += 1;
                if open > found.depth {
                    found = Deepest { depth: open, at };
                }
            }
            Step::Out => open = open.saturating_sub(1),
        }
    }
    found
}

/// How deep the brackets of a Rust file nest, read from its code alone (`rust::code`), so that a bracket in a string,
/// a character literal or a comment is no level.
pub fn in_rust(source: &str) -> Deepest {
    let code = crate::rust::code(source);
    let steps: Vec<_> = code
        .bytes()
        .enumerate()
        .filter_map(|(at, b)| match b {
            b'(' | b'[' | b'{' => Some((at, Step::In)),
            b')' | b']' | b'}' => Some((at, Step::Out)),
            _ => None,
        })
        .collect();
    deepest(&steps)
}

/// The finding for the file at `path`, whose text is `source`, when it nests deeper than [`LIMIT`].
pub fn finding(path: &str, source: &str, deepest: Deepest) -> Option<String> {
    (deepest.depth > LIMIT).then(|| {
        format!(
            "{path}:{}: the code nests {} levels deep here, more than {LIMIT}: no person writes it so, so it is code a \
             tool made (generated or minified) or code to split. Split it; or let git ignore what a build generates, as \
             no check reads it then; or move it out of the layers and list it in unchecked in .config/rotproof.toml, \
             which the person decides",
            line_of(source, deepest.at),
            deepest.depth
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(text: &str) -> Vec<(usize, Step)> {
        text.char_indices()
            .filter_map(|(at, c)| match c {
                '(' => Some((at, Step::In)),
                ')' => Some((at, Step::Out)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_deepest_nesting_is_found_where_it_first_opens() {
        assert_eq!(deepest(&steps("")), Deepest::default());
        assert_eq!(deepest(&steps("()")), Deepest { depth: 1, at: 0 });
        // The first place that reaches the depth, not a later one as deep
        assert_eq!(deepest(&steps("(()) (())")), Deepest { depth: 2, at: 1 });
        assert_eq!(deepest(&steps("() ((()))")), Deepest { depth: 3, at: 5 });
        // A stray close closes nothing, and the levels after it count from zero
        assert_eq!(deepest(&steps("))(()")), Deepest { depth: 2, at: 3 });
        // A level never closed still counts
        assert_eq!(deepest(&steps("(((")), Deepest { depth: 3, at: 2 });
    }

    #[test]
    fn a_bracket_of_rust_in_a_string_a_character_or_a_comment_is_no_level() {
        assert_eq!(
            in_rust("fn f() { g([1, (2)]); }\n"),
            Deepest { depth: 4, at: 15 }
        );
        let quoted =
            "fn f() { let a = \"((((\"; let b = '('; let c = r#\"[[\"#; } // {{{{\n/* (((( */\n";
        assert_eq!(in_rust(quoted).depth, 1);
    }

    #[test]
    fn a_file_fails_only_past_the_limit_and_is_named_at_the_line_it_goes_past() {
        let at = |depth| "(".repeat(depth) + &")".repeat(depth);
        let source = |depth| format!("x\n{}\n", at(depth));
        assert_eq!(
            finding("a.rs", &source(LIMIT), in_rust(&source(LIMIT))),
            None
        );
        let over = source(LIMIT + 1);
        let found = finding("a.rs", &over, in_rust(&over)).unwrap();
        assert!(
            found.starts_with("a.rs:2: the code nests 51 levels deep here, more than 50"),
            "{found}"
        );
    }
}
