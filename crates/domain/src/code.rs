//! What Rotproof reads from code, as plain values. The port to the readers that give them is `protocol::outbound`'s
//! `Parsers`.
//!
//! The readers wrap parsers (Ruff for Python, oxc for TypeScript, toml_edit for a `Cargo.toml`) and give what a file
//! imports, its comments, its first syntax error and how deep it nests; the checks judge those values and never see
//! a parser. The rules on the values are here too: the module a Python file is and which files are TypeScript source.
//! Where a TypeScript import lands is in [`crate::landing`].

use std::collections::BTreeMap;

use crate::nesting::Deepest;
use crate::paths::join;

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
