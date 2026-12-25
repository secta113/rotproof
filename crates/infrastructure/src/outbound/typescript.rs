//! Reading TypeScript and JavaScript with oxc. [`read`] gives what a file imports, its comments and its uses of names;
//! the outline, the aliases and the packages are read apart, by a module each in `typescript/`.
//!
//! - **What a file imports** (here): `import` (`import type` too), `export ... from`, `import("...")`,
//!   `import.meta.resolve("...")` and `require("...")` with a literal string, `import x = require("...")`, and
//!   `import("...")` in a type. A specifier built at run time is not seen. A call of Vite's `import.meta.glob` is read
//!   apart (`globs.rs`), as its patterns name files only the tree can list.
//! - **Its comments** (here), `//` and `/* */`. JSX text is not a comment.
//! - **How deep it nests** (here, for `domain::nesting`), from the tokens oxc collects as it parses: a bracket is a
//!   level, and the parser tells it from one in a string, a template's text or a regular expression.
//! - **Its uses of names** (`uses.rs`, for `domain::environment`), with the scopes of the language, which oxc's
//!   semantic analysis (`oxc_semantic`) resolves: a name an import binds, and a global. `process.env` and
//!   `import.meta.env` are read from them. What a file cannot be read for is in `unread`.
//! - **Where it writes a string as HTML** (`raw_html.rs`, for `domain::raw_html`), by the forms the syntax shows.
//! - **What it says of types** (`typing.rs`, for `domain::raw_types`): each `any` it writes, the parameters it leaves
//!   without an annotation, and the names its type references take from its imports, from a TypeScript file.
//! - **Its outline** ([`outline`], in `outline.rs`), every definition with its names and its range, for a knowledge
//!   document that follows one.
//! - **The body of each of its functions** ([`bodies()`], in `bodies.rs`), as the tokens oxc collects, for the check of
//!   copies.
//! - **The aliases an import resolves through** ([`aliases`], in `aliases.rs`): `compilerOptions.paths` and `baseUrl`
//!   of the `tsconfig*.json` files at the root and at each unit's root, and the local files they extend. Where an
//!   import lands through them is the rule of `code.rs` ([`Aliases::resolve`](domain::code::Aliases::resolve)).
//! - **The packages of the units** ([`aliases`] too, from `packages.rs`): the `name`, `exports`, `types` and `main` of
//!   the `package.json` at each unit's root, which an import of the package resolves through after the aliases
//!   ([`Aliases::package`](domain::code::Aliases::package)).
//!
//! The imports and the comments stay here because they are what [`read`] returns: a module for them would hold the
//! visitor and leave `read` calling it. Here too is what more than one reader needs: how a file is parsed
//! ([`source_type`], [`first_error`]) and [`literal`], the text of a literal string, which the imports and the uses
//! both look for.

mod aliases;
mod bodies;
pub mod dependencies;
mod globs;
mod outline;
mod packages;
mod raw_html;
mod typing;
mod uses;

pub use bodies::bodies;
pub use outline::outline;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, CallExpression, ExportAllDeclaration, ExportFromDeclaration, Expression,
    ImportDeclaration, ImportDeclarationSpecifier, ImportExpression, TSImportEqualsDeclaration,
    TSImportType, TSModuleReference,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::config::TokensParserConfig;
use oxc_parser::{Kind, Parser, ParserReturn};
use oxc_semantic::{Scoping, SemanticBuilder};
use oxc_span::SourceType;

use std::io;

use domain::code::{Aliases, GlobImport, Import, Source};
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
    let mut imports = Imports {
        source,
        scoping,
        found: Vec::new(),
        globs: Vec::new(),
    };
    imports.visit_program(&parsed.program);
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
        imports: imports.found,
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
        globs: imports.globs,
        ..Source::default()
    }
}

struct Imports<'s> {
    source: &'s str,
    /// The scopes of the file, which say whether `require` is the global one
    scoping: &'s Scoping,
    found: Vec<(usize, Import)>,
    /// Every call of `import.meta.glob`, or why it cannot be read
    globs: Vec<(usize, Result<GlobImport, String>)>,
}

impl Imports<'_> {
    /// An import of `specifier` at `at` that takes the `names`.
    fn add_names(&mut self, at: u32, specifier: &str, names: Vec<String>) {
        let import = Import {
            specifier: specifier.to_string(),
            names,
        };
        self.found.push((line_of(self.source, at as usize), import));
    }

    /// An import of `specifier` at `at` that takes no name: the module.
    fn add(&mut self, at: u32, specifier: &str) {
        self.add_names(at, specifier, Vec::new());
    }
}

impl<'a> Visit<'a> for Imports<'_> {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let names = it
            .specifiers
            .iter()
            .flatten()
            .map(|specifier| match specifier {
                ImportDeclarationSpecifier::ImportSpecifier(named) => {
                    named.imported.name().to_string()
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(_) => "default".to_string(),
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(_) => "*".to_string(),
            })
            .collect();
        self.add_names(it.source.span.start, &it.source.value, names);
        walk::walk_import_declaration(self, it);
    }

    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        self.add_names(
            it.source.span.start,
            &it.source.value,
            vec!["*".to_string()],
        );
        walk::walk_export_all_declaration(self, it);
    }

    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        let names = it
            .specifiers
            .iter()
            .map(|specifier| specifier.local.name().to_string())
            .collect();
        self.add_names(it.source.span.start, &it.source.value, names);
        walk::walk_export_from_declaration(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Some(specifier) = literal(&it.source) {
            self.add(it.span.start, specifier);
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        // `import.meta.resolve("./x")` names a module as `import("./x")` does, from the file it is written in
        let names_a_module = is_global_require(self.scoping, &it.callee)
            || matches!(&it.callee, Expression::StaticMemberExpression(member)
                if member.property.name == "resolve" && matches!(member.object, Expression::ImportMeta(_)));
        if names_a_module && let Some(specifier) = module_argument(&it.arguments) {
            self.add(it.span.start, specifier);
        }
        if globs::is_glob(&it.callee) {
            let line = line_of(self.source, it.span.start as usize);
            self.globs.push((line, globs::read(&it.arguments)));
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_ts_import_equals_declaration(&mut self, it: &TSImportEqualsDeclaration<'a>) {
        if let TSModuleReference::ExternalModuleReference(reference) = &it.module_reference {
            self.add(reference.expression.span.start, &reference.expression.value);
        }
        walk::walk_ts_import_equals_declaration(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        self.add(it.source.span.start, &it.source.value);
        walk::walk_ts_import_type(self, it);
    }
}

/// The text of a literal string: `'x'`, or a template without expressions. `None` for anything built at run time.
fn literal<'b>(expression: &'b Expression) -> Option<&'b str> {
    match expression {
        Expression::StringLiteral(string) => Some(string.value.as_str()),
        Expression::TemplateLiteral(template) if template.expressions.is_empty() => template
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked.as_ref())
            .map(|cooked| cooked.as_str()),
        _ => None,
    }
}

/// Whether `callee` is the global `require`, which loads a module: the name, bound by nothing in the file. A parameter,
/// an import, a function or a variable named `require` is the file's own, and a call of it names no module.
fn is_global_require(scoping: &Scoping, callee: &Expression) -> bool {
    let Expression::Identifier(callee) = callee else {
        return false;
    };
    callee.name == "require"
        && callee
            .reference_id
            .get()
            .is_some_and(|id| scoping.get_reference(id).symbol_id().is_none())
}

/// The module a call names with its one argument, when that is a literal string (`require("m")`): `None` for any other
/// arguments.
fn module_argument<'b>(arguments: &'b [Argument]) -> Option<&'b str> {
    let [argument] = arguments else {
        return None;
    };
    argument.as_expression().and_then(literal)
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
