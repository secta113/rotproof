//! Raw types: what a contract says when it says "anything goes". A type that holds any value says nothing of the value
//! that crosses the boundary, so the `protocol` layer and its levels fail on it.
//!
//! What a raw type is, by language, is what the language defines; a library's type that holds anything
//! (`serde_json::Value`, `pydantic.JsonValue`) is the project's to name, in `extra`, by the full name its code writes.
//!
//! - **Python:** `typing.Any` (`typing_extensions.Any` too) and `object`, anywhere in a type position, nested too
//!   (`list[Any]`, `dict[str, Any]`); a generic container written without its type arguments (`dict`, `list`, `tuple`,
//!   `set`, `frozenset`, and the same of `typing` and of `collections.abc`: [`CONTAINERS`]); a parameter with no
//!   annotation, `*args` and `**kwargs` among them, and a function or method with no return annotation. The first
//!   parameter of a method (`self`, `cls`) needs none. A base class (`class C(object)`) is no type position, and a
//!   string annotation is not resolved. Which positions count is said in [`crate::code::Typing`].
//! - **TypeScript:** the keyword type `any` anywhere in a type (`Array<any>`, `Record<string, any>`, `any[]`), and a
//!   parameter with no annotation in a function declaration, a method or constructor of a class, and a method or call
//!   signature of an interface or a type literal. Not the parameter of an arrow function or a function expression,
//!   which may be typed from where it is written, a callback's for one. `unknown` is not raw, and a return type is not
//!   required.
//! - **Rust:** `std::any::Any`, named by its path, through a `use` or a rename, outside `#[cfg(test)]`.
//!
//! The readers give the facts ([`crate::code::Typing`] for Python and TypeScript, the text for Rust, which Rotproof's
//! scanner reads here), and these functions judge them.

use crate::code::{Missing, Typing};
use crate::rust::{Item, Token, bound_names, code, items, tokens, without_tests};
use crate::text::line_of;

/// The names of Python's `Any`: the module of the standard library and the one that backports it.
pub const PYTHON_ANY: [&str; 2] = ["typing.Any", "typing_extensions.Any"];

/// The generic containers of Python, which written with no type arguments hold anything: the builtins, those of
/// `typing` and those of `collections.abc`, by the name they resolve to.
pub const CONTAINERS: [&str; 24] = [
    "builtins.dict",
    "builtins.list",
    "builtins.tuple",
    "builtins.set",
    "builtins.frozenset",
    "typing.Dict",
    "typing.List",
    "typing.Tuple",
    "typing.Set",
    "typing.FrozenSet",
    "typing.Mapping",
    "typing.MutableMapping",
    "typing.Sequence",
    "typing.MutableSequence",
    "typing.Iterable",
    "typing.Iterator",
    "typing.Collection",
    "collections.abc.Mapping",
    "collections.abc.MutableMapping",
    "collections.abc.Sequence",
    "collections.abc.MutableSequence",
    "collections.abc.Iterable",
    "collections.abc.Iterator",
    "collections.abc.Collection",
];

/// The name of Rust's `Any`.
pub const RUST_ANY: &str = "std::any::Any";

/// Every raw type in a Python file, from its facts: the line, and what it is (`typing.Any`, `object`, `dict without
/// type arguments`, `parameter x of f has no annotation`, `f has no return annotation`). `extra` is the names of
/// the project's own raw types, as its code writes them once resolved (`pydantic.JsonValue`), each raw wherever it
/// sits in a type position, subscripted or not. In the order of the lines.
pub fn in_python(typing: &Typing, extra: &[String]) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = typing
        .names
        .iter()
        .filter_map(|name| {
            let what = python_name(&name.name, name.subscripted, extra)?;
            Some((name.line, what))
        })
        .collect();
    found.extend(unannotated(typing, "annotation"));
    found.sort();
    found.dedup();
    found
}

/// What a name in a type position is, when it is raw.
fn python_name(name: &str, subscripted: bool, extra: &[String]) -> Option<String> {
    if PYTHON_ANY.contains(&name) || extra.iter().any(|raw| raw == name) {
        return Some(name.to_string());
    }
    if name == "builtins.object" {
        return Some("object".to_string());
    }
    if !subscripted && CONTAINERS.contains(&name) {
        let short = name.strip_prefix("builtins.").unwrap_or(name);
        return Some(format!("{short} without type arguments"));
    }
    None
}

/// Every raw type in a TypeScript file, from its facts: the line, and `any` or the parameter that has no annotation
/// (`parameter x of f has no type annotation`). In the order of the lines.
pub fn in_typescript(typing: &Typing) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = typing
        .any
        .iter()
        .map(|line| (*line, "any".to_string()))
        .collect();
    found.extend(unannotated(typing, "type annotation"));
    found.sort();
    found.dedup();
    found
}

/// The parameters and returns of `typing` that have no annotation, as `kind` calls the annotation.
fn unannotated<'a>(
    typing: &'a Typing,
    kind: &'a str,
) -> impl Iterator<Item = (usize, String)> + 'a {
    typing.unannotated.iter().map(move |lacking| {
        let what = match &lacking.missing {
            Missing::Parameter(name) => {
                format!("parameter {name} of {} has no {kind}", lacking.function)
            }
            Missing::Return => format!("{} has no return {kind}", lacking.function),
        };
        (lacking.line, what)
    })
}

/// Every raw type in a Rust source: the line, and the name it is written with in full (`std::any::Any`). `extra` is the
/// names of the project's own raw types as its code writes them, each a path to an item of a module
/// (`serde_json::Value`). A name is found as the scanner finds the items of a module ([`items`]): by its whole path,
/// through a `use`, through a rename; and by the name a `use` binds to it (`dyn Any` after `use std::any::Any;`),
/// outside the `use` itself, and by the name a glob of its module brings in. What is under `#[cfg(test)]` is a test and
/// no contract ([`without_tests`]). In the order of the lines.
pub fn in_rust(source: &str, extra: &[String]) -> Vec<(usize, String)> {
    let code = without_tests(&code(source));
    let tokens = tokens(&code);
    let mut found = Vec::new();
    for raw in std::iter::once(RUST_ANY).chain(extra.iter().map(String::as_str)) {
        let path: Vec<&str> = raw.split("::").collect();
        let Some((item, module)) = path.split_last() else {
            continue;
        };
        if module.is_empty() || path.iter().any(|part| part.is_empty()) {
            continue;
        }
        let mut bound = bound_names(&code, &path);
        for (at, found_item) in items(&code, module) {
            match found_item {
                Item::Named(name) if name == *item => found.push((line_of(source, at), raw)),
                // The names a glob of the very module brings in are bound without a `use` naming them
                Item::Glob(of) if of == module => bound.push((*item).to_string()),
                _ => {}
            }
        }
        let mut in_use = false;
        for (i, (at, token)) in tokens.iter().enumerate() {
            match token {
                Token::Word(word) if word == "use" => in_use = true,
                Token::Punct(';') => in_use = false,
                Token::Word(word) if bound.contains(word) && !in_use => {
                    let inside_path =
                        i > 0 && matches!(tokens[i - 1].1, Token::PathSep | Token::Punct('.'));
                    if !inside_path {
                        found.push((line_of(source, *at), raw));
                    }
                }
                _ => {}
            }
        }
    }
    found.sort();
    found.dedup();
    found
        .into_iter()
        .map(|(line, raw)| (line, raw.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::{TypeName, Unannotated};

    fn name(line: usize, name: &str, subscripted: bool) -> TypeName {
        TypeName {
            line,
            name: name.to_string(),
            subscripted,
        }
    }

    fn rust(source: &str) -> Vec<String> {
        shown(in_rust(source, &[]))
    }

    fn shown(found: Vec<(usize, String)>) -> Vec<String> {
        found
            .into_iter()
            .map(|(line, what)| format!("{line}:{what}"))
            .collect()
    }

    #[test]
    fn the_raw_names_of_python_are_the_ones_the_language_defines() {
        // Written out in full, so that a name taken from the list or added to it shows
        let spelled = [
            "builtins.dict",
            "builtins.list",
            "builtins.tuple",
            "builtins.set",
            "builtins.frozenset",
            "typing.Dict",
            "typing.List",
            "typing.Tuple",
            "typing.Set",
            "typing.FrozenSet",
            "typing.Mapping",
            "typing.MutableMapping",
            "typing.Sequence",
            "typing.MutableSequence",
            "typing.Iterable",
            "typing.Iterator",
            "typing.Collection",
            "collections.abc.Mapping",
            "collections.abc.MutableMapping",
            "collections.abc.Sequence",
            "collections.abc.MutableSequence",
            "collections.abc.Iterable",
            "collections.abc.Iterator",
            "collections.abc.Collection",
        ];
        assert_eq!(CONTAINERS, spelled);
        for (at, container) in spelled.iter().enumerate() {
            let typing = Typing {
                names: vec![
                    name(at + 1, container, false),
                    name(at + 1, container, true),
                ],
                ..Typing::default()
            };
            let short = container.strip_prefix("builtins.").unwrap_or(container);
            assert_eq!(
                in_python(&typing, &[]),
                [(at + 1, format!("{short} without type arguments"))]
            );
        }
        let typing = Typing {
            names: vec![
                name(1, "typing.Any", true),
                name(2, "typing_extensions.Any", false),
                name(3, "builtins.object", false),
                name(4, "builtins.int", false),
                name(5, "typing.Optional", true),
                name(6, "typing.Callable", false),
            ],
            ..Typing::default()
        };
        assert_eq!(
            shown(in_python(&typing, &[])),
            ["1:typing.Any", "2:typing_extensions.Any", "3:object"]
        );
    }

    #[test]
    fn a_name_the_project_lists_is_raw_as_a_name_in_a_type_position() {
        let typing = Typing {
            names: vec![
                name(1, "pydantic.JsonValue", false),
                name(2, "pydantic.JsonValue", true),
                name(3, "pydantic.Json", false),
            ],
            ..Typing::default()
        };
        assert_eq!(in_python(&typing, &[]), []);
        assert_eq!(
            shown(in_python(&typing, &["pydantic.JsonValue".to_string()])),
            ["1:pydantic.JsonValue", "2:pydantic.JsonValue"]
        );
    }

    #[test]
    fn what_has_no_annotation_is_said_with_the_function_and_the_parameter() {
        let missing = |line, function: &str, missing| Unannotated {
            line,
            function: function.to_string(),
            missing,
        };
        let typing = Typing {
            any: vec![5, 3, 3],
            unannotated: vec![
                missing(4, "f", Missing::Parameter("x".to_string())),
                missing(4, "f", Missing::Return),
            ],
            ..Typing::default()
        };
        assert_eq!(
            shown(in_python(&typing, &[])),
            [
                "4:f has no return annotation",
                "4:parameter x of f has no annotation"
            ]
        );
        // TypeScript asks for no return, and says `any` once for a line
        assert_eq!(
            shown(in_typescript(&typing)),
            [
                "3:any",
                "4:f has no return type annotation",
                "4:parameter x of f has no type annotation",
                "5:any"
            ]
        );
    }

    #[test]
    fn rust_names_any_by_its_path_through_a_use_and_through_a_rename() {
        assert_eq!(
            rust("fn f(x: Box<dyn std::any::Any>) {}\n"),
            ["1:std::any::Any"]
        );
        assert_eq!(
            rust("use std::any::Any;\nfn f(x: &dyn Any) {}\n"),
            ["1:std::any::Any", "2:std::any::Any"]
        );
        assert_eq!(
            rust("use std::any::Any as A;\nfn f(x: &dyn A) {}\n"),
            ["1:std::any::Any", "2:std::any::Any"]
        );
        assert_eq!(
            rust("use std::any;\nfn f(x: &dyn any::Any) {}\n"),
            ["2:std::any::Any"]
        );
        assert_eq!(
            rust("use std as s;\nfn f(x: &dyn s::any::Any) {}\n"),
            ["2:std::any::Any"]
        );
        assert_eq!(
            rust("use std::any::{Any, TypeId};\nfn f(x: &dyn Any, y: TypeId) {}\n"),
            ["1:std::any::Any", "2:std::any::Any"]
        );
        // A glob of the module brings the name in, and the `use` of it names none
        assert_eq!(
            rust("use std::any::*;\nfn f(x: &dyn Any) {}\n"),
            ["2:std::any::Any"]
        );
        // A name inside a `use` that spans lines is found once, where the path starts
        assert_eq!(
            rust("use std::{\n    any::Any,\n    fmt,\n};\n"),
            ["1:std::any::Any"]
        );
    }

    #[test]
    fn what_is_not_the_any_of_std_is_not_raw_in_rust() {
        let source = "\
use std::any::TypeId;
use std::error::Error;
// std::any::Any in a comment
const S: &str = \"std::any::Any\";
struct Any;
fn f(x: &dyn Error, y: TypeId, z: Any) {}
fn g(a: a::Any, b: x.Any) {}
";
        assert_eq!(rust(source), Vec::<String>::new());
    }

    #[test]
    fn rust_leaves_out_what_is_under_cfg_test() {
        let source = "\
use std::any::Any;
#[cfg(test)]
mod tests {
    use std::any::Any;
    fn f(x: &dyn Any, y: &dyn std::any::Any) {}
}
";
        assert_eq!(rust(source), ["1:std::any::Any"]);
    }

    #[test]
    fn rust_names_what_the_project_lists_as_its_code_writes_it() {
        let source = "\
use serde_json::Value;
fn f(v: Value) -> serde_json::Value { v }
fn g(m: std::collections::HashMap<String, serde_json::Value>) {}
";
        let extra = ["serde_json::Value".to_string()];
        assert_eq!(shown(in_rust(source, &[])), Vec::<String>::new());
        assert_eq!(
            shown(in_rust(source, &extra)),
            [
                "1:serde_json::Value",
                "2:serde_json::Value",
                "3:serde_json::Value"
            ]
        );
        // A name that is no path to an item of a module names nothing
        let nothing = ["Value".to_string(), String::new(), "::".to_string()];
        assert_eq!(shown(in_rust(source, &nothing)), Vec::<String>::new());
    }
}
