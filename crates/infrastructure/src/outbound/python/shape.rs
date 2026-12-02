//! The shape of a class at the top of a Python module, read from what the module binds: whether it is a vocabulary.

use std::collections::HashMap;

use ruff_python_ast::{
    ExceptHandler, Expr, Number, Stmt, StmtAssign, StmtClassDef, StmtFunctionDef, UnaryOp,
};

use domain::definitions::Shape;

/// What the top of a module binds, to tell a name of the module `enum` from any other thing of the same name. It is
/// read from the module's own statements and not from the scopes of `uses.rs`, as a vocabulary is a plain thing: a name
/// that is bound twice is not told apart, and is not taken for one of `enum`.
pub(super) struct Bindings {
    /// How many times each name is bound in the module outside any function or class: by an import, an assignment, a
    /// `def`, a `class`, a loop, and so on, in an `if` or a `try` too, as such a statement may rebind it
    bound: HashMap<String, usize>,
    /// The names that `import enum` or `import enum as e` binds
    modules: Vec<String>,
    /// The names that `from enum import Enum` or `from enum import Enum as E` binds, with the member they name
    members: HashMap<String, String>,
}

impl Bindings {
    pub(super) fn of(body: &[Stmt]) -> Self {
        let mut bindings = Bindings {
            bound: HashMap::new(),
            modules: Vec::new(),
            members: HashMap::new(),
        };
        bindings.count(body);
        // Only the import statements that stand directly in the module's body: one in an `if` may not have run
        for stmt in body {
            match stmt {
                Stmt::Import(import) => {
                    for alias in &import.names {
                        match &alias.asname {
                            Some(name) if alias.name.as_str() == "enum" => {
                                bindings.modules.push(name.to_string());
                            }
                            // `import enum.x` binds `enum`, the package, as `import enum` does
                            None if alias.name.split('.').next() == Some("enum") => {
                                bindings.modules.push("enum".to_string());
                            }
                            _ => {}
                        }
                    }
                }
                Stmt::ImportFrom(import)
                    if import.level == 0 && import.module.as_deref() == Some("enum") =>
                {
                    for alias in &import.names {
                        let bound = alias.asname.as_ref().unwrap_or(&alias.name);
                        bindings
                            .members
                            .insert(bound.to_string(), alias.name.to_string());
                    }
                }
                _ => {}
            }
        }
        bindings
    }

    fn bind(&mut self, name: &str) {
        *self.bound.entry(name.to_string()).or_default() += 1;
    }

    /// Count what `body` binds, and what the statements in it that hold a body bind, but not what a function or a class
    /// binds inside: that is another scope.
    fn count(&mut self, body: &[Stmt]) {
        for stmt in body {
            match stmt {
                Stmt::Import(import) => {
                    for alias in &import.names {
                        match &alias.asname {
                            Some(name) => self.bind(name),
                            None => self.bind(alias.name.split('.').next().unwrap_or_default()),
                        }
                    }
                }
                Stmt::ImportFrom(import) => {
                    for alias in &import.names {
                        self.bind(alias.asname.as_ref().unwrap_or(&alias.name));
                    }
                }
                Stmt::FunctionDef(def) => self.bind(&def.name),
                Stmt::ClassDef(class) => self.bind(&class.name),
                Stmt::Assign(assign) => assign.targets.iter().for_each(|t| self.target(t)),
                Stmt::AnnAssign(assign) => self.target(&assign.target),
                Stmt::AugAssign(assign) => self.target(&assign.target),
                Stmt::For(stmt) => {
                    self.target(&stmt.target);
                    self.count(&stmt.body);
                    self.count(&stmt.orelse);
                }
                Stmt::While(stmt) => {
                    self.count(&stmt.body);
                    self.count(&stmt.orelse);
                }
                Stmt::If(stmt) => {
                    self.count(&stmt.body);
                    for clause in &stmt.elif_else_clauses {
                        self.count(&clause.body);
                    }
                }
                Stmt::With(stmt) => {
                    for item in &stmt.items {
                        if let Some(target) = &item.optional_vars {
                            self.target(target);
                        }
                    }
                    self.count(&stmt.body);
                }
                Stmt::Try(stmt) => {
                    self.count(&stmt.body);
                    for handler in &stmt.handlers {
                        let ExceptHandler::ExceptHandler(handler) = handler;
                        if let Some(name) = &handler.name {
                            self.bind(name);
                        }
                        self.count(&handler.body);
                    }
                    self.count(&stmt.orelse);
                    self.count(&stmt.finalbody);
                }
                Stmt::Match(stmt) => stmt.cases.iter().for_each(|case| self.count(&case.body)),
                Stmt::TypeAlias(alias) => self.target(&alias.name),
                _ => {}
            }
        }
    }

    fn target(&mut self, target: &Expr) {
        match target {
            Expr::Name(name) => self.bind(&name.id),
            Expr::Tuple(tuple) => tuple.elts.iter().for_each(|e| self.target(e)),
            Expr::List(list) => list.elts.iter().for_each(|e| self.target(e)),
            Expr::Starred(starred) => self.target(&starred.value),
            _ => {}
        }
    }

    fn bound_once(&self, name: &str) -> bool {
        self.bound.get(name) == Some(&1)
    }

    /// The member of `enum` that `expr` names, when it is a name or an attribute that resolves to one through the
    /// module's top-level imports: `Enum`, `enum.Enum`, `E` after `from enum import Enum as E`.
    fn member<'a>(&'a self, expr: &'a Expr) -> Option<&'a str> {
        match expr {
            Expr::Name(name) => {
                let name = name.id.as_str();
                if self.bound_once(name) {
                    self.members.get(name).map(String::as_str)
                } else {
                    None
                }
            }
            Expr::Attribute(attribute) => {
                let Expr::Name(module) = attribute.value.as_ref() else {
                    return None;
                };
                let module = module.id.as_str();
                (self.bound_once(module) && self.modules.iter().any(|m| m == module))
                    .then_some(attribute.attr.as_str())
            }
            _ => None,
        }
    }

    /// Whether `expr` is the builtin `name`: the module does not bind it itself.
    fn builtin(&self, expr: &Expr, name: &str) -> bool {
        matches!(expr, Expr::Name(n) if n.id.as_str() == name && !self.bound.contains_key(name))
    }

    /// Whether `expr` is the call `enum.auto()`, with no argument.
    fn auto(&self, expr: &Expr) -> bool {
        matches!(expr, Expr::Call(call)
            if call.arguments.args.is_empty()
                && call.arguments.keywords.is_empty()
                && self.member(&call.func) == Some("auto"))
    }

    /// The shape of the class `class` at the top of the module: [`Shape::Vocabulary`] for an enum of the module `enum`
    /// (with `str` or `int` beside the enum) that holds nothing but its members, a docstring, and methods named
    /// `__x__` or `_x_`; [`Shape::Methods`] for one that would be, but holds another method too; and
    /// [`Shape::Plain`] for every other class, one whose metaclass, a decorator or a base could change what it is
    /// among them.
    pub(super) fn shape(&self, class: &StmtClassDef) -> Shape {
        match self.enum_of_members(class) {
            Some((members, others)) if members > 0 => {
                if others == 0 {
                    Shape::Vocabulary
                } else {
                    Shape::Methods
                }
            }
            _ => Shape::Plain,
        }
    }

    /// How many members and how many other methods `class` holds, when it is an enum of the module `enum` whose body
    /// holds members, a docstring, methods named `__x__` or `_x_`, and other methods, and nothing else: `None` for
    /// every other class. The members may be none, which is no vocabulary.
    fn enum_of_members(&self, class: &StmtClassDef) -> Option<(usize, usize)> {
        if class.type_params.is_some() {
            return None;
        }
        let arguments = class.arguments.as_ref()?;
        if !arguments.keywords.is_empty() || arguments.args.is_empty() {
            return None;
        }
        let mut enum_base = false;
        for base in &arguments.args {
            if matches!(
                self.member(base),
                Some("Enum" | "StrEnum" | "IntEnum" | "Flag" | "IntFlag")
            ) {
                enum_base = true;
            } else if !(self.builtin(base, "str") || self.builtin(base, "int")) {
                return None;
            }
        }
        if !enum_base {
            return None;
        }
        let decorated = class
            .decorator_list
            .iter()
            .all(|decorator| match &decorator.expression {
                Expr::Call(call) => self.member(&call.func) == Some("verify"),
                expression => self.member(expression) == Some("unique"),
            });
        if !decorated {
            return None;
        }
        let mut members = 0;
        let mut others = 0;
        for (at, stmt) in class.body.iter().enumerate() {
            match stmt {
                Stmt::Expr(expr) if at == 0 && expr.value.is_string_literal_expr() => {}
                Stmt::Expr(expr) if matches!(*expr.value, Expr::EllipsisLiteral(_)) => {}
                Stmt::Pass(_) => {}
                Stmt::Assign(assign) if self.member_assignment(assign) => members += 1,
                Stmt::FunctionDef(def) if self.special_method(def) => {}
                Stmt::FunctionDef(_) => others += 1,
                _ => return None,
            }
        }
        Some((members, others))
    }

    fn member_assignment(&self, assign: &StmtAssign) -> bool {
        let [Expr::Name(target)] = assign.targets.as_slice() else {
            return false;
        };
        let name = target.id.as_str();
        !is_dunder(name) && !is_sunder(name) && self.literal(&assign.value)
    }

    /// A string, an int or a float written out, a negative one, or `auto()`.
    fn literal(&self, value: &Expr) -> bool {
        let number = |expr: &Expr| matches!(expr, Expr::NumberLiteral(n) if matches!(n.value, Number::Int(_) | Number::Float(_)));
        value.is_string_literal_expr()
            || number(value)
            || matches!(value, Expr::UnaryOp(op) if op.op == UnaryOp::USub && number(&op.operand))
            || self.auto(value)
    }

    fn special_method(&self, def: &StmtFunctionDef) -> bool {
        (is_dunder(&def.name) || is_sunder(&def.name))
            && !def.is_async
            && def.decorator_list.iter().all(|decorator| {
                self.builtin(&decorator.expression, "classmethod")
                    || self.builtin(&decorator.expression, "staticmethod")
            })
    }
}

/// `__x__`, as Python's `enum` tells a dunder: two underscores each side, and the inside neither starts nor ends with
/// one.
fn is_dunder(name: &str) -> bool {
    name.len() > 4
        && name.starts_with("__")
        && name.ends_with("__")
        && !name[2..].starts_with('_')
        && !name[..name.len() - 2].ends_with('_')
}

/// `_x_`, as Python's `enum` tells a sunder: one underscore each side, and the inside neither starts nor ends with one.
fn is_sunder(name: &str) -> bool {
    name.len() > 2
        && name.starts_with('_')
        && name.ends_with('_')
        && !name[1..].starts_with('_')
        && !name[..name.len() - 1].ends_with('_')
}

#[cfg(test)]
mod tests {
    use super::super::outline;
    use super::*;

    /// The shape of the definition of that name, which the file defines once.
    fn shape(source: &str, dotted: &str) -> Shape {
        let outline = outline(source);
        let mut named = outline.iter().filter(|d| d.names.join(".") == dotted);
        let definition = named
            .next()
            .unwrap_or_else(|| panic!("{dotted} is not defined in {source}"));
        assert!(named.next().is_none(), "{dotted} is defined twice");
        definition.shape.clone()
    }

    /// Whether the class `C` of the file is a vocabulary.
    fn vocabulary(source: &str) -> bool {
        shape(source, "C") == Shape::Vocabulary
    }

    #[test]
    fn a_class_of_members_with_an_enum_base_is_a_vocabulary_whichever_way_the_base_is_imported() {
        let cases = [
            ("from enum import Enum", "Enum"),
            ("import enum", "enum.Enum"),
            ("import enum as e", "e.Enum"),
            ("from enum import Enum as E", "E"),
            ("from enum import StrEnum", "StrEnum"),
            ("from enum import IntEnum", "IntEnum"),
            ("from enum import Flag", "Flag"),
            ("from enum import IntFlag", "IntFlag"),
            ("import enum", "enum.StrEnum"),
            ("import enum as e", "e.IntFlag"),
            ("from enum import Enum", "str, Enum"),
            ("from enum import Enum", "Enum, int"),
            ("import enum", "str, enum.Enum"),
            ("from enum import Enum as E", "str, E"),
            ("import enum.x", "enum.Enum"),
        ];
        for (import, bases) in cases {
            let source = format!("{import}\n\nclass C({bases}):\n    A = \"a\"\n    B = \"b\"\n");
            assert!(vocabulary(&source), "{import}: {bases}");
        }
    }

    #[test]
    fn a_member_is_a_string_a_number_a_negative_number_or_auto() {
        let source = r#"
import enum
from enum import Enum, auto

class C(Enum):
    A = "a"
    B = 1
    C = -2
    D = 1.5
    E = auto()
    F = enum.auto()
    G = 'one' 'two'
"#;
        assert!(vocabulary(source));
        let aliased = "import enum as e\nfrom enum import Enum, auto as a\n\nclass C(Enum):\n    A = a()\n    B = e.auto()\n";
        assert!(vocabulary(aliased));
    }

    #[test]
    fn a_docstring_pass_and_an_ellipsis_leave_a_vocabulary_one() {
        let source = r#"
from enum import Enum

class C(Enum):
    """The colours."""
    pass
    ...
    RED = "red"
"#;
        assert!(vocabulary(source));
    }

    #[test]
    fn dunder_and_sunder_methods_leave_a_vocabulary_one() {
        let source = r#"
from enum import Enum

class C(str, Enum):
    RED = "red"

    def __str__(self):
        return self.value

    @classmethod
    def _missing_(cls, value):
        return cls.RED

    @staticmethod
    def _generate_next_value_(name, start, count, last_values):
        return name

    def __init_subclass__(cls, **kwargs):
        pass
"#;
        assert!(vocabulary(source));
    }

    #[test]
    fn unique_and_verify_leave_a_vocabulary_one() {
        let cases = [
            ("from enum import Enum, unique", "@unique"),
            ("import enum\nfrom enum import Enum", "@enum.unique"),
            ("import enum as e\nfrom enum import Enum", "@e.unique"),
            ("from enum import Enum, verify, UNIQUE", "@verify(UNIQUE)"),
            (
                "import enum\nfrom enum import Enum",
                "@enum.verify(enum.UNIQUE)",
            ),
            ("from enum import Enum, unique", "@unique\n@unique"),
        ];
        for (import, decorator) in cases {
            let source = format!("{import}\n\n{decorator}\nclass C(Enum):\n    A = 1\n");
            assert!(vocabulary(&source), "{decorator}");
        }
    }

    #[test]
    fn only_a_class_at_the_top_has_a_shape_and_every_other_definition_is_plain() {
        let source = r#"
from enum import Enum

class Colour(Enum):
    RED = "red"

class Outer:
    class Inner(Enum):
        A = 1

def f():
    class Local(Enum):
        A = 1

def g(): ...
X = 1
"#;
        assert_eq!(shape(source, "Colour"), Shape::Vocabulary);
        for plain in ["Outer", "Outer.Inner", "f", "f.Local", "g"] {
            assert_eq!(shape(source, plain), Shape::Plain, "{plain}");
        }
        assert!(
            outline(source)
                .iter()
                .all(|d| d.shape == Shape::Plain || d.names == ["Colour"])
        );
    }

    #[test]
    fn a_class_with_a_plain_method_is_an_enum_with_methods() {
        let source = "from enum import Enum\n\nclass C(Enum):\n    A = 1\n\n    def label(self):\n        return 1\n";
        assert_eq!(shape(source, "C"), Shape::Methods);
        let property = "from enum import Enum\n\nclass C(Enum):\n    A = 1\n\n    @property\n    def __x__(self):\n        return 1\n";
        assert_eq!(shape(property, "C"), Shape::Methods);
        let asynchronous = "from enum import Enum\n\nclass C(Enum):\n    A = 1\n\n    async def __x__(self):\n        pass\n";
        assert_eq!(shape(asynchronous, "C"), Shape::Methods);
        let shadowed = "from enum import Enum\nclassmethod = print\n\nclass C(Enum):\n    A = 1\n\n    @classmethod\n    def _x_(cls):\n        pass\n";
        assert_eq!(shape(shadowed, "C"), Shape::Methods);
        // A method does not make a class of no members, or of something that is no member, an enum of values
        let empty =
            "from enum import Enum\n\nclass C(Enum):\n    def label(self):\n        return 1\n";
        assert_eq!(shape(empty, "C"), Shape::Plain);
        let other = "from enum import Enum\n\nclass C(Enum):\n    A = None\n\n    def label(self):\n        return 1\n";
        assert_eq!(shape(other, "C"), Shape::Plain);
        let record = "class C:\n    A = 1\n\n    def label(self):\n        return 1\n";
        assert_eq!(shape(record, "C"), Shape::Plain);
    }

    #[test]
    fn a_member_that_is_not_a_plain_name_bound_to_a_literal_is_not_a_member() {
        let bodies = [
            "_ignore_ = 1",
            "__order__ = 1",
            "A: int = 1",
            "A = f\"a{1}\"",
            "A = b\"a\"",
            "A = 1j",
            "A = None",
            "A = True",
            "A = -\"a\"",
            "A = +1",
            "A = 1 + 1",
            "A = auto(1)",
            "A = auto",
            "A = (1, 2)",
            "A = B = 1",
            "A, B = 1, 2",
            "A += 1",
            "class N:\n        pass",
            "if True:\n        A = 1",
            "import os",
            "A = other.auto()",
        ];
        for body in bodies {
            let source = format!(
                "from enum import Enum, auto\nimport other\n\nclass C(Enum):\n    Z = 1\n    {body}\n"
            );
            assert!(!vocabulary(&source), "{body}");
        }
    }

    #[test]
    fn a_docstring_that_is_not_first_is_not_one() {
        let source = "from enum import Enum\n\nclass C(Enum):\n    A = 1\n    \"later\"\n";
        assert!(!vocabulary(source));
    }

    #[test]
    fn an_enum_that_is_empty_or_holds_no_member_is_not_a_vocabulary() {
        for body in [
            "pass",
            "\"\"\"Doc.\"\"\"",
            "...",
            "def __str__(self):\n        return \"\"",
        ] {
            let source = format!("from enum import Enum\n\nclass C(Enum):\n    {body}\n");
            assert!(!vocabulary(&source), "{body}");
        }
    }

    #[test]
    fn a_class_whose_bases_are_not_all_known_is_not_a_vocabulary() {
        let cases = [
            ("from enum import Enum", "Enum, metaclass=Meta"),
            ("from enum import Enum", "Enum, boundary=STRICT"),
            (
                "from enum import Enum\nfrom project import Base",
                "Base, Enum",
            ),
            ("from enum import Enum\nfrom project import Base", "Base"),
            ("from enum import Enum", "str"),
            ("from enum import Enum", "int, str"),
            ("from enum import Enum", "float, Enum"),
            ("from enum import Enum", "Enum, object"),
            ("from enum import Enum", "Enum[int]"),
            ("from enum import Enum", "enum.Enum"),
            ("import enum", "Enum"),
            ("import enum", "enum.EnumType"),
            ("import enum", "enum.auto"),
            ("import enum", "enum.Enum.A"),
            ("import enum", "other.Enum"),
            ("from enum import Enum as E", "Enum"),
            ("from enum import auto", "auto"),
            ("from other import Enum", "Enum"),
            ("from .enum import Enum", "Enum"),
            ("from enum.sub import Enum", "Enum"),
            ("import other as enum", "enum.Enum"),
            ("import enum.sub as e", "e.Enum"),
        ];
        for (import, bases) in cases {
            let source = format!("{import}\n\nclass C({bases}):\n    A = 1\n");
            assert!(!vocabulary(&source), "{import}: {bases}");
        }
        let no_bases = "class C:\n    A = 1\n";
        assert!(!vocabulary(no_bases));
        let empty_call = "from enum import Enum\n\nclass C():\n    A = 1\n";
        assert!(!vocabulary(empty_call));
        let generic = "from enum import Enum\n\nclass C[T](Enum):\n    A = 1\n";
        assert!(!vocabulary(generic));
    }

    #[test]
    fn an_alias_made_by_assignment_is_not_followed() {
        let source = "import enum\nE = enum.Enum\n\nclass C(E):\n    A = 1\n";
        assert!(!vocabulary(source));
        let member = "import enum\nfrom enum import Enum\nauto = enum.auto\n\nclass C(Enum):\n    A = auto()\n";
        assert!(!vocabulary(member));
    }

    #[test]
    fn a_name_bound_more_than_once_at_the_top_is_not_resolved() {
        let cases = [
            "from enum import Enum\nfrom enum import Enum\n",
            "from enum import Enum\nfrom other import Enum\n",
            "from enum import Enum\nEnum = 1\n",
            "from enum import Enum\ndef Enum(): ...\n",
            "from enum import Enum\nclass Enum: ...\n",
            "from enum import Enum\nfor Enum in []: ...\n",
            "from enum import Enum\nwith open('f') as Enum: ...\n",
            "from enum import Enum\ntry:\n    pass\nexcept Exception as Enum:\n    pass\n",
            "from enum import Enum\nEnum: int = 1\n",
            "from enum import Enum\n(Enum, other) = 1, 2\n",
            "from enum import Enum\nif other:\n    Enum = 1\n",
            "from enum import Enum\nif other:\n    from other import Enum\n",
            "import enum\nimport enum\n",
            "import enum as e\nimport other as e\n",
        ];
        for head in cases {
            let base = if head.starts_with("import enum") && !head.contains("as e") {
                "enum.Enum"
            } else if head.contains("as e") {
                "e.Enum"
            } else {
                "Enum"
            };
            let source = format!("{head}\nclass C({base}):\n    A = 1\n");
            assert!(!vocabulary(&source), "{head}");
        }
    }

    #[test]
    fn a_name_bound_inside_a_function_or_a_class_does_not_count_against_the_top() {
        let source = r#"
from enum import Enum

def f():
    Enum = 1

class Other:
    Enum = 2

class C(Enum):
    A = 1
"#;
        assert!(vocabulary(source));
    }

    #[test]
    fn a_str_or_int_that_the_module_rebinds_is_not_the_builtin() {
        let cases = [
            "from enum import Enum\nfrom other import str\n",
            "from enum import Enum\nstr = 1\n",
            "from enum import Enum\nclass str: ...\n",
            "from enum import Enum\ndef str(): ...\n",
            "from enum import Enum\nimport str\n",
        ];
        for head in cases {
            let source = format!("{head}\nclass C(str, Enum):\n    A = 1\n");
            assert!(!vocabulary(&source), "{head}");
        }
        let int = "from enum import Enum\nint = 1\n\nclass C(int, Enum):\n    A = 1\n";
        assert!(!vocabulary(int));
        // A rebound `str` does no harm to a class that does not name it
        let unused = "from enum import Enum\nstr = 1\n\nclass C(Enum):\n    A = 1\n";
        assert!(vocabulary(unused));
    }

    #[test]
    fn an_enum_import_that_is_not_a_statement_of_the_module_body_is_not_used() {
        let cases = [
            "if True:\n    from enum import Enum\n",
            "try:\n    from enum import Enum\nexcept ImportError:\n    pass\n",
            "def f():\n    from enum import Enum\n",
        ];
        for head in cases {
            let source = format!("{head}\nclass C(Enum):\n    A = 1\n");
            assert!(!vocabulary(&source), "{head}");
        }
        let module = "if True:\n    import enum\n\nclass C(enum.Enum):\n    A = 1\n";
        assert!(!vocabulary(module));
        let auto = "from enum import Enum\nif True:\n    from enum import auto\n\nclass C(Enum):\n    A = auto()\n";
        assert!(!vocabulary(auto));
    }

    #[test]
    fn a_decorator_other_than_unique_or_verify_is_not_allowed() {
        let cases = [
            "@dataclass",
            "@unique()",
            "@verify",
            "@enum.verify",
            "@other.unique",
            "@decorate(1)",
            "@enum.unique\n@dataclass",
            "@enum.unique.x",
        ];
        for decorator in cases {
            let source = format!(
                "import enum\nimport other\nfrom enum import Enum, unique, verify\nfrom dataclasses import dataclass\n\n{decorator}\nclass C(Enum):\n    A = 1\n"
            );
            assert!(!vocabulary(&source), "{decorator}");
        }
        let rebound =
            "from enum import Enum, unique\nunique = print\n\n@unique\nclass C(Enum):\n    A = 1\n";
        assert!(!vocabulary(rebound));
    }

    #[test]
    fn a_syntax_error_below_a_vocabulary_leaves_its_shape() {
        let source =
            "from enum import Enum\n\nclass C(Enum):\n    A = 1\n\ndef broken(:\n    pass\n";
        assert!(vocabulary(source));
    }
}
