//! What a TypeScript file says of types, for `domain::raw_types`: every keyword type `any` it writes, and the
//! parameters it leaves without an annotation (`domain::code::Typing`).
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
//! A JavaScript file has neither, as no type can be written in it: nothing is read from it.

use oxc_ast::ast::{
    BindingPattern, FormalParameters, Function, FunctionBody, FunctionType, MethodDefinition,
    MethodDefinitionKind, Program, PropertyKey, StaticBlock, TSAnyKeyword, TSAsExpression,
    TSCallSignatureDeclaration, TSConstructSignatureDeclaration, TSConstructorType, TSFunctionType,
    TSMethodSignature, TSSatisfiesExpression, TSTypeAssertion,
};
use oxc_ast_visit::{Visit, walk};
use oxc_semantic::ScopeFlags;

use domain::code::{Missing, Typing, Unannotated};
use domain::text::line_of;

/// What the file whose syntax tree is `program` says of types; `typescript` is whether it is TypeScript, which can
/// write them.
pub fn read(source: &str, program: &Program, typescript: bool) -> Typing {
    let mut reader = Reader {
        source,
        found: Typing::default(),
    };
    if typescript {
        reader.visit_program(program);
        reader.found.any.sort_unstable();
        reader.found.unannotated.sort_by_key(|lacking| lacking.line);
    }
    reader.found
}

struct Reader<'s> {
    source: &'s str,
    found: Typing,
}

impl Reader<'_> {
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
        domain::raw_types::in_typescript(&read.typing)
            .into_iter()
            .map(|(line, what)| format!("{line}:{what}"))
            .collect()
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
