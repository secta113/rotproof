//! The body of each function of a file, as tokens every language's reader gives in one form: what the check of copies
//! compares. A reader says what each token is ([`Token`]) and where each function and its body are ([`Found`]); here
//! the two are put together, the same for every language.
//!
//! **Every function with a body is found,** wherever it is written: a method, a function in a function, one under an
//! `if`, one given as an argument. A `lambda` of Python and a closure of Rust are no function here. The outline
//! (`definitions.rs`) holds only what a key can name, so it is not what a reader finds them by. One that stands in
//! [`DEEPEST`] others or more is left out.
//!
//! **What a formatter writes one way or another by the width of a line is taken out,** as the same function stands
//! deeper in one place than in another:
//!
//! - **Left out by the readers:** comments, docstrings, line breaks, the parentheses round a whole value (`return (a
//!   and b)`), the braces round the one value of a `match` arm or a closure, the quotes between two strings that are
//!   one (`"a" "b"`), and in Python which quotes they are, the break in a string that Rust carries on in the next line,
//!   the mark before the first type of a union, the one after the last member of a type, and `{" "}` in the text of an
//!   element, which is the space it writes.
//! - **Left out here:** a comma before the bracket that closes a list.
//! - **Joined here:** literals written one after the other, which are one (the pieces of an f-string, and of a string
//!   written in several).
//!
//! What a formatter writes one way everywhere (quotes in TypeScript, semicolons, a block on lines of its own) stays as
//! it is written: in a project that runs one, every copy has it alike.

/// One token of the code of a body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Token {
    /// A name: of a variable, a function, a type, an attribute. A word that is a keyword only in some places (`type`,
    /// `match` in Python, `source` in TypeScript) is a name too, as it is mostly used as one
    Name(String),
    /// A string, a number, a regular expression or the text of an element, as it is written. A string that takes names
    /// (`f"{x}"`, a template) is a literal for each piece of its text, with the tokens of what it takes between them
    Literal(String),
    /// A keyword, an operator or a bracket. `True`, `false` and `None` are keywords: a copy that differs in one does
    /// something else. The comma of a tuple of one value is [`Token::ONE`], as it is no comma of a list
    Mark(String),
    /// Where an indented block starts, in Python, where no bracket says so
    In,
    /// Where an indented block ends
    Out,
}

impl Token {
    /// The comma that makes one value a tuple (`(x,)`): `(x)` is another value, so no formatter takes it out.
    pub const ONE: &str = "(,)";
}

/// One function of a file, as its reader found it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its names from the outermost: the classes, modules and functions around it, and its own. One with no name has
    /// that of what it is given to (a variable, a key), and [`ANONYMOUS`] when it is given to nothing
    pub names: Vec<String>,
    /// Where it starts and ends, in bytes, its decorators, attributes and comments not held: which function holds which
    pub start: usize,
    pub end: usize,
    /// Where its body is, without what opens and closes it (braces, a docstring)
    pub body: (usize, usize),
}

/// The most names a function that is read goes by: as many as the levels a person's code nests, so a file that has more
/// is one some tool wrote, which the check of the nesting names. Each body holds that of every function in it, so
/// thousands of them in each other would make of a small file more tokens than fit in memory.
pub const DEEPEST: usize = crate::nesting::LIMIT;

/// The name of a function that has none and is given to nothing that has one.
pub const ANONYMOUS: &str = "(anonymous)";

/// The body of one function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// As [`Found::names`]
    pub names: Vec<String>,
    /// As [`Found::start`]
    pub start: usize,
    pub end: usize,
    pub tokens: Vec<Token>,
}

impl Body {
    /// How long the body is: its tokens, without the marks of an indented block, which only one language has.
    pub fn size(&self) -> usize {
        self.tokens
            .iter()
            .filter(|token| !matches!(token, Token::In | Token::Out))
            .count()
    }
}

/// The body of each function in `found`, in the order they are written, cut from `tokens`: every token of the file,
/// each with its byte offset, in the order of the file. An empty body has no token.
pub fn bodies(mut found: Vec<Found>, tokens: &[(usize, Token)]) -> Vec<Body> {
    found.sort_by_key(|function| (function.start, std::cmp::Reverse(function.end)));
    found
        .into_iter()
        .map(|function| {
            let (from, to) = function.body;
            let first = tokens.partition_point(|(at, _)| *at < from);
            let after = tokens.partition_point(|(at, _)| *at < to).max(first);
            Body {
                names: function.names,
                start: function.start,
                end: function.end,
                tokens: tidy(tokens[first..after].iter().map(|(_, token)| token)),
            }
        })
        .collect()
}

/// The tokens without what a formatter decides (see the module).
fn tidy<'t>(tokens: impl Iterator<Item = &'t Token>) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    for token in tokens {
        match (out.last_mut(), token) {
            (Some(Token::Literal(before)), Token::Literal(text)) => {
                before.push_str(text);
                continue;
            }
            (Some(Token::Mark(comma)), Token::Mark(closing))
                if comma == "," && matches!(closing.as_str(), ")" | "]" | "}" | ">") =>
            {
                out.pop();
            }
            _ => {}
        }
        out.push(token.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(text: &str) -> Token {
        Token::Mark(text.into())
    }

    fn name(text: &str) -> Token {
        Token::Name(text.into())
    }

    fn literal(text: &str) -> Token {
        Token::Literal(text.into())
    }

    fn found(name: &str, start: usize, end: usize, body: (usize, usize)) -> Found {
        Found {
            names: vec![name.to_string()],
            start,
            end,
            body,
        }
    }

    #[test]
    fn a_body_is_the_tokens_of_its_range_in_the_order_the_functions_are_written() {
        // f ( ) { a } g
        let tokens = [
            (0, name("f")),
            (1, mark("(")),
            (2, mark(")")),
            (3, mark("{")),
            (4, name("a")),
            (5, mark("}")),
            (6, name("g")),
        ];
        let functions = vec![
            found("empty", 6, 9, (7, 7)),
            found("inner", 0, 5, (4, 4)),
            found("f", 0, 6, (4, 5)),
        ];
        let read = bodies(functions, &tokens);
        let names: Vec<&str> = read.iter().map(|body| body.names[0].as_str()).collect();
        assert_eq!(names, ["f", "inner", "empty"]);
        assert_eq!((read[0].start, read[0].end), (0, 6));
        assert_eq!(read[0].tokens, [name("a")]);
        assert_eq!(read[2].tokens, []);
    }

    #[test]
    fn what_a_formatter_decides_is_taken_out() {
        let tokens = [
            name("f"),
            mark("("),
            literal("\"a"),
            literal("b\""),
            mark(","),
            mark(")"),
            mark(","),
            name("x"),
            mark(Token::ONE),
            mark(")"),
        ];
        assert_eq!(
            tidy(tokens.iter()),
            [
                name("f"),
                mark("("),
                literal("\"ab\""),
                mark(")"),
                mark(","),
                name("x"),
                mark(Token::ONE),
                mark(")"),
            ]
        );
    }

    #[test]
    fn the_size_of_a_body_leaves_out_where_its_blocks_start_and_end() {
        let body = Body {
            names: vec!["f".into()],
            start: 0,
            end: 9,
            tokens: vec![
                mark("if"),
                name("x"),
                mark(":"),
                Token::In,
                mark("pass"),
                Token::Out,
            ],
        };
        assert_eq!(body.size(), 4);
    }
}
