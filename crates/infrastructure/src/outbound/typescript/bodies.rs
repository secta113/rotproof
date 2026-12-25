//! The body of each function of a TypeScript or JavaScript file, as tokens, for the check of copies
//! (`domain::bodies`): the tokens oxc collects as it parses, cut by the functions of the syntax tree.

use std::collections::HashSet;

use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, ArrowFunctionBody, AssignmentTarget, BindingPattern,
    ExportDefaultDeclarationKind, Expression, FunctionBody, FunctionType, JSXAttributeName,
    JSXExpression, MemberExpression, PropertyKey, TSTupleElement, TSType,
};
use oxc_ast_visit::Visit;
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{Kind, Parser, Token as Lexed};
use oxc_span::{GetSpan, Span};

use domain::bodies::{ANONYMOUS, Body, DEEPEST, Found, Token, bodies as cut};

use super::{first_error, source_type};

/// The body of every function of the file that has one: a function, a method, an arrow, each wherever it is written. A
/// comment is no part of it. `Err` with the first error of the file: how far the parser recovers says nothing of what
/// it holds.
pub fn bodies(source: &str, path: &str) -> Result<Vec<Body>, (usize, String)> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, source_type(path))
        .with_config(TokensParserConfig)
        .parse();
    if let Some(error) = first_error(source, &parsed) {
        return Err(error);
    }
    if parsed.fatal_error {
        return Err((1, "the parser gave up on the file".to_string()));
    }
    let mut functions = Functions {
        source,
        ..Functions::default()
    };
    functions.visit_program(&parsed.program);
    let mut tokens: Vec<(usize, Token)> = Vec::new();
    for token in &parsed.tokens {
        let at = token.start();
        if functions.dropped.contains(&at) {
            continue;
        }
        // `{ a: A; b: B; }` broken over lines is `{ a: A; b: B }` on one
        if functions.closing.contains(&at)
            && matches!(tokens.last(), Some((_, Token::Mark(mark))) if mark == ";")
        {
            tokens.pop();
        }
        if functions.spaces.contains(&at) {
            tokens.push((at as usize, Token::Literal(" ".to_string())));
        } else if token.kind() == Kind::JSXText {
            let text = &source[at as usize..token.end() as usize];
            tokens.extend(said(text).map(|(from, text)| (at as usize + from, text)));
        } else if let Some(read) = read(token, source) {
            tokens.push((at as usize, read));
        }
    }
    Ok(cut(functions.found, &tokens))
}

/// What a token of oxc's is, or `None` for one that is no code. The text of an element is read by [`said`].
fn read(token: &Lexed, source: &str) -> Option<Token> {
    let kind = token.kind();
    let text = &source[token.start() as usize..token.end() as usize];
    Some(match kind {
        Kind::Eof | Kind::Undetermined | Kind::Skip | Kind::HashbangComment => return None,
        Kind::Str
        | Kind::RegExp
        | Kind::NoSubstitutionTemplate
        | Kind::TemplateHead
        | Kind::TemplateMiddle
        | Kind::TemplateTail => Token::Literal(text.to_string()),
        kind if kind.is_number() => Token::Literal(text.to_string()),
        Kind::PrivateIdentifier => Token::Name(text.to_string()),
        // `source`, `type` and the like are keywords in a few places and names in most
        kind if kind.is_identifier_name() && !kind.is_reserved_keyword() => {
            Token::Name(text.to_string())
        }
        _ => Token::Mark(text.to_string()),
    })
}

/// What the text between two elements says, each piece with its offset in it: its words, and a space where one stands
/// beside an element on its own line. White space that breaks the line there says nothing, and a formatter that breaks
/// the line at a space writes it as `{" "}`.
fn said(text: &str) -> impl Iterator<Item = (usize, Token)> + use<> {
    let blank = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r');
    let literal = |from: usize, text: &str| (from, Token::Literal(text.to_string()));
    let words = text.trim_matches(blank);
    let from = if words.is_empty() {
        text.len()
    } else {
        text.find(words).unwrap_or(0)
    };
    let to = from + words.len();
    let space = |white: &str| !white.is_empty() && !white.contains('\n');
    let each: Vec<&str> = words.split(blank).filter(|word| !word.is_empty()).collect();
    [
        space(&text[..from]).then(|| literal(0, " ")),
        (!each.is_empty()).then(|| literal(from, &each.join(" "))),
        space(&text[to..]).then(|| literal(to, " ")),
    ]
    .into_iter()
    .flatten()
}

/// The functions of a program as they are met, and the tokens a formatter writes or not by the width of the line.
#[derive(Default)]
struct Functions<'s> {
    source: &'s str,
    found: Vec<Found>,
    /// The names around what is being read, from the outermost
    names: Vec<String>,
    /// Whether the last of `names` is that of what a value is given to, which a function or a class there takes
    given: bool,
    /// What `names` and `given` were before each node that changes them
    outer: Vec<(usize, bool)>,
    /// Where the tokens to leave out start
    dropped: HashSet<u32>,
    /// Where the string of each `{" "}` starts
    spaces: HashSet<u32>,
    /// Where the brace that closes each type of an object is
    closing: HashSet<u32>,
}

impl Functions<'_> {
    /// A value inside is given to `name`: a variable, a key, an attribute.
    fn give(&mut self, name: Option<String>) {
        if let Some(name) = name {
            self.names.push(name);
            self.given = true;
        }
    }

    /// A function or a class with the name `own`, if any. A declaration goes by it; a value goes by what it is given
    /// to.
    fn define(&mut self, own: Option<&str>, declared: bool) {
        if declared || !self.given {
            self.names.push(own.unwrap_or(ANONYMOUS).to_string());
        }
        self.given = false;
    }

    fn function(&mut self, span: Span, body: Span) {
        if self.names.len() > DEEPEST {
            return;
        }
        self.found.push(Found {
            names: self.names.clone(),
            start: span.start as usize,
            end: span.end as usize,
            body: (body.start as usize, body.end as usize),
        });
    }

    /// Leave out the bracket at each end of `span`.
    fn drop_ends(&mut self, span: Span) {
        self.dropped
            .extend([span.start, span.end.saturating_sub(1)]);
    }

    /// `value` stands where any value may, so parentheses round the whole of it say nothing. `(a, b)` keeps them, as
    /// `a, b` there is two values.
    fn whole(&mut self, value: &Expression) {
        let mut value = value;
        while let Expression::ParenthesizedExpression(around) = value {
            if matches!(around.expression, Expression::SequenceExpression(_)) {
                return;
            }
            self.drop_ends(around.span);
            value = &around.expression;
        }
    }

    /// Leave out the `|` or the `&` before the first of the types a union or an intersection, which starts at `span`,
    /// is of: one broken over lines has it.
    fn drop_leading(&mut self, span: Span) {
        if self.source[span.start as usize..].starts_with(['|', '&']) {
            self.dropped.insert(span.start);
        }
    }

    fn arguments(&mut self, arguments: &[Argument]) {
        for value in arguments.iter().filter_map(Argument::as_expression) {
            self.whole(value);
        }
    }

    /// The name of what stands under `key`: what is written in the brackets, for one that is computed.
    fn key(&self, key: &PropertyKey) -> Option<String> {
        Some(match key {
            PropertyKey::StaticIdentifier(id) => id.name.to_string(),
            PropertyKey::PrivateIdentifier(id) => format!("#{}", id.name),
            PropertyKey::StringLiteral(text) => text.value.to_string(),
            key => {
                let span = key.span();
                let text = self
                    .source
                    .get(span.start as usize..span.end as usize)?
                    .split_whitespace();
                format!("[{}]", text.collect::<Vec<_>>().join(" "))
            }
        })
    }
}

/// Whether a node changes the names around what it holds.
fn names(kind: &AstKind) -> bool {
    matches!(
        kind,
        AstKind::VariableDeclarator(_)
            | AstKind::AssignmentExpression(_)
            | AstKind::ObjectProperty(_)
            | AstKind::MethodDefinition(_)
            | AstKind::PropertyDefinition(_)
            | AstKind::AccessorProperty(_)
            | AstKind::JSXAttribute(_)
            | AstKind::ExportDefaultDeclaration(_)
            | AstKind::TSNamespaceDeclaration(_)
            | AstKind::Function(_)
            | AstKind::ArrowFunctionExpression(_)
            | AstKind::Class(_)
    )
}

impl<'a> Visit<'a> for Functions<'_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        if names(&kind) {
            self.outer.push((self.names.len(), self.given));
        }
        match kind {
            AstKind::VariableDeclarator(variable) => {
                if let BindingPattern::BindingIdentifier(id) = &variable.id {
                    self.give(Some(id.name.to_string()));
                }
                if let Some(value) = &variable.init {
                    self.whole(value);
                }
            }
            AstKind::AssignmentExpression(assigned) => {
                self.give(match &assigned.left {
                    AssignmentTarget::AssignmentTargetIdentifier(id) => Some(id.name.to_string()),
                    target => target
                        .as_member_expression()
                        .and_then(MemberExpression::static_property_name)
                        .map(|name| name.to_string()),
                });
                self.whole(&assigned.right);
            }
            AstKind::ObjectProperty(property) => {
                self.give(self.key(&property.key));
                self.whole(&property.value);
            }
            AstKind::MethodDefinition(method) => self.give(self.key(&method.key)),
            AstKind::PropertyDefinition(property) => {
                self.give(self.key(&property.key));
                if let Some(value) = &property.value {
                    self.whole(value);
                }
            }
            AstKind::AccessorProperty(property) => self.give(self.key(&property.key)),
            AstKind::JSXAttribute(attribute) => self.give(Some(match &attribute.name {
                JSXAttributeName::Identifier(id) => id.name.to_string(),
                JSXAttributeName::NamespacedName(name) => {
                    format!("{}:{}", name.namespace.name, name.name.name)
                }
            })),
            AstKind::ExportDefaultDeclaration(export) => {
                let own = match &export.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(function) => {
                        function.id.is_some()
                    }
                    ExportDefaultDeclarationKind::ClassDeclaration(class) => class.id.is_some(),
                    _ => false,
                };
                self.give((!own).then(|| "default".to_string()));
            }
            AstKind::TSNamespaceDeclaration(namespace) => {
                self.names.push(namespace.id.name.to_string());
                self.given = false;
            }
            AstKind::Function(function) => {
                let own = function.id.as_ref().map(|id| id.name.as_str());
                let declared = function.r#type == FunctionType::FunctionDeclaration;
                self.define(own, declared && own.is_some());
                if let Some(body) = &function.body {
                    self.function(function.span, inside(body));
                }
            }
            AstKind::ArrowFunctionExpression(arrow) => {
                self.define(None, false);
                if let ArrowFunctionBody::FunctionBody(body) = &arrow.body {
                    self.function(arrow.span, inside(body));
                } else {
                    self.function(arrow.span, arrow.body.span());
                }
                // `=> ({})` gives an object, and `=> {}` nothing
                if let Some(value) = arrow.body.as_expression() {
                    let from = value.without_parentheses().span().start as usize;
                    if !self.source[from..].starts_with('{') {
                        self.whole(value);
                    }
                }
            }
            AstKind::Class(class) => {
                let own = class.id.as_ref().map(|id| id.name.as_str());
                self.define(own, class.is_declaration() && own.is_some());
            }
            AstKind::ReturnStatement(given) => {
                if let Some(value) = &given.argument {
                    self.whole(value);
                }
            }
            AstKind::ThrowStatement(thrown) => self.whole(&thrown.argument),
            AstKind::YieldExpression(given) => {
                if let Some(value) = &given.argument {
                    self.whole(value);
                }
            }
            AstKind::TSUnionType(union) => self.drop_leading(union.span),
            AstKind::TSIntersectionType(both) => self.drop_leading(both.span),
            AstKind::TSTypeLiteral(object) => {
                self.closing.insert(object.span.end.saturating_sub(1));
            }
            AstKind::TSMappedType(object) => {
                self.closing.insert(object.span.end.saturating_sub(1));
            }
            // Prettier writes parentheses round a union in a tuple where it breaks it, and round a conditional type in
            // another where it does not
            AstKind::TSTupleType(tuple) => {
                for element in &tuple.element_types {
                    if let TSTupleElement::TSParenthesizedType(around) = element
                        && matches!(around.type_annotation, TSType::TSUnionType(_))
                    {
                        self.drop_ends(around.span);
                    }
                }
            }
            AstKind::TSConditionalType(either) => {
                for branch in [&either.true_type, &either.false_type] {
                    if let TSType::TSParenthesizedType(around) = branch
                        && matches!(around.type_annotation, TSType::TSConditionalType(_))
                    {
                        self.drop_ends(around.span);
                    }
                }
            }
            AstKind::ConditionalExpression(either) => {
                self.whole(&either.consequent);
                self.whole(&either.alternate);
            }
            AstKind::CallExpression(call) => self.arguments(&call.arguments),
            AstKind::NewExpression(new) => self.arguments(&new.arguments),
            AstKind::ArrayExpression(array) => {
                for value in array
                    .elements
                    .iter()
                    .filter_map(ArrayExpressionElement::as_expression)
                {
                    self.whole(value);
                }
            }
            // An element ends where its tag does, so no parentheses round one say anything
            AstKind::ParenthesizedExpression(around)
                if matches!(
                    around.expression.without_parentheses(),
                    Expression::JSXElement(_) | Expression::JSXFragment(_)
                ) =>
            {
                self.drop_ends(around.span);
            }
            AstKind::JSXExpressionContainer(container) => {
                if let JSXExpression::StringLiteral(text) = &container.expression
                    && text.value == " "
                {
                    self.drop_ends(container.span);
                    self.spaces.insert(text.span.start);
                } else if let Some(value) = container.expression.as_expression() {
                    self.whole(value);
                }
            }
            _ => {}
        }
    }

    fn leave_node(&mut self, kind: AstKind<'a>) {
        if names(&kind)
            && let Some((held, given)) = self.outer.pop()
        {
            self.names.truncate(held);
            self.given = given;
        }
    }
}

/// What stands between the braces of a function's body.
fn inside(body: &FunctionBody) -> Span {
    let start = body.span.start + 1;
    Span::new(start, body.span.end.saturating_sub(1).max(start))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each body as its name and its tokens, written with a space between them: a literal in `‹›`, a mark after `'`.
    fn written(source: &str) -> Vec<(String, String)> {
        bodies(source, "src/domain/x.tsx")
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
                        Token::In | Token::Out => unreachable!("a block is in braces"),
                    })
                    .collect();
                (body.names.join("."), tokens.join(" "))
            })
            .collect()
    }

    /// The tokens of the first function of a file whose one function does `code`.
    fn doing(code: &str) -> String {
        written(&format!("async function f() {{ {code} }}"))
            .remove(0)
            .1
    }

    #[test]
    fn a_body_is_what_stands_between_the_braces_or_the_value_of_an_arrow() {
        let source = r#"
export function f(a: number): number;
export function f(a: any) {
    // why
    return g(
        a,
        1.5,
    );
}
export const arrow = (x: number) => x === 1;
const block = async () => { await go(); };
const named = function () { return true };
export default () => null;
class Shop {
    m() { return this.#x; }
    held = () => 2;
    y = 1;
    abstract z(): void;
}
const other = 1;
"#;
        assert_eq!(
            written(source),
            [
                ("f".to_string(), "'return g '( a ', ‹1.5› ') ';".to_string()),
                ("arrow".to_string(), "x '=== ‹1›".to_string()),
                ("block".to_string(), "'await go '( ') ';".to_string()),
                ("named".to_string(), "'return 'true".to_string()),
                ("default".to_string(), "'null".to_string()),
                ("Shop.m".to_string(), "'return 'this '. #x ';".to_string()),
                ("Shop.held".to_string(), "‹2›".to_string()),
            ]
        );
    }

    #[test]
    fn a_function_is_found_wherever_it_is_written_and_goes_by_what_it_is_given_to() {
        for (source, names) in [
            (
                "const o = { sum(a) { x }, avg: (a) => a, 'do-it': (a) => a, [k.x]: (a) => a, 1: () => 2 };",
                "o.sum o.avg o.do-it o.[k.x] o.[1]",
            ),
            (
                "class C { #sum() {} #held = () => 1; [Symbol.iterator]() {} 'do-it'() {} }",
                "C.#sum C.#held C.[Symbol.iterator] C.do-it",
            ),
            (
                "class C { get v() { return 1 } set v(x) {} static { run(() => 1) } }",
                "C.v C.v C.(anonymous)",
            ),
            ("export const X = memo((a) => a);", "X"),
            ("export const X = ((a) => a) satisfies H;", "X"),
            ("export const X = ((a) => a);", "X"),
            ("const X = class Y { m() {} };", "X.m"),
            (
                "use(class Y { m() {} }, class { n() {} });",
                "Y.m (anonymous).n",
            ),
            ("module.exports.total = function () {};", "total"),
            ("total = function own() {};", "total"),
            ("if (flag) { function f() {} }", "f"),
            (
                "register('total', (a) => a, function own() {});",
                "(anonymous) own",
            ),
            (
                "function View() { const go = () => { run(() => 1) }; return go; }",
                "View View.go View.go.(anonymous)",
            ),
            (
                "const View = () => <b onClick={() => go()} a:b={() => 1}/>;",
                "View View.onClick View.a:b",
            ),
            (
                "create((set) => ({ total: () => 1 }));",
                "(anonymous) (anonymous).total",
            ),
            ("namespace N { export function f() {} }", "N.f"),
            ("export default function total() {}", "total"),
            ("export default function () {}", "default"),
            ("export default class { m() {} }", "default.m"),
            ("export default class C { m() {} }", "C.m"),
            ("const { a } = f(() => 1);", "(anonymous)"),
        ] {
            let found: Vec<String> = written(source).into_iter().map(|(name, _)| name).collect();
            assert_eq!(found.join(" "), names, "{source}");
        }
    }

    #[test]
    fn a_name_a_template_takes_is_a_name_and_the_text_of_an_element_is_its_words() {
        let source = r#"
function View({ source, type }) {
    return (
        <p className="a">
            two   words {`${source}-${type}`} <b/>
        </p>
    );
}
"#;
        assert_eq!(
            written(source),
            [(
                "View".to_string(),
                "'return '< p className '= ‹\"a\"› '> ‹two words › '{ ‹`${› source ‹}-${› type ‹}`› '} ‹ › '< b '/ '> \
                 '< '/ p '> ';"
                    .to_string()
            )]
        );
    }

    /// The second of each pair is what Prettier writes when the line is too long for the first.
    #[test]
    fn what_a_formatter_writes_by_the_width_of_a_line_is_no_part_of_a_body() {
        for (short, long) in [
            ("return a && b;", "return (\n a &&\n b\n );"),
            ("throw a ?? b;", "throw (a ?? b);"),
            ("return <p>x</p>;", "return (\n <p>\n x\n </p>\n );"),
            ("return a && <p/>;", "return a && (\n <p/>\n );"),
            (
                "return a ? <p/> : <b/>;",
                "return a ? (\n <p/>\n ) : (\n <b/>\n );",
            ),
            ("const p = <p/>;", "const p = (\n <p/>\n );"),
            ("p = a || b;", "p = ((a || b));"),
            (
                "g(a || b, [a || b], { k: a || b });",
                "g((a || b), [(a || b)], { k: (a || b) });",
            ),
            ("new G(a || b);", "new G((a || b),);"),
            (
                "const a: { b: B; c?: C } = d;",
                "const a: {\n b: B;\n c?: C;\n } = d;",
            ),
            (
                "const a: [B | C, D] = e;",
                "const a: [\n (\n | B\n | C\n ),\n D,\n ] = e;",
            ),
            (
                "type A = B extends C ? (D extends E ? F : G) : (H extends I ? J : K);",
                "type A = B extends C\n ? D extends E\n ? F\n : G\n : H extends I\n ? J\n : K;",
            ),
            (
                "type A = { [K in keyof B]: C<K> };",
                "type A = {\n [K in keyof B]: C<K>;\n };",
            ),
            (
                "const a: B | (C & D) = e as F | G;",
                "const a:\n | B\n | (\n & C\n & D) = e as\n | F\n | G;",
            ),
            ("return () => a && b;", "return () => (\n a && b\n );"),
            (
                "return <p>Hello <b/> and {x} on</p>;",
                "return (\n <p>\n Hello{\" \"}\n <b/>{\" \"}\n and {x}\n {\" \"}\n on\n </p>\n );",
            ),
        ] {
            assert_eq!(doing(short), doing(long), "{long}");
        }
    }

    #[test]
    fn the_value_a_generator_gives_is_written_with_parentheses_or_without() {
        let given = |code: &str| written(&format!("function* f() {{ {code} }}")).remove(0).1;
        assert_eq!(given("yield a && b;"), given("yield (\n a && b\n );"));
        assert_eq!(given("yield* a ?? b;"), given("yield* (a ?? b);"));
        assert_ne!(given("yield (a, b);"), given("yield a, b;"));
        assert_ne!(given("(yield a) && b;"), given("yield a && b;"));
    }

    #[test]
    fn what_changes_the_value_stays() {
        for (one, other) in [
            ("return (a + b) * c;", "return a + b * c;"),
            ("g((a, b));", "g(a, b);"),
            ("return () => ({});", "return () => {};"),
            ("return (await a).b;", "return await a.b;"),
            ("return <p>a <b/></p>;", "return <p>a<b/></p>;"),
        ] {
            assert_ne!(doing(one), doing(other), "{one}");
        }
    }

    #[test]
    fn a_function_deeper_in_others_than_a_person_writes_is_left_out() {
        let source = format!("g({}1);", "() => ".repeat(DEEPEST + 5));
        assert_eq!(bodies(&source, "src/x.ts").unwrap().len(), DEEPEST);
    }

    #[test]
    fn a_file_with_an_error_says_where_though_the_parser_reads_on() {
        assert!(bodies("function f( {", "src/x.ts").is_err());
        let source = "const a = 1;\nfunction f() { return await a; }";
        assert_eq!(bodies(source, "src/x.ts").unwrap_err().0, 2);
    }
}
