//! The check of raw types, read from the tree: the code of `protocol` and of its levels, in every unit, read by the
//! reader of its language and judged by `domain::raw_types`. What it finds is a [`Forbidden`] of its own rule.
//!
//! The rule: "Raw types in the protocol layer" in SPECIFICATION.md.

use std::io;

use crate::code::{aliases_of, by_package};
use crate::tree::judged_files;
use domain::declaration::Declared;
use domain::forbidden::Forbidden;
use domain::layers::Language;
use domain::raw_types::{
    by_the_listed_name, findings, in_python, in_rust, in_typescript, is_judged,
};
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// What the check cannot read is named as, in the finding of a file that is no UTF-8.
const WHAT: &str = "raw types";

/// What the check found.
#[derive(Debug, Default)]
pub struct RawTypes {
    /// A raw type, for each file and each thing it names, to be approved or frozen
    pub forbidden: Vec<Forbidden>,
    /// A file that is not UTF-8, which cannot be read
    pub problems: Vec<String>,
}

/// Every raw type of the `protocol` layer and its levels in the project of `declared`. An error is a directory that
/// could not be walked.
pub fn problems(
    tree: &dyn Tree,
    parsers: &dyn Parsers,
    declared: &Declared,
) -> io::Result<RawTypes> {
    let mut found = RawTypes::default();
    let Some(layout) = &declared.layout else {
        // A repository of records only has no code to read
        return Ok(found);
    };
    // A layer's levels sit in its directory, so walking the layer reads them. A test and the entry file are not
    // judged, and what is `unchecked` or `moving` is in no layer
    let layers = declared.layers().filter(|p| is_judged(p));
    let extra = declared
        .declaration
        .raw_types
        .as_deref()
        .unwrap_or_default();
    let aliases = aliases_of(tree, parsers, declared, layout)?;
    for (path, source, _) in judged_files(tree, layout, layers, &[], WHAT, &mut found.problems)? {
        let raw = match layout.language {
            Language::Python => in_python(
                &parsers.python(&source, declared.in_project(&path)).typing,
                extra,
            ),
            Language::TypeScript => {
                let read = parsers.typescript(&source, &path);
                match &aliases {
                    // `"#json": "type-fest"` in the `imports` of a `package.json` is `type-fest`
                    Some(aliases) => {
                        let said = by_package(tree, aliases, &path, &read);
                        in_typescript(
                            &by_the_listed_name(&read.typing, &said.typing, extra),
                            extra,
                        )
                    }
                    None => in_typescript(&read.typing, extra),
                }
            }
            Language::Rust => in_rust(&path, &source, extra),
        };
        found.forbidden.extend(findings(&path, &source, &raw));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use infrastructure::outbound::readers::Readers;

    /// What the check finds in a project of `stack` whose declaration ends with `more`, and that holds `files`, as
    /// `file:key` for each finding.
    fn checked(stack: &str, more: &str, files: &[(&str, &str)]) -> Vec<String> {
        let declaration = format!("stack = \"{stack}\"\nareas = []\nui_design = \"none\"\n{more}");
        let mut all = vec![(".config/rotproof.toml", declaration.as_str())];
        all.extend_from_slice(files);
        let tree = Fake::new(&all);
        let declared = crate::structure::problems(&tree)
            .unwrap()
            .declared
            .expect("the declaration is read");
        let found = problems(&tree, &Readers, &declared).unwrap();
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        found
            .forbidden
            .iter()
            .map(|f| {
                assert_eq!(f.rule, domain::forbidden::Rule::RawType);
                format!("{}:{}", f.file, f.import)
            })
            .collect()
    }

    const PYTHON: &str =
        "from typing import Any\nclass A:\n    x: Any\n    def f(self, y) -> object: ...\n";

    #[test]
    fn python_is_judged_in_protocol_and_its_levels_and_in_no_other_layer() {
        let files = [
            ("protocol/inbound/a.py", PYTHON),
            (
                "protocol/outbound/b.py",
                "from typing import Any\nx: Any = 1\n",
            ),
            ("domain/c.py", PYTHON),
            ("application/d.py", PYTHON),
            ("infrastructure/inbound/e.py", PYTHON),
            ("composition/f.py", PYTHON),
            ("tests/test_a.py", PYTHON),
            ("__main__.py", PYTHON),
        ];
        assert_eq!(
            checked("python", "", &files),
            [
                "protocol/inbound/a.py:typing.Any",
                "protocol/inbound/a.py:object",
                "protocol/inbound/a.py:parameter y of f has no annotation",
                "protocol/outbound/b.py:typing.Any",
            ]
        );
    }

    #[test]
    fn typescript_is_judged_in_protocol_and_its_levels_and_in_no_other_layer() {
        let source = "export function f(x: any, y): void {}\n";
        let files = [
            ("src/protocol/inbound/a.ts", source),
            (
                "src/protocol/outbound/b.ts",
                "export type T = Array<any>;\n",
            ),
            ("src/protocol/inbound/a.test.ts", source),
            ("src/domain/c.ts", source),
            ("src/application/d.ts", source),
            ("package.json", "{\"name\":\"x\"}\n"),
        ];
        assert_eq!(
            checked("typescript", "", &files),
            [
                "src/protocol/inbound/a.ts:any",
                "src/protocol/inbound/a.ts:parameter y of f has no type annotation",
                "src/protocol/outbound/b.ts:any",
            ]
        );
    }

    #[test]
    fn rust_is_judged_in_the_protocol_crate_and_in_no_other_layer() {
        let source = "use std::any::Any;\npub fn f(x: &dyn Any) {}\n#[cfg(test)]\nmod tests { use std::any::Any; }\n";
        let files = [
            ("crates/protocol/src/lib.rs", source),
            (
                "crates/protocol/src/outbound/tree.rs",
                "use std::any;\npub fn f(x: &dyn crate::outbound::tree::any::Any) {}\n",
            ),
            ("crates/protocol/tests/t.rs", source),
            ("crates/domain/src/lib.rs", source),
            ("crates/application/src/lib.rs", source),
        ];
        assert_eq!(
            checked("rust", "", &files),
            [
                "crates/protocol/src/lib.rs:std::any::Any",
                "crates/protocol/src/outbound/tree.rs:std::any::Any"
            ]
        );
    }

    #[test]
    fn a_unit_has_its_own_protocol_layer_judged() {
        let more = "\n[[unit]]\nname = \"shop\"\npath = \"shop\"\n\n[[unit]]\nname = \"stock\"\npath = \"stock\"\n";
        let files = [
            ("shop/protocol/inbound/a.py", PYTHON),
            ("shop/domain/b.py", PYTHON),
            (
                "stock/protocol/outbound/c.py",
                "from typing import Any\nx: Any = 1\n",
            ),
        ];
        assert_eq!(
            checked("python", more, &files),
            [
                "shop/protocol/inbound/a.py:typing.Any",
                "shop/protocol/inbound/a.py:object",
                "shop/protocol/inbound/a.py:parameter y of f has no annotation",
                "stock/protocol/outbound/c.py:typing.Any",
            ]
        );
    }

    #[test]
    fn what_is_moving_or_unchecked_is_in_no_layer_and_is_not_judged() {
        let files = [
            ("protocol/inbound/a.py", "x = 1\n"),
            ("legacy/old.py", PYTHON),
            ("scripts/run.py", PYTHON),
        ];
        let more = "moving = [\"legacy\"]\nunchecked = [\"scripts\"]\n";
        assert!(checked("python", more, &files).is_empty());
    }

    #[test]
    fn the_names_the_project_lists_are_raw_in_each_language() {
        let python = "from pydantic import JsonValue\nimport pydantic as p\nx: JsonValue\ny: list[p.JsonValue]\n";
        assert_eq!(
            checked(
                "python",
                "raw_types = [\"pydantic.JsonValue\"]\n",
                &[("protocol/inbound/a.py", python)]
            ),
            ["protocol/inbound/a.py:pydantic.JsonValue"]
        );
        assert!(checked("python", "", &[("protocol/inbound/a.py", python)]).is_empty());
        let rust = "use serde_json::Value;\npub fn f(v: Value) {}\n";
        assert_eq!(
            checked(
                "rust",
                "raw_types = [\"serde_json::Value\"]\n",
                &[("crates/protocol/src/lib.rs", rust)]
            ),
            ["crates/protocol/src/lib.rs:serde_json::Value"]
        );
        assert!(checked("rust", "", &[("crates/protocol/src/lib.rs", rust)]).is_empty());
    }

    #[test]
    fn a_typescript_name_is_raw_through_each_way_a_file_imports_it() {
        let more = "raw_types = [\"type-fest.JsonValue\", \"@prisma/client.Prisma.JsonValue\"]\n";
        let package = ("package.json", "{\"name\":\"x\"}\n");
        let found = |source: &str| {
            checked(
                "typescript",
                more,
                &[("src/protocol/inbound/a.ts", source), package],
            )
        };
        let key = "src/protocol/inbound/a.ts:type-fest.JsonValue";
        assert_eq!(
            found("import type { JsonValue } from 'type-fest';\nexport type T = JsonValue;\n"),
            [key]
        );
        assert_eq!(
            found("import { JsonValue as J } from 'type-fest';\nexport type T = { a: J };\n"),
            [key]
        );
        assert_eq!(
            found("import * as tf from 'type-fest';\nexport type T = tf.JsonValue[];\n"),
            [key]
        );
        assert_eq!(
            found("import { Prisma } from '@prisma/client';\nexport type T = Prisma.JsonValue;\n"),
            ["src/protocol/inbound/a.ts:@prisma/client.Prisma.JsonValue"]
        );
        assert_eq!(
            found("export type T = import('type-fest').JsonValue;\n"),
            [key]
        );
        // Through a `#name` that the `imports` of `package.json` map to the package: by the `#name` when that is
        // listed, else by the package, and never both
        let mapped = |listed: &str| {
            checked(
                "typescript",
                &format!("raw_types = [\"{listed}\"]\n"),
                &[
                    (
                        "src/protocol/inbound/a.ts",
                        "import type { JsonValue as J } from '#json';\nexport type T = J;\n",
                    ),
                    (
                        "package.json",
                        "{\"name\":\"x\",\"imports\":{\"#json\":\"type-fest\"}}\n",
                    ),
                ],
            )
        };
        let written = "src/protocol/inbound/a.ts:#json.JsonValue";
        assert_eq!(mapped("type-fest.JsonValue"), [key]);
        assert_eq!(mapped("#json.JsonValue"), [written]);
        assert_eq!(
            mapped("type-fest.JsonValue\", \"#json.JsonValue"),
            [written]
        );
        // A name no import binds is never resolved: the file's own type of that name, a type parameter, a global
        assert!(found("export type JsonValue = string;\nexport type T = JsonValue;\n").is_empty());
        assert!(found("export type T<JsonValue> = JsonValue;\n").is_empty());
        assert!(found("import { Other } from 'type-fest';\nexport type T = Other;\n").is_empty());
        assert!(
            found("import type { JsonValue } from 'other';\nexport type T = JsonValue;\n")
                .is_empty()
        );
    }

    #[test]
    fn a_subpath_import_is_read_by_the_package_json_of_the_unit_that_holds_the_file() {
        let found = checked(
            "typescript",
            "raw_types = [\"type-fest.JsonValue\"]\n\
             [[unit]]\nname = \"billing\"\npath = \"packages/billing/src\"\nroot = \"packages/billing\"\n",
            &[
                (
                    "packages/billing/package.json",
                    "{\"name\":\"@acme/billing\",\"imports\":{\"#json\":\"type-fest\"}}\n",
                ),
                (
                    "packages/billing/src/protocol/inbound/a.ts",
                    "import type { JsonValue } from '#json';\nexport type T = JsonValue;\n",
                ),
            ],
        );
        assert_eq!(
            found,
            ["packages/billing/src/protocol/inbound/a.ts:type-fest.JsonValue"]
        );
    }

    #[test]
    fn one_finding_for_each_file_and_name_says_every_line_and_shows_the_first() {
        let source = "from typing import Any\nx: Any = 1\ny: Any = 2\n";
        let tree = Fake::new(&[
            (
                ".config/rotproof.toml",
                "stack = \"python\"\nareas = []\nui_design = \"none\"\n",
            ),
            ("protocol/inbound/a.py", source),
        ]);
        let declared = crate::structure::problems(&tree)
            .unwrap()
            .declared
            .expect("the declaration is read");
        let found = problems(&tree, &Readers, &declared).unwrap().forbidden;
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].import, "typing.Any");
        assert_eq!(
            found[0].detail,
            "protocol/inbound/a.py:2: typing.Any, on lines 2, 3\nx: Any = 1"
        );
    }
}
