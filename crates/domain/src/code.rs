//! What Rotproof reads from code, as plain values. The port to the readers that give them is `protocol::outbound`'s
//! `Parsers`.
//!
//! The readers wrap parsers (Ruff for Python, oxc for TypeScript, toml_edit for a `Cargo.toml`) and give what a file
//! imports, its comments, its first syntax error and how deep it nests; the checks judge those values and never see
//! a parser. The rules on the values are here too: the module a Python file is, which files are TypeScript source,
//! the alias an entry of `compilerOptions.paths` makes, where a TypeScript import lands through the project's aliases,
//! and where one lands through the `package.json` of a unit's package.
//!
//! Where a TypeScript import lands is a path from the root, found without asking whether a file is there: the place of
//! an import is its directory. A relative specifier resolves against the file's directory, and one that starts with
//! `/` against the root, as Vite reads it. Another resolves through the aliases (`compilerOptions.paths`), then
//! through a `baseUrl` when a module is there, those of the unit that holds the file before those of the project's
//! root, then through the name of a unit's package ([`Aliases::package`]);
//! otherwise it names a package that is no unit's, which no layer is. A query (`./logo.svg?url`) is not part of the
//! path. Whether a module is under a `baseUrl` is the one question asked of the tree: [`Aliases::resolve`] gives the
//! paths to ask about, and the caller asks.
//!
//! A unit's package is read from the `package.json` at the unit's `root`: `name` is what an import starts with, and
//! the rest of the specifier is a subpath of the package. With `exports`, only a subpath it lists is the package's,
//! each key an exact subpath or a pattern with one `*`, the longest prefix winning as in Node, and a target a path
//! from the package's root, or conditions among which the first of `types`, `import` and `default` that leads to a
//! path is taken. An import of a subpath it does not list names no file Node or tsc would find, so it is a finding of
//! its own, never a path ([`Reach::Unlisted`]); so does one it lists whose target holds no file, which the caller that
//! asks the tree finds ([`Reach::Missing`]). Without `exports`, a subpath is a path in the package, and the
//! package itself is its `types`, or its `main`, or its root. Not read: a condition other than the three.
//!
//! A specifier that starts with `#` and that neither `paths` nor a `baseUrl` takes is a subpath import of Node: it
//! resolves through the `imports` of the nearest `package.json` above the file, among those at the roots of the units
//! and at the project's root ([`Aliases::through_imports`]), read as `exports` is, to a path in that package or to
//! another specifier, a package's. One that it does not map is no package and no path, so where it lands is not known
//! ([`Through::Unmapped`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::glob::escaped;
use crate::nesting::Deepest;
use crate::paths::{inside, join, normalize, parent, within};

/// What one file of code holds: what it imports, as `I`, its comments and its first syntax error.
#[derive(Debug, Clone)]
pub struct Source<I> {
    /// Everything the file imports, each with the line (from 1) it is imported on
    pub imports: Vec<(usize, I)>,
    /// How each of `imports` was written, one for each and in the same order: Python's reader gives them, so that a
    /// rule that judges the names an import takes need not guess the form from the module (see [`Form`]). TypeScript's
    /// reader gives none, as its imports carry their names ([`Import`])
    pub forms: Vec<Form>,
    /// Every comment: its byte offset in the source, and its text with its delimiters. A reader reads comments past a
    /// syntax error too
    pub comments: Vec<(usize, String)>,
    /// The byte range of every docstring (a string that stands alone as the first statement of a module, a class or a
    /// function), which is documentation as a comment is and no comment for the marker check. Python's reader gives
    /// them; TypeScript's JSDoc is a comment already
    pub docstrings: Vec<(usize, usize)>,
    /// Every use of a name that resolves to something outside the file's own code, in the order of the lines: what
    /// the checks of a language judge (`domain::environment::in_python` and `in_typescript`). See [`Use`]
    pub uses: Vec<Use>,
    /// What the reader met and could not read: the line (from 1), and what it is. In Python, the function a file calls
    /// to import a module whose name it does not write as a string (`importlib.import_module(name)`, a relative
    /// `".x"`), which is built at run time, and `eval` and `exec` (`builtins.eval`), whether called or taken as a
    /// value; in TypeScript, `import` and `require` of what is no literal string (`import()`, `require`), `eval` and
    /// `Function`
    pub unread: Vec<(usize, String)>,
    /// Every call of an attribute, whatever it is the attribute of (`a.b()`, `f().g()`, `self.x.y()`), in the order of
    /// the lines: what a rule judges by the method's name alone, when the type of the receiver cannot be known.
    /// Python's reader gives them; TypeScript's does not
    pub methods: Vec<Method>,
    /// Every method a class defines, with how many parameters it takes: what a rule that judges a method by its name
    /// leaves out when the project has one of its own. Python's reader gives them; TypeScript's does not
    pub defined: Vec<Defined>,
    /// Every place the file puts a string into the page as HTML by a form the syntax shows (an attribute, a key, an
    /// assignment, a call of a method), in the order of the lines: the line (from 1), and what
    /// `domain::raw_html::written` names it. TypeScript's reader gives them; Python's does not
    pub raw_html: Vec<(usize, String)>,
    /// What the file says of types, for `domain::raw_types`: the names in its type positions, the `any` it writes and
    /// the parameters and returns it leaves without an annotation. See [`Typing`]
    pub typing: Typing,
    /// The first syntax error, if any: its line and what the parser says. The parser recovers, but what follows may be
    /// misread
    pub error: Option<(usize, String)>,
    /// How deep the code nests, and where: the levels its tokens open, as `domain::nesting` counts them. Python's and
    /// TypeScript's readers give it
    pub deepest: Deepest,
    /// Every call of Vite's `import.meta.glob`, with its line (from 1): what it asks for, or why it cannot be read.
    /// TypeScript's reader gives them; the files they import are found in the tree (`crate::import_glob`)
    pub globs: Vec<(usize, Result<GlobImport, String>)>,
}

impl<I> Default for Source<I> {
    fn default() -> Self {
        Source {
            imports: Vec::new(),
            forms: Vec::new(),
            comments: Vec::new(),
            docstrings: Vec::new(),
            uses: Vec::new(),
            unread: Vec::new(),
            methods: Vec::new(),
            defined: Vec::new(),
            raw_html: Vec::new(),
            typing: Typing::default(),
            error: None,
            deepest: Deepest::default(),
            globs: Vec::new(),
        }
    }
}

/// What a Python or TypeScript file says of types, as facts of the one file: the readers give them and
/// `domain::raw_types` judges them, as the checks judge the uses. A file of another language, and a JavaScript file,
/// has none of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Typing {
    /// **Python.** Every name in a type position of the contract, in the order of the lines, resolved as a [`Use`]
    /// is (`typing.Any`, `builtins.dict`, `pydantic.JsonValue`), with whether a subscript follows it. The contract is
    /// what a module or a class says outside any function body: the annotation of a parameter or of a return, of an
    /// attribute (an annotated assignment in a class body or at the top of a module), the value of a `type` statement
    /// and of an alias written `X: TypeAlias = ...`, and the bound or default of a type parameter. What a function's
    /// body annotates (`x: Any = f()`), and a function defined in one, is no part of it. A call in a type position, and
    /// all it holds, is no type (`Annotated[int, Field(default_factory=dict)]` names `int`).
    ///
    /// **TypeScript.** Every type reference that an import binds, in the same places and outside the same casts, in
    /// the order of the lines, as the specifier of the import and the path of the export (`type-fest.JsonValue`, and
    /// `@prisma/client.Prisma.JsonValue` for a name below an export). A name no import binds is not here
    pub names: Vec<TypeName>,
    /// **TypeScript.** The line of every keyword type `any`, wherever it is written in a type (`Array<any>`,
    /// `Record<string, any>`, `any[]`, `value as any`)
    pub any: Vec<usize>,
    /// The parameters and the returns that have no annotation, in the order of the lines. **Python:** a parameter of
    /// a function that is no part of another's body, but for the first parameter of a method in a class body (`self`
    /// or `cls`) unless the method is a `@staticmethod`, with `*args` and `**kwargs` among them, and a function with no
    /// `->`. **TypeScript:** a parameter of a function declaration (an overload and a `declare function` too), of a
    /// method, accessor or constructor of a class, and of a method signature or a call signature of an interface or a
    /// type literal; not one of an arrow function, a function expression or a method of an object literal, which may
    /// be typed from where it is written, and no return
    pub unannotated: Vec<Unannotated>,
    /// **Python.** Every class defined in the module's own scope (under an `if` or a `try` too, not in a function or
    /// another class), in the order of the lines, with what it is made from and the parameters of its methods, for
    /// `domain::validated_types`, which tells a port from a type of data and judges what a port takes
    pub classes: Vec<Class>,
}

/// A class defined in the scope of a Python module, as its definition is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Class {
    /// The line (from 1) of its name
    pub line: usize,
    pub name: String,
    /// Each base it lists, in the order written (`Protocol` for `Protocol[T]`); a keyword (`metaclass=`) is none
    pub bases: Vec<Named>,
    /// Each decorator, in the order written: what is called for a called one (`dataclass` for
    /// `@dataclass(frozen=True)`)
    pub decorators: Vec<Named>,
    /// Each method defined directly in its body (`def` and `async def`), in the order of the lines
    pub methods: Vec<ClassMethod>,
}

/// A method defined directly in the body of a [`Class`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassMethod {
    /// The line (from 1) of its name
    pub line: usize,
    pub name: String,
    /// Its parameters, the positional ones first, then the keyword-only ones, then `*args` and `**kwargs`, without the
    /// first of a method that is no `@staticmethod` (`self`, or the `cls` of a `@classmethod`)
    pub parameters: Vec<Parameter>,
}

/// One parameter of a [`ClassMethod`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    /// The line (from 1) of its name
    pub line: usize,
    /// Its name as written, without the `*` of `*args` or the `**` of `**kwargs`
    pub name: String,
    /// Its annotation; `None` when it has none
    pub annotation: Option<Annotation>,
}

/// A type as a Python annotation writes it, with each name resolved: what a rule unwraps to the types at its leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Annotation {
    /// A name or a chain of attributes (`int`, `Req`, `typing.Any`)
    Name(Named),
    /// A name subscripted with its arguments (`list[Req]`, `dict[str, int]`, `Annotated[Req, ...]`): one argument for
    /// each element of a tuple in the brackets, else one
    Subscript(Named, Vec<Annotation>),
    /// The alternatives of a union written with `|` (`Req | None`), flattened
    Union(Vec<Annotation>),
    /// `None`
    None,
    /// `...`, as the second argument of `tuple[Req, ...]` writes it
    Ellipsis,
    /// Anything else, as written: a string (`"Req"`), which is not resolved, a literal, a list, a call
    Other(String),
}

/// A name or a chain of attributes in a Python file, and what it resolves to in the scope it is written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// The chain as written (`Req`, `typing.Protocol`)
    pub written: String,
    /// The dotted names it stands for, as a [`Use`] names them, when its first name is an import or a builtin
    /// (`pydantic.BaseModel`, `builtins.int`): one for each import that binds it. Empty for a name the file binds
    /// itself, and for one nothing binds
    pub resolved: Vec<String>,
    /// Whether its first name is bound by the file itself, not by an import (a class the module defines)
    pub own: bool,
}

/// One name in a type position of a Python or TypeScript file, resolved to what it stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeName {
    /// The line (from 1) the name starts on
    pub line: usize,
    /// The dotted name it resolves to, as [`Use::name`]: in TypeScript the specifier of the import and the export
    pub name: String,
    /// Whether the name is subscripted where it is written (`list[int]`), so that it says what it holds
    pub subscripted: bool,
}

/// A parameter or a return that a file leaves without an annotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unannotated {
    /// The line (from 1) of the parameter, or of the name of the function for its return
    pub line: usize,
    /// The name of the function: `constructor` for a constructor, `call signature` for a call signature, and the name
    /// the key gives a method (`[computed]` for one that is built at run time)
    pub function: String,
    /// What it lacks
    pub missing: Missing,
}

/// What an [`Unannotated`] lacks an annotation on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// The parameter of that name: for a destructured one, `{...}` or `[...]`
    Parameter(String),
    /// The return
    Return,
}

/// How one entry of a Python file's `imports` was written. The entry names `module` alone, or `module.name` when the
/// statement takes a name from the module, so `from m import n` and `import m.n` read alike there; this tells them
/// apart.
///
/// - `from m import a, b as c`: an entry for `a` and one for `b`, each with the module `m` and the name as `m` defines
///   it (`b`, not the alias `c`).
/// - `from m import *`: the module `m` and the name `*`.
/// - `import m.n`, with or without `as`, and a call of `importlib.import_module("m.n")` or `__import__("m.n")`: the
///   module `m.n` and no name.
///
/// A relative import is resolved against the file's package as the entry is, to the root at most: one that climbs out
/// above the root has no entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    /// The module the statement names, as the parts of its path from the root
    pub module: Vec<String>,
    /// The name it takes from that module, `*` for all of them; `None` when it takes none
    pub name: Option<String>,
    /// Whether it is relative (`from . import x`): a path from the root, which no directory of Python's path is asked
    /// for and which is never a package
    pub relative: bool,
}

/// What the first positional argument of a call is, when it is a literal a rule asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum First {
    /// Anything else, and a call that has none
    #[default]
    Other,
    /// The literal `None` (Python): `time.gmtime(None)` reads the clock as `time.gmtime()` does
    Null,
    /// A string literal (Python's `p.open("w")`), with any quotes; an f-string is not one
    Text,
}

/// One call of an attribute in Python, whatever it is the attribute of: `p.read_text()`, `Path("a").exists()`,
/// `self.repo.mkdir(name)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Method {
    /// The line (from 1) of the attribute's name
    pub line: usize,
    /// The attribute called, without what it is the attribute of
    pub name: String,
    /// What the chain of names the call starts at resolves to, when its first name is an import or a builtin: the whole
    /// callee, as a [`Use`] names it (`os.path.exists` for `os.path.exists(p)`); empty when it starts at anything else
    /// (a variable, a parameter, a call, a subscript)
    pub resolved: Vec<String>,
    /// How many positional arguments, a `*args` not counted
    pub positional: usize,
    /// The names of the keyword arguments, in the order written
    pub keywords: Vec<String>,
    /// Whether the call has a `*args` or a `**kwargs`, which hides how many arguments there are
    pub unpacked: bool,
    /// What the first positional argument is
    pub first: First,
}

/// One method a class defines (a `def` directly in a class body), with how many parameters it takes, not counting
/// `self` (nor the `cls` of a `@classmethod`); a `@staticmethod` has no such parameter and counts them all. A `*args`
/// and a `**kwargs` count one each.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Defined {
    pub name: String,
    pub parameters: usize,
}

/// One use of a name in a Python or TypeScript file that resolves to something outside the file's own code, as the
/// scopes of the language resolve it (in Python: module, function and lambda, class body, comprehension, where a name
/// is the one of the scope it is bound in at all, wherever in the scope it is bound; in TypeScript: the block, the
/// function, the module, with what `var` hoists and the names `declare` makes).
///
/// A name is outside the file's own code when an `import` binds it (in Python `import a.b as c`, then `c.x` is
/// `a.b.x`; `from a import b as c`, then `c` is `a.b`; `import os`, then `os.path.exists` is `os.path.exists`; in
/// TypeScript `import * as fs from "fs"`, then `fs.readFile` is `"fs".readFile`), or when no scope binds it and it is a
/// builtin in Python (`open` is `builtins.open`) or a global in TypeScript (`fetch`). A name the file defines, a
/// parameter, a name assigned and, in Python, one no scope binds that is no builtin are not uses. A chain of names is
/// followed as far as it is static: the use is the whole of it (`os.environ.get`, `process.env.X`), and what comes
/// after a call or a subscript that is no literal is not part of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    /// The line (from 1) the use starts on
    pub line: usize,
    /// The name it resolves to, whole.
    ///
    /// **In Python** it is dotted: `os.path.exists`, `datetime.datetime.now`, `builtins.open`. The module `from m
    /// import *` brings the names of, for [`How::Star`].
    ///
    /// **In TypeScript** a global is as written, dotted, with what the global object (`window`, `globalThis`, `self`,
    /// `global`) holds taken as a global: `fetch`, `Date.now`, `localStorage.getItem`, `process.env.X`, and
    /// `import.meta.env.X` for `import.meta`. A name taken from a module starts with the specifier as written, in
    /// double quotes (it has dots and slashes in it, and `#` at times; a `"` or a `\` in it is escaped with a `\`),
    /// then the export it takes and the properties that follow, after dots: `"node:fs".readFile`,
    /// `"fs".promises.readFile` for `import * as fs` then `fs.promises.readFile`, `"react".default.useState` for
    /// `import React from "react"` then `React.useState`, and `"fs"` for the namespace itself. A name a declarator
    /// binds from `require("fs")` or `await import("fs")` with a literal is taken as an import's (`const fs =
    /// require("fs")` is the namespace, `const { readFile } = require("fs")` takes `readFile`). A property that is no
    /// identifier is written `["a-b"]`, after no dot. [`typescript_name`] writes one and [`split_typescript_name`]
    /// reads one back
    pub name: String,
    /// How the name is used
    pub how: How,
    /// Whether the use sits in a type position: an annotation, a bound or default of a type parameter, or the value
    /// of a `type` statement, and in it a name, an attribute or a subscript (`Path`, `os.PathLike`, `list[Path]`). A
    /// call in it, with its callee and its arguments, is not: it runs when the annotation is evaluated, so
    /// `Annotated[datetime, Field(default_factory=datetime.now)]` has `datetime` in a type position and `Field` and
    /// `datetime.now` out of it. A rule on what the code does at run time does not judge a use in a type position.
    ///
    /// TypeScript's reader leaves a type position out (a type reference is no value reference, and `import type` takes
    /// nothing a program runs), so it is `false` there
    pub in_type: bool,
}

/// How a name is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    /// The name is taken at an import, `from m import n` (`m.n`, resolved against the package for a relative `m`),
    /// whether the file uses it or not. `import m` is no use: it is in [`Source::imports`]. In TypeScript, a named or
    /// a default import (`import { readFile } from "node:fs"` is `"node:fs".readFile`, `import React from "react"` is
    /// `"react".default`), at the line of the specifier; `import * as fs` takes no name, and `import type` is no use
    Imported,
    /// `from m import *`: the names it brings in cannot be read. The use is of the module `m`; the names the file then
    /// uses without binding them are not uses
    Star,
    /// The name is called: `os.getenv("X")`, `datetime.now()`, `open(path)`
    Called {
        /// How many positional arguments, a `*args` not counted
        positional: usize,
        /// The names of the keyword arguments, in the order written (`**kwargs` is not one)
        keywords: Vec<String>,
        /// Whether the call has a `*args` or a `**kwargs`, which hides how many arguments there are
        unpacked: bool,
        /// What the first positional argument is: Python's reader tells `None` and a string literal, TypeScript's
        /// leaves it [`First::Other`]
        first: First,
    },
    /// The name is used as a value, and called by no one here: `default_factory=datetime.now`, `f = time.time`,
    /// `os.environ["A"]`, `getattr(os, "environ")` (the `os`), `o = os`, `@functools.cache`; in TypeScript
    /// `useState(Date.now)`, `const f = fetch`, `process.env.X`, `document.title`. When the name is a module (`os`),
    /// the module object itself is used: the reader does not know which names are modules, a rule asks its own table
    /// of them
    Value,
    /// TypeScript's `new`: `new Date()` is `Date` constructed with none, `new Date(x)` with one. Python's reader gives
    /// none: a class is called there
    Constructed {
        /// How many arguments, a spread not counted
        positional: usize,
        /// Whether one is a spread (`new Date(...args)`), which hides how many there are
        unpacked: bool,
    },
    /// The name is the operand of `typeof` (TypeScript): `typeof window`, `typeof process.env`. Nothing of it runs but
    /// the test of what it is, which does not fail for a name nothing binds, so a rule on what the code reads may skip
    /// it. Python's reader gives none
    TypeOf,
}

/// The name of a TypeScript [`Use`] taken from `module` (as written, `None` for a global) with the `parts` that follow
/// it: `"node:fs".readFile`, `localStorage.getItem`, `import.meta.env`, `["a-b"]` for a part that is no identifier.
pub fn typescript_name(module: Option<&str>, parts: &[String]) -> String {
    let escape = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
    let mut name = String::new();
    if let Some(module) = module {
        name.push('"');
        name.push_str(&escape(module));
        name.push('"');
    }
    for part in parts {
        let mut chars = part.chars();
        let identifier = chars
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
            && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$');
        if identifier {
            if !name.is_empty() {
                name.push('.');
            }
            name.push_str(part);
        } else {
            name.push_str("[\"");
            name.push_str(&escape(part));
            name.push_str("\"]");
        }
    }
    name
}

/// The module a name of TypeScript's [`Use`] is taken from, unquoted (`None` for a global), and its names, each
/// without the dot or the brackets: `"node:fs".readFile` is `Some("node:fs")` and `["readFile"]`, `fetch` is `None` and
/// `["fetch"]`, `"react".default.useState` is `Some("react")` and `["default", "useState"]`, and `"fs"` alone has none
/// (the module itself).
pub fn split_typescript_name(name: &str) -> (Option<String>, Vec<String>) {
    let mut chars = name.chars().peekable();
    let module = (chars.peek() == Some(&'"')).then(|| quoted(&mut chars));
    let mut parts = Vec::new();
    while let Some(&next) = chars.peek() {
        match next {
            '.' => {
                chars.next();
            }
            '[' => {
                chars.next();
                parts.push(quoted(&mut chars));
                // The closing bracket
                chars.next();
            }
            _ => {
                let mut part = String::new();
                while let Some(&c) = chars.peek() {
                    if c == '.' || c == '[' {
                        break;
                    }
                    part.push(c);
                    chars.next();
                }
                parts.push(part);
            }
        }
    }
    (module, parts)
}

/// What a string in double quotes holds, the quotes taken: a `\` stands for the character after it.
fn quoted(chars: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut text = String::new();
    chars.next();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => text.extend(chars.next()),
            _ => text.push(c),
        }
    }
    text
}

/// What one import of a TypeScript or JavaScript file names: the module, and the names it takes from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// The specifier, as written
    pub specifier: String,
    /// The names it takes, as the module exports them: `default`, `*` for the whole module (`import * as ns`,
    /// `export * from`), and each name of `import { a as b }` or `export { a as b } from` as `a`. Empty for an import
    /// that takes none (`import "x"`, `import("x")`, `import.meta.resolve("x")`, `require("x")`,
    /// `import x = require("x")`, `import("x")` in a type), which is read as the module
    pub names: Vec<String>,
}

/// One call of Vite's `import.meta.glob`, as written: its patterns and the options that change what it imports. Every
/// argument is a literal, or the call is not one of these but the reason it cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobImport {
    /// The patterns, in the order written, each with its `!` when it leaves files out
    pub patterns: Vec<String>,
    /// `base`: the directory a pattern written `./` or `../` starts from, itself written `/`, `./` or `../`
    pub base: Option<String>,
    /// `caseSensitive`, `true` unless written `false`
    pub case_sensitive: bool,
    /// `exhaustive`: whether files in `node_modules` are matched too
    pub exhaustive: bool,
    /// The names each file is imported for, as [`Import::names`]: the export `import` names, `*` for an `eager`
    /// call that names none (`import * as`), and none for a lazy one (`import("./x")`), which is the module
    pub names: Vec<String>,
}

/// The module a file is, as parts: `ui/pages/home.py` is `ui.pages.home`, and `ui/pages/__init__.py` is `ui.pages`.
pub fn module_parts(path: &str) -> Vec<String> {
    let mut parts: Vec<String> = path.split('/').map(String::from).collect();
    let last = parts.pop().unwrap_or_default();
    // `.PY` too: Windows runs it with Python
    let stem = &last[..last.len() - ".py".len()];
    if !stem.eq_ignore_ascii_case("__init__") {
        parts.push(stem.to_string());
    }
    parts
}

/// The two files the Python module at `at` can be, a path from the root with the module's parts joined with `/`:
/// `at.py` and `at/__init__.py`, in the order they are looked for.
pub fn python_module_files(at: &str) -> [String; 2] {
    [format!("{at}.py"), join(at, "__init__.py")]
}

/// The extensions read as source, in lower case
pub const EXTENSIONS: [&str; 8] = ["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

/// Whether a file is TypeScript or JavaScript source, by its extension in any case.
pub fn is_source(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, extension)| EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

/// `path` without the extension that makes it source (`a/b.ts` is `a/b`, `a/b.d.ts` is `a/b`), which an import leaves
/// off as often as not: the name of the module an import lands in.
pub fn without_extension(path: &str) -> &str {
    if !is_source(path) {
        return path;
    }
    let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
    stem.strip_suffix(".d").unwrap_or(stem)
}

/// One entry of `compilerOptions.paths`: a pattern with at most one `*`, and the first of its targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
    /// Before the `*`, or the whole pattern
    pub prefix: String,
    /// After the `*`; `None` for a pattern without one, which matches only itself
    pub suffix: Option<String>,
    /// The target, with `*` where the matched text goes, from the root
    pub target: String,
    /// The config that maps it, for the message
    pub config: String,
}

/// How a specifier that is not relative resolves in this project, from the `tsconfig*.json` files at the root and at
/// the root of each unit.
#[derive(Debug, Default)]
pub struct Aliases {
    pub paths: Vec<Alias>,
    /// The `baseUrl` directories, from the root
    pub base_urls: BTreeSet<String>,
    /// The aliases of each unit whose root holds a `tsconfig*.json` that gives some, once for each root: a file of the
    /// unit resolves through them before those of the project's root
    pub units: Vec<UnitAliases>,
    /// The package of each unit that has a `package.json` with a name, once for each root
    pub packages: Vec<Package>,
    /// The `imports` of each `package.json` at the root of a unit or of the project, once for each root
    pub imports: Vec<SubpathImports>,
    /// What could not be read, each with the config it is in: the aliases it would give are not known
    pub problems: Vec<String>,
}

/// The `imports` of one `package.json`, which a `#name` resolves through from the files under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubpathImports {
    /// The directory the `package.json` is in, from the root
    pub root: String,
    /// The `package.json`, from the root, for the message
    pub config: String,
    /// `imports` as its entries, each a key (`#name`, with at most one `*`) and what it leads to; `None` when the
    /// `package.json` has no `imports`, which still ends the search for one, as Node stops at the nearest
    pub entries: Option<Vec<(String, Target)>>,
}

/// What a specifier that starts with `#` stands for through `imports`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Through {
    /// A path from the root, in the package of the `package.json`
    Path(String),
    /// Another specifier, a package's (`"#dep": "lodash"`), which then resolves as a package does
    Specifier(String),
    /// Nothing that Node or tsc would resolve: the words that say why, after "which", for the message
    Unmapped(String),
}

/// The aliases of the `tsconfig*.json` files at the root of a unit (and the local files they extend).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UnitAliases {
    /// The unit's root, from the root of the tree
    pub root: String,
    pub paths: Vec<Alias>,
    /// The `baseUrl` directories, from the root of the tree
    pub base_urls: BTreeSet<String>,
}

/// Where a specifier lands, as far as the aliases say.
#[derive(Debug, PartialEq, Eq)]
pub enum SpecifierLanding {
    /// A path from the root, or `None` for a package, or a path above the root
    At(Option<String>),
    /// The first of these paths (from the root, under each `baseUrl` in turn) where a module is, by
    /// [`module_files`]; a package when there is none
    UnderBaseUrl(Vec<String>),
}

/// What an `exports` entry leads to, as `package.json` writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A path from the package's root, written `./...`, with a `*` where a pattern's match goes
    Path(String),
    /// Conditions, each with what it leads to, in the order written
    Conditions(Vec<(String, Target)>),
    /// A list, of which the first that leads to a path is taken
    Any(Vec<Target>),
    /// `null`: the subpath is not exported
    Nothing,
}

/// The conditions Rotproof takes, in the order it tries them: `types` is what tsc reads, `import` what an import
/// takes, and `default` what is left. Any other (`node`, `require`, `browser`) is passed over.
const CONDITIONS: [&str; 3] = ["types", "import", "default"];

/// What stands for the `*` of an entry while its target is read, so that the path it leads to can be written as a
/// pattern around what the `*` matched; no path holds it.
const STAR_MARK: &str = "\u{1}";

/// What an entry of `exports` or `imports` leads to, once its conditions are chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Lead {
    /// A path from the package's root
    Path(String),
    /// A package's specifier, which only `imports` may lead to
    Package(String),
}

impl Target {
    /// The path this leads to, `star` put where the pattern's `*` was, from the package's root; `None` when it leads
    /// to none: `null`, a path that is not written `./...`, or none of the three conditions.
    fn path(&self, star: &str) -> Option<String> {
        match self.lead(star, false)? {
            Lead::Path(path) => Some(path),
            Lead::Package(_) => None,
        }
    }

    /// What this leads to, `star` put where the pattern's `*` was: a path written `./...`, or, where `packages` (an
    /// entry of `imports`), a package's specifier, which is no URL (`node:fs`) and does not start with `../` or `/`, as
    /// Node resolves them. `None` when it leads to neither, or to none of the three conditions.
    fn lead(&self, star: &str, packages: bool) -> Option<Lead> {
        match self {
            Target::Path(path) => match path.strip_prefix("./") {
                Some(rest) => Some(Lead::Path(rest.replace('*', star))),
                None if packages
                    && !path.starts_with("../")
                    && !path.starts_with('/')
                    && !is_url(path) =>
                {
                    Some(Lead::Package(path.replace('*', star)))
                }
                None => None,
            },
            Target::Conditions(conditions) => CONDITIONS.iter().find_map(|wanted| {
                conditions
                    .iter()
                    .find(|(name, _)| name == wanted)
                    .and_then(|(_, target)| target.lead(star, packages))
            }),
            Target::Any(targets) => targets
                .iter()
                .find_map(|target| target.lead(star, packages)),
            Target::Nothing => None,
        }
    }
}

/// Whether `text` starts with a scheme, as a URL does (`node:fs`, `https:`): letters, digits, `+`, `-` and `.` before
/// a `:`, the first a letter.
fn is_url(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

/// The package of a unit, from its `package.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// `name`: what an import of the package starts with
    pub name: String,
    /// The directory the `package.json` is in, from the root
    pub root: String,
    /// The `package.json`, from the root, for the message
    pub config: String,
    /// `exports` as its entries, each a key (`.` or `./subpath`, with at most one `*`) and what it leads to: a string
    /// or a map of conditions alone is the entry `.`. `None` when the package has no `exports`
    pub exports: Option<Vec<(String, Target)>>,
    /// `types` (or `typings`) and `main`, as written, from the root of the package
    pub types: Option<String>,
    pub main: Option<String>,
}

/// Where an import through a unit's package lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// A path from the root, or `None` for one above the root
    At(Option<String>),
    /// The package has `exports` and the subpath is not among them (or is `null`, or leads to no path by the three
    /// conditions): Node and tsc fail it, and where it would land is not known
    Unlisted {
        /// The `package.json`, from the root
        config: String,
    },
    /// The package exports the subpath, but the path it leads to holds no file: a pattern such as
    /// `"./*": "./src/*/index.ts"` takes `domain/invoice.ts` to `src/domain/invoice.ts/index.ts`. The package never
    /// gives this itself, as it does not look at the tree: the caller that does (`lands`) turns an `At` into it
    Missing {
        /// The `package.json`, from the root
        config: String,
        /// Where the export leads, from the root, where no file is
        path: String,
    },
    /// A subpath import (`#name`) that the `imports` of the nearest `package.json` does not map: Node and tsc fail it,
    /// and where it lands is not known. The package never gives this: the caller that resolves a specifier does
    Unmapped {
        /// Why, after "which" ([`Through::Unmapped`])
        why: String,
    },
}

impl Package {
    /// Where the subpath `sub` of this package (`protocol/inbound`; "" for the package itself) lands.
    pub fn reach(&self, sub: &str) -> Reach {
        let at = |path: &str| Reach::At(normalize(&join(&self.root, path)));
        let Some(exports) = &self.exports else {
            let main = self.types.as_deref().or(self.main.as_deref()).unwrap_or("");
            return at(if sub.is_empty() { main } else { sub });
        };
        let key = if sub.is_empty() {
            ".".to_string()
        } else {
            format!("./{sub}")
        };
        match export_for(exports, &key).and_then(|(target, star)| target.path(&star)) {
            Some(path) => at(&path),
            None => Reach::Unlisted {
                config: self.config.clone(),
            },
        }
    }
}

/// The entry of `exports` that `key` is, and the text a `*` of its key matched: an exact key first, then the pattern
/// with the longest part before its `*`, as Node chooses.
fn export_for<'a>(exports: &'a [(String, Target)], key: &str) -> Option<(&'a Target, String)> {
    if let Some((_, target)) = exports.iter().find(|(name, _)| name == key)
        && !key.contains('*')
    {
        return Some((target, String::new()));
    }
    exports
        .iter()
        .filter(|(name, _)| name.matches('*').count() == 1)
        .filter_map(|(name, target)| {
            let (before, after) = name.split_once('*')?;
            let star = key.strip_prefix(before)?.strip_suffix(after)?;
            // `*` matches at least one character
            (!star.is_empty()).then(|| (before.len(), name.len(), target, star.to_string()))
        })
        .max_by_key(|(before, length, _, _)| (*before, *length))
        .map(|(_, _, target, star)| (target, star))
}

impl Alias {
    /// The alias one entry of `paths`, `pattern` mapped to its first `target`, makes, the target resolved against the
    /// directory `base` (from the root) and the entry kept as the one of `config`. `None` when the entry cannot be
    /// read: a pattern with more than one `*`, or a target with more `*` than the pattern, since there would be no
    /// text to put in the extra one.
    pub fn from_entry(pattern: &str, target: &str, base: &str, config: &str) -> Option<Alias> {
        let stars = pattern.matches('*').count();
        if stars > 1 || target.matches('*').count() > stars {
            return None;
        }
        let (prefix, suffix) = match pattern.split_once('*') {
            Some((prefix, suffix)) => (prefix.to_string(), Some(suffix.to_string())),
            None => (pattern.to_string(), None),
        };
        Some(Alias {
            prefix,
            suffix,
            target: join(base, target),
            config: config.to_string(),
        })
    }

    /// Whether `other` lands where this one does whatever the `*` matches, its target spelled another way or not
    /// (`./src/*`, `././src/*` and `src/*` are one path). Two targets that cannot be folded so ([`folded_target`]) are
    /// one only as written.
    pub fn same_target(&self, other: &Alias) -> bool {
        match (folded_target(&self.target), folded_target(&other.target)) {
            (Some(one), Some(two)) => one == two,
            _ => self.target == other.target,
        }
    }

    /// The target `specifier` maps to, with what the `*` matched in place of the target's `*`; `None` when the
    /// pattern does not match it.
    pub fn mapped(&self, specifier: &str) -> Option<String> {
        self.star(specifier)
            .map(|star| self.target.replacen('*', star, 1))
    }

    /// The pattern of `import.meta.glob` that `pattern` maps to: the target with what the `*` matched in place of its
    /// `*`, and the rest of the target, a path of the tree, escaped so that a pattern reads it as written
    /// (`domain::glob::escaped`); `None` when the pattern of the alias does not match it.
    fn mapped_pattern(&self, pattern: &str) -> Option<String> {
        let star = self.star(pattern)?;
        Some(match self.target.split_once('*') {
            Some((before, after)) => format!("{}{star}{}", escaped(before), escaped(after)),
            None => escaped(&self.target),
        })
    }

    /// What the `*` of this alias matches in `specifier` ("" for an alias without one, which matches only itself);
    /// `None` when it does not match.
    fn star<'a>(&self, specifier: &'a str) -> Option<&'a str> {
        let rest = specifier.strip_prefix(&self.prefix)?;
        match &self.suffix {
            None => rest.is_empty().then_some(rest),
            Some(suffix) => rest.strip_suffix(suffix.as_str()),
        }
    }
}

impl Aliases {
    /// Where `specifier`, imported by the file at `file` (from the root), lands, in the order TypeScript tries: a
    /// relative path, a path from the root, `paths`, then each `baseUrl`. The `paths` and `baseUrl` of the unit that
    /// holds the file, the innermost when units nest, come before those of the project's root.
    pub fn resolve(&self, file: &str, specifier: &str) -> SpecifierLanding {
        let specifier = without_query(specifier);
        if is_relative(specifier) {
            return SpecifierLanding::At(normalize(&join(parent(file), specifier)));
        }
        if let Some(from_root) = specifier.strip_prefix('/') {
            return SpecifierLanding::At(normalize(from_root));
        }
        let unit = self.unit_of(file);
        let target = unit
            .and_then(|unit| mapped(&unit.paths, specifier))
            .or_else(|| mapped(&self.paths, specifier));
        if let Some(target) = target {
            return SpecifierLanding::At(normalize(&target));
        }
        let unit_bases = unit.into_iter().flat_map(|unit| unit.base_urls.iter());
        let mut under = Vec::new();
        for base in unit_bases.chain(self.base_urls.iter()) {
            if let Some(path) = normalize(&join(base, specifier))
                && !under.contains(&path)
            {
                under.push(path);
            }
        }
        SpecifierLanding::UnderBaseUrl(under)
    }

    /// Whether an entry of `paths` maps `specifier` for the file at `file`: one of its unit's, or of the root's.
    pub fn maps(&self, file: &str, specifier: &str) -> bool {
        let specifier = without_query(specifier);
        self.unit_of(file)
            .is_some_and(|unit| mapped(&unit.paths, specifier).is_some())
            || mapped(&self.paths, specifier).is_some()
    }

    /// The pattern from the root an entry of `paths` maps the pattern of `import.meta.glob` `pattern` to for the file
    /// at `file`, one of its unit's before one of the root's, the entry with the longest prefix as for an import
    /// ([`Alias::mapped_pattern`]). The pattern is taken as written: a query is not cut from it, as `?` is a wildcard
    /// there. `None` when no entry maps it, and `Some(None)` for a pattern above the root.
    pub fn through_paths(&self, file: &str, pattern: &str) -> Option<Option<String>> {
        let longest = |paths: &[Alias]| {
            paths
                .iter()
                .filter_map(|alias| Some((alias.prefix.len(), alias.mapped_pattern(pattern)?)))
                .max_by_key(|(length, _)| *length)
                .map(|(_, target)| target)
        };
        self.unit_of(file)
            .and_then(|unit| longest(&unit.paths))
            .or_else(|| longest(&self.paths))
            .map(|target| normalize(&target))
    }

    /// The aliases of the innermost unit whose root holds `file`.
    fn unit_of(&self, file: &str) -> Option<&UnitAliases> {
        self.units
            .iter()
            .filter(|unit| within(file, &unit.root))
            .max_by_key(|unit| unit.root.len())
    }

    /// Where `specifier` lands through the package of a unit whose name it starts with (the longest, when two do), or
    /// `None` when it names no such package. It is tried after `paths` and `baseUrl`, as tsc does.
    pub fn package(&self, specifier: &str) -> Option<Reach> {
        self.package_of(specifier)
            .map(|(package, sub)| package.reach(sub))
    }

    /// The package of a unit whose name `specifier` starts with (the longest, when two do), and the subpath that is
    /// left of it (`protocol/inbound`; "" for the package itself).
    pub fn package_of<'a>(&'a self, specifier: &'a str) -> Option<(&'a Package, &'a str)> {
        let specifier = without_query(specifier);
        self.packages
            .iter()
            .filter_map(|package| {
                let rest = specifier.strip_prefix(&package.name)?;
                let sub = if rest.is_empty() {
                    rest
                } else {
                    rest.strip_prefix('/')?
                };
                Some((package, sub))
            })
            .max_by_key(|(package, _)| package.name.len())
    }

    /// What `specifier`, imported by the file at `file` (from the root), stands for through the `imports` of the
    /// nearest `package.json` above the file; `None` when it does not start with `#`. Its entries are read as those of
    /// `exports` are (an exact key, then the pattern with the longest prefix; among conditions the first of `types`,
    /// `import` and `default`). A path that holds an empty part, `.`, `..` or `node_modules` once the `*` is put in is
    /// one Node refuses. It is asked after `paths` and a `baseUrl`, which tsc tries first.
    pub fn through_imports(&self, file: &str, specifier: &str) -> Option<Through> {
        self.subpath(file, without_query(specifier), false)
    }

    /// What the pattern of `import.meta.glob` `pattern`, written in the file at `file` (from the root), stands for
    /// through the `imports` of the nearest `package.json`, as [`Aliases::through_imports`] says of a specifier, but
    /// for the pattern: it is taken as written, a `?` is a wildcard and no query, and a path it leads to is a pattern
    /// that matches that path alone but for what the `*` of the entry matched, which is the text of the pattern (as
    /// [`Alias::mapped_pattern`] makes one of `paths`). `None` when it does not start with `#`.
    pub fn through_imports_pattern(&self, file: &str, pattern: &str) -> Option<Through> {
        self.subpath(file, pattern, true)
    }

    /// [`Aliases::through_imports`] for the text `specifier` as it stands, with the path it leads to written as a
    /// pattern when `pattern` is true.
    fn subpath(&self, file: &str, specifier: &str, pattern: bool) -> Option<Through> {
        if !specifier.starts_with('#') {
            return None;
        }
        let Some(scope) = self
            .imports
            .iter()
            .filter(|scope| inside(file, &scope.root))
            .max_by_key(|scope| scope.root.len())
        else {
            return Some(Through::Unmapped(
                "no package.json at the root of the file's unit or of the project maps in its imports".to_string(),
            ));
        };
        let config = &scope.config;
        let Some(entries) = &scope.entries else {
            return Some(Through::Unmapped(format!(
                "the nearest package.json, {config}, has no imports to map"
            )));
        };
        let unmapped = || {
            Through::Unmapped(format!(
                "the imports of {config} do not map to a path written ./... or to a package"
            ))
        };
        // What the `*` of the entry matched goes where the target has its `*`, as it is, and the rest of a path is
        // written as a pattern reads it when it is one
        let (target, star) = match export_for(entries, specifier) {
            Some((target, star)) => (Some(target), star),
            None => (None, String::new()),
        };
        let put = |text: &str| text.replace(STAR_MARK, &star);
        Some(
            match target.and_then(|target| target.lead(STAR_MARK, true)) {
                Some(Lead::Path(path)) => {
                    let path_put = put(&path);
                    let refused = path_put.split('/').any(|part| {
                        matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case("node_modules")
                    });
                    if refused {
                        Through::Unmapped(format!(
                            "the imports of {config} map to {path_put:?}, a path Node refuses (an empty part, ., .. \
                             or node_modules)"
                        ))
                    } else if pattern {
                        let written: Vec<String> = path.split(STAR_MARK).map(escaped).collect();
                        Through::Path(join(&escaped(&scope.root), &written.join(&star)))
                    } else {
                        Through::Path(join(&scope.root, &path_put))
                    }
                }
                // Node does not resolve a subpath import through another
                Some(Lead::Package(other)) if !other.starts_with('#') => {
                    Through::Specifier(put(&other))
                }
                Some(Lead::Package(_)) | None => unmapped(),
            },
        )
    }
}

/// The parts of `target` with `.`, `..` and empty parts folded and the part that holds the `*` kept as it is, so that
/// two targets with the same parts land on the same path whatever the `*` matches: [`Aliases::resolve`] folds the path
/// after it puts the match in, and the parts before the match fold the same whatever it is. `None` when they need not:
/// a `..` after the `*`, which takes back a part of the match, or a target that climbs above the root.
fn folded_target(target: &str) -> Option<Vec<String>> {
    let parts: Vec<&str> = target.split('/').collect();
    let star = parts.iter().position(|part| part.contains('*'));
    let (before, from_star) = parts.split_at(star.unwrap_or(parts.len()));
    if from_star.contains(&"..") {
        return None;
    }
    let mut folded: Vec<String> = normalize(&before.join("/"))?
        .split('/')
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    folded.extend(
        from_star
            .iter()
            .filter(|part| !matches!(**part, "" | "."))
            .map(|part| part.to_string()),
    );
    Some(folded)
}

/// The target of the alias among `paths` that maps `specifier`: the one with the longest prefix, as in TypeScript.
fn mapped(paths: &[Alias], specifier: &str) -> Option<String> {
    paths
        .iter()
        .filter_map(|alias| Some((alias.prefix.len(), alias.mapped(specifier)?)))
        .max_by_key(|(length, _)| *length)
        .map(|(_, target)| target)
}

/// Whether `specifier` is spelled as an alias of the project's own files, `@/...` or `~/...`: no package of npm is
/// named so, so one that no entry of `paths` maps names neither a package nor a path the check can place. `~name`
/// without the `/` is not: a plugin of the bundler names its virtual modules so (`~icons/mdi/home`).
pub fn is_alias_spelling(specifier: &str) -> bool {
    let specifier = without_query(specifier);
    specifier.starts_with("@/") || specifier.starts_with("~/")
}

/// `specifier` without a query: the part before the first `?`.
pub fn without_query(specifier: &str) -> &str {
    specifier.split('?').next().unwrap_or(specifier)
}

/// The scheme `specifier` starts with and what follows its colon, when it starts with one as RFC 3986 writes a scheme
/// (a letter, then letters, digits, `+`, `-` and `.`): `node:fs` is `node` and `fs`, `web+x:y` is `web+x` and `y`.
/// `None` for `./a:b`, `@x:y/z` and `1a:b`, whose colon makes no scheme. Node reads a specifier as a URL by the same
/// form, so every check that asks whether a specifier names a package asks here.
pub fn scheme(specifier: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = specifier.split_once(':')?;
    let mut chars = scheme.chars();
    let written = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    written.then_some((scheme, rest))
}

/// Whether `specifier` is relative to the file that imports it: `.`, `..`, or a path that starts with either.
fn is_relative(specifier: &str) -> bool {
    specifier == "."
        || specifier == ".."
        || specifier.starts_with("./")
        || specifier.starts_with("../")
}

/// The files that make a module at `path` (from the root), any one of them enough: the file itself, with one of
/// [`EXTENSIONS`], or an `index` in it.
pub fn module_files(path: &str) -> Vec<String> {
    let mut files = vec![path.to_string()];
    for extension in EXTENSIONS {
        files.push(format!("{path}.{extension}"));
        files.push(format!("{path}/index.{extension}"));
    }
    files
}

/// Where a dependency comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// A path, from the manifest's directory, as written
    Path(String),
    /// The entry of the same name in its workspace's `[workspace.dependencies]`
    Workspace,
}

/// A dependency that can name a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The line (from 1) of its name
    pub line: usize,
    /// Its name in the manifest (with `package`, the name the crate is used by)
    pub name: String,
    pub origin: Origin,
}

/// What one manifest holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    /// Every dependency read that comes from a path or from the workspace, in the order written
    pub dependencies: Vec<Dependency>,
    /// Whether the manifest declares a package (`[package]`): a manifest that declares only `[workspace]` builds no
    /// crate
    pub is_package: bool,
    /// `[package] workspace`: the workspace's directory, from the manifest's directory
    pub workspace: Option<String>,
    /// Whether the manifest declares a workspace
    pub is_workspace: bool,
    /// `[workspace.dependencies]`: name -> its path from the manifest's directory, or `None` for one from a registry
    /// or git
    pub workspace_dependencies: BTreeMap<String, Option<String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alias_with_the_longest_prefix_maps_and_a_suffix_must_match() {
        let alias = |pattern: &str, target: &str| {
            Alias::from_entry(pattern, target, "", "tsconfig.json").unwrap()
        };
        let aliases = Aliases {
            paths: vec![
                alias("@/*", "src/*"),
                alias("@/ui/*", "lib/ui/*"),
                alias("#styles/*.css", "src/styles/*.css"),
                alias("#theme", "src/theme"),
            ],
            ..Aliases::default()
        };
        let at = |s: &str| match aliases.resolve("src/a.ts", s) {
            SpecifierLanding::At(path) => path,
            other => panic!("{s}: {other:?}"),
        };
        assert_eq!(at("@/domain/song"), Some("src/domain/song".into()));
        assert_eq!(at("@/ui/button"), Some("lib/ui/button".into()));
        assert_eq!(at("#styles/main.css"), Some("src/styles/main.css".into()));
        assert_eq!(at("#theme"), Some("src/theme".into()));
        // A pattern without `*` matches only itself, and one with a suffix only what ends in it
        assert_eq!(
            aliases.resolve("src/a.ts", "#theme/dark"),
            SpecifierLanding::UnderBaseUrl(Vec::new())
        );
        assert_eq!(
            aliases.resolve("src/a.ts", "#styles/main.scss"),
            SpecifierLanding::UnderBaseUrl(Vec::new())
        );
    }

    #[test]
    fn an_entry_of_paths_with_one_star_at_most_on_both_sides_is_an_alias() {
        let alias = Alias::from_entry("@/*", "*", "src", "tsconfig.app.json").unwrap();
        assert_eq!(alias.prefix, "@/");
        assert_eq!(alias.suffix.as_deref(), Some(""));
        assert_eq!(alias.target, "src/*");
        assert_eq!(alias.config, "tsconfig.app.json");
        // A pattern without `*` is itself, and so is its target, from the root when the base is
        let theme = Alias::from_entry("#theme", "ui/theme", "", "tsconfig.json").unwrap();
        assert_eq!((theme.prefix.as_str(), theme.suffix), ("#theme", None));
        assert_eq!(theme.target, "ui/theme");
        // A suffix is what follows the `*`
        let css = Alias::from_entry("#styles/*.css", "s/*.css", "src", "t.json").unwrap();
        assert_eq!(
            (css.prefix.as_str(), css.suffix.as_deref()),
            ("#styles/", Some(".css"))
        );
        // Two `*` in the pattern, or more in the target than in the pattern, cannot be read
        for (pattern, target) in [("*/*", "src/*"), ("a", "src/*"), ("a/*", "*/*")] {
            assert_eq!(
                Alias::from_entry(pattern, target, "", "t.json"),
                None,
                "{pattern} {target}"
            );
        }
    }

    #[test]
    fn two_targets_are_one_when_they_land_on_one_path_whatever_the_star_matches() {
        let target =
            |base: &str, target: &str| Alias::from_entry("@/*", target, base, "t.json").unwrap();
        let same = |one: &Alias, two: &Alias| (one.same_target(two), two.same_target(one));
        let src = target("", "src/*");
        // `./`, a base of `.` read through `./tsconfig.json`, an empty part, a `..` before the `*`, and a `.` or an
        // empty part after it
        for (base, written) in [
            ("", "./src/*"),
            ("./.", "src/*"),
            (".", "./src/*"),
            ("", "src//*"),
            ("lib/..", "src/*"),
            ("", "src/*/"),
            ("", "src/*/."),
        ] {
            assert_eq!(
                same(&src, &target(base, written)),
                (true, true),
                "{base} {written}"
            );
        }
        // Another directory, the `*` in another part, or after the `..` the match takes back
        for (base, written) in [("", "lib/*"), ("", "src/x*"), ("", "src/*/../lib")] {
            assert_eq!(
                same(&src, &target(base, written)),
                (false, false),
                "{written}"
            );
        }
        // Above the root, or with a `..` after the `*`, a target is one only with itself as written
        for written in ["../src/*", "src/*/../lib"] {
            assert!(
                target("", written).same_target(&target("", written)),
                "{written}"
            );
        }
        assert!(!target("", "../src/*").same_target(&target("", "./../src/*")));
        // Two targets that are one land on one path, whatever the `*` matches: several parts, a `..` or nothing
        let aliases = |alias: Alias| Aliases {
            paths: vec![alias],
            ..Aliases::default()
        };
        for specifier in ["@/a", "@/a/b", "@/../x", "@/"] {
            assert_eq!(
                aliases(src.clone()).resolve("x.ts", specifier),
                aliases(target("./.", "./src//*/.")).resolve("x.ts", specifier),
                "{specifier}"
            );
        }
    }

    #[test]
    fn a_relative_or_rooted_specifier_resolves_against_the_file() {
        let aliases = Aliases::default();
        let at = |s: &str| match aliases.resolve("src/ui/atoms/button.tsx", s) {
            SpecifierLanding::At(path) => path,
            other => panic!("{s}: {other:?}"),
        };
        assert_eq!(at("../molecules/row"), Some("src/ui/molecules/row".into()));
        assert_eq!(
            at("./theme.css?inline"),
            Some("src/ui/atoms/theme.css".into())
        );
        assert_eq!(at("../../domain"), Some("src/domain".into()));
        assert_eq!(at("/src/utils/x"), Some("src/utils/x".into()));
        assert_eq!(at("../../../../../out"), None);
        // Without a baseUrl, nothing to ask about: a package
        assert_eq!(
            aliases.resolve("src/a.ts", "react"),
            SpecifierLanding::UnderBaseUrl(Vec::new())
        );
    }

    #[test]
    fn a_file_of_a_unit_resolves_through_the_aliases_of_its_unit_before_those_of_the_root() {
        let alias = |pattern: &str, target: &str, config: &str| {
            Alias::from_entry(pattern, target, "", config).unwrap()
        };
        let aliases = Aliases {
            paths: vec![
                alias("@/*", "src/*", "tsconfig.json"),
                alias("#root", "src/root", "tsconfig.json"),
            ],
            base_urls: ["src".to_string()].into(),
            units: vec![
                UnitAliases {
                    root: "packages/billing".into(),
                    paths: vec![alias(
                        "@/*",
                        "packages/billing/src/*",
                        "packages/billing/tsconfig.json",
                    )],
                    base_urls: ["packages/billing/src".to_string()].into(),
                },
                UnitAliases {
                    root: "packages/billing/nested".into(),
                    paths: vec![alias(
                        "@/*",
                        "packages/billing/nested/lib/*",
                        "packages/billing/nested/tsconfig.json",
                    )],
                    base_urls: BTreeSet::new(),
                },
            ],
            ..Aliases::default()
        };
        let at = |file: &str, s: &str| match aliases.resolve(file, s) {
            SpecifierLanding::At(path) => path,
            other => panic!("{s}: {other:?}"),
        };
        // The unit's alias wins in the unit, the innermost unit's in a nested one, and the root's everywhere else
        assert_eq!(
            at("packages/billing/src/domain/a.ts", "@/infra/db"),
            Some("packages/billing/src/infra/db".into())
        );
        assert_eq!(
            at("packages/billing/nested/lib/a.ts", "@/b"),
            Some("packages/billing/nested/lib/b".into())
        );
        assert_eq!(at("src/domain/a.ts", "@/b"), Some("src/b".into()));
        // A directory that only starts with the unit's name is not in it
        assert_eq!(at("packages/billing-old/a.ts", "@/b"), Some("src/b".into()));
        // What the unit does not map, the root's aliases still do
        assert_eq!(
            at("packages/billing/src/a.ts", "#root"),
            Some("src/root".into())
        );
        // The unit's `baseUrl` is asked about first, then the root's
        assert_eq!(
            aliases.resolve("packages/billing/src/a.ts", "domain/song"),
            SpecifierLanding::UnderBaseUrl(vec![
                "packages/billing/src/domain/song".into(),
                "src/domain/song".into()
            ])
        );
    }

    #[test]
    fn only_at_slash_and_tilde_slash_are_spelled_as_an_alias() {
        for alias in ["@/a", "~/a/b", "@/a.md?raw", "~/"] {
            assert!(is_alias_spelling(alias), "{alias}");
        }
        for other in [
            "~icons/mdi/home",
            "@scope/pkg",
            "#internal",
            "./a",
            "/a",
            "react",
            "@",
        ] {
            assert!(!is_alias_spelling(other), "{other}");
        }
    }

    #[test]
    fn paths_map_a_specifier_for_a_file_through_its_unit_or_the_root() {
        let alias = |pattern: &str, target: &str| {
            Alias::from_entry(pattern, target, "", "tsconfig.json").unwrap()
        };
        let aliases = Aliases {
            paths: vec![alias("~/*", "src/*")],
            units: vec![UnitAliases {
                root: "packages/a".into(),
                paths: vec![alias("@/*", "packages/a/src/*")],
                base_urls: BTreeSet::new(),
            }],
            ..Aliases::default()
        };
        assert!(aliases.maps("packages/a/src/x.ts", "@/y?raw"));
        assert!(aliases.maps("packages/a/src/x.ts", "~/y"));
        assert!(!aliases.maps("packages/b/src/x.ts", "@/y"));
        assert!(aliases.maps("packages/b/src/x.ts", "~/y"));
    }

    #[test]
    fn under_a_base_url_a_specifier_is_each_path_it_names_in_turn() {
        let aliases = Aliases {
            base_urls: ["src".to_string(), "lib".to_string()].into(),
            ..Aliases::default()
        };
        assert_eq!(
            aliases.resolve("src/a.ts", "domain/song?raw"),
            SpecifierLanding::UnderBaseUrl(vec![
                "lib/domain/song".into(),
                "src/domain/song".into()
            ])
        );
        let files = module_files("src/domain/song");
        assert_eq!(files.len(), 1 + 2 * EXTENSIONS.len());
        assert!(files.contains(&"src/domain/song".into()));
        assert!(files.contains(&"src/domain/song.tsx".into()));
        assert!(files.contains(&"src/domain/song/index.mjs".into()));
    }

    #[test]
    fn a_subpath_import_stands_for_what_the_imports_of_the_nearest_package_json_map() {
        let path = |p: &str| Target::Path(p.to_string());
        let scope = |root: &str, entries: Option<Vec<(&str, Target)>>| SubpathImports {
            root: root.to_string(),
            config: join(root, "package.json"),
            entries: entries.map(|e| e.into_iter().map(|(k, t)| (k.to_string(), t)).collect()),
        };
        let aliases = Aliases {
            imports: vec![
                scope(
                    "",
                    Some(vec![
                        ("#infra/*", path("./src/infrastructure/*")),
                        ("#infra/db", path("./src/infrastructure/outbound/db.ts")),
                        ("#helper", path("./libs/helper.ts")),
                        ("#dep", path("lodash")),
                        ("#fp/*", path("lodash/*")),
                        ("#fs", path("node:fs")),
                        ("#up", path("../outside.ts")),
                        ("#rooted", path("/etc/x")),
                        ("#loop", path("#helper")),
                        ("#gone", Target::Nothing),
                        ("#dots/*", path("./src/*")),
                        ("#modules", path("./node_modules/x/index.js")),
                        (
                            "#env",
                            Target::Conditions(vec![
                                ("node".into(), path("./src/node.ts")),
                                ("import".into(), path("./src/browser.ts")),
                            ]),
                        ),
                    ]),
                ),
                scope(
                    "packages/billing",
                    Some(vec![("#infra/*", path("./src/infra/*"))]),
                ),
                scope("packages/plain", None),
            ],
            ..Aliases::default()
        };
        let at = |file: &str, specifier: &str| aliases.through_imports(file, specifier);
        let to_path = |p: &str| Some(Through::Path(p.into()));
        let to_package = |p: &str| Some(Through::Specifier(p.into()));
        // A path in the package: the exact key before the pattern, the query left off, a condition of the three
        assert_eq!(
            at("src/domain/a.ts", "#infra/cache"),
            to_path("src/infrastructure/cache")
        );
        assert_eq!(
            at("src/domain/a.ts", "#infra/db"),
            to_path("src/infrastructure/outbound/db.ts")
        );
        assert_eq!(
            at("src/domain/a.ts", "#helper?raw"),
            to_path("libs/helper.ts")
        );
        assert_eq!(at("src/domain/a.ts", "#env"), to_path("src/browser.ts"));
        // A package, the match put in its subpath
        assert_eq!(at("src/domain/a.ts", "#dep"), to_package("lodash"));
        assert_eq!(at("src/domain/a.ts", "#fp/map"), to_package("lodash/map"));
        // The nearest package.json decides: a unit's, and one with no imports, which ends the search
        assert_eq!(
            at("packages/billing/src/domain/a.ts", "#infra/db"),
            to_path("packages/billing/src/infra/db")
        );
        assert!(
            matches!(at("packages/plain/src/a.ts", "#infra/db"), Some(Through::Unmapped(why)) if why.contains("has no imports"))
        );
        // What Node refuses or does not map
        for specifier in [
            "#missing",
            "#gone",
            "#fs",
            "#up",
            "#rooted",
            "#loop",
            "#dots/../x",
            "#dots/./x",
            "#modules",
        ] {
            assert!(
                matches!(at("src/domain/a.ts", specifier), Some(Through::Unmapped(_))),
                "{specifier}"
            );
        }
        // Not a subpath import
        assert_eq!(at("src/domain/a.ts", "lodash"), None);
        assert_eq!(at("src/domain/a.ts", "./a"), None);
        // No package.json above the file
        let none = Aliases::default();
        assert!(matches!(
            none.through_imports("src/a.ts", "#x"),
            Some(Through::Unmapped(_))
        ));
    }

    #[test]
    fn an_export_leads_to_a_path_alone_where_an_import_may_lead_to_a_package() {
        let target = Target::Any(vec![
            Target::Path("lodash".into()),
            Target::Path("./a/*.ts".into()),
        ]);
        assert_eq!(target.path("x"), Some("a/x.ts".into()));
        assert_eq!(target.lead("x", true), Some(Lead::Package("lodash".into())));
        for url in ["node:fs", "https://x", "data:text/javascript,"] {
            assert!(is_url(url), "{url}");
        }
        for name in ["lodash", "@scope/pkg", "fs", "a/b:c", ":x", "1a:b"] {
            assert!(!is_url(name), "{name}");
        }
    }

    #[test]
    fn a_python_file_is_the_module_its_path_names() {
        let parts = |path: &str| module_parts(path).join(".");
        assert_eq!(parts("ui/pages/home.py"), "ui.pages.home");
        assert_eq!(parts("ui/pages/__init__.py"), "ui.pages");
        assert_eq!(parts("domain/Model.PY"), "domain.Model");
    }

    #[test]
    fn the_name_of_a_typescript_use_is_written_and_read_back() {
        let parts = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        for (module, names, written) in [
            (None, &["fetch"][..], "fetch"),
            (None, &["process", "env", "X"], "process.env.X"),
            (None, &["import", "meta", "env"], "import.meta.env"),
            (Some("node:fs"), &["readFile"], "\"node:fs\".readFile"),
            (
                Some("react"),
                &["default", "useState"],
                "\"react\".default.useState",
            ),
            (Some("fs"), &[], "\"fs\""),
            (Some("#internal/x.js"), &["a"], "\"#internal/x.js\".a"),
            (None, &["window", "a-b", "c"], "window[\"a-b\"].c"),
            (Some("a\"b\\c"), &["d.e"], "\"a\\\"b\\\\c\"[\"d.e\"]"),
        ] {
            let names = parts(names);
            assert_eq!(typescript_name(module, &names), written);
            assert_eq!(
                split_typescript_name(written),
                (module.map(String::from), names),
                "{written}"
            );
        }
    }

    #[test]
    fn typescript_source_is_named_by_its_extension_in_any_case() {
        assert!(is_source("src/a.ts") && is_source("src/A.TSX") && is_source("x.mjs"));
        assert!(!is_source("src/a.css") && !is_source("src/a.d") && !is_source("ts"));
    }
}
