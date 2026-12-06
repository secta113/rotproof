//! What a TypeScript file says of types, for `domain::raw_types`: every keyword type `any` it writes, the parameters it
//! leaves without an annotation, and the names its type references resolve to (`domain::code::Typing`).
//!
//! Only what the file offers is read, as in Python: nothing in the body of a function or of a `static {}` block,
//! where a value's type is the function's own business.
//!
//! - **`any`** is read wherever it is written in a type (`any[]`, `Array<any>`, `Record<string, any>`, `<T extends
//!   any>`), with the line of the keyword. `unknown` is another keyword. The type of `value as any`, `value
//!   satisfies any` and `<any>value` is not read: a cast says nothing of a contract, and is lint's to judge.
//! - **A parameter with no annotation** is read in the places a type says what a function takes and a caller reads it:
//!   a function declaration (an overload and `declare function` too), a method, accessor or constructor of a class (an
//!   abstract one too), a method signature, a call signature or a construct signature of an interface or of a type
//!   literal, and a function type or a constructor type (`(x) => void`, `new (x) => T`). An arrow function, a
//!   function expression and the method of an object literal are not read: where they are written they may be typed
//!   from context, as a callback is. A destructured parameter and `...rest` count as any other; one with a default
//!   (`x = 1`) takes the type of the default, and is not read. No return is asked of: what a function returns,
//!   TypeScript reads from its body.
//!
//! - **A type reference** is read wherever a type writes one, with the name its import gives it, as the specifier and
//!   the export: `JsonValue` after `import type { JsonValue } from 'type-fest'` is `type-fest.JsonValue`, so is `J`
//!   after `import { JsonValue as J } from 'type-fest'` and `tf.JsonValue` after `import * as tf from 'type-fest'`, and
//!   a name below an export keeps the rest of its path (`Prisma.JsonValue` after `import { Prisma } from
//!   '@prisma/client'` is `@prisma/client.Prisma.JsonValue`). An import type (`import('type-fest').JsonValue`) names
//!   what it imports as written. A name no import binds (a type of the file's own, a global such as `Record`, a
//!   type parameter) is not resolved, and is not read: a project names the raw types of a library, which only an
//!   import can bring in.
//!
//! A JavaScript file has none of them, as no type can be written in it: nothing is read from it.

use std::collections::HashMap;

use oxc_ast::ast::{
    BindingPattern, FormalParameters, Function, FunctionBody, FunctionType,
    ImportDeclarationSpecifier, MethodDefinition, MethodDefinitionKind, Program, PropertyKey,
    Statement, StaticBlock, TSAnyKeyword, TSAsExpression, TSCallSignatureDeclaration,
    TSConstructSignatureDeclaration, TSConstructorType, TSFunctionType, TSImportType,
    TSImportTypeQualifier, TSMethodSignature, TSModuleReference, TSSatisfiesExpression,
    TSTypeAssertion, TSTypeName, TSTypeReference,
};
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::{ScopeFlags, Scoping, SymbolId};

use domain::code::{Missing, TypeName, Typing, Unannotated};
use domain::text::line_of;

/// What the file whose syntax tree is `program` and whose scopes are `scoping` says of types; `typescript` is whether
/// it is TypeScript, which can write them.
pub fn read(source: &str, program: &Program, scoping: &Scoping, typescript: bool) -> Typing {
    let mut reader = Reader {
        source,
        scoping,
        imports: HashMap::new(),
        found: Typing::default(),
    };
    if typescript {
        reader.bind_imports(program);
        reader.visit_program(program);
        reader.found.any.sort_unstable();
        reader.found.unannotated.sort_by_key(|lacking| lacking.line);
        reader.found.names.sort_by_key(|name| name.line);
    }
    reader.found
}

/// What an import binds: the module it names, and the path below the module that the name stands for (the export,
/// none for a namespace).
struct Bound {
    module: String,
    path: Vec<String>,
}

struct Reader<'s> {
    source: &'s str,
    scoping: &'s Scoping,
    /// The symbols the imports at the top of the file bind, type-only ones too
    imports: HashMap<SymbolId, Bound>,
    found: Typing,
}

impl Reader<'_> {
    /// The symbols the imports of the file bind.
    fn bind_imports(&mut self, program: &Program) {
        for statement in &program.body {
            match statement {
                Statement::ImportDeclaration(import) => {
                    let module = import.source.value.as_str();
                    for specifier in import.specifiers.iter().flatten() {
                        let (local, path) = match specifier {
                            ImportDeclarationSpecifier::ImportSpecifier(named) => {
                                (&named.local, vec![named.imported.name().to_string()])
                            }
                            ImportDeclarationSpecifier::ImportDefaultSpecifier(default) => {
                                (&default.local, vec!["default".to_string()])
                            }
                            ImportDeclarationSpecifier::ImportNamespaceSpecifier(namespace) => {
                                (&namespace.local, Vec::new())
                            }
                        };
                        self.bind(local.symbol_id.get(), module, path);
                    }
                }
                Statement::TSImportEqualsDeclaration(import) => {
                    if let TSModuleReference::ExternalModuleReference(reference) =
                        &import.module_reference
                    {
                        self.bind(
                            import.id.symbol_id.get(),
                            reference.expression.value.as_str(),
                            Vec::new(),
                        );
                    }
                }
                _ => {}
            }
        }
    }

    fn bind(&mut self, symbol: Option<SymbolId>, module: &str, path: Vec<String>) {
        if let Some(symbol) = symbol {
            self.imports.insert(
                symbol,
                Bound {
                    module: module.to_string(),
                    path,
                },
            );
        }
    }

    /// The name `type_name` stands for through an import, as the module and the path: `None` when its root is no
    /// import's.
    fn resolve(&self, type_name: &TSTypeName) -> Option<String> {
        let mut keys = Vec::new();
        let mut at = type_name;
        let root = loop {
            match at {
                TSTypeName::IdentifierReference(identifier) => break identifier,
                TSTypeName::QualifiedName(qualified) => {
                    keys.push(qualified.right.name.to_string());
                    at = &qualified.left;
                }
                TSTypeName::ThisExpression(_) => return None,
            }
        };
        let reference = self.scoping.get_reference(root.reference_id.get()?);
        let bound = self.imports.get(&reference.symbol_id()?)?;
        keys.reverse();
        Some(dotted(&bound.module, bound.path.iter().chain(&keys)))
    }

    /// The parameters of `function` that have no annotation and no default.
    fn parameters(&mut self, function: &str, parameters: &FormalParameters) {
        let line = |reader: &Self, at: u32| line_of(reader.source, at as usize);
        for parameter in &parameters.items {
            if parameter.type_annotation.is_none() && parameter.initializer.is_none() {
                let name = parameter_name(&parameter.pattern);
                self.add(function, line(self, parameter.span.start), name);
            }
        }
        if let Some(rest) = &parameters.rest
            && rest.type_annotation.is_none()
        {
            let name = parameter_name(&rest.rest.argument);
            self.add(function, line(self, rest.span.start), name);
        }
    }

    fn add(&mut self, function: &str, line: usize, name: String) {
        self.found.unannotated.push(Unannotated {
            line,
            function: function.to_string(),
            missing: Missing::Parameter(name),
        });
    }
}

/// The name an import gives: the module and the path below it, joined with dots.
fn dotted<'p>(module: &str, path: impl Iterator<Item = &'p String>) -> String {
    path.fold(module.to_string(), |name, part| format!("{name}.{part}"))
}

/// The name a parameter binds, or `{...}` or `[...]` for a destructured one.
fn parameter_name(pattern: &BindingPattern) -> String {
    match pattern.get_identifier_name() {
        Some(name) => name.to_string(),
        None => match pattern {
            BindingPattern::ArrayPattern(_) => "[...]".to_string(),
            _ => "{...}".to_string(),
        },
    }
}

/// What a method is called, by its key: `[computed]` for one that is built at run time.
fn key_name(key: &PropertyKey) -> String {
    key.static_name()
        .map_or_else(|| "[computed]".to_string(), |name| name.to_string())
}

impl<'a> Visit<'a> for Reader<'_> {
    fn visit_ts_any_keyword(&mut self, it: &TSAnyKeyword) {
        self.found
            .any
            .push(line_of(self.source, it.span.start as usize));
    }

    fn visit_ts_type_reference(&mut self, it: &TSTypeReference<'a>) {
        if let Some(name) = self.resolve(&it.type_name) {
            self.found.names.push(TypeName {
                line: line_of(self.source, it.span.start as usize),
                name,
                subscripted: it.type_arguments.is_some(),
            });
        }
        walk::walk_ts_type_reference(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        let mut keys = Vec::new();
        let mut at = it.qualifier.as_ref();
        while let Some(qualifier) = at {
            match qualifier {
                TSImportTypeQualifier::Identifier(name) => {
                    keys.push(name.name.to_string());
                    at = None;
                }
                TSImportTypeQualifier::QualifiedName(qualified) => {
                    keys.push(qualified.right.name.to_string());
                    at = Some(&qualified.left);
                }
            }
        }
        if !keys.is_empty() {
            keys.reverse();
            self.found.names.push(TypeName {
                line: line_of(self.source, it.span.start as usize),
                name: dotted(&it.source.value, keys.iter()),
                subscripted: it.type_arguments.is_some(),
            });
        }
        walk::walk_ts_import_type(self, it);
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        if matches!(
            it.r#type,
            FunctionType::FunctionDeclaration | FunctionType::TSDeclareFunction
        ) {
            let name = it.id.as_ref().map_or("default", |id| id.name.as_str());
            self.parameters(name, &it.params);
        }
        walk::walk_function(self, it, flags);
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        let name = match it.kind {
            MethodDefinitionKind::Constructor => "constructor".to_string(),
            _ => key_name(&it.key),
        };
        self.parameters(&name, &it.value.params);
        walk::walk_method_definition(self, it);
    }

    fn visit_ts_method_signature(&mut self, it: &TSMethodSignature<'a>) {
        self.parameters(&key_name(&it.key), &it.params);
        walk::walk_ts_method_signature(self, it);
    }

    fn visit_ts_call_signature_declaration(&mut self, it: &TSCallSignatureDeclaration<'a>) {
        self.parameters("call signature", &it.params);
        walk::walk_ts_call_signature_declaration(self, it);
    }

    fn visit_ts_construct_signature_declaration(
        &mut self,
        it: &TSConstructSignatureDeclaration<'a>,
    ) {
        self.parameters("construct signature", &it.params);
        walk::walk_ts_construct_signature_declaration(self, it);
    }

    fn visit_ts_function_type(&mut self, it: &TSFunctionType<'a>) {
        self.parameters("function type", &it.params);
        walk::walk_ts_function_type(self, it);
    }

    fn visit_ts_constructor_type(&mut self, it: &TSConstructorType<'a>) {
        self.parameters("constructor type", &it.params);
        walk::walk_ts_constructor_type(self, it);
    }

    fn visit_function_body(&mut self, _: &FunctionBody<'a>) {}

    fn visit_static_block(&mut self, _: &StaticBlock<'a>) {}

    fn visit_ts_as_expression(&mut self, it: &TSAsExpression<'a>) {
        self.visit_expression(&it.expression);
    }

    fn visit_ts_satisfies_expression(&mut self, it: &TSSatisfiesExpression<'a>) {
        self.visit_expression(&it.expression);
    }

    fn visit_ts_type_assertion(&mut self, it: &TSTypeAssertion<'a>) {
        self.visit_expression(&it.expression);
    }
}

#[cfg(test)]
mod tests {
    use crate::outbound::typescript::read;

    /// The raw types of a file, as `line:what`.
    fn raw(source: &str, path: &str) -> Vec<String> {
        let read = read(source, path);
        assert_eq!(read.error, None, "{path}");
        domain::raw_types::in_typescript(&read.typing, &[])
            .into_iter()
            .map(|(line, what)| format!("{line}:{what}"))
            .collect()
    }

    /// The names the type references of a file take from its imports, as `line:name`.
    fn names(source: &str, path: &str) -> Vec<String> {
        let read = read(source, path);
        assert_eq!(read.error, None, "{path}");
        read.typing
            .names
            .into_iter()
            .map(|name| format!("{}:{}", name.line, name.name))
            .collect()
    }

    #[test]
    fn a_type_reference_takes_the_name_its_import_gives_it_whichever_way_it_is_imported() {
        let source = "\
import type { JsonValue } from 'type-fest';
import { JsonObject as J } from 'type-fest';
import * as tf from 'type-fest';
import { Prisma } from '@prisma/client';
import Default from './default';
import fs = require('node:fs');
export type A = JsonValue;
export type B = { k: J[] };
export type C = Promise<tf.JsonArray>;
export type D = Prisma.JsonValue;
export type E = Prisma.Sub.Deep;
export interface F { m(x: Default): fs.Stats }
export type G = import('type-fest').Primitive;
export type H = import('@prisma/client').Prisma.JsonObject;
";
        assert_eq!(
            names(source, "src/protocol/a.ts"),
            [
                "7:type-fest.JsonValue",
                "8:type-fest.JsonObject",
                "9:type-fest.JsonArray",
                "10:@prisma/client.Prisma.JsonValue",
                "11:@prisma/client.Prisma.Sub.Deep",
                "12:./default.default",
                "12:node:fs.Stats",
                "13:type-fest.Primitive",
                "14:@prisma/client.Prisma.JsonObject",
            ]
        );
    }

    #[test]
    fn a_name_no_import_binds_is_not_resolved() {
        let source = "\
import { Other, JsonObject } from 'type-fest';
type JsonValue = string;
export type A = JsonValue;
export type B<T> = T;
export type C = Record<string, string>;
export type D = Array<Other>;
export class K<JsonObject> { x: JsonObject; y: this; }
declare namespace N { type Inner = number }
export type E = N.Inner;
";
        assert_eq!(names(source, "src/protocol/a.ts"), ["6:type-fest.Other"]);
    }

    #[test]
    fn the_names_are_read_where_the_contract_is_and_not_in_a_body_or_a_cast() {
        let source = "\
import type { JsonValue } from 'type-fest';
export function f(x: JsonValue): void {
    const y: JsonValue = x as JsonValue;
}
const v = value as JsonValue;
const w = <JsonValue>value;
class C { m(): void { let a: JsonValue; } static { let b: JsonValue; } k: JsonValue = 1; }
";
        assert_eq!(
            names(source, "src/protocol/a.ts"),
            ["2:type-fest.JsonValue", "7:type-fest.JsonValue"]
        );
        // JavaScript writes no type
        assert!(
            names(
                "import { J } from 'x';\n/** @type {J} */\nlet a;\n",
                "src/protocol/a.js"
            )
            .is_empty()
        );
    }

    #[test]
    fn any_is_raw_wherever_a_type_writes_it_and_unknown_is_not() {
        let source = "\
export function a(x: any, y: any[], z: Array<any>, w: Record<string, any>): any { return x; }
type L = { k: any };
type M = Promise<Map<string, any[]>>;
export const h = (e: any): void => {};
let n: Array<unknown> = [];
function ok(x: unknown, y?: string): unknown { return x; }
";
        assert_eq!(
            raw(source, "src/protocol/a.ts"),
            ["1:any", "2:any", "3:any", "4:any"]
        );
    }

    #[test]
    fn nothing_is_read_in_the_body_of_a_function_and_a_cast_is_not_read() {
        let source = "\
const v = value as any;
const w = <any>value;
const s = value satisfies any;
export function f(x: string): void {
    const y: any = x as any;
    function inner(z) {}
    class Local { m(q) {} }
}
class C {
    m(): void { let a: any; }
    static { let b: any; }
    k = () => { let c: any; };
}
";
        assert_eq!(raw(source, "src/protocol/a.ts"), Vec::<String>::new());
    }

    #[test]
    fn a_parameter_with_no_annotation_is_raw_in_a_declaration_a_class_and_a_signature() {
        let source = "\
interface I { m(x): void; (z): void; p: (cb) => void }
interface J { n(y: unknown): unknown; q(r: string): void }
type L = { m(x): void; k(a: number): void };
class C { constructor(a, private b) {} m(c) {} n(d: string) {} static s(e) {} }
class D { set g(v) {} get g(): number { return 1; } }
declare function d(x): void;
function over(x: number): void;
function over(x: string): void {}
function r(...rest) {}
function de({ a, b }) {}
function ar([a]) {}
function def(x = 1) {}
function ok(x: unknown, y?: string, ...z: number[]): void {}
interface K { new (a): K }
type F = (b) => void;
type N = new (c) => K;
";
        assert_eq!(
            raw(source, "src/protocol/a.ts"),
            [
                "1:parameter cb of function type has no type annotation",
                "1:parameter x of m has no type annotation",
                "1:parameter z of call signature has no type annotation",
                "3:parameter x of m has no type annotation",
                "4:parameter a of constructor has no type annotation",
                "4:parameter b of constructor has no type annotation",
                "4:parameter c of m has no type annotation",
                "4:parameter e of s has no type annotation",
                "5:parameter v of g has no type annotation",
                "6:parameter x of d has no type annotation",
                "9:parameter rest of r has no type annotation",
                "10:parameter {...} of de has no type annotation",
                "11:parameter [...] of ar has no type annotation",
                "14:parameter a of construct signature has no type annotation",
                "15:parameter b of function type has no type annotation",
                "16:parameter c of constructor type has no type annotation",
            ]
        );
    }

    #[test]
    fn the_parameters_of_an_arrow_function_a_function_expression_and_an_object_method_are_not_asked_for()
     {
        let source = "\
const arrow = (x) => x;
const fe = function (y) {};
const o = { m(z) {}, n: (w) => w };
xs.map((x) => x).forEach(function (y) {});
class C { handler = (e) => e; }
";
        assert_eq!(raw(source, "src/protocol/a.ts"), Vec::<String>::new());
    }

    #[test]
    fn a_javascript_file_has_no_type_to_write_and_gives_none() {
        let source = "function f(x) { return x; }\nclass C { m(y) {} }\n";
        assert_eq!(raw(source, "src/protocol/a.js"), Vec::<String>::new());
        assert_eq!(raw(source, "src/protocol/a.jsx"), Vec::<String>::new());
        assert_eq!(raw(source, "src/protocol/a.tsx").len(), 2);
        assert_eq!(
            raw(
                "export declare function f(x: any): void;\n",
                "src/protocol/a.d.ts"
            ),
            ["1:any"]
        );
    }
}
