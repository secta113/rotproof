//! The outline of a Python file: every function and class with its names and range.

use ruff_python_ast::{PySourceType, Stmt};

use domain::definitions::{Definition, Kind, Shape};

use super::shape::Bindings;

/// The outline of a Python file: every function and class at the top, and inside a class or a function (a method, a
/// function in a function), each with its names from the outermost and its range from its first decorator to its end,
/// for a knowledge document that follows it (`follows.rs` in `domain`). What sits in an `if` or a `try` is not in the
/// outline, as a name after `::` leads through classes and functions alone. A class at the top has the shape
/// [`Bindings::shape`] gives it; every other definition is plain. A file with a syntax error is read as far as the
/// parser recovers.
pub fn outline(source: &str) -> Vec<Definition> {
    let module = ruff_python_parser::parse_unchecked_source(source, PySourceType::Python);
    let body = &module.syntax().body;
    let bindings = Bindings::of(body);
    let mut found = Vec::new();
    nested(body, &bindings, &mut Vec::new(), &mut found);
    found
}

/// The definitions in `body`, under the names in `scope`, and in the body of each.
fn nested(
    body: &[Stmt],
    bindings: &Bindings,
    scope: &mut Vec<String>,
    found: &mut Vec<Definition>,
) {
    for stmt in body {
        let (name, range, decorators, inner, kind) = match stmt {
            Stmt::FunctionDef(def) => (
                &def.name,
                def.range,
                &def.decorator_list,
                &def.body,
                Kind::Function,
            ),
            Stmt::ClassDef(class) => (
                &class.name,
                class.range,
                &class.decorator_list,
                &class.body,
                Kind::Type,
            ),
            _ => continue,
        };
        let start = decorators
            .iter()
            .map(|d| d.range.start())
            .chain([range.start()])
            .min()
            .expect("the definition's own start is there");
        // A class inside another class or a function is no vocabulary: only the top of the module is read
        let shape = match stmt {
            Stmt::ClassDef(class) if scope.is_empty() => bindings.shape(class),
            _ => Shape::Plain,
        };
        scope.push(name.to_string());
        found.push(Definition {
            names: scope.clone(),
            start: start.to_usize(),
            end: range.end().to_usize(),
            kind,
            shape,
        });
        nested(inner, bindings, scope, found);
        scope.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::definitions::pieces;

    /// The source of every definition of that name in a file, as a key hashes it.
    fn found(source: &str, dotted: &str) -> Vec<String> {
        pieces(source, &outline(source), dotted)
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn a_definition_is_cut_from_its_first_decorator_to_its_end() {
        let source = "import x\n\n@first\n@second(1)\ndef f(a):\n    return a\n\n\nclass C:\n    \
                      @staticmethod\n    def m():\n        pass\n\n    def n(self):\n        pass\n";
        assert_eq!(
            found(source, "f"),
            ["@first\n@second(1)\ndef f(a):\n    return a"]
        );
        assert_eq!(
            found(source, "C.m"),
            ["@staticmethod\n    def m():\n        pass"]
        );
        let class = found(source, "C");
        assert_eq!(class.len(), 1);
        assert!(class[0].ends_with("def n(self):\n        pass"));
        for missing in ["g", "C.f", "f.a", "x", "C.m.z"] {
            assert_eq!(found(source, missing), Vec::<String>::new(), "{missing}");
        }
    }

    #[test]
    fn a_function_and_a_method_are_functions_and_a_class_is_a_type() {
        let source = r#"
X = 1

def f():
    pass

async def g():
    pass

class C:
    y = 1
    def m(self):
        pass
    class D:
        pass

class P(Protocol):
    def q(self): ...
"#;
        let kinds: Vec<(String, Kind)> = outline(source)
            .into_iter()
            .map(|d| (d.names.join("."), d.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("f".to_string(), Kind::Function),
                ("g".to_string(), Kind::Function),
                ("C".to_string(), Kind::Type),
                ("C.m".to_string(), Kind::Function),
                ("C.D".to_string(), Kind::Type),
                ("P".to_string(), Kind::Type),
                ("P.q".to_string(), Kind::Function),
            ]
        );
    }

    #[test]
    fn the_outline_names_each_definition_from_the_outermost() {
        let source = "def f():\n    def inner():\n        pass\n\nclass C:\n    class D:\n        def m(self):\n            \
                      pass\n\nif True:\n    def hidden():\n        pass\n";
        let names: Vec<Vec<String>> = outline(source).into_iter().map(|d| d.names).collect();
        assert_eq!(
            names,
            [
                vec!["f"],
                vec!["f", "inner"],
                vec!["C"],
                vec!["C", "D"],
                vec!["C", "D", "m"],
            ]
        );
    }

    #[test]
    fn a_name_defined_more_than_once_gives_every_piece_in_the_order_they_appear() {
        let source = "class C:\n    @property\n    def x(self):\n        return 1\n\n    @x.setter\n    \
                      def x(self, v):\n        pass\n\n\ndef f():\n    return 1\n\n\ndef f():\n    return 2\n\n\n\
                      class C:\n    def x(self):\n        return 3\n";
        assert_eq!(
            found(source, "C.x"),
            [
                "@property\n    def x(self):\n        return 1",
                "@x.setter\n    def x(self, v):\n        pass",
                "def x(self):\n        return 3",
            ]
        );
        assert_eq!(
            found(source, "f"),
            ["def f():\n    return 1", "def f():\n    return 2"]
        );
        // A class opened twice gives both of its pieces
        let classes = found(source, "C");
        assert_eq!(classes.len(), 2, "{classes:?}");
        assert!(classes[0].starts_with("class C:\n    @property"));
        assert_eq!(classes[1], "class C:\n    def x(self):\n        return 3");
    }

    #[test]
    fn definitions_after_a_syntax_error_are_read() {
        // A half-written file still names what it defines below the error
        let source = "def broken(:\n    pass\n\ndef after():\n    pass\n";
        assert_eq!(found(source, "after"), ["def after():\n    pass"]);
    }
}
