//! Reading TypeScript and JavaScript with oxc. [`read`] gives what a file imports (`imports.rs`), its comments, how
//! deep it nests and, through the readers in `typescript/`, its uses of names (`uses.rs`), where it writes a string as
//! HTML (`raw_html.rs`) and what it says of types (`typing.rs`). The outline ([`outline`]), the bodies of the functions
//! ([`bodies()`]) and the aliases ([`aliases`], which holds the packages of the units too) are read apart.
//!
//! The comments are read here, where [`read`] puts together what the readers give. Here too is what more than one
//! reader needs: how a file is parsed ([`source_type`], [`first_error`]) and [`literal`], the text of a literal string.
//!
//! The rule: "TypeScript imports" in SPECIFICATION.md.

mod aliases;
mod bodies;
mod chains;
pub mod dependencies;
mod globs;
mod imports;
mod outline;
mod packages;
mod raw_html;
mod typing;
mod uses;

pub use bodies::bodies;
pub use outline::outline;

use oxc_allocator::Allocator;
use oxc_ast::ast::{Argument, Expression};
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{Kind, Parser, ParserReturn};
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;

use std::io;

use domain::code::{Import, Source};
use domain::landing::Aliases;
use domain::nesting::{Step, deepest};
use domain::text::line_of;
use protocol::outbound::Tree;

/// The aliases an import resolves through in the project in `tree` that starts at the directory `home` ("" for the
/// root): those of the `tsconfig*.json` files there and at the roots `roots` of its units (from the root of the
/// tree), and the packages of those units. An error is a file that cannot be read at all.
pub fn aliases(tree: &dyn Tree, home: &str, roots: &[String]) -> io::Result<Aliases> {
    let mut aliases = aliases::aliases_in(tree, home)?;
    aliases.units = aliases::units(tree, home, roots, &mut aliases.problems)?;
    let read = packages::packages(tree, roots, home)?;
    aliases.packages = read.packages;
    aliases.imports = read.imports;
    aliases.problems.extend(read.problems);
    Ok(aliases)
}

/// Read one file, whose path from the root says how: `.tsx` with JSX, `.d.ts` as declarations.
pub fn read(source: &str, path: &str) -> Source<Import> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, source_type(path))
        .with_config(TokensParserConfig)
        .parse();
    // Scopes are read from the tree as the parser left it, whatever its errors: oxc recovers
    let semantic = SemanticBuilder::new().build(&parsed.program);
    let scoping = semantic.semantic.scoping();
    let imported = imports::read(source, &parsed.program, scoping);
    let comments = parsed
        .program
        .comments
        .iter()
        .map(|comment| {
            let (start, end) = (comment.span.start as usize, comment.span.end as usize);
            (start, source[start..end].to_string())
        })
        .collect();
    let found = uses::read(source, &parsed.program, scoping);
    Source {
        imports: imported.imports,
        comments,
        uses: found.uses,
        unread: found.unread,
        raw_html: raw_html::read(source, &parsed.program),
        typing: typing::read(
            source,
            &parsed.program,
            scoping,
            source_type(path).is_typescript(),
        ),
        error: first_error(source, &parsed),
        deepest: deepest(&steps(&parsed)),
        globs: imported.globs,
        ..Source::default()
    }
}

/// The text of a literal string: `'x'`, or a template without expressions, in parentheses and TypeScript's casts or not
/// (`"x" as string`), which are gone when the code runs. `None` for anything built at run time.
fn literal<'b>(expression: &'b Expression) -> Option<&'b str> {
    match expression.get_inner_expression() {
        Expression::StringLiteral(string) => Some(string.value.as_str()),
        Expression::TemplateLiteral(template) if template.expressions.is_empty() => template
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked.as_ref())
            .map(|cooked| cooked.as_str()),
        _ => None,
    }
}

/// The module a call names with its first argument, when that is a literal string (`require("m")`): `None` for any
/// other. Node takes nothing from the arguments after it: `import.meta.resolve("./x", parent)` is `./x` from the file.
fn module_argument<'b>(arguments: &'b [Argument]) -> Option<&'b str> {
    arguments.first()?.as_expression().and_then(literal)
}

/// Every bracket of a parse that collected its tokens, as a level it opens or closes, with its byte offset. The `${`
/// and `}` of a template's substitution are part of its pieces, never a bracket of their own.
fn steps(parsed: &ParserReturn) -> Vec<(usize, Step)> {
    parsed
        .tokens
        .iter()
        .filter_map(|token| {
            let step = match token.kind() {
                Kind::LParen | Kind::LBrack | Kind::LCurly => Step::In,
                Kind::RParen | Kind::RBrack | Kind::RCurly => Step::Out,
                _ => return None,
            };
            Some((token.start() as usize, step))
        })
        .collect()
}

/// The line of the first syntax error of a parse, and what the parser says of it.
fn first_error(source: &str, parsed: &ParserReturn) -> Option<(usize, String)> {
    parsed.diagnostics.errors().next().map(|e| {
        let at = e.labels.first().map_or(0, |label| label.offset() as usize);
        (line_of(source, at), e.message.to_string())
    })
}

/// What a file is parsed as, by its extension in any case: `.tsx` with JSX, `.d.ts` as declarations.
fn source_type(path: &str) -> SourceType {
    SourceType::from_path(path.to_ascii_lowercase()).unwrap_or_else(|_| SourceType::tsx())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_parsed_by_its_extension_in_any_case() {
        for path in ["a.tsx", "A.TSX", "a.jsx"] {
            assert!(source_type(path).is_jsx(), "{path}");
        }
        for path in ["a.ts", "A.TS", "a.mts", "a.cts"] {
            let kind = source_type(path);
            assert!(kind.is_typescript() && !kind.is_jsx(), "{path}");
            assert!(!kind.is_typescript_definition(), "{path}");
        }
        for path in ["a.d.ts", "A.D.TS"] {
            assert!(source_type(path).is_typescript_definition(), "{path}");
        }
        for path in ["a.js", "a.jsx"] {
            assert!(!source_type(path).is_typescript(), "{path}");
        }
    }

    #[test]
    fn a_call_of_a_require_the_file_binds_is_no_import() {
        let specifiers = |source: &str| -> Vec<String> {
            let read = read(source, "src/domain/x.ts");
            assert_eq!(read.error, None);
            read.imports
                .into_iter()
                .map(|(_, import)| import.specifier)
                .collect()
        };
        // A parameter, a name taken from a module, a function and a variable of the file
        assert!(
            specifiers(
                "export function g(require: (m: string) => unknown) {\n  return require('../a');\n}\n"
            )
            .is_empty()
        );
        assert_eq!(
            specifiers("import { require } from 'mod';\nexport const v = require('../b');\n"),
            ["mod"]
        );
        assert!(
            specifiers(
                "function require(m: string) { return m; }\nexport const v = require('../c');\n"
            )
            .is_empty()
        );
        assert!(
            specifiers("const require = (m: string) => m;\nexport const v = require('../d');\n")
                .is_empty()
        );
        // The global one is read, in a function that binds another name too
        assert_eq!(
            specifiers("export function g(other: string) {\n  return require('../e');\n}\n"),
            ["../e"]
        );
        // A binding of an inner scope hides the global only there
        assert_eq!(
            specifiers(
                "export const v = require('../f');\nfunction g(require: (m: string) => unknown) { return require('../g'); }\n"
            ),
            ["../f"]
        );
    }

    #[test]
    fn every_form_of_import_is_read() {
        let source = "\
import a from '../domain/a';
import type { B } from \"../application/b\";
export * from './c';
export { d } from './d';
const e = await import('../infrastructure/e');
const f = require(`../utils/f`);
import g = require('../handler/g');
type H = typeof import('../ui/h');
const i = import(name);
const j = require('x' + y);
export const k = 1;
const l = import.meta.resolve('../domain/l');
const m = import.meta.resolve(`../domain/m`);
const n = import.meta.resolve(name);
const o = import.meta.resolve('x' + y);
const p = import.meta.env.resolve('../domain/p');
const q = other.resolve('../domain/q');
";
        let read = read(source, "src/ui/atoms/x.ts");
        assert_eq!(read.error, None);
        let found: Vec<(usize, &str)> = read
            .imports
            .iter()
            .map(|(l, s)| (*l, s.specifier.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                (1, "../domain/a"),
                (2, "../application/b"),
                (3, "./c"),
                (4, "./d"),
                (5, "../infrastructure/e"),
                (6, "../utils/f"),
                (7, "../handler/g"),
                (8, "../ui/h"),
                (12, "../domain/l"),
                (13, "../domain/m"),
            ]
        );
    }

    /// A call names a module by what it calls and by the text it is given, however the types are written around them:
    /// the parentheses and the casts are gone when the code runs.
    #[test]
    fn a_call_names_a_module_through_parentheses_and_casts_and_the_global_object() {
        let named = |call: &str| -> Vec<String> {
            let read = read(&format!("export const x = {call};\n"), "src/domain/x.ts");
            assert_eq!(read.error, None, "{call}");
            let specifiers = read.imports.into_iter().map(|(_, i)| i.specifier);
            specifiers.collect()
        };
        for call in [
            "import.meta.resolve('./m')",
            "(import.meta as any).resolve('./m')",
            "(import.meta).resolve('./m')",
            "(<any>import.meta).resolve('./m')",
            "import.meta.resolve!('./m')",
            "(import.meta.resolve satisfies unknown)('./m')",
            "import.meta['resolve']('./m')",
            "import.meta?.resolve?.('./m')",
            "(import.meta?.resolve)!('./m')",
            "(import.meta?.resolve!)('./m')",
            // Node resolves it from the file, whatever parent is given
            "import.meta.resolve('./m', parent)",
            "require('./m')",
            "(require)('./m')",
            "(require as any)('./m')",
            "require!('./m')",
            "(require<string>)('./m')",
            "globalThis.require('./m')",
            "(window as any).require('./m')",
            "import(('./m'))",
            "import('./m' as string)",
            "require(<string>`./m`)",
        ] {
            assert_eq!(named(call), ["./m"], "{call}");
        }
        for call in [
            "import.meta.env.resolve('./m')",
            "import.meta['re' + 'solve']('./m')",
            "(other.meta as any).resolve('./m')",
            "require.resolve('./m')",
            "loader.require('./m')",
            "import.meta.resolve(name, './m')",
            "import.meta.resolve(...['./m'])",
            "((require: any) => (require as any)('./m'))(f)",
        ] {
            assert_eq!(named(call), [""; 0], "{call}");
        }
    }

    #[test]
    fn the_names_an_import_takes_are_read_with_it() {
        let source = "\
import a, { b, c as d, type E } from './one';
import * as f from './two';
import './three';
import {} from './four';
import type { G } from './five';
export * from './six';
export * as h from './seven';
export { i, j as k } from './eight';
const l = await import('./nine');
const m = require('./ten');
import n = require('./eleven');
";
        let read = read(source, "src/ui/atoms/x.ts");
        assert_eq!(read.error, None);
        let found: Vec<(&str, Vec<&str>)> = read
            .imports
            .iter()
            .map(|(_, import)| {
                (
                    import.specifier.as_str(),
                    import.names.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("./one", vec!["default", "b", "c", "E"]),
                ("./two", vec!["*"]),
                ("./three", vec![]),
                ("./four", vec![]),
                ("./five", vec!["G"]),
                ("./six", vec!["*"]),
                ("./seven", vec!["*"]),
                ("./eight", vec!["i", "j"]),
                // No name is taken by what is built at run time or required: the module
                ("./nine", vec![]),
                ("./ten", vec![]),
                ("./eleven", vec![]),
            ]
        );
    }

    #[test]
    fn jsx_text_is_not_a_comment_and_comments_are_read() {
        let source = "// one\nconst x = <p>// TODO not a comment</p>;\n/* two\n three */\n";
        let read = read(source, "src/a.tsx");
        assert_eq!(read.error, None);
        let texts: Vec<&str> = read.comments.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(texts, ["// one", "/* two\n three */"]);
        assert_eq!(read.comments[1].0, source.find("/*").unwrap());
    }

    #[test]
    fn a_syntax_error_is_named_with_its_line() {
        let read = read("import a from './a';\nconst = ;\n", "src/x.ts");
        assert_eq!(read.error.map(|(line, _)| line), Some(2));
    }
}
