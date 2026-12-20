//! What a port of `protocol.inbound` takes, in Python: each type of data a method of a port takes is one that checks
//! its fields when it is made, of a kind the project names as `validated_types` in the declaration.
//!
//! - **Why:** a contract that is a `dataclass` or a `TypedDict` checks nothing, so an honest `Req(**json.loads(s))`
//!   passes whatever the data is. A type that checks its fields when it is made (a `pydantic.BaseModel`, or a base
//!   class or decorator of the project's own that checks them) runs its check whenever the value is made honestly: what
//!   is left is a lie in an annotation, which no reader of syntax can see. The kind is the project's to name, as the
//!   way it checks is the project's to choose; Rotproof reads that the contract is of that kind, never that the kind
//!   checks.
//! - **What is judged:** each parameter of each method of each port defined in the code of `protocol.inbound`, in every
//!   unit ([`is_judged`]), but the first of one that is no `@staticmethod`. A port is a class with
//!   `typing.Protocol` among its bases and a method in its body ([`PROTOCOLS`]); a `Protocol` with no method is a type
//!   of data, judged as any other. A parameter with no annotation is the raw types' to fail (`crate::raw_types`), and
//!   is not judged here. What a method gives back is no input, and is not judged.
//! - **How an annotation is read:** to the types at its leaves. A union (`Req | None`, `Optional`, `Union`) is each of
//!   its alternatives, `None` none; `Annotated[Req, ...]` is `Req`; a subscript of a container (`list[Req]`,
//!   `dict[str, Req]`) is its arguments, and one of a class of the project is that class and its arguments; a
//!   `Callable` is no data, and passes with whatever it holds.
//! - **What a leaf may be:** a class of `protocol.inbound` that is a port, or that is of a kind `validated_types`
//!   names: a decorator of it, or a base of it, or a base that is such a class of `protocol.inbound` again, in any of
//!   its files ([`Target::Class`]); a class of the `domain` of a shared unit, which every unit's `protocol.inbound` may
//!   import ([`Target::Shared`]): it is not judged, as asking it to check would put a library of checks into `domain`;
//!   and a name `validated_types` lists itself. Anything else fails: `str`, `int`, `Path`, an `Enum` (a vocabulary of
//!   `domain` among them), a `dataclass`, a class of a library, a type variable, and an annotation that is no name
//!   (a string, which is not resolved).
//! - **A forbidden import, kept as one:** each finding is a [`Forbidden`] of its own rule, so that `rotproof approve`
//!   approves it with a reason (a port whose data is checked by a function, not by its type) and `rotproof baseline`
//!   freezes it. Its key is the parameter (`parameter limit of Search.run`), with no line.
//!
//! What a kind of the standard library is, the language says: a `dataclass`, a `TypedDict` and a `NamedTuple` check
//! nothing, so a declaration that names one of them as a kind that checks fails ([`UNCHECKED`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::code::{Annotation, Class, Named};
use crate::declaration::DECLARATION;
use crate::forbidden::{Forbidden, Rule};
use crate::layers::{Language, Place};
use crate::text::line_text;

/// The level judged.
pub const LEVEL: &str = "protocol.inbound";

/// The field of the declaration that names the kinds.
pub const FIELD: &str = "validated_types";

/// The heading a finding is printed under.
pub const HEADING: &str = "a port of protocol.inbound takes only types that check their fields when they are made (a \
                           dataclass or a plain value checks nothing that crosses the boundary: take a type of a kind \
                           validated_types in the declaration names, which the user decides. What cannot be fixed \
                           now is approved with `rotproof approve <file> <what the finding names> --reason \"<why>\"`, \
                           which the user asks for, or frozen once by `rotproof baseline`)";

/// The bases that make a class a port, when it has a method: `typing.Protocol`, and the one that backports it.
pub const PROTOCOLS: [&str; 2] = ["typing.Protocol", "typing_extensions.Protocol"];

/// The names of a function type, which is no data and passes with whatever it holds.
pub const CALLABLES: [&str; 3] = [
    "typing.Callable",
    "typing_extensions.Callable",
    "collections.abc.Callable",
];

/// The names that annotate a type with more that is no type: the type is the first argument.
pub const ANNOTATED: [&str; 2] = ["typing.Annotated", "typing_extensions.Annotated"];

/// The names that write a union with a subscript: each argument is an alternative.
pub const UNIONS: [&str; 4] = [
    "typing.Optional",
    "typing.Union",
    "typing_extensions.Optional",
    "typing_extensions.Union",
];

/// The kinds of the standard library that check nothing when a value is made, which a declaration may not name.
pub const UNCHECKED: [&str; 6] = [
    "dataclasses.dataclass",
    "typing.TypedDict",
    "typing_extensions.TypedDict",
    "typing.NamedTuple",
    "typing_extensions.NamedTuple",
    "collections.namedtuple",
];

const GUIDE_TEXT: &str = include_str!("../../../project/rotproof/validated-types.md.in");

/// What the guide says of this rule in the section on the layers, for a project in `language`: nothing where the
/// language is not Python.
pub fn guide(language: Language) -> &'static str {
    match language {
        Language::Python => GUIDE_TEXT,
        Language::TypeScript | Language::Rust => "",
    }
}

/// Whether the rule judges the code of `place`: the level `protocol.inbound`, in any unit.
pub fn is_judged(place: &Place) -> bool {
    place.name == LEVEL
}

/// What is wrong with the names `validated_types` lists, in a project of `language`: the field in a project that is
/// not Python, a name not written as a dotted name, and a kind of the standard library that checks nothing.
pub fn problems(language: Language, validated_types: &[String]) -> Vec<String> {
    if language != Language::Python {
        return vec![format!(
            "{DECLARATION}: {FIELD} is read in a python project only: take it out"
        )];
    }
    validated_types
        .iter()
        .filter_map(|name| {
            let parts: Vec<&str> = name.split('.').collect();
            if name.chars().any(char::is_whitespace)
                || parts.len() < 2
                || parts.iter().any(|part| part.is_empty())
            {
                Some(format!(
                    "{DECLARATION}: {FIELD} lists {name:?}, which is not a dotted name as the code's import resolves \
                     it (`pydantic.BaseModel`)"
                ))
            } else if UNCHECKED.contains(&name.as_str()) {
                Some(format!(
                    "{DECLARATION}: {FIELD} lists {name:?}, which checks nothing when a value is made: name a kind \
                     that checks the fields, or take it out"
                ))
            } else {
                None
            }
        })
        .collect()
}

/// The finding of a kind `validated_types` names, `kind`, whose package `package` the code of `protocol.inbound` is not
/// allowed to import, so that a port could take no type of it without the I/O of the inner layers failing: one
/// decision written in two places, of which `rotproof create` writes the second (`declaration_text::with_allowed`).
/// `part` is the `root` of the part whose declaration it is, `None` for a project that declares none.
pub fn not_allowed(kind: &str, package: &str, part: Option<&str>) -> String {
    let table = if part.is_some() {
        "[part.dependencies]"
    } else {
        "[dependencies]"
    };
    format!(
        "{DECLARATION}: {FIELD} names {kind}, of the package {package}, which {LEVEL} is not allowed to import: run \
         `rotproof create`, which adds {package} for {LEVEL} to allowed under {table}"
    )
}

/// What a name written in a file of `protocol.inbound` stands for, as the check finds it across the files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A class defined at the top of a file of `protocol.inbound`: the file, from the root, and the class
    Class { file: String, name: String },
    /// A definition of the `domain` of a shared unit
    Shared,
    /// Anything else: a builtin, the standard library, a library, another layer
    Other,
}

/// One file of `protocol.inbound`: its path from the root, its text, and the classes its reader found.
pub struct File<'a> {
    pub path: &'a str,
    pub source: &'a str,
    pub classes: &'a [Class],
}

/// What a name imported into a file stands for, by the file and the dotted name it resolves to, as `application` finds
/// them for [`names`]: a pair not in it stands for nothing of ours ([`Target::Other`]).
pub type Targets = BTreeMap<(String, String), Target>;

/// Every name imported into `files` that the rule asks what it stands for: the file, and each dotted name it resolves
/// to, of each base and decorator of a class and of each name in an annotation of a method's parameter. A name the file
/// binds itself is none of them: it is found among the file's classes.
pub fn names(files: &[File]) -> BTreeSet<(String, String)> {
    let mut found = BTreeSet::new();
    let mut add = |file: &str, named: &Named| {
        if !named.own {
            for name in &named.resolved {
                found.insert((file.to_string(), name.clone()));
            }
        }
    };
    for file in files {
        for class in file.classes {
            for named in class.bases.iter().chain(&class.decorators) {
                add(file.path, named);
            }
            for parameter in class.methods.iter().flat_map(|m| &m.parameters) {
                if let Some(annotation) = &parameter.annotation {
                    each_name(annotation, &mut |named| add(file.path, named));
                }
            }
        }
    }
    found
}

fn each_name(annotation: &Annotation, add: &mut dyn FnMut(&Named)) {
    match annotation {
        Annotation::Name(named) => add(named),
        Annotation::Subscript(named, arguments) => {
            add(named);
            for argument in arguments {
                each_name(argument, add);
            }
        }
        Annotation::Union(alternatives) => {
            for alternative in alternatives {
                each_name(alternative, add);
            }
        }
        Annotation::None | Annotation::Ellipsis | Annotation::Other(_) => {}
    }
}

/// Every parameter of a port in `files` whose type is no type that checks its fields, as a [`Forbidden`] of the rule:
/// `declared` is what `validated_types` lists, and `targets` what each of the [`names`] stands for. In the order of the
/// files, then of the lines.
pub fn findings(files: &[File], declared: &[String], targets: &Targets) -> Vec<Forbidden> {
    let judge = Judge {
        classes: files
            .iter()
            .flat_map(|file| {
                file.classes
                    .iter()
                    .map(|class| ((file.path.to_string(), class.name.clone()), class))
            })
            .collect(),
        declared,
        targets,
    };
    let mut found = Vec::new();
    for file in files {
        for port in file.classes.iter().filter(|class| is_port(class)) {
            for method in &port.methods {
                for parameter in &method.parameters {
                    let Some(annotation) = &parameter.annotation else {
                        continue;
                    };
                    let mut taken = Vec::new();
                    judge.annotation(file.path, annotation, &mut taken);
                    if taken.is_empty() {
                        continue;
                    }
                    taken.dedup();
                    let key = format!(
                        "parameter {} of {}.{}",
                        parameter.name, port.name, method.name
                    );
                    found.push(Forbidden {
                        file: file.path.to_string(),
                        detail: format!(
                            "{}:{}: {key} takes {}, which is of no kind {FIELD} names\n{}",
                            file.path,
                            parameter.line,
                            taken.join(", "),
                            line_text(file.source, parameter.line)
                        ),
                        import: key,
                        rule: Rule::ValidatedType,
                    });
                }
            }
        }
    }
    found
}

/// Whether `class` is a port: `Protocol` among its bases, and a method in its body.
pub fn is_port(class: &Class) -> bool {
    !class.methods.is_empty() && class.bases.iter().any(|base| resolves_to(base, &PROTOCOLS))
}

fn resolves_to(named: &Named, names: &[&str]) -> bool {
    named
        .resolved
        .iter()
        .any(|name| names.contains(&name.as_str()))
}

/// What judges the leaves of an annotation: every class of `protocol.inbound` by its file and name, the kinds the
/// declaration names, and what a name imported into a file stands for.
struct Judge<'a> {
    classes: BTreeMap<(String, String), &'a Class>,
    declared: &'a [String],
    targets: &'a Targets,
}

impl Judge<'_> {
    /// What `named`, written in `file`, stands for: a name the file binds is one of its classes or nothing of ours.
    fn target(&self, file: &str, named: &Named) -> Target {
        if named.own {
            let key = (file.to_string(), named.written.clone());
            return if self.classes.contains_key(&key) {
                Target::Class {
                    file: key.0,
                    name: key.1,
                }
            } else {
                Target::Other
            };
        }
        named
            .resolved
            .iter()
            .find_map(|name| self.targets.get(&(file.to_string(), name.clone())))
            .cloned()
            .unwrap_or(Target::Other)
    }

    fn declared(&self, named: &Named) -> bool {
        named
            .resolved
            .iter()
            .any(|name| self.declared.contains(name))
    }

    /// Whether the class `name` of `file` is of a kind the declaration names: by a decorator, or by a base, followed
    /// through the classes of `protocol.inbound`. `seen` stops a cycle of bases.
    fn validated(&self, file: &str, name: &str, seen: &mut BTreeSet<(String, String)>) -> bool {
        let key = (file.to_string(), name.to_string());
        let Some(class) = self.classes.get(&key) else {
            return false;
        };
        if !seen.insert(key) {
            return false;
        }
        class.decorators.iter().any(|d| self.declared(d))
            || class.bases.iter().any(|base| {
                self.declared(base)
                    || matches!(self.target(file, base), Target::Class { file, name }
                        if self.validated(&file, &name, seen))
            })
    }

    /// The leaves of `annotation`, written in `file`, that are of no kind the declaration names, as written.
    fn annotation(&self, file: &str, annotation: &Annotation, taken: &mut Vec<String>) {
        match annotation {
            Annotation::Name(named) => self.leaf(file, named, taken),
            Annotation::Subscript(named, arguments) => {
                if resolves_to(named, &CALLABLES) {
                    return;
                }
                if resolves_to(named, &ANNOTATED) {
                    if let Some(first) = arguments.first() {
                        self.annotation(file, first, taken);
                    }
                    return;
                }
                if !resolves_to(named, &UNIONS)
                    && matches!(
                        self.target(file, named),
                        Target::Class { .. } | Target::Shared
                    )
                {
                    self.leaf(file, named, taken);
                }
                for argument in arguments {
                    self.annotation(file, argument, taken);
                }
            }
            Annotation::Union(alternatives) => {
                for alternative in alternatives {
                    self.annotation(file, alternative, taken);
                }
            }
            Annotation::None | Annotation::Ellipsis => {}
            Annotation::Other(written) => taken.push(written.clone()),
        }
    }

    fn leaf(&self, file: &str, named: &Named, taken: &mut Vec<String>) {
        if resolves_to(named, &CALLABLES) || self.declared(named) {
            return;
        }
        let passes = match self.target(file, named) {
            Target::Class { file, name } => {
                self.classes
                    .get(&(file.clone(), name.clone()))
                    .is_some_and(|class| is_port(class))
                    || self.validated(&file, &name, &mut BTreeSet::new())
            }
            Target::Shared => true,
            Target::Other => false,
        };
        if !passes {
            taken.push(named.written.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::{ClassMethod, Parameter};

    fn named(written: &str, resolved: &[&str]) -> Named {
        Named {
            written: written.to_string(),
            resolved: resolved.iter().map(|name| name.to_string()).collect(),
            own: false,
        }
    }

    fn own(written: &str) -> Named {
        Named {
            written: written.to_string(),
            resolved: Vec::new(),
            own: true,
        }
    }

    fn class(
        name: &str,
        bases: Vec<Named>,
        decorators: Vec<Named>,
        methods: Vec<ClassMethod>,
    ) -> Class {
        Class {
            line: 1,
            name: name.to_string(),
            bases,
            decorators,
            methods,
        }
    }

    fn method(name: &str, parameters: Vec<(&str, Option<Annotation>)>) -> ClassMethod {
        ClassMethod {
            line: 1,
            name: name.to_string(),
            parameters: parameters
                .into_iter()
                .enumerate()
                .map(|(at, (name, annotation))| Parameter {
                    line: at + 2,
                    name: name.to_string(),
                    annotation,
                })
                .collect(),
        }
    }

    fn port(methods: Vec<ClassMethod>) -> Class {
        class(
            "Port",
            vec![named("Protocol", &["typing.Protocol"])],
            vec![],
            methods,
        )
    }

    /// The keys found in one file of `protocol.inbound` holding `classes`, with the names of `other` imported from a
    /// second file holding `elsewhere`, and every other name of the project in a shared unit's `domain` when it
    /// resolves to `shared.<name>`.
    fn keys(classes: Vec<Class>, elsewhere: Vec<Class>, declared: &[&str]) -> Vec<String> {
        let source = "a\nb\nc\nd\ne\nf\ng\n";
        let files = [
            File {
                path: "protocol/inbound/ports.py",
                source,
                classes: &classes,
            },
            File {
                path: "protocol/inbound/requests.py",
                source,
                classes: &elsewhere,
            },
        ];
        let declared: Vec<String> = declared.iter().map(|name| name.to_string()).collect();
        let targets: Targets = names(&files)
            .into_iter()
            .filter_map(|(file, name)| {
                let target = if let Some(class) = name.strip_prefix("requests.") {
                    Target::Class {
                        file: "protocol/inbound/requests.py".to_string(),
                        name: class.to_string(),
                    }
                } else if name.starts_with("shared.") {
                    Target::Shared
                } else {
                    return None;
                };
                Some(((file, name), target))
            })
            .collect();
        findings(&files, &declared, &targets)
            .into_iter()
            .map(|found| {
                assert_eq!(found.rule, Rule::ValidatedType);
                format!("{}: {}", found.import, found.detail.lines().next().unwrap())
            })
            .collect()
    }

    fn name(written: &str, resolved: &[&str]) -> Option<Annotation> {
        Some(Annotation::Name(named(written, resolved)))
    }

    #[test]
    fn a_class_of_a_declared_kind_passes_by_its_base_followed_across_files_or_its_decorator() {
        let base_model = named("BaseModel", &["pydantic.BaseModel"]);
        let requests = vec![
            class("Base", vec![base_model.clone()], vec![], vec![]),
            class("Req", vec![own("Base")], vec![], vec![]),
            class(
                "Decorated",
                vec![],
                vec![named("dataclass", &["pydantic.dataclasses.dataclass"])],
                vec![],
            ),
            class(
                "Plain",
                vec![],
                vec![named("dataclass", &["dataclasses.dataclass"])],
                vec![],
            ),
        ];
        let ports = vec![
            class(
                "Local",
                vec![named("Req", &["requests.Req"])],
                vec![],
                vec![],
            ),
            port(vec![method(
                "run",
                vec![
                    ("a", name("Req", &["requests.Req"])),
                    ("b", Some(Annotation::Name(own("Local")))),
                    ("c", name("Decorated", &["requests.Decorated"])),
                    ("d", name("Plain", &["requests.Plain"])),
                    ("e", name("BaseModel", &["pydantic.BaseModel"])),
                ],
            )]),
        ];
        assert_eq!(
            keys(
                ports,
                requests,
                &["pydantic.BaseModel", "pydantic.dataclasses.dataclass"]
            ),
            [
                "parameter d of Port.run: protocol/inbound/ports.py:5: parameter d of Port.run takes Plain, which is of \
              no kind validated_types names"
            ]
        );
    }

    #[test]
    fn a_plain_value_an_enum_and_an_unread_annotation_fail_and_a_callable_a_port_and_shared_domain_pass()
     {
        let ports = vec![
            class(
                "Other",
                vec![named("Protocol", &["typing.Protocol"])],
                vec![],
                vec![method("f", vec![])],
            ),
            class(
                "Data",
                vec![named("Protocol", &["typing.Protocol"])],
                vec![],
                vec![],
            ),
            port(vec![method(
                "run",
                vec![
                    ("limit", name("int", &["builtins.int"])),
                    ("kind", name("Kind", &["app.domain.kinds.Kind"])),
                    ("later", Some(Annotation::Other("\"Req\"".to_string()))),
                    (
                        "say",
                        Some(Annotation::Subscript(
                            named("Callable", &["typing.Callable"]),
                            vec![
                                Annotation::Other("an expression that is no type".to_string()),
                                Annotation::None,
                            ],
                        )),
                    ),
                    ("other", Some(Annotation::Name(own("Other")))),
                    ("data", Some(Annotation::Name(own("Data")))),
                    ("money", name("Money", &["shared.Money"])),
                    ("bare", None),
                ],
            )]),
        ];
        assert_eq!(
            keys(ports, vec![], &[]),
            [
                "parameter limit of Port.run: protocol/inbound/ports.py:2: parameter limit of Port.run takes int, \
                 which is of no kind validated_types names",
                "parameter kind of Port.run: protocol/inbound/ports.py:3: parameter kind of Port.run takes Kind, \
                 which is of no kind validated_types names",
                "parameter later of Port.run: protocol/inbound/ports.py:4: parameter later of Port.run takes \"Req\", \
                 which is of no kind validated_types names",
                "parameter data of Port.run: protocol/inbound/ports.py:7: parameter data of Port.run takes Data, \
                 which is of no kind validated_types names",
            ]
        );
    }

    #[test]
    fn an_annotation_is_read_to_its_leaves() {
        let req = || Annotation::Name(named("Req", &["requests.Req"]));
        let int = || Annotation::Name(named("int", &["builtins.int"]));
        let ports = vec![port(vec![method(
            "run",
            vec![
                ("a", Some(Annotation::Union(vec![req(), Annotation::None]))),
                (
                    "b",
                    Some(Annotation::Subscript(
                        named("list", &["builtins.list"]),
                        vec![req()],
                    )),
                ),
                (
                    "c",
                    Some(Annotation::Subscript(
                        named("tuple", &["builtins.tuple"]),
                        vec![req(), Annotation::Ellipsis],
                    )),
                ),
                (
                    "d",
                    Some(Annotation::Subscript(
                        named("dict", &["builtins.dict"]),
                        vec![int(), req()],
                    )),
                ),
                (
                    "e",
                    Some(Annotation::Subscript(
                        named("Optional", &["typing.Optional"]),
                        vec![int()],
                    )),
                ),
                (
                    "f",
                    Some(Annotation::Subscript(
                        named("Annotated", &["typing.Annotated"]),
                        vec![
                            req(),
                            Annotation::Other("an expression that is no type".to_string()),
                        ],
                    )),
                ),
                (
                    "g",
                    Some(Annotation::Subscript(
                        named("Page", &["requests.Page"]),
                        vec![req()],
                    )),
                ),
            ],
        )])];
        let requests = vec![
            class(
                "Req",
                vec![named("BaseModel", &["pydantic.BaseModel"])],
                vec![],
                vec![],
            ),
            class(
                "Page",
                vec![named("Generic", &["typing.Generic"])],
                vec![],
                vec![],
            ),
        ];
        assert_eq!(
            keys(ports, requests, &["pydantic.BaseModel"]),
            [
                "parameter d of Port.run: protocol/inbound/ports.py:5: parameter d of Port.run takes int, which is of \
                 no kind validated_types names",
                "parameter e of Port.run: protocol/inbound/ports.py:6: parameter e of Port.run takes int, which is of \
                 no kind validated_types names",
                "parameter g of Port.run: protocol/inbound/ports.py:8: parameter g of Port.run takes Page, which is of \
                 no kind validated_types names",
            ]
        );
    }

    #[test]
    fn a_cycle_of_bases_ends() {
        let requests = vec![
            class("A", vec![own("B")], vec![], vec![]),
            class("B", vec![own("A")], vec![], vec![]),
        ];
        let ports = vec![port(vec![method(
            "run",
            vec![("a", name("A", &["requests.A"]))],
        )])];
        assert_eq!(keys(ports, requests, &["pydantic.BaseModel"]).len(), 1);
    }

    #[test]
    fn a_declaration_names_dotted_kinds_that_check_in_a_python_project_only() {
        assert!(problems(Language::Python, &["pydantic.BaseModel".to_string()]).is_empty());
        assert_eq!(
            problems(
                Language::Python,
                &["BaseModel".to_string(), "dataclasses.dataclass".to_string()]
            ),
            [
                ".config/rotproof.toml: validated_types lists \"BaseModel\", which is not a dotted name as the code's \
                 import resolves it (`pydantic.BaseModel`)",
                ".config/rotproof.toml: validated_types lists \"dataclasses.dataclass\", which checks nothing when a \
                 value is made: name a kind that checks the fields, or take it out",
            ]
        );
        assert_eq!(
            problems(Language::Rust, &[]),
            [
                ".config/rotproof.toml: validated_types is read in a python project only: take it out"
            ]
        );
    }
}
