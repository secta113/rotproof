//! Reading Python with Ruff's parser: what a file imports, as the modules it names, its comments, the names it uses,
//! and the functions and classes it defines.
//!
//! - **What a file imports:** every module an `import` or `from ... import` names, inside functions, classes and
//!   `if TYPE_CHECKING:` too. `from m import n` names `m.n`, which is the module `n` when there is one and `m`
//!   otherwise; both sit in the place of `m` unless `m.n` is a place itself (`from ui import atoms`). A relative import
//!   is resolved against the file's package, as a path from the root: one that climbs above the top package to the
//!   root is the root's (Python runs it when the root is a package imported from its parent), and one that climbs out
//!   above the root is left out, as code outside the project.
//!   A call that resolves to `importlib.import_module` or to the builtin `__import__` (`builtins.__import__`, or a name
//!   bound to either by `from importlib import import_module`) with a string literal as its module is an import of
//!   that module, as `import` of it is. A name that is not a literal (a variable, an f-string, a concatenation), and a
//!   relative one (`".x"`), is built at run time and is not seen: the reader says so in `Source::unread`. How each
//!   entry was written is in `Source::forms` (`domain::code::Form`): the module and the name taken from it, none for
//!   an `import`, so that `from m import n` and `import m.n` are told apart.
//! - **How deep it nests** (`domain::nesting`), from Ruff's tokens: a bracket, and an indented block, is a level.
//! - **Its comments,** `#` to the end of the line. A docstring is a string, so it is not a comment; its range is given
//!   apart (`Source::docstrings`), for the count of the lines of code, which leaves documentation out.
//! - **Its uses** (`uses.rs`, `domain::code::Use`): every name that resolves to something outside the file's own code,
//!   as Python's scopes resolve it, which the environment check, and the checks after it, judge.
//! - **What it says of types** (`uses.rs`, `domain::code::Typing`, for `domain::raw_types`): the names in the type
//!   positions of its contract, resolved as a use is and with whether a subscript follows, and the parameters and
//!   returns it leaves with no annotation.
//! - **Its outline** ([`outline()`]), every function and class with its names and its range, for a knowledge document
//!   that follows one and for a link that names one, and the shape of a class at the top that is a vocabulary: bases
//!   from `enum` (with `str` or `int` beside them), and a body of literal or `auto()` members and dunder or sunder
//!   methods, for the rule that lets `protocol.inbound` read one.
//! - **The body of each of its functions** ([`bodies()`]), as the tokens Ruff's parser gives, for the check of copies.

mod bodies;
mod outline;
mod shape;
mod uses;

pub use bodies::bodies;
pub use outline::outline;

use ruff_python_ast::statement_visitor::{StatementVisitor, walk_stmt};
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::{ModModule, PySourceType, Stmt};
use ruff_python_parser::Parsed;

use domain::code::{Form, Source, module_parts};
use domain::nesting::{Step, deepest};
use domain::text::line_of;

/// Read one file, whose path from the root names the package its relative imports start from.
pub fn read(source: &str, path: &str) -> Source<Vec<String>> {
    let parsed = ruff_python_parser::parse_unchecked_source(source, PySourceType::Python);
    let package = package(path);
    let mut imports = Imports {
        source,
        package: &package,
        found: Vec::new(),
    };
    imports.visit_body(&parsed.syntax().body);
    let mut found = imports.found;
    let read = uses::read(source, &parsed.syntax().body, &package);
    found.extend(read.dynamic.into_iter().map(|(line, module)| {
        let form = Form {
            module: module.clone(),
            name: None,
            relative: false,
        };
        (line, module, form)
    }));
    // In the order of the lines, as the statements are read, with the calls among them
    found.sort_by_key(|(line, _, _)| *line);
    let (imports, forms): (Vec<_>, Vec<_>) = found
        .into_iter()
        .map(|(line, module, form)| ((line, module), form))
        .unzip();
    let comments = parsed
        .tokens()
        .iter()
        .map(|token| token.as_tuple())
        .filter(|(kind, _)| *kind == TokenKind::Comment)
        .map(|(_, range)| {
            let (start, end) = (range.start().to_usize(), range.end().to_usize());
            (start, source[start..end].to_string())
        })
        .collect();
    let error = first_error(source, &parsed);
    // An indented block is a level, as a block in braces is in the other languages
    let steps: Vec<_> = parsed
        .tokens()
        .iter()
        .filter_map(|token| {
            let (kind, range) = token.as_tuple();
            let step = match kind {
                TokenKind::Lpar | TokenKind::Lsqb | TokenKind::Lbrace | TokenKind::Indent => {
                    Step::In
                }
                TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace | TokenKind::Dedent => {
                    Step::Out
                }
                _ => return None,
            };
            Some((range.start().to_usize(), step))
        })
        .collect();
    Source {
        imports,
        forms,
        comments,
        docstrings: docstrings(&parsed.syntax().body),
        uses: read.uses,
        unread: read.unread,
        methods: read.methods,
        defined: read.defined,
        raw_html: Vec::new(),
        typing: read.typing,
        error,
        deepest: deepest(&steps),
        globs: Vec::new(),
    }
}

/// The first syntax error of a file, with its line.
fn first_error(source: &str, parsed: &Parsed<ModModule>) -> Option<(usize, String)> {
    parsed.errors().first().map(|e| {
        (
            line_of(source, e.location.start().to_usize()),
            e.error.to_string(),
        )
    })
}

/// The byte range of every docstring in `body`: a string statement that stands first in the body of the module, of a
/// class or of a function, wherever the class or the function is defined.
fn docstrings(body: &[Stmt]) -> Vec<(usize, usize)> {
    let mut found = Docstrings { found: Vec::new() };
    found.first(body);
    found.visit_body(body);
    found.found
}

struct Docstrings {
    found: Vec<(usize, usize)>,
}

impl Docstrings {
    fn first(&mut self, body: &[Stmt]) {
        if let Some(Stmt::Expr(expr)) = body.first()
            && expr.value.is_string_literal_expr()
        {
            self.found
                .push((expr.range.start().to_usize(), expr.range.end().to_usize()));
        }
    }
}

impl<'a> StatementVisitor<'a> for Docstrings {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(def) => self.first(&def.body),
            Stmt::ClassDef(class) => self.first(&class.body),
            _ => {}
        }
        walk_stmt(self, stmt);
    }
}

/// The package a relative import of `level` dots starts from, followed by the module it names, as a path from the
/// root: one that climbs above the top package to the root itself is resolved there, as Python does when the root is
/// a package imported from its parent (`from ..infrastructure import db` in `domain/x.py` is
/// `infrastructure.db`). `None` when it climbs out above the root, which is outside the project.
fn base_of(package: &[String], level: u32, module: Option<&str>) -> Option<Vec<String>> {
    let level = level as usize;
    let mut base: Vec<String> = if level == 0 {
        Vec::new()
    } else if level - 1 <= package.len() {
        package[..package.len() - (level - 1)].to_vec()
    } else {
        return None;
    };
    if let Some(module) = module {
        base.extend(module.split('.').map(String::from));
    }
    Some(base)
}

struct Imports<'s> {
    source: &'s str,
    package: &'s [String],
    found: Vec<(usize, Vec<String>, Form)>,
}

impl Imports<'_> {
    fn line(&self, at: usize) -> usize {
        line_of(self.source, at)
    }
}

impl<'a> StatementVisitor<'a> for Imports<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Import(import) => {
                for alias in &import.names {
                    let module: Vec<String> = alias.name.split('.').map(String::from).collect();
                    let form = Form {
                        module: module.clone(),
                        name: None,
                        relative: false,
                    };
                    self.found
                        .push((self.line(alias.range.start().to_usize()), module, form));
                }
            }
            Stmt::ImportFrom(import) => {
                // Out above the root: what it imports is outside the project, and nothing is read of it
                if let Some(base) = base_of(self.package, import.level, import.module.as_deref()) {
                    for alias in &import.names {
                        let mut module = base.clone();
                        if alias.name.as_str() != "*" {
                            module.push(alias.name.to_string());
                        }
                        let form = Form {
                            module: base.clone(),
                            name: Some(alias.name.to_string()),
                            relative: import.level > 0,
                        };
                        self.found
                            .push((self.line(alias.range.start().to_usize()), module, form));
                    }
                }
            }
            _ => {}
        }
        walk_stmt(self, stmt);
    }
}

/// The package a file's relative imports start from: the module itself for `__init__.py`, its parent otherwise.
fn package(path: &str) -> Vec<String> {
    let mut parts = module_parts(path);
    let is_init = path
        .rsplit('/')
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("__init__.py"));
    if !is_init {
        parts.pop();
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(dotted: &str) -> Vec<String> {
        dotted.split('.').map(String::from).collect()
    }

    #[test]
    fn a_module_is_named_from_its_path() {
        assert_eq!(module_parts("ui/pages/home.py"), parts("ui.pages.home"));
        assert_eq!(module_parts("ui/pages/__init__.py"), parts("ui.pages"));
        assert_eq!(module_parts("domain/Stray.PY"), parts("domain.Stray"));
        assert_eq!(package("ui/pages/home.py"), parts("ui.pages"));
        assert_eq!(package("ui/pages/__init__.py"), parts("ui.pages"));
        assert_eq!(package("domain/__INIT__.PY"), parts("domain"));
    }

    #[test]
    fn every_form_of_import_is_read() {
        let source = "\
import os, domain.song as song
from typing import TYPE_CHECKING
if TYPE_CHECKING:
    from application import play
def f():
    import infrastructure.db
class C:
    from . import theme
from .. import organisms
from ..molecules.row import Row
from ... import beyond
from .... import further
from ui import *
";
        let read = read(source, "ui/atoms/__init__.py");
        assert_eq!(read.error, None);
        let found: Vec<(usize, String)> = read
            .imports
            .into_iter()
            .map(|(l, m)| (l, m.join(".")))
            .collect();
        let expected = [
            (1, "os"),
            (1, "domain.song"),
            (2, "typing.TYPE_CHECKING"),
            (4, "application.play"),
            (6, "infrastructure.db"),
            (8, "ui.atoms.theme"),
            (9, "ui.organisms"),
            (10, "ui.molecules.row.Row"),
            // Line 11 climbs above the top package `ui` to the root, as a package imported from its parent; line 12
            // climbs out above the root and imports nothing
            (11, "beyond"),
            (13, "ui"),
        ];
        let expected: Vec<(usize, String)> =
            expected.iter().map(|(l, m)| (*l, m.to_string())).collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn every_import_says_the_module_and_the_name_it_takes_and_an_import_takes_none() {
        let source = "\
import os, domain.song as song
from typing import TYPE_CHECKING
if TYPE_CHECKING:
    from application import play, load as l
def f():
    import infrastructure.db
    from domain.song import Kind as K
class C:
    from . import theme
from .. import organisms
from ..molecules.row import Row, Cell as C2
from ... import beyond
from ui import *
from .x import *
import importlib
importlib.import_module(\"a.b\")
try:
    from domain import (
        Dir,
        Level as L,
    )
except ImportError:
    import legacy as old
";
        let read = read(source, "ui/atoms/__init__.py");
        assert_eq!(read.error, None);
        // Each entry of the imports has its form, in the same order, and names the module and the name joined
        assert_eq!(read.forms.len(), read.imports.len());
        for ((_, module), form) in read.imports.iter().zip(&read.forms) {
            let mut named = form.module.clone();
            named.extend(form.name.iter().filter(|name| *name != "*").cloned());
            assert_eq!(*module, named);
        }
        let found: Vec<(usize, String, Option<String>)> = read
            .imports
            .iter()
            .zip(&read.forms)
            .map(|((line, _), form)| (*line, form.module.join("."), form.name.clone()))
            .collect();
        let expected = [
            (1, "os", None),
            (1, "domain.song", None),
            (2, "typing", Some("TYPE_CHECKING")),
            (4, "application", Some("play")),
            (4, "application", Some("load")),
            (6, "infrastructure.db", None),
            (7, "domain.song", Some("Kind")),
            (9, "ui.atoms", Some("theme")),
            (10, "ui", Some("organisms")),
            (11, "ui.molecules.row", Some("Row")),
            (11, "ui.molecules.row", Some("Cell")),
            // Line 12 climbs above the top package `ui` to the root, which takes a name from no module
            (12, "", Some("beyond")),
            (13, "ui", Some("*")),
            (14, "ui.atoms.x", Some("*")),
            (15, "importlib", None),
            (16, "a.b", None),
            (19, "domain", Some("Dir")),
            (20, "domain", Some("Level")),
            (23, "legacy", None),
        ];
        let expected: Vec<(usize, String, Option<String>)> = expected
            .iter()
            .map(|(l, m, n)| (*l, m.to_string(), n.map(String::from)))
            .collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn a_call_that_imports_a_module_by_a_literal_is_an_import_of_it_with_no_name() {
        let source = "\
from importlib import import_module as load
def f():
    load(\"billing.domain.x\")
";
        let read = read(source, "app/main.py");
        let found: Vec<(usize, String, Option<String>)> = read
            .forms
            .iter()
            .zip(&read.imports)
            .map(|(form, (line, _))| (*line, form.module.join("."), form.name.clone()))
            .collect();
        assert_eq!(
            found,
            [
                (
                    1,
                    "importlib".to_string(),
                    Some("import_module".to_string())
                ),
                (3, "billing.domain.x".to_string(), None),
            ]
        );
    }

    #[test]
    fn a_call_that_imports_a_module_by_a_literal_is_an_import_of_it() {
        let source = "\
import importlib
import importlib.util as util
import builtins as b
from importlib import import_module as load
def f():
    importlib.import_module(\"billing.domain.x\")
    __import__(\"billing.domain.y\")
    b.__import__(name=\"billing.domain.z\")
    return load(\"shipping.\" \"domain\")
class C:
    m = [importlib.import_module(\"one\") for _ in ()]
";
        let found: Vec<(usize, String)> = read(source, "app/main.py")
            .imports
            .into_iter()
            .map(|(l, m)| (l, m.join(".")))
            .collect();
        let expected = [
            (1, "importlib"),
            (2, "importlib.util"),
            (3, "builtins"),
            (4, "importlib.import_module"),
            (6, "billing.domain.x"),
            (7, "billing.domain.y"),
            (8, "billing.domain.z"),
            (9, "shipping.domain"),
            (11, "one"),
        ];
        let expected: Vec<(usize, String)> =
            expected.iter().map(|(l, m)| (*l, m.to_string())).collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn a_call_whose_module_is_built_at_run_time_or_is_not_importlibs_is_not_an_import() {
        let source = "\
import importlib
import mylib
name = \"billing.domain.x\"
importlib.import_module(name)
importlib.import_module(f\"billing.{name}\")
importlib.import_module(\"billing.\" + name)
importlib.import_module(\".x\", package=\"billing\")
importlib.import_module()
__import__(*[\"billing\"])
mylib.import_module(\"billing.domain.x\")
import_module(\"billing.domain.x\")
other.__import__(\"billing.domain.x\")
";
        let found: Vec<String> = read(source, "app/main.py")
            .imports
            .into_iter()
            .map(|(_, m)| m.join("."))
            .collect();
        assert_eq!(found, ["importlib", "mylib"]);
    }

    #[test]
    fn a_syntax_error_is_named_with_its_line() {
        let read = read("import domain\ndef (:\nimport utils\n", "ui/x.py");
        assert_eq!(read.imports.first().map(|(l, _)| *l), Some(1));
        assert_eq!(read.error.map(|(line, _)| line), Some(2));
    }

    #[test]
    fn a_docstring_is_a_string_standing_first_in_a_module_a_class_or_a_function_and_nothing_else() {
        let source = "\"\"\"Module.\"\"\"\nx = \"not\"\nclass C:\n    \"\"\"Class.\"\"\"\n    y = \"not\"\n    \
                      def m(self):\n        \"\"\"Method.\"\"\"\n        z = \"not\"\n        def inner():\n            \
                      \"inner\"\nif x:\n    def g():\n        \"\"\"G.\"\"\"\n    \"loose\"\n";
        let found: Vec<&str> = read(source, "x.py")
            .docstrings
            .into_iter()
            .map(|(from, to)| &source[from..to])
            .collect();
        assert_eq!(
            found,
            [
                "\"\"\"Module.\"\"\"",
                "\"\"\"Class.\"\"\"",
                "\"\"\"Method.\"\"\"",
                "\"inner\"",
                "\"\"\"G.\"\"\""
            ]
        );
    }

    #[test]
    fn comments_are_read_and_docstrings_are_not() {
        let source = "\"\"\"# not a comment\"\"\"\nx = 1  # one\n# two\n";
        let read = read(source, "x.py");
        let texts: Vec<&str> = read.comments.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(texts, ["# one", "# two"]);
        assert_eq!(read.comments[0].0, source.find("# one").unwrap());
    }
}
