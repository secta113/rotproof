//! The body of each function of a Python file, as tokens, for the check of copies (`domain::bodies`): the tokens
//! Ruff's parser gives, cut by the functions of the syntax tree.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::iter;

use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::{
    Visitor, walk_arguments, walk_expr, walk_interpolated_string_element, walk_match_case,
    walk_pattern, walk_pattern_arguments, walk_stmt,
};
use ruff_python_ast::{
    AnyStringFlags, Arguments, Decorator, ExceptHandler, Expr, FStringPartRef,
    InterpolatedStringElement, MatchCase, Pattern, PatternArguments, PySourceType, Stmt,
    StringFlags,
};
use ruff_text_size::{Ranged, TextRange};

use domain::bodies::{Body, DEEPEST, Found, Token, bodies as cut};

use super::{docstrings, first_error};

/// The body of every function and method of the file, wherever it is written: in a function, under an `if` or a `try`.
/// A comment, a docstring and a line break are no part of it; where an indented block starts and ends is. A `lambda`
/// is no function here. `Err` with the first syntax error: how far the parser recovers says nothing of what the file
/// holds.
pub fn bodies(source: &str) -> Result<Vec<Body>, (usize, String)> {
    let parsed = ruff_python_parser::parse_unchecked_source(source, PySourceType::Python);
    if let Some(error) = first_error(source, &parsed) {
        return Err(error);
    }
    let body = &parsed.syntax().body;
    let docstrings = docstrings(body);
    let code: Vec<Code> = parsed
        .tokens()
        .iter()
        .map(|token| {
            let (kind, range) = token.as_tuple();
            let (start, end) = (range.start().to_usize(), range.end().to_usize());
            (start, end, kind, token.string_flags())
        })
        .filter(|(start, end, kind, _)| {
            !matches!(kind, TokenKind::Comment | TokenKind::NonLogicalNewline)
                && !docstrings
                    .iter()
                    .any(|(from, to)| from <= start && end <= to)
        })
        .collect();
    let mut functions = Functions::over(&code);
    functions.visit_body(body);
    let mut tokens: Vec<(usize, Token)> = functions
        .gaps
        .iter()
        .map(|at| (*at, Token::Literal(String::new())))
        .chain(
            code.iter()
                .filter(|(start, ..)| !functions.dropped.contains(start))
                .filter_map(|&(start, end, kind, flags)| {
                    let token = if functions.ones.contains(&start) {
                        Token::Mark(Token::ONE.to_string())
                    } else {
                        let text = &source[start..end];
                        let text = flags.map_or(text.into(), |flags| quoted(kind, flags, text));
                        let from = functions.opened.get(&start).unwrap_or(&0);
                        let to = text.len() - usize::from(functions.closed.contains(&end));
                        let text = &text[*from..to];
                        if functions.taking.contains(&start) {
                            Token::Literal(format!("f{text}"))
                        } else {
                            read(kind, text)?
                        }
                    };
                    Some((start, token))
                }),
        )
        .collect();
    // A gap comes before the token that starts where it is: the sort keeps the order of the two
    tokens.sort_by_key(|(at, _)| *at);
    Ok(cut(functions.found, &tokens))
}

/// A token of Ruff's that is code: where it starts and ends, its kind, and how it is quoted when it is of a string.
type Code = (usize, usize, TokenKind, Option<AnyStringFlags>);

/// The text of a token of a string as it is compared. One that is not in triple quotes is in `"`, whatever it is
/// written in: Ruff joins `'a "b" ' "c"` where the line has room, in one kind of quote, and leaves the two as they are
/// where it has none. A quote in it is written as it is there, `'` alone and `"` after a `\`, as Ruff writes the one it
/// has to. A brace that an f-string writes twice is one, as it is in the piece beside it that takes no name.
fn quoted(kind: TokenKind, flags: AnyStringFlags, text: &str) -> Cow<'_, str> {
    let middle = matches!(kind, TokenKind::FStringMiddle | TokenKind::TStringMiddle);
    let text: Cow<'_, str> = if middle {
        text.replace("{{", "{").replace("}}", "}").into()
    } else {
        text.into()
    };
    if flags.is_triple_quoted() {
        return text;
    }
    let inner = |text: &str| {
        if flags.is_raw_string() {
            text.to_string()
        } else {
            in_double_quotes(text)
        }
    };
    match kind {
        _ if middle => inner(&text).into(),
        TokenKind::String => {
            let open = flags.opener_len().to_usize();
            let prefix = &text[..open - 1];
            format!("{prefix}\"{}\"", inner(&text[open..text.len() - 1])).into()
        }
        _ => text.replace('\'', "\"").into(),
    }
}

/// `text`, of a string that is not raw, with each quote as it is written in `"`.
fn in_double_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars();
    while let Some(c) = rest.next() {
        match c {
            '\\' => match rest.next() {
                Some('\'') => out.push('\''),
                escaped => out.extend(iter::once(c).chain(escaped)),
            },
            '"' => out.push_str("\\\""),
            _ => out.push(c),
        }
    }
    out
}

/// What a token of Ruff's is, or `None` for one that is no code.
fn read(kind: TokenKind, text: &str) -> Option<Token> {
    let text = text.to_string();
    Some(match kind {
        TokenKind::Newline | TokenKind::EndOfFile => return None,
        TokenKind::Indent => Token::In,
        TokenKind::Dedent => Token::Out,
        // A soft keyword is a name wherever it starts no statement of its own
        TokenKind::Identifier
        | TokenKind::Case
        | TokenKind::Lazy
        | TokenKind::Match
        | TokenKind::Type => Token::Name(text),
        TokenKind::Int
        | TokenKind::Float
        | TokenKind::Complex
        | TokenKind::String
        | TokenKind::FStringStart
        | TokenKind::FStringMiddle
        | TokenKind::FStringEnd
        | TokenKind::TStringStart
        | TokenKind::TStringMiddle
        | TokenKind::TStringEnd => Token::Literal(text),
        _ => Token::Mark(text),
    })
}

/// The functions of a module as they are met, and the tokens a formatter writes or not by the width of the line.
struct Functions<'c> {
    code: &'c [Code],
    /// The parenthesis that closes each one, both by their place in `code`
    closing: HashMap<usize, usize>,
    found: Vec<Found>,
    /// The names of the classes and the functions around what is being read, from the outermost
    names: Vec<String>,
    /// Where the parentheses of a call, a class or a class pattern start: they hold arguments, and group nothing
    own: HashSet<usize>,
    /// Where the tokens to leave out start
    dropped: HashSet<usize>,
    /// Where the comma of each tuple of one value is
    ones: HashSet<usize>,
    /// Where each name an f-string takes starts and ends: the text there, which Ruff gives no token when it is empty
    gaps: Vec<usize>,
    /// Where each string that goes on the one before it starts, with how long its prefix and its quote are
    opened: HashMap<usize, usize>,
    /// Where each string that the next one goes on ends, after its quote
    closed: HashSet<usize>,
    /// Where each string starts that takes no name itself, and that one that does goes on
    taking: HashSet<usize>,
}

impl<'c> Functions<'c> {
    fn over(code: &'c [Code]) -> Self {
        let mut open = Vec::new();
        let mut closing = HashMap::new();
        for (i, (_, _, kind, _)) in code.iter().enumerate() {
            match kind {
                TokenKind::Lpar => open.push(i),
                TokenKind::Rpar => {
                    if let Some(at) = open.pop() {
                        closing.insert(at, i);
                    }
                }
                _ => {}
            }
        }
        Self {
            code,
            closing,
            found: Vec::new(),
            names: Vec::new(),
            own: HashSet::new(),
            dropped: HashSet::new(),
            ones: HashSet::new(),
            gaps: Vec::new(),
            opened: HashMap::new(),
            closed: HashSet::new(),
            taking: HashSet::new(),
        }
    }

    /// The place in `code` of the first token that starts at `offset` or after it.
    fn at(&self, offset: usize) -> usize {
        self.code.partition_point(|(start, ..)| *start < offset)
    }

    fn kind(&self, place: usize) -> Option<TokenKind> {
        self.code.get(place).map(|(_, _, kind, _)| *kind)
    }

    fn drop_at(&mut self, place: usize) {
        self.dropped
            .extend(self.code.get(place).map(|(start, ..)| *start));
    }

    /// Leave out the parentheses that open at `open`, with a comma before the closing one.
    fn drop_list(&mut self, open: usize) {
        if let Some(&close) = self.closing.get(&open) {
            self.drop_at(open);
            self.drop_at(close);
            if self.kind(close - 1) == Some(TokenKind::Comma) {
                self.drop_at(close - 1);
            }
        }
    }

    /// `value` stands where any value may, so parentheses round the whole of it say nothing. A tuple keeps its own, and
    /// so does a `yield`, which takes what comes after it.
    fn whole(&mut self, value: &Expr) {
        if !matches!(value, Expr::Yield(_) | Expr::YieldFrom(_)) {
            self.drop_around(value);
        }
    }

    /// Leave out the parentheses round the whole of `value`, a value or a pattern.
    fn drop_around(&mut self, value: &impl Ranged) {
        let mut open = self.at(value.start().to_usize());
        let mut close = self.at(value.end().to_usize());
        while open > 0
            && self.closing.get(&(open - 1)) == Some(&close)
            && !self.own.contains(&self.code[open - 1].0)
        {
            open -= 1;
            self.drop_at(open);
            self.drop_at(close);
            close += 1;
        }
    }

    /// As [`Self::whole`], where a tuple needs no parentheses either, as `return a, b`.
    fn listed(&mut self, value: &Expr) {
        self.whole(value);
        let Expr::Tuple(tuple) = value else {
            return;
        };
        let open = self.at(value.start().to_usize());
        let last = self.at(value.end().to_usize()).saturating_sub(1);
        match (tuple.parenthesized, tuple.elts.len()) {
            (_, 0) | (false, 1) => {}
            // The comma is what makes the one value a tuple
            (true, 1) => {
                self.drop_at(open);
                self.drop_at(last);
            }
            (true, _) => self.drop_list(open),
            (false, _) => {
                if self.kind(last) == Some(TokenKind::Comma) {
                    self.drop_at(last);
                }
            }
        }
    }

    /// `pattern` stands where any pattern may, as [`Self::listed`] says it of a value.
    fn listed_pattern(&mut self, pattern: &Pattern) {
        self.drop_around(pattern);
        if let Pattern::MatchSequence(sequence) = pattern
            && sequence.patterns.len() > 1
        {
            let open = self.at(pattern.start().to_usize());
            let last = self.at(pattern.end().to_usize()).saturating_sub(1);
            if self.closing.get(&open) == Some(&last) {
                self.drop_list(open);
            } else if self.kind(last) == Some(TokenKind::Comma) {
                self.drop_at(last);
            }
        }
    }

    /// The strings `parts` are one, written in several. Ruff joins them where the line has room, when neither is in
    /// triple quotes and they are both raw or neither: there the quotes between them say nothing ([`quoted`] makes them
    /// one kind).
    fn joined(&mut self, parts: &[(TextRange, AnyStringFlags)]) {
        let mut first = parts.first();
        for pair in parts.windows(2) {
            let [(before, one), next @ (after, other)] = pair else {
                continue;
            };
            if one.is_triple_quoted()
                || other.is_triple_quoted()
                || one.is_raw_string() != other.is_raw_string()
            {
                first = Some(next);
                continue;
            }
            self.closed.insert(before.end().to_usize());
            self.opened
                .insert(after.start().to_usize(), other.opener_len().to_usize());
            if let Some((start, of_first)) = first
                && other.is_interpolated_string()
                && !of_first.is_interpolated_string()
            {
                self.taking.insert(start.start().to_usize());
            }
        }
    }

    fn each(&mut self, values: &[Expr]) {
        for value in values {
            self.whole(value);
        }
    }

    /// The function `name`, which is written as `def` and runs `body`: after its docstring, from its first statement,
    /// which starts at its first decorator.
    fn function(&mut self, start: usize, end: usize, body: &[Stmt]) {
        if self.names.len() > DEEPEST {
            return;
        }
        let documented =
            matches!(body.first(), Some(Stmt::Expr(first)) if first.value.is_string_literal_expr());
        let from = body
            .get(usize::from(documented))
            .map_or(end, |first| match first {
                Stmt::FunctionDef(def) => first_of(&def.decorator_list, def.start().to_usize()),
                Stmt::ClassDef(class) => first_of(&class.decorator_list, class.start().to_usize()),
                other => other.start().to_usize(),
            });
        self.found.push(Found {
            names: self.names.clone(),
            start,
            end,
            body: (from, end),
        });
    }

    /// The values a statement holds where any value may stand.
    fn statement(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Return(given) => given.value.iter().for_each(|value| self.listed(value)),
            Stmt::Assign(assigned) => {
                assigned
                    .targets
                    .iter()
                    .for_each(|target| self.listed(target));
                self.listed(&assigned.value);
            }
            Stmt::AugAssign(assigned) => self.listed(&assigned.value),
            Stmt::AnnAssign(assigned) => assigned.value.iter().for_each(|value| self.listed(value)),
            Stmt::Expr(run) => self.listed(&run.value),
            Stmt::For(each) => {
                self.listed(&each.target);
                self.listed(&each.iter);
            }
            Stmt::Match(matched) => self.listed(&matched.subject),
            Stmt::TypeAlias(alias) => self.whole(&alias.value),
            Stmt::Delete(deleted) => match deleted.targets.as_slice() {
                [one] => self.listed(one),
                several => self.each(several),
            },
            Stmt::If(either) => {
                self.whole(&either.test);
                for clause in &either.elif_else_clauses {
                    clause.test.iter().for_each(|test| self.whole(test));
                }
            }
            Stmt::While(repeated) => self.whole(&repeated.test),
            // From Python 3.14 on `except A, B:` needs no parentheses
            Stmt::Try(tried) => {
                for ExceptHandler::ExceptHandler(handler) in &tried.handlers {
                    handler.type_.iter().for_each(|error| self.listed(error));
                }
            }
            Stmt::Assert(asserted) => {
                self.whole(&asserted.test);
                asserted.msg.iter().for_each(|said| self.whole(said));
            }
            Stmt::Raise(raised) => {
                raised.exc.iter().for_each(|error| self.whole(error));
                raised.cause.iter().for_each(|error| self.whole(error));
            }
            Stmt::With(with) => {
                // `with (a as b, c as d):`, whose parentheses hold the list and no value
                if let Some(first) = with.items.first() {
                    let mut open = self.at(with.start().to_usize());
                    while self.kind(open) != Some(TokenKind::With) && open + 1 < self.code.len() {
                        open += 1;
                    }
                    open += 1;
                    if self.kind(open) == Some(TokenKind::Lpar)
                        && self.code[open].0 < first.start().to_usize()
                        && self
                            .closing
                            .get(&open)
                            .is_some_and(|close| self.kind(close + 1) == Some(TokenKind::Colon))
                    {
                        self.drop_list(open);
                    }
                }
                for item in &with.items {
                    self.whole(&item.context_expr);
                }
            }
            Stmt::ImportFrom(import) => {
                let last = self.at(import.end().to_usize()).saturating_sub(1);
                if let Some(first) = import.names.first()
                    && self.kind(last) == Some(TokenKind::Rpar)
                {
                    self.drop_list(self.at(first.start().to_usize()).saturating_sub(1));
                }
            }
            _ => {}
        }
    }

    /// The values a value holds where any may stand, and the value itself where it ends by itself: parentheses round a
    /// name, a call or a list say nothing, wherever it stands.
    fn value(&mut self, value: &Expr) {
        match value {
            Expr::Name(_)
            | Expr::Attribute(_)
            | Expr::Call(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::FString(_)
            | Expr::TString(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_) => self.whole(value),
            Expr::Subscript(subscript) => {
                self.whole(value);
                self.listed(&subscript.slice);
            }
            Expr::List(list) => {
                self.whole(value);
                self.each(&list.elts);
            }
            Expr::Set(set) => {
                self.whole(value);
                self.each(&set.elts);
            }
            Expr::Dict(dict) => {
                self.whole(value);
                for item in dict.items.iter().filter(|item| item.key.is_some()) {
                    item.key.iter().for_each(|key| self.whole(key));
                    self.whole(&item.value);
                }
            }
            Expr::Tuple(tuple) => {
                self.each(&tuple.elts);
                if let [_] = tuple.elts.as_slice() {
                    let end = self.at(tuple.end().to_usize());
                    let comma = end.saturating_sub(1 + usize::from(tuple.parenthesized));
                    if self.kind(comma) == Some(TokenKind::Comma) {
                        self.ones.insert(self.code[comma].0);
                    }
                }
            }
            Expr::Lambda(lambda) => self.whole(&lambda.body),
            Expr::If(either) => self.whole(&either.orelse),
            Expr::Yield(given) => given.value.iter().for_each(|value| self.listed(value)),
            _ => {}
        }
    }
}

impl<'a> Visitor<'a> for Functions<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        self.statement(stmt);
        match stmt {
            Stmt::FunctionDef(def) => {
                self.names.push(def.name.to_string());
                self.function(def.name.start().to_usize(), def.end().to_usize(), &def.body);
                walk_stmt(self, stmt);
                self.names.pop();
            }
            Stmt::ClassDef(class) => {
                self.names.push(class.name.to_string());
                walk_stmt(self, stmt);
                self.names.pop();
            }
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, value: &'a Expr) {
        self.value(value);
        self.joined(&strings(value));
        walk_expr(self, value);
    }

    fn visit_annotation(&mut self, annotation: &'a Expr) {
        self.whole(annotation);
        self.visit_expr(annotation);
    }

    fn visit_match_case(&mut self, case: &'a MatchCase) {
        self.listed_pattern(&case.pattern);
        case.guard.iter().for_each(|guard| self.whole(guard));
        walk_match_case(self, case);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        if let Pattern::MatchSequence(sequence) = pattern {
            for inner in &sequence.patterns {
                self.drop_around(inner);
            }
            // `(x,)` and `x,` match one thing in a list, and `(x)` anything. `[x,]` is `[x]`
            let start = self.at(pattern.start().to_usize());
            let last = self.at(pattern.end().to_usize()).saturating_sub(1);
            let bare = self.kind(last) == Some(TokenKind::Comma);
            let comma = if bare { last } else { last.saturating_sub(1) };
            if sequence.patterns.len() == 1
                && (bare || self.kind(start) == Some(TokenKind::Lpar))
                && self.kind(comma) == Some(TokenKind::Comma)
            {
                self.ones.insert(self.code[comma].0);
            }
        }
        walk_pattern(self, pattern);
    }

    fn visit_arguments(&mut self, arguments: &'a Arguments) {
        self.own.insert(arguments.start().to_usize());
        self.each(&arguments.args);
        for keyword in &*arguments.keywords {
            self.whole(&keyword.value);
        }
        walk_arguments(self, arguments);
    }

    fn visit_pattern_arguments(&mut self, arguments: &'a PatternArguments) {
        self.own.insert(arguments.start().to_usize());
        for pattern in &arguments.patterns {
            self.drop_around(pattern);
        }
        for keyword in &arguments.keywords {
            self.drop_around(&keyword.pattern);
        }
        walk_pattern_arguments(self, arguments);
    }

    fn visit_interpolated_string_element(&mut self, element: &'a InterpolatedStringElement) {
        if let InterpolatedStringElement::Interpolation(taken) = element {
            self.gaps
                .extend([taken.start().to_usize(), taken.end().to_usize()]);
        }
        walk_interpolated_string_element(self, element);
    }
}

/// The strings `value` is written in, when it is one: one for most, and more for `"a" "b"`.
fn strings(value: &Expr) -> Vec<(TextRange, AnyStringFlags)> {
    match value {
        Expr::StringLiteral(text) => text
            .value
            .iter()
            .map(|part| (part.range(), part.flags.into()))
            .collect(),
        Expr::BytesLiteral(text) => text
            .value
            .iter()
            .map(|part| (part.range(), part.flags.into()))
            .collect(),
        Expr::FString(text) => text
            .value
            .iter()
            .map(|part| match part {
                FStringPartRef::Literal(plain) => (plain.range(), plain.flags.into()),
                FStringPartRef::FString(taking) => (taking.range(), taking.flags.into()),
            })
            .collect(),
        Expr::TString(text) => text
            .value
            .iter()
            .map(|part| (part.range(), part.flags.into()))
            .collect(),
        _ => Vec::new(),
    }
}

/// Where a definition that starts at `start` starts with its `decorators`.
fn first_of(decorators: &[Decorator], start: usize) -> usize {
    decorators
        .iter()
        .map(|decorator| decorator.start().to_usize())
        .chain([start])
        .min()
        .unwrap_or(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each body as its name and its tokens, written with a space between them: a literal in `‹›`, a mark after `'`.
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
                        Token::In => "→".into(),
                        Token::Out => "←".into(),
                    })
                    .collect();
                (body.names.join("."), tokens.join(" "))
            })
            .collect()
    }

    #[test]
    fn a_body_is_the_statements_of_a_function_after_its_docstring() {
        let source = r#"
@wrap
def f(a: int = 1) -> int:
    """Doc."""
    # why
    return g(
        a,
        1.5,
    )

class Shop:
    def m(self): return self.x
    def d(self):
        'only a docstring'
"#;
        assert_eq!(
            written(source),
            [
                ("f".to_string(), "'return g '( a ', ‹1.5› ')".to_string()),
                ("Shop.m".to_string(), "'return self '. x".to_string()),
                ("Shop.d".to_string(), String::new()),
            ]
        );
    }

    #[test]
    fn where_a_block_starts_and_ends_is_in_the_body() {
        let inside = r"
def f(xs):
    for x in xs:
        a(x)
        return b
";
        let after = r"
def f(xs):
    for x in xs:
        a(x)
    return b
";
        assert_eq!(
            written(inside),
            [(
                "f".to_string(),
                "'for x 'in xs ': → a '( x ') 'return b".to_string()
            )]
        );
        assert_eq!(
            written(after),
            [(
                "f".to_string(),
                "'for x 'in xs ': → a '( x ') ← 'return b".to_string()
            )]
        );
    }

    #[test]
    fn a_name_an_f_string_takes_is_a_name_and_strings_side_by_side_are_one() {
        let source = r#"
def f(who, match):
    say(f"hi {who!r}!" "x", f'{who}', None, match)
"#;
        assert_eq!(
            written(source),
            [(
                "f".to_string(),
                "say '( ‹f\"hi › '{ who '! r '} ‹!x\"› ', ‹f\"› '{ who '} ‹\"› ', 'None ', match ')"
                    .to_string()
            )]
        );
    }

    #[test]
    fn a_function_in_a_function_has_a_body_of_its_own_and_its_docstring_is_in_neither() {
        let source = r#"
def f():
    @wrap
    def g():
        """Doc."""
        return 1
    return g
"#;
        assert_eq!(
            written(source),
            [
                (
                    "f".to_string(),
                    "'@ wrap 'def g '( ') ': → 'return ‹1› ← 'return g".to_string()
                ),
                ("f.g".to_string(), "'return ‹1›".to_string()),
            ]
        );
    }

    /// The tokens of a function whose body is `code`.
    fn doing(code: &str) -> String {
        let lines: Vec<String> = code.lines().map(|line| format!("    {line}\n")).collect();
        let source = format!("async def f():\n{}", lines.concat());
        assert!(
            ruff_python_parser::parse_module(&source).is_ok(),
            "{source}"
        );
        written(&source).remove(0).1
    }

    #[test]
    fn a_function_is_found_under_any_statement() {
        let source = r"
if FLAG:
    def a(): pass
else:
    def b(): pass
try:
    import x
except ImportError:
    def c(): pass
with y:
    for z in y:
        def d(): pass
class C:
    if FLAG:
        def e(self):
            while True:
                def g(): pass
            match z:
                case 1:
                    def h(): pass
";
        let names: Vec<String> = written(source).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["a", "b", "c", "d", "C.e", "C.e.g", "C.e.h"]);
    }

    /// The second of each pair is what Black and Ruff write when the line is too long for the first.
    #[test]
    fn what_a_formatter_writes_by_the_width_of_a_line_is_no_part_of_a_body() {
        for (short, long) in [
            ("return a and b", "return (\n    a\n    and b\n)"),
            ("return a, b", "return (\n    a,\n    b,\n)"),
            ("return a,", "return (a,)"),
            ("x = a + b", "x = (\n    a + b\n)"),
            ("x, y = a, b", "(x, y) = (\n    a,\n    b,\n)"),
            ("x: T = a + b", "x: T = (\n    a + b\n)"),
            ("x += a + b", "x += (\n    a + b\n)"),
            ("a.b().c()", "(\n    a.b()\n    .c()\n)"),
            ("if a and b: pass", "if (\n    a\n    and b\n): pass"),
            (
                "if a: pass\nelif b or c: pass",
                "if a: pass\nelif (\n    b or c\n): pass",
            ),
            ("while a or b: pass", "while (\n    a or b\n): pass"),
            (
                "for x, y in a, b: pass",
                "for (\n    x,\n    y,\n) in (\n    a,\n    b,\n): pass",
            ),
            ("assert a or b, c", "assert (\n    a or b\n), (\n    c\n)"),
            ("raise E(a) from b", "raise (\n    E(a)\n) from (\n    b\n)"),
            ("del a, b", "del (\n    a,\n    b,\n)"),
            (
                "with a as x, b as y: pass",
                "with (\n    a as x,\n    b as y,\n): pass",
            ),
            (
                "async with a, b: pass",
                "async with (\n    a,\n    b,\n): pass",
            ),
            ("with a as x: pass", "with (a) as x: pass"),
            ("from m import a, b", "from m import (\n    a,\n    b,\n)"),
            ("await g(x)", "await (\n    g(x)\n)"),
            (
                "match a or b:\n    case 1: pass",
                "match (\n    a or b\n):\n    case 1: pass",
            ),
            (
                "g(a if b else c, k=a or b)",
                "g(\n    (a if b else c),\n    k=(\n        a or b\n    ),\n)",
            ),
            (
                "x = [a or b, {k: a or b}]",
                "x = [(a or b), {(k): (a or b)}]",
            ),
            ("x[a, b] = 1", "x[(a, b)] = 1"),
            ("yield a, b", "yield (\n    a,\n    b,\n)"),
            (
                "match a:\n    case B() if c or d: pass",
                "match a:\n    case B() if (\n        c or d\n    ): pass",
            ),
            (
                "match a:\n    case B.c | B.d: pass",
                "match a:\n    case (\n        B.c | B.d\n    ): pass",
            ),
            (
                "match a:\n    case b, [c | d], E(f, g=1 | 2): pass",
                "match a:\n    case (\n        b,\n        [(c | d)],\n        E((f), g=(1 | 2),),\n    ): pass",
            ),
            ("x: A | B = c", "x: (\n    A | B\n) = c"),
            (
                "def g(a: A | B) -> A | B: pass",
                "def g(\n    a: (\n        A | B\n    ),\n) -> (\n    A | B\n): pass",
            ),
            ("type A = B | C", "type A = (\n    B | C\n)"),
            (r#"g("ab")"#, "g(\n    \"a\"\n    \"b\"\n)"),
            (
                r#"g(f"a{b}cd{e}")"#,
                "g(\n    \"a\"\n    f\"{b}\"\n    \"c\"\n    f\"d{e}\"\n)",
            ),
            (r#"g(rb"ab")"#, "g(\n    rb\"a\"\n    rb\"b\"\n)"),
            (
                r#"g('no "a" in b')"#,
                "g(\n    'no \"a\" '\n    \"in b\"\n)",
            ),
            (
                r#"g(f'no "{a}" in {b}')"#,
                "g(\n    f'no \"{a}\" '\n    f\"in {b}\"\n)",
            ),
            (
                r#"g('no "a" in b\'s', f"no \"{a}\" in b's \\")"#,
                "g(\n    'no \"a\" '\n    \"in b's\",\n    f'no \"{a}\" '\n    \"in b's \\\\\",\n)",
            ),
            (
                r#"g(f"use {{a}} for {b} {{c}}")"#,
                "g(\n    \"use {a} \"\n    f\"for {b}\"\n    \" {c}\"\n)",
            ),
            (
                "try: a()\nexcept (B, C): pass\nexcept D: pass",
                "try: a()\nexcept (\n    B,\n    C,\n): pass\nexcept (\n    D\n): pass",
            ),
        ] {
            assert_eq!(doing(short), doing(long), "{long}");
        }
    }

    /// Only Python 3.14 reads the first, which Ruff writes for it.
    #[test]
    fn several_errors_of_one_except_need_no_parentheses() {
        let caught = |errors: &str| {
            let source = format!("def f():\n    try: a()\n    except {errors}: pass\n");
            written(&source).remove(0).1
        };
        assert_eq!(caught("B, C"), caught("(\n        B,\n        C,\n    )"));
        assert_ne!(caught("(B,)"), caught("(B)"));
    }

    #[test]
    fn what_changes_the_value_stays() {
        for (one, other) in [
            ("return (a + b) * c", "return a + b * c"),
            ("return (a,)", "return (a)"),
            ("return ()", "return"),
            ("return (a,) + b", "return (a) + b"),
            ("x[1,]", "x[1]"),
            ("g((a, b))", "g(a, b)"),
            ("g((a,))", "g((a))"),
            ("x = [(a, b)]", "x = [a, b]"),
            ("return (yield a), b", "return (yield a, b)"),
            (
                "match a:\n    case (b,): pass",
                "match a:\n    case (b): pass",
            ),
            (
                "match a:\n    case C((b,)): pass",
                "match a:\n    case C((b)): pass",
            ),
            (
                "match a:\n    case ((b, c), d): pass",
                "match a:\n    case (b, c, d): pass",
            ),
            (r#"g("a" "b")"#, r#"g("a", "b")"#),
            (r#"g("a" "b")"#, r#"g("ac")"#),
            (r#"g(r"\d" "b")"#, r#"g(r"\db")"#),
            ("g('''a''' 'b')", "g('ab')"),
            (r#"g(f"{{a}}")"#, r#"g(f"{a}")"#),
            (r#"g('it"s')"#, r#"g("it's")"#),
            (r#"g('""a""')"#, r#"g("""a""")"#),
            (r#"g('a"r"b')"#, "g('a' r'b')"),
            (r"g(r'a\'b')", r#"g(r"a'b")"#),
            ("for x in y:\n    a()\n    b()", "for x in y:\n    a()\nb()"),
        ] {
            assert_ne!(doing(one), doing(other), "{one}");
        }
        // Parentheses that hold arguments group nothing
        assert_eq!(doing("g(a)"), "g '( a ')");
        assert_eq!(doing("class C(a): pass"), "'class C '( a ') ': 'pass");
        assert_eq!(
            doing("match a:\n    case C(b.c): pass"),
            "match a ': → case C '( b '. c ') ': 'pass"
        );
    }

    #[test]
    fn a_function_deeper_in_others_than_a_person_writes_is_left_out() {
        let source: String = (0..DEEPEST + 5)
            .map(|n| format!("{}def f():\n", " ".repeat(n)))
            .chain([format!("{}return 1\n", " ".repeat(DEEPEST + 5))])
            .collect();
        assert_eq!(bodies(&source).unwrap().len(), DEEPEST);
    }

    #[test]
    fn a_file_with_an_error_says_where_though_the_parser_reads_on() {
        let source = "def f():\n    return 1\n\n\ndef g(:\n    return 2\n";
        assert_eq!(bodies(source).unwrap_err().0, 5);
    }

    #[test]
    fn two_names_side_by_side_in_an_f_string_have_the_text_between_them() {
        let form = |code: &str| {
            let of = doing(code);
            of.split('\u{2039}').count()
        };
        assert_eq!(form("g(f'{a}{b}')"), form("g(f'{a}-{b}')"));
        assert_eq!(form("g(f'{a:{b}}')"), form("g(f'{a:>{b}d}')"));
    }
}
