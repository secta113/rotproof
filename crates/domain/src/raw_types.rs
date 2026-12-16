//! Raw types: what a contract says when it says "anything goes". A type that holds any value says nothing of the value
//! that crosses the boundary, so the `protocol` layer and its levels fail on it.
//!
//! - **Where:** the code of the `protocol` layer and of its levels (`protocol.inbound`, `protocol.outbound`), in every
//!   unit, in Python, TypeScript and Rust ([`is_judged`]). Not another layer, the entry file, a test, or the code that
//!   is `unchecked` or `moving`: a raw type in `domain` or in `application` is a value's own business, and what a port
//!   says is what crosses the boundary.
//! - **A forbidden import, kept as one:** each finding is a [`Forbidden`] of its own rule, so that `rotproof approve`
//!   approves it with a reason, and `rotproof baseline` freezes it. Its key is what the finding says it is
//!   (`typing.Any`, `object`, `any`, `parameter x of f has no annotation`), with no line, so that moving the code keeps
//!   an approval, and one approval covers every line of the file that writes it ([`findings`]).
//!
//! What a raw type is, by language, is what the language defines; a library's type that holds anything
//! (`serde_json::Value`, `pydantic.JsonValue`) is the project's to name, as `raw_types` in the declaration, by the full
//! name its code writes (`extra` below), in each language:
//!
//! - **Python:** `typing.Any` (`typing_extensions.Any` too) and `object`, anywhere in a type position, nested too
//!   (`list[Any]`, `dict[str, Any]`); a generic container written without its type arguments (`dict`, `list`, `tuple`,
//!   `set`, `frozenset`, and the same of `typing` and of `collections.abc`: [`CONTAINERS`]); a parameter with no
//!   annotation, `*args` and `**kwargs` among them, and a function or method with no return annotation. The first
//!   parameter of a method (`self`, `cls`) needs none. A base class (`class C(object)`) is no type position, and a
//!   string annotation is not resolved. Which positions count is said in [`crate::code::Typing`]. A name of the project
//!   is the dotted name its import resolves to (`pydantic.JsonValue`).
//! - **TypeScript:** the keyword type `any` anywhere in a type (`Array<any>`, `Record<string, any>`, `any[]`), and a
//!   parameter with no annotation in a function declaration, a method or constructor of a class, and a method or call
//!   signature of an interface or a type literal. Not the parameter of an arrow function or a function expression,
//!   which may be typed from where it is written, a callback's for one. `unknown` is not raw, and a return type is not
//!   required. A name of the project is the specifier of the import and the export it takes (`type-fest.JsonValue`,
//!   `@prisma/client.Prisma.JsonValue`), whichever way the file imports it (a rename, a namespace); a name no import
//!   binds is never one.
//! - **Rust:** `std::any::Any`, and `core::any::Any`, the same trait as the core library names it (a `#![no_std]`
//!   crate has only this name), each named by its path, through a `use` or a rename, outside `#[cfg(test)]`. A name of
//!   the project is a path to an item of a module (`serde_json::Value`).
//!
//! The readers give the facts ([`crate::code::Typing`] for Python and TypeScript, the text for Rust, which Rotproof's
//! scanner reads here), and these functions judge them. A declaration that lists a name no code writes is not stale:
//! the list is a fence for what a project may write, and a name nobody writes yet is no mistake.

use std::collections::BTreeMap;

use crate::code::{Missing, Typing};
use crate::declaration::DECLARATION;
use crate::forbidden::{Forbidden, Rule};
use crate::inner_io::on_lines;
use crate::layers::{Language, Place};
use crate::rust::{Item, Token, bound_names, code, items, tokens, without_tests};
use crate::text::{line_of, line_text};

/// The layer judged.
pub const LAYER: &str = "protocol";

/// The heading a finding is printed under.
pub const HEADING: &str = "the protocol layer and its levels write no raw type (a type that holds any value says \
                           nothing of what crosses the boundary: give the value a type of the fields it has. What \
                           cannot be fixed now is approved with `rotproof approve <file> <what the finding \
                           names> --reason \"<why>\"`, which the user asks for, or frozen once by `rotproof \
                           baseline`; a library's own raw type is named in raw_types in the declaration)";

const GUIDE_TEXT: &str = include_str!("../../../project/rotproof/raw-types.md.in");

/// What the guide says of this rule in the section on the layers, for a project of `language`.
pub fn guide(language: Language) -> String {
    let (raw, own) = match language {
        Language::Python => (
            "`typing.Any` and `object` (`typing_extensions.Any` too) anywhere in an annotation (`list[Any]` too), a \
             container written with no type arguments (`dict`, `list`, `tuple`, `set`, `frozenset`, and the same \
             of `typing` and `collections.abc`), and a parameter or a return with no annotation (`*args` and \
             `**kwargs` too; not `self` or `cls`)",
            "the dotted name its import resolves to (`pydantic.JsonValue`)",
        ),
        Language::TypeScript => (
            "the type `any` anywhere in a type (`Array<any>`, `Record<string, any>`) and a parameter with no type \
             annotation in a function declaration, a method or constructor of a class, and a signature of an \
             interface or a type literal (`unknown` is not raw; a cast is not read)",
            "the specifier of its import and the export it takes (`type-fest.JsonValue`, \
             `@prisma/client.Prisma.JsonValue`)",
        ),
        Language::Rust => (
            "`std::any::Any` and `core::any::Any`, each by its path, through a `use` or a rename",
            "the path of the item (`serde_json::Value`)",
        ),
    };
    GUIDE_TEXT
        .replace("{raw}", raw)
        .replace("{own}", own)
        .replace("{tests}", language.tests_in_the_guide())
}

/// Whether the code of `place` is judged: the `protocol` layer and its levels.
pub fn is_judged(place: &Place) -> bool {
    place.layer_name() == LAYER
}

/// What is wrong with the names `raw_types` of the declaration lists, for a project in `language`: a name that holds a
/// space, or is not written as the code of the language writes a name, so that it could never match.
pub fn problems(language: Language, raw_types: &[String]) -> Vec<String> {
    let (form, shaped): (&str, fn(&str) -> bool) = match language {
        Language::Python => (
            "a dotted name as the code's import resolves it (`pydantic.JsonValue`)",
            |name| {
                let parts: Vec<&str> = name.split('.').collect();
                parts.len() >= 2 && parts.iter().all(|part| !part.is_empty())
            },
        ),
        Language::TypeScript => (
            "the specifier of the import and the name it exports (`type-fest.JsonValue`, \
             `@prisma/client.Prisma.JsonValue`)",
            |name| name.contains('.') && !name.starts_with('.') && !name.ends_with('.'),
        ),
        Language::Rust => (
            "a path to an item of a module (`serde_json::Value`)",
            |name| {
                let parts: Vec<&str> = name.split("::").collect();
                parts.len() >= 2 && parts.iter().all(|part| !part.is_empty())
            },
        ),
    };
    raw_types
        .iter()
        .filter(|name| name.chars().any(char::is_whitespace) || !shaped(name))
        .map(|name| format!("{DECLARATION}: raw_types lists {name:?}, which is not {form}"))
        .collect()
}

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

/// The names of Rust's `Any`: one trait, which the standard library re-exports from the core library, each name found
/// and named as it is written.
pub const RUST_ANY: [&str; 2] = ["std::any::Any", "core::any::Any"];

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

/// Every raw type in a TypeScript file, from its facts: the line, and `any`, the parameter that has no annotation
/// (`parameter x of f has no type annotation`) or a name of the project's own (`type-fest.JsonValue`: `extra`, as the
/// import of the file resolves it, the specifier and the export). In the order of the lines.
pub fn in_typescript(typing: &Typing, extra: &[String]) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = typing
        .any
        .iter()
        .map(|line| (*line, "any".to_string()))
        .collect();
    found.extend(
        typing
            .names
            .iter()
            .filter(|name| extra.contains(&name.name))
            .map(|name| (name.line, name.name.clone())),
    );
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

/// Every raw type in a Rust source: the line, and the name it is written with in full (`std::any::Any`,
/// `core::any::Any`). `extra` is the names of the project's own raw types as its code writes them, each a path to an
/// item of a module (`serde_json::Value`). A name is found as the scanner finds the items of a module ([`items`]): by
/// its whole path, through a `use`, through a rename; and by the name a `use` binds to it (`dyn Any` after `use
/// std::any::Any;`), outside the `use` itself, and by the name a glob of its module brings in. What is under
/// `#[cfg(test)]` is a test and no contract ([`without_tests`]). In the order of the lines.
pub fn in_rust(source: &str, extra: &[String]) -> Vec<(usize, String)> {
    let code = without_tests(&code(source));
    let tokens = tokens(&code);
    let mut found = Vec::new();
    for raw in RUST_ANY.into_iter().chain(extra.iter().map(String::as_str)) {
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

/// The findings for `found`, the raw types of the file at `path` whose text is `source`: **one for each thing it
/// names, with every line it is on**, as a [`Forbidden`] of the rule. The key of an approval is the file and the name,
/// so a file that writes `typing.Any` on 13 lines is one finding that says the 13 lines and shows the text of the
/// first, and one approval covers them. In the order of the first line.
pub fn findings(path: &str, source: &str, found: &[(usize, String)]) -> Vec<Forbidden> {
    let mut lines: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (line, what) in found {
        lines.entry(what).or_default().push(*line);
    }
    let mut grouped: Vec<(&str, Vec<usize>)> = lines.into_iter().collect();
    for (_, lines) in &mut grouped {
        lines.sort_unstable();
        lines.dedup();
    }
    grouped.sort_by_key(|(what, lines)| (lines[0], *what));
    grouped
        .into_iter()
        .map(|(what, lines)| {
            let line = lines[0];
            Forbidden {
                file: path.to_string(),
                import: what.to_string(),
                detail: format!(
                    "{path}:{line}: {what}{}\n{}",
                    on_lines(&lines),
                    line_text(source, line)
                ),
                rule: Rule::RawType,
            }
        })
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
            shown(in_typescript(&typing, &[])),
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
    fn rust_names_the_any_of_core_as_it_names_the_any_of_std() {
        assert_eq!(
            rust("fn f(x: Box<dyn core::any::Any>) {}\n"),
            ["1:core::any::Any"]
        );
        assert_eq!(
            rust("use core::any::Any;\nfn f(x: &dyn Any) {}\n"),
            ["1:core::any::Any", "2:core::any::Any"]
        );
        assert_eq!(
            rust("use core::any::Any as A;\nfn f(x: &dyn A) {}\n"),
            ["1:core::any::Any", "2:core::any::Any"]
        );
        assert_eq!(
            rust("use core as c;\nfn f(x: &dyn c::any::Any) {}\n"),
            ["2:core::any::Any"]
        );
        assert_eq!(
            rust("use core::any::*;\nfn f(x: &dyn Any) {}\n"),
            ["2:core::any::Any"]
        );
        assert_eq!(
            rust("fn f(x: &dyn ::core::any::Any) {}\n"),
            ["1:core::any::Any"]
        );
        // Each name is found by its own path, so the two in one file are two findings. A bare `Any` is counted for
        // each name whose full path the file writes, as the scanner reads a full path as binding its last name: the
        // `Any` that `use std::any::Any;` binds on line 2 is listed for `core::any::Any` too
        assert_eq!(
            rust("use std::any::Any;\nfn f(x: &dyn Any) {}\nfn g(y: &dyn core::any::Any) {}\n"),
            [
                "1:std::any::Any",
                "2:core::any::Any",
                "2:std::any::Any",
                "3:core::any::Any"
            ]
        );
        // Not under `#[cfg(test)]`, and not another item of `core::any`
        assert_eq!(
            rust("use core::any::TypeId;\n#[cfg(test)]\nmod tests { use core::any::Any; }\n"),
            Vec::<String>::new()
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

    #[test]
    fn a_typescript_name_the_project_lists_is_raw_as_the_import_resolves_it() {
        let typing = Typing {
            names: vec![
                name(1, "type-fest.JsonValue", false),
                name(2, "@prisma/client.Prisma.JsonValue", true),
                name(3, "type-fest.JsonObject", false),
            ],
            any: vec![4],
            ..Typing::default()
        };
        assert_eq!(shown(in_typescript(&typing, &[])), ["4:any"]);
        let extra = [
            "type-fest.JsonValue".to_string(),
            "@prisma/client.Prisma.JsonValue".to_string(),
        ];
        assert_eq!(
            shown(in_typescript(&typing, &extra)),
            [
                "1:type-fest.JsonValue",
                "2:@prisma/client.Prisma.JsonValue",
                "4:any"
            ]
        );
    }

    #[test]
    fn only_the_protocol_layer_and_its_levels_are_judged_in_every_unit() {
        use crate::declaration::{Declared, parse_declaration};
        let judged = |text: &str| -> Vec<String> {
            let declared = Declared::new(parse_declaration(text).unwrap()).unwrap();
            declared
                .places
                .iter()
                .filter(|place| is_judged(place))
                .map(|place| format!("{}:{}", place.unit.name, place.name))
                .collect()
        };
        assert_eq!(
            judged("stack = \"python\"\nareas = []\nui_design = \"none\"\n"),
            [":protocol", ":protocol.inbound", ":protocol.outbound"]
        );
        let units = "[[unit]]\nname = \"shop\"\npath = \"shop\"\n[[unit]]\nname = \"stock\"\npath = \"stock\"\n";
        assert_eq!(
            judged(&format!(
                "stack = \"python\"\nareas = []\nui_design = \"none\"\n{units}"
            )),
            [
                "shop:protocol",
                "shop:protocol.inbound",
                "shop:protocol.outbound",
                "stock:protocol",
                "stock:protocol.inbound",
                "stock:protocol.outbound"
            ]
        );
    }

    #[test]
    fn a_finding_is_one_for_each_name_with_every_line_and_the_name_is_its_key() {
        let source = "a\nb: Any\nc\nd: Any\ne: object\n";
        let found = vec![
            (4, "typing.Any".to_string()),
            (2, "typing.Any".to_string()),
            (5, "object".to_string()),
            (2, "typing.Any".to_string()),
        ];
        let forbidden = findings("protocol/a.py", source, &found);
        let said: Vec<(&str, &str, &str)> = forbidden
            .iter()
            .map(|f| (f.file.as_str(), f.import.as_str(), f.detail.as_str()))
            .collect();
        assert_eq!(
            said,
            [
                (
                    "protocol/a.py",
                    "typing.Any",
                    "protocol/a.py:2: typing.Any, on lines 2, 4\nb: Any"
                ),
                (
                    "protocol/a.py",
                    "object",
                    "protocol/a.py:5: object\ne: object"
                ),
            ]
        );
        assert!(forbidden.iter().all(|f| f.rule == Rule::RawType));
        assert!(findings("protocol/a.py", source, &[]).is_empty());
    }

    #[test]
    fn a_listed_name_that_could_never_match_is_a_problem_of_the_declaration() {
        let bad = |language, names: &[&str]| -> Vec<String> {
            let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
            problems(language, &names)
                .into_iter()
                .map(|said| said.split(", which").next().unwrap().to_string())
                .collect()
        };
        assert!(
            bad(
                Language::Python,
                &["pydantic.JsonValue", "a.b.C", "typing_extensions.Any"]
            )
            .is_empty()
        );
        assert_eq!(
            bad(
                Language::Python,
                &[
                    "",
                    "JsonValue",
                    "a..b",
                    ".a",
                    "a.",
                    "serde_json::Value",
                    "a. b"
                ]
            ),
            [
                ".config/rotproof.toml: raw_types lists \"\"",
                ".config/rotproof.toml: raw_types lists \"JsonValue\"",
                ".config/rotproof.toml: raw_types lists \"a..b\"",
                ".config/rotproof.toml: raw_types lists \".a\"",
                ".config/rotproof.toml: raw_types lists \"a.\"",
                ".config/rotproof.toml: raw_types lists \"serde_json::Value\"",
                ".config/rotproof.toml: raw_types lists \"a. b\"",
            ]
        );
        assert!(
            bad(
                Language::TypeScript,
                &["type-fest.JsonValue", "@prisma/client.Prisma.JsonValue"]
            )
            .is_empty()
        );
        assert_eq!(
            bad(Language::TypeScript, &["JsonValue", "x.", ".y", "a::b"]).len(),
            4
        );
        assert!(bad(Language::Rust, &["serde_json::Value", "a::b::C"]).is_empty());
        assert_eq!(
            bad(Language::Rust, &["Value", "::Value", "a::", "a.b", ""]).len(),
            5
        );
    }

    #[test]
    fn the_guide_says_what_counts_in_each_language_and_who_decides_the_list() {
        for (language, counts, own) in [
            (Language::Python, "`typing.Any`", "pydantic.JsonValue"),
            (
                Language::TypeScript,
                "the type `any`",
                "type-fest.JsonValue",
            ),
            (
                Language::Rust,
                "`std::any::Any` and `core::any::Any`",
                "serde_json::Value",
            ),
        ] {
            let text = guide(language);
            assert!(text.contains(counts) && text.contains(own), "{text}");
            assert!(!text.contains('{'), "{text}");
            for word in ["rotproof approve", "baseline", "never take a name out"] {
                assert!(text.contains(word), "{word}");
            }
        }
    }
}
