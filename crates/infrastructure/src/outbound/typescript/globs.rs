//! A call of Vite's `import.meta.glob`, read as its arguments are written: its patterns and the options that change
//! what it imports, for `domain::import_glob`. Rotproof reads a call without running it, so it asks that every argument
//! be a literal, as Vite's dev server does; a call that is not, or that gives an option Rotproof does not know, is read
//! as what cannot be read, with why, and fails the direction check rather than importing nothing.

use oxc_ast::ast::{
    Argument, ArrayExpressionElement, Expression, ObjectPropertyKind, PropertyKind, UnaryOperator,
};

use super::literal;
use domain::code::GlobImport;

/// The options Vite knows and Rotproof reads, for the words of a finding
const OPTIONS: &str = "as, base, caseSensitive, eager, exhaustive, import, query";

/// Whether `callee` is `import.meta.glob`, with any parentheses and TypeScript's casts (`as`, `!`, `<T>`) around it
/// or around `import.meta`, which are gone when Vite reads the call.
pub(super) fn is_glob(callee: &Expression) -> bool {
    matches!(callee.get_inner_expression(), Expression::StaticMemberExpression(member)
        if member.property.name == "glob"
            && matches!(member.object.get_inner_expression(), Expression::ImportMeta(_)))
}

/// The call of `import.meta.glob` with `arguments`, or why it cannot be read, in words that follow "whose" and end
/// with how to fix it.
pub(super) fn read(arguments: &[Argument]) -> Result<GlobImport, String> {
    let (first, options) = match arguments {
        [first] => (first, None),
        [first, options] => (first, Some(options)),
        _ => {
            return Err(format!(
                "arguments are {} where Rotproof reads one or two, the patterns and the options: give it those",
                arguments.len()
            ));
        }
    };
    let not_literal = || {
        "patterns are no literal string or array of literal strings, the only patterns Rotproof reads: write them as literals"
            .to_string()
    };
    let first = first
        .as_expression()
        .ok_or_else(not_literal)?
        .get_inner_expression();
    let patterns = match first {
        Expression::ArrayExpression(array) => {
            let mut patterns = Vec::new();
            for element in &array.elements {
                match element {
                    ArrayExpressionElement::Elision(_) => {}
                    ArrayExpressionElement::SpreadElement(_) => return Err(not_literal()),
                    expression => {
                        let pattern = expression
                            .as_expression()
                            .map(Expression::get_inner_expression)
                            .and_then(literal)
                            .ok_or_else(not_literal)?;
                        patterns.push(pattern.to_string());
                    }
                }
            }
            patterns
        }
        single => vec![literal(single).ok_or_else(not_literal)?.to_string()],
    };
    let mut call = GlobImport {
        patterns,
        base: None,
        case_sensitive: true,
        exhaustive: false,
        names: Vec::new(),
    };
    let mut eager = false;
    let mut import = None;
    // `as: 'raw'` and `as: 'url'` import `default` unless `import` says otherwise, as Vite does
    let mut as_default = false;
    if let Some(options) = options {
        let not_object = || {
            "options are no object literal, the only options Rotproof reads: write them as one"
                .to_string()
        };
        let Some(Expression::ObjectExpression(object)) = options
            .as_expression()
            .map(Expression::get_inner_expression)
        else {
            return Err(not_object());
        };
        for property in &object.properties {
            let ObjectPropertyKind::ObjectProperty(property) = property else {
                return Err(not_object());
            };
            let key = match property.key.static_name() {
                Some(key)
                    if property.kind == PropertyKind::Init
                        && !property.method
                        && !property.computed =>
                {
                    key
                }
                _ => return Err(not_object()),
            };
            let value = property.value.get_inner_expression();
            let not_a = |kind: &str| {
                format!(
                    "option {key} is no literal {kind}, the only value of it Rotproof reads: write it as one"
                )
            };
            match key.as_ref() {
                "eager" => eager = boolean(value).ok_or_else(|| not_a("true or false"))?,
                "exhaustive" => {
                    call.exhaustive = boolean(value).ok_or_else(|| not_a("true or false"))?
                }
                "caseSensitive" => {
                    call.case_sensitive = boolean(value).ok_or_else(|| not_a("true or false"))?
                }
                "import" => {
                    import = Some(literal(value).ok_or_else(|| not_a("string"))?.to_string())
                }
                "as" => {
                    let kind = literal(value).ok_or_else(|| not_a("string"))?;
                    as_default = matches!(kind, "raw" | "url");
                }
                // A query is no part of the path a file is imported by, so only whether it is written so is asked
                "query" => {
                    if literal(value).is_none() && !is_literal_query(value) {
                        return Err(not_a("string or object of literals"));
                    }
                }
                "base" => {
                    let base = literal(value).ok_or_else(|| not_a("string"))?;
                    // An empty base is none, as Vite reads it
                    if base.is_empty() {
                        continue;
                    }
                    if !(base.starts_with('/') || base.starts_with("./") || base.starts_with("../"))
                    {
                        return Err(format!(
                            "option base {base} starts with none of /, ./ and ../, as Rotproof and Vite ask: write it so"
                        ));
                    }
                    call.base = Some(base.to_string());
                }
                other => {
                    return Err(format!(
                        "option {other} is none Rotproof knows ({OPTIONS}), and it may change what the call imports: take it out"
                    ));
                }
            }
        }
    }
    call.names = match import.as_deref() {
        None if as_default => vec!["default".to_string()],
        Some("*") | None if eager => vec!["*".to_string()],
        Some("*") | None => Vec::new(),
        Some(name) => vec![name.to_string()],
    };
    Ok(call)
}

/// The value of `true` or `false`, or of `!0` and `!1` as a minifier writes them, which Vite evaluates.
fn boolean(expression: &Expression) -> Option<bool> {
    match expression {
        Expression::BooleanLiteral(literal) => Some(literal.value),
        Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::LogicalNot => {
            match unary.argument.get_inner_expression() {
                Expression::NumericLiteral(number) => Some(number.value == 0.0),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether `expression` is an object of literal strings, numbers and booleans, as Vite takes a query.
fn is_literal_query(expression: &Expression) -> bool {
    let Expression::ObjectExpression(object) = expression else {
        return false;
    };
    object.properties.iter().all(|property| match property {
        ObjectPropertyKind::ObjectProperty(property) => {
            property.key.static_name().is_some()
                && !property.computed
                && property.kind == PropertyKind::Init
                && !property.method
                && (matches!(
                    property.value.get_inner_expression(),
                    Expression::NumericLiteral(_) | Expression::BooleanLiteral(_)
                ) || literal(property.value.get_inner_expression()).is_some())
        }
        ObjectPropertyKind::SpreadProperty(_) => false,
    })
}

#[cfg(test)]
mod tests {
    use crate::outbound::typescript::read as read_file;
    use domain::code::GlobImport;

    fn globs(source: &str) -> Vec<(usize, Result<GlobImport, String>)> {
        let read = read_file(source, "src/ui/app.ts");
        assert_eq!(read.error, None);
        read.globs
    }

    fn call(patterns: &[&str]) -> GlobImport {
        GlobImport {
            patterns: patterns.iter().map(|p| p.to_string()).collect(),
            base: None,
            case_sensitive: true,
            exhaustive: false,
            names: Vec::new(),
        }
    }

    #[test]
    fn a_call_is_read_with_its_patterns_and_options() {
        let source = "\
const a = import.meta.glob('./pages/*.ts');
const b = import.meta.glob(['./a/*.ts', `!./a/x.ts`, , ]);
const c = import.meta.glob('./c/*.ts', { eager: true });
const d = import.meta.glob('./d/*.ts', { import: 'setup', base: '../x', caseSensitive: false, exhaustive: true });
const e = import.meta.glob('./e/*.svg', { query: '?raw', import: 'default' });
const f = import.meta.glob('./f/*.ts', { query: { url: '', n: 1, b: true }, 'eager': true, import: '*' } as const);
const g = import.meta.glob('./g/*.ts', { as: 'raw' });
const h = import.meta.glob('./h/*.ts', { eager: !0, exhaustive: !1, base: '' });
";
        let mut b = call(&["./a/*.ts", "!./a/x.ts"]);
        b.names = Vec::new();
        let mut c = call(&["./c/*.ts"]);
        c.names = vec!["*".to_string()];
        let mut d = call(&["./d/*.ts"]);
        d.names = vec!["setup".to_string()];
        d.base = Some("../x".to_string());
        d.case_sensitive = false;
        d.exhaustive = true;
        let mut e = call(&["./e/*.svg"]);
        e.names = vec!["default".to_string()];
        let mut f = call(&["./f/*.ts"]);
        f.names = vec!["*".to_string()];
        let mut g = call(&["./g/*.ts"]);
        g.names = vec!["default".to_string()];
        let mut h = call(&["./h/*.ts"]);
        h.names = vec!["*".to_string()];
        assert_eq!(
            globs(source),
            [
                (1, Ok(call(&["./pages/*.ts"]))),
                (2, Ok(b)),
                (3, Ok(c)),
                (4, Ok(d)),
                (5, Ok(e)),
                (6, Ok(f)),
                (7, Ok(g)),
                (8, Ok(h)),
            ]
        );
    }

    #[test]
    fn a_call_that_is_not_written_in_literals_cannot_be_read() {
        let source = "\
const a = import.meta.glob(pattern);
const b = import.meta.glob(['./a/*.ts', other]);
const c = import.meta.glob(`./${dir}/*.ts`);
const d = import.meta.glob('./d/*.ts', options);
const e = import.meta.glob('./e/*.ts', { eager: flag });
const f = import.meta.glob('./f/*.ts', { ...rest });
const g = import.meta.glob('./g/*.ts', { lazy: true });
const h = import.meta.glob('./h/*.ts', { base: 'x' });
const i = import.meta.glob();
const j = import.meta.glob(['./j/*.ts', ...more]);
const k = import.meta.glob('./k/*.ts', { query: { a: b } });
const l = import.meta.glob('./l/*.ts', { [key]: true });
";
        let found = globs(source);
        assert_eq!(found.len(), 12);
        let why = |line: usize| found[line - 1].1.clone().unwrap_err();
        for line in [1, 2, 3, 10] {
            assert!(
                why(line).starts_with("patterns are no literal"),
                "{line}: {}",
                why(line)
            );
        }
        for line in [4, 6, 12] {
            assert!(
                why(line).starts_with("options are no object literal"),
                "{line}: {}",
                why(line)
            );
        }
        assert!(why(5).starts_with("option eager is no literal true or false"));
        assert!(why(7).starts_with("option lazy is none Rotproof knows"));
        assert!(why(8).starts_with("option base x starts with none of"));
        assert!(why(9).starts_with("arguments are 0 where Rotproof reads one or two"));
        assert!(why(11).starts_with("option query is no literal"));
    }

    #[test]
    fn only_the_glob_of_import_meta_is_read() {
        let source = "\
const a = other.glob('./a/*.ts');
const b = import.meta.env.glob('./b/*.ts');
const c = import.meta.globEager('./c/*.ts');
";
        assert!(globs(source).is_empty());
    }

    #[test]
    fn parentheses_and_casts_around_the_callee_or_import_meta_are_read_through() {
        let source = "\
const a = (import.meta as any).glob('./a/*.ts');
const b = import.meta.glob!('./b/*.ts');
const c = (import.meta).glob('./c/*.ts');
const d = (import.meta.glob)('./d/*.ts');
const e = (<any>import.meta).glob('./e/*.ts');
";
        let found = globs(source);
        assert!(found.iter().all(|(_, call)| call.is_ok()), "{found:?}");
        let lines: Vec<usize> = found.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [1, 2, 3, 4, 5]);
    }
}
