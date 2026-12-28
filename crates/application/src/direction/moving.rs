//! The code that is moving, read from the tree: the code files in the paths `moving` lists, and which of them import
//! which, and what each does that the check of the I/O of the inner layers fails. No finding comes of it: a file that
//! cannot be read, or whose imports are misread, only leaves out what it would have said, since no check judges the
//! code that is moving.
//!
//! The rule: "The code that is moving" in SPECIFICATION.md.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use crate::tree::{code_files, exactly};
use domain::code::{is_source, python_module_files};
use domain::declaration::Declared;
use domain::direction::Landing;
use domain::inner_io::Allowlist;
use domain::layers::{Language, Layout, Place};
use domain::moving::{Barred, Does, File, Order, order};
use domain::paths::{file_name, parent};
use domain::rust::is_source as is_rust;
use domain::units::Unit;

/// What is read of one file that is moving.
#[derive(Debug, Default)]
struct FileRead<'a> {
    /// The files that are moving that it imports
    needs: BTreeSet<String>,
    /// Where its other imports land
    landings: Vec<Landing<'a>>,
    /// The places of the files that import it that are in a layer, or are an entry file, by their unit and name: a
    /// place is named so, not held, as the file that is read is no longer than the loop that reads it
    readers: BTreeSet<(String, String)>,
    /// What it does that the check of the I/O of the inner layers fails
    does: Does,
    /// The first of its imports that no code may make
    barred: Option<Barred>,
    /// Whether it starts an entry file as a worker, or takes its URL
    starts_entry: bool,
}

/// The files of the paths `moving` lists, the imports among them, and what each imports of the layers and the layers
/// import of it.
#[derive(Debug, Default)]
pub(super) struct Moving<'a> {
    /// Whether the declaration lists a path at all: nothing is said of a project that lists none
    listed: bool,
    /// Every code file in the paths listed, by path
    files: BTreeMap<String, FileRead<'a>>,
}

impl<'a> Moving<'a> {
    /// The code files of the paths `declared` lists in `moving` that are there, as the language of `layout` reads them.
    /// A path that is not there, or holds or sits in a layer, is the structure check's to say.
    pub(super) fn list(
        tree: &dyn protocol::outbound::Tree,
        layout: &Layout,
        declared: &Declared,
    ) -> io::Result<Moving<'a>> {
        let mut moving = Moving {
            listed: !declared.declaration.moving.is_empty(),
            ..Moving::default()
        };
        let is_code = |name: &str| match layout.language {
            Language::Python => layout.is_code(name),
            Language::TypeScript => is_source(name),
            Language::Rust => is_rust(name),
        };
        for path in declared
            .moving()
            .filter(|path| declared.overlapped(path).is_none())
        {
            let Ok((path, is_dir)) = exactly(tree, path) else {
                continue;
            };
            // A test is no code to move into a layer, wherever it sits: the paths of `moving` that are one fail as a
            // declaration, and the tests inside a broader path are left out
            if is_dir {
                for file in code_files(tree, &path, is_code)? {
                    if !declared.is_tests(&file) {
                        moving.files.insert(file, FileRead::default());
                    }
                }
            } else if is_code(file_name(&path)) && !declared.is_tests(&path) {
                moving.files.insert(path, FileRead::default());
            }
        }
        Ok(moving)
    }

    /// The files, in the byte order of their paths.
    pub(super) fn files(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    /// The file that is moving among `candidates`, the first that is: the files a module at the place an import lands
    /// can be, the most specific first.
    fn find(&self, candidates: impl IntoIterator<Item = String>) -> Option<String> {
        candidates
            .into_iter()
            .find(|candidate| self.files.contains_key(candidate))
    }

    /// Note an import by the file `from`, which is moving, of what `candidates` name and `landing` is where it lands: a
    /// file that is moving (not itself), or else where it lands, when it lands anywhere.
    pub(super) fn imports(
        &mut self,
        from: &str,
        candidates: Vec<String>,
        landing: Option<Landing<'a>>,
    ) {
        let imported = self.find(candidates);
        let Some(read) = self.files.get_mut(from) else {
            return;
        };
        match (imported, landing) {
            (Some(to), _) if to != from => {
                read.needs.insert(to);
            }
            (Some(_), _) => {}
            (None, Some(landing)) => read.landings.push(landing),
            (None, None) => {}
        }
    }

    /// Note that the file `from`, which is moving, has an import that fails wherever it goes.
    pub(super) fn bars(&mut self, from: &str, barred: Barred) {
        if let Some(read) = self.files.get_mut(from) {
            read.barred.get_or_insert(barred);
        }
    }

    /// Note that the file `from`, which is moving, starts an entry file as a worker, or takes its URL.
    pub(super) fn starts_an_entry(&mut self, from: &str) {
        if let Some(read) = self.files.get_mut(from) {
            read.starts_entry = true;
        }
    }

    /// Note an import by a file of the place `reader`, a layer's or an entry file's, of what `candidates` name, when it
    /// is a file that is moving. `candidates` is asked for only when there is such a file to find.
    pub(super) fn read_by(&mut self, reader: &Place, candidates: impl FnOnce() -> Vec<String>) {
        if self.files.is_empty() {
            return;
        }
        if let Some(to) = self.find(candidates())
            && let Some(read) = self.files.get_mut(&to)
        {
            read.readers
                .insert((reader.unit.name.clone(), reader.name.clone()));
        }
    }

    /// Note what each file does, by its path: a file that is not here is read as one that does nothing.
    pub(super) fn does(&mut self, found: BTreeMap<String, Does>) {
        for (path, does) in found {
            if let Some(read) = self.files.get_mut(&path) {
                read.does = does;
            }
        }
    }

    /// What to say of the files: `None` when the declaration lists no path. `read` is whether their imports were read:
    /// where they were not, they are counted and not put in an order. `places` and `entries` are what the readers of a
    /// file are found among, and what it could be moved into, and `allowed` is what the inner layers may import of the
    /// packages.
    pub(super) fn order(
        &self,
        read: bool,
        places: &[&'a Place],
        entries: &'a [Place],
        units: &[Unit],
        allowed: &Allowlist,
    ) -> Option<Order> {
        if !self.listed {
            return None;
        }
        if !read {
            return Some(Order::unordered(self.files.len()));
        }
        let files: Vec<File> = self
            .files
            .iter()
            .map(|(path, read)| File {
                path: path.clone(),
                needs: read.needs.clone(),
                landings: read.landings.clone(),
                readers: read
                    .readers
                    .iter()
                    .filter_map(|(unit, name)| {
                        places
                            .iter()
                            .copied()
                            .chain(entries)
                            .find(|place| &place.unit.name == unit && &place.name == name)
                    })
                    .collect(),
                does: read.does.clone(),
                barred: read.barred.clone(),
                starts_entry: read.starts_entry,
            })
            .collect();
        Some(order(&files, places, units, allowed))
    }
}

/// The files a Python module at `target` (a path from the root, the module's parts joined with `/`) can be, the most
/// specific first: the module is a file (`legacy/order.py`) or a package (`legacy/order/__init__.py`), and a name
/// imported from it (`legacy.order.total`, which is not a file) is read as the module that holds it.
pub(super) fn python_files(target: &str) -> Vec<String> {
    let mut files = Vec::new();
    let mut at = target;
    while !at.is_empty() {
        files.extend(python_module_files(at));
        at = parent(at);
    }
    files
}

#[cfg(test)]
mod tests {
    use super::super::read;
    use super::super::tests::LAYERS;
    use super::*;
    use crate::tree::fake::Fake;
    use domain::declaration::parse_declaration;
    use infrastructure::outbound::readers::Readers;

    #[test]
    fn a_python_module_is_a_file_or_a_package_and_a_name_in_it_is_read_as_the_module() {
        assert_eq!(
            python_files("legacy/order/total"),
            [
                "legacy/order/total.py",
                "legacy/order/total/__init__.py",
                "legacy/order.py",
                "legacy/order/__init__.py",
                "legacy.py",
                "legacy/__init__.py",
            ]
        );
        assert!(python_files("").is_empty());
    }

    /// What the direction check makes of the code that is moving in a project of one unit declared as `declaration`
    /// says, over `files`, and the problems it found.
    fn moving(declaration: &str, files: &[(&str, &str)]) -> (Option<Order>, Vec<String>) {
        let declared = Declared::new(parse_declaration(declaration).unwrap()).unwrap();
        let found = read(&Fake::new(files), &Readers, &declared).unwrap();
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        (found.moving, found.problems)
    }

    fn next(order: &Order) -> Vec<Vec<&str>> {
        order
            .next
            .iter()
            .map(|group| group.iter().map(|next| next.path.as_str()).collect())
            .collect()
    }

    const PYTHON_MOVING: &str =
        "stack = \"python\"\nareas = []\nui_design = \"none\"\nmoving = [\"legacy\", \"old.py\"]\n";

    #[test]
    fn python_files_that_are_moving_are_ordered_by_what_they_import_of_each_other() {
        let (order, problems) = moving(
            PYTHON_MOVING,
            &[
                ("domain/a.py", ""),
                // A leaf: what it imports is the standard library, a package of the project's and a layer
                (
                    "legacy/money.py",
                    "import os\nimport requests\nfrom domain import a\n",
                ),
                // A module, a name taken from one, a package and a relative import: each a file that is moving
                (
                    "legacy/order.py",
                    "from legacy import money\nfrom legacy.money import total\nfrom . import tax\nimport legacy.pkg\n",
                ),
                ("legacy/tax.py", "from .order import x\nimport legacy.tax\n"),
                ("legacy/pkg/__init__.py", ""),
                ("legacy/pkg/inner.py", "from ..pkg import inner\n"),
                // Outside the directory listed, and a file listed alone
                ("old.py", "import legacy.money\n"),
                ("elsewhere.py", "import legacy.order\n"),
            ],
        );
        let order = order.expect("the declaration lists paths");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(order.total, 6);
        assert!(order.ordered);
        // `order` and `tax` import each other and wait for `money` and the package; `old.py` waits for `money`;
        // `inner` imports only itself; `elsewhere.py` is not listed
        assert_eq!(
            next(&order),
            [
                vec!["legacy/money.py"],
                vec!["legacy/pkg/__init__.py"],
                vec!["legacy/pkg/inner.py"]
            ]
        );
        assert_eq!(order.more, 0);
    }

    #[test]
    fn python_files_that_import_each_other_are_one_group_and_wait_for_the_files_they_import() {
        let (order, _) = moving(
            PYTHON_MOVING,
            &[
                ("legacy/a.py", "from legacy import b\n"),
                (
                    "legacy/b.py",
                    "from legacy.a import x\nfrom legacy import leaf\n",
                ),
                ("legacy/c.py", "from legacy import a\n"),
                ("legacy/leaf.py", ""),
            ],
        );
        // a and b are one group, which waits for the leaf; c waits for them
        assert_eq!(next(&order.unwrap()), [vec!["legacy/leaf.py"]]);
    }

    #[test]
    fn a_file_with_a_syntax_error_is_counted_and_says_nothing() {
        let (order, problems) = moving(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\nmoving = [\"legacy\"]\n",
            &[("legacy/a.py", "def broken(:\n"), ("legacy/b.py", "")],
        );
        assert!(problems.is_empty(), "{problems:?}");
        let order = order.unwrap();
        assert_eq!(order.total, 2);
        assert_eq!(next(&order), [vec!["legacy/a.py"], vec!["legacy/b.py"]]);
    }

    #[test]
    fn typescript_files_that_are_moving_are_ordered_by_what_they_import_of_each_other() {
        let (order, problems) = moving(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nmoving = [\"src/legacy\"]\n",
            &[
                ("src/domain/index.ts", ""),
                (
                    "src/legacy/money.ts",
                    "import { d } from \"../domain\";\nimport x from \"react\";\n",
                ),
                (
                    "src/legacy/order.ts",
                    "import { m } from \"./money\";\nexport * from \"./tax.js\";\n",
                ),
                ("src/legacy/tax.ts", "import \"./order\";\n"),
                ("src/legacy/ui/index.tsx", "import { o } from \"..\";\n"),
                ("src/legacy/index.ts", "import \"./ui\";\n"),
                ("src/legacy/logo.svg", "<svg/>"),
            ],
        );
        let order = order.unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        // The `.svg` is no source. `order` and `tax` import each other and wait for `money`; `index` and `ui/index`
        // import each other and nothing else
        assert_eq!(order.total, 5);
        assert_eq!(
            next(&order),
            [
                vec!["src/legacy/index.ts", "src/legacy/ui/index.tsx"],
                vec!["src/legacy/money.ts"]
            ]
        );
    }

    #[test]
    fn rust_files_that_are_moving_are_counted_and_put_in_no_order() {
        let (order, problems) = moving(
            "stack = \"rust\"\nareas = []\nui_design = \"none\"\nmoving = [\"crates/legacy\"]\n",
            &[
                ("crates/legacy/Cargo.toml", "[package]\nname = \"legacy\"\n"),
                ("crates/legacy/src/lib.rs", "pub mod a;\n"),
                ("crates/legacy/src/a.rs", ""),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(order, Some(Order::unordered(2)));
    }

    #[test]
    fn nothing_is_said_of_a_project_that_lists_no_path_as_moving() {
        let (order, _) = moving(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\n",
            &[("legacy/a.py", "")],
        );
        assert_eq!(order, None);
    }

    /// The layers each file named by the order of a Python project that lists `legacy` could go in, by path. `None`
    /// for every layer there is, and the names, innermost first, otherwise.
    fn candidates(files: &[(&str, &str)]) -> Vec<(String, Option<Vec<String>>)> {
        candidates_declaring("", files)
    }

    /// [`candidates`] for a project whose declaration has `rest` after its first lines, the tables of it.
    fn candidates_declaring(
        rest: &str,
        files: &[(&str, &str)],
    ) -> Vec<(String, Option<Vec<String>>)> {
        let mut all = LAYERS.to_vec();
        all.extend_from_slice(files);
        let (order, _) = moving(
            &format!(
                "stack = \"python\"\nareas = []\nui_design = \"none\"\nmoving = [\"legacy\"]\n{rest}"
            ),
            &all,
        );
        order
            .unwrap()
            .next
            .into_iter()
            .flatten()
            .map(|file| {
                let places = match file.candidates {
                    domain::moving::Candidates::Any => None,
                    domain::moving::Candidates::Only(places) => Some(places),
                    domain::moving::Candidates::Barred(why) => Some(vec![why]),
                };
                (file.path, places)
            })
            .collect()
    }

    fn only(path: &str, places: &[&str]) -> (String, Option<Vec<String>>) {
        (
            path.to_string(),
            Some(places.iter().map(|place| place.to_string()).collect()),
        )
    }

    #[test]
    fn a_python_file_that_imports_an_entry_file_or_a_test_is_offered_no_layer() {
        let found = candidates(&[
            ("__main__.py", ""),
            ("tests/helpers.py", ""),
            ("legacy/program.py", "from __main__ import container\n"),
            ("legacy/relative.py", "from .. import __main__\n"),
            ("legacy/test.py", "import tests.helpers\n"),
            ("legacy/free.py", "import json\n"),
        ]);
        let entry = ", and no code imports an entry file";
        assert_eq!(
            found,
            [
                ("legacy/free.py".to_string(), None),
                only(
                    "legacy/program.py",
                    &[&format!(
                        "it imports __main__.container, the program that started, which is an entry file{entry}"
                    )]
                ),
                only(
                    "legacy/relative.py",
                    &[&format!(
                        "it imports __main__, the entry file __main__.py{entry}"
                    )]
                ),
                only(
                    "legacy/test.py",
                    &[
                        "it imports tests.helpers, in tests/, which holds tests, and no code that is not a test \
                         imports one"
                    ]
                ),
            ]
        );
    }

    #[test]
    fn a_typescript_file_that_imports_an_entry_file_or_a_test_is_offered_no_layer() {
        let (order, _) = moving(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nmoving = [\"src/legacy\"]\n",
            &[
                ("src/main.tsx", ""),
                ("src/domain/a.test.ts", ""),
                ("src/legacy/entry.ts", "import '../main';\n"),
                ("src/legacy/test.ts", "import '../domain/a.test';\n"),
            ],
        );
        let found: Vec<domain::moving::Candidates> = order
            .unwrap()
            .next
            .into_iter()
            .flatten()
            .map(|file| file.candidates)
            .collect();
        let barred = |why: &str| domain::moving::Candidates::Barred(why.to_string());
        assert_eq!(
            found,
            [
                barred(
                    "it imports ../main (src/main), the entry file src/main.tsx, and no code imports an entry file"
                ),
                barred(
                    "it imports ../domain/a.test (src/domain/a.test), a test (*.test.*, *.spec.*, __tests__/), and no \
                     code that is not a test imports one"
                ),
            ]
        );
    }

    #[test]
    fn a_typescript_file_that_starts_a_worker_of_an_entry_file_is_offered_the_layers_that_may() {
        let (order, _) = moving(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nmoving = [\"src/legacy\"]\n",
            &[
                ("src/main.tsx", ""),
                ("src/composition/index.ts", ""),
                ("src/infrastructure/inbound/index.ts", ""),
                ("src/infrastructure/outbound/index.ts", ""),
                ("src/application/index.ts", ""),
                ("src/protocol/inbound/index.ts", ""),
                ("src/protocol/outbound/index.ts", ""),
                ("src/domain/index.ts", ""),
                ("src/legacy/start.ts", "import W from '../main?worker';\n"),
            ],
        );
        let order = order.unwrap();
        assert_eq!(
            order.next[0][0].candidates,
            domain::moving::Candidates::Only(vec![
                "infrastructure.outbound".to_string(),
                "infrastructure.inbound".to_string(),
                "composition".to_string(),
            ])
        );
    }

    #[test]
    fn the_layers_a_file_could_go_in_are_those_that_pass_for_what_it_imports_of_the_layers() {
        let found = candidates(&[
            ("legacy/leaf.py", "import os\nimport json\n"),
            (
                "legacy/price.py",
                "from domain import money\nfrom legacy import leaf\n",
            ),
            (
                "legacy/store.py",
                "from infrastructure.outbound import db\n",
            ),
            ("domain/money.py", ""),
            ("infrastructure/outbound/db.py", ""),
        ]);
        // `price` waits for `leaf`, and is not named: the order is the graph's, the layers are the rules'
        assert_eq!(
            found,
            [
                ("legacy/leaf.py".to_string(), None),
                only(
                    "legacy/store.py",
                    &["infrastructure.outbound", "composition"]
                ),
            ]
        );
    }

    #[test]
    fn the_layers_a_file_could_go_in_are_those_that_the_layers_importing_it_may_import() {
        let found = candidates(&[
            ("legacy/price.py", "from domain import money\n"),
            ("legacy/rule.py", ""),
            // `domain` reads `price`, and `application` reads `rule`
            ("domain/money.py", ""),
            ("domain/uses.py", "from legacy import price\n"),
            ("application/use.py", "from legacy import rule\n"),
            // The entry file is no layer, and a place of its own that may import `composition` alone
            ("__main__.py", "from legacy import rule\n"),
        ]);
        assert_eq!(
            found,
            [
                only("legacy/price.py", &["domain"]),
                // Read by `application` and by the entry file: no layer is imported by both
                only("legacy/rule.py", &[]),
            ]
        );
    }

    #[test]
    fn what_a_file_imports_of_code_outside_the_layers_that_is_not_moving_passes_every_layer() {
        let found = candidates(&[("legacy/a.py", "import helper\n"), ("helper.py", "")]);
        assert_eq!(found, [("legacy/a.py".to_string(), None)]);
    }

    #[test]
    fn a_file_in_a_unit_could_go_in_a_layer_of_its_unit_by_the_rules_between_units() {
        let (order, problems) = moving(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\nmoving = [\"billing/legacy\"]\n\
             [[unit]]\nname = \"core\"\npath = \"core\"\nshared = true\n\
             [[unit]]\nname = \"billing\"\npath = \"billing\"\n",
            &[
                ("core/domain/__init__.py", ""),
                ("core/domain/money.py", ""),
                ("core/application/__init__.py", ""),
                ("core/application/pay.py", ""),
                ("billing/domain/__init__.py", ""),
                ("billing/application/__init__.py", ""),
                ("billing/infrastructure/__init__.py", ""),
                ("billing/infrastructure/inbound/__init__.py", ""),
                ("billing/infrastructure/outbound/__init__.py", ""),
                // A shared unit's `domain` is read as its own is, by the table
                ("billing/legacy/price.py", "from core.domain import money\n"),
                // Another unit's `application` is read by no `application`, and the table lets no other layer in
                (
                    "billing/legacy/use.py",
                    "from core.application import pay\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        let found: Vec<_> = order
            .unwrap()
            .next
            .into_iter()
            .flatten()
            .map(|file| (file.path, file.candidates))
            .collect();
        let names = |places: &[&str]| {
            domain::moving::Candidates::Only(places.iter().map(|place| place.to_string()).collect())
        };
        assert_eq!(
            found,
            [
                (
                    "billing/legacy/price.py".to_string(),
                    names(&[
                        "domain of unit billing",
                        "application of unit billing",
                        "infrastructure.outbound of unit billing",
                    ])
                ),
                ("billing/legacy/use.py".to_string(), names(&[])),
            ]
        );
    }

    /// The places that judge no I/O, which are all a file that does some can go in.
    const FREE: &[&str] = &[
        "infrastructure.outbound",
        "infrastructure.inbound",
        "composition",
    ];

    #[test]
    fn a_python_file_that_does_io_the_check_of_the_inner_layers_fails_is_offered_no_layer_it_judges()
     {
        let free = |path: &str| only(path, FREE);
        // The first five groups are named, so the kinds of I/O are tried in two runs
        let found = candidates(&[
            // An import of the table
            ("legacy/table.py", "import shutil\n"),
            // A name judged by the allowlists, a group and the terminal
            ("legacy/name.py", "import os\nhere = os.getcwd()\n"),
            ("legacy/clock.py", "import time\nnow = time.time()\n"),
            ("legacy/args.py", "import sys\nargs = sys.argv\n"),
            ("legacy/term.py", "print('x')\n"),
        ]);
        assert_eq!(
            found,
            [
                free("legacy/args.py"),
                free("legacy/clock.py"),
                free("legacy/name.py"),
                free("legacy/table.py"),
                free("legacy/term.py"),
            ]
        );
        let found = candidates(&[
            // A class, a star import of a module with names that are I/O, and what cannot be read
            (
                "legacy/path.py",
                "from pathlib import Path\nhere = Path('a')\n",
            ),
            // The import of a class in a type position alone is free, and the file is offered every layer
            (
                "legacy/typed.py",
                "from pathlib import Path\n\n\ndef f(p: Path) -> None:\n    pass\n",
            ),
            ("legacy/star.py", "from datetime import *\n"),
            ("legacy/dyn.py", "eval('1')\n"),
            // What is pure: the names of an allowlist, and a module that only holds values
            (
                "legacy/pure.py",
                "import os\nimport json\nx = os.fspath('a')\n",
            ),
        ]);
        assert_eq!(
            found,
            [
                free("legacy/dyn.py"),
                free("legacy/path.py"),
                ("legacy/pure.py".to_string(), None),
                free("legacy/star.py"),
                ("legacy/typed.py".to_string(), None),
            ]
        );
    }

    #[test]
    fn a_python_method_the_project_defines_is_left_out_of_the_net_for_a_file_that_is_moving_too() {
        let call = ("legacy/call.py", "def f(p):\n    return p.read_text()\n");
        // The net judges a method of a path by its name: the file may not go in an inner layer
        assert_eq!(candidates(&[call]), [only("legacy/call.py", FREE)]);
        // The project defines one of that name and number of parameters, wherever it is: it is its own, and no path's
        let defined = (
            "tests/helper.py",
            "class T:\n    def read_text(self):\n        pass\n",
        );
        assert_eq!(
            candidates(&[call, defined]),
            [("legacy/call.py".to_string(), None)]
        );
    }

    #[test]
    fn a_python_file_is_offered_the_layers_that_allow_every_package_it_imports() {
        let files = [
            ("legacy/model.py", "import pydantic\n"),
            ("legacy/web.py", "import pydantic\nimport requests\n"),
            // The standard library is no package
            ("legacy/plain.py", "import json\nimport typing\n"),
        ];
        // No list: the packages are allowed nowhere, and a file that imports none is not narrowed
        let found = candidates(&files);
        assert_eq!(
            found,
            [
                only("legacy/model.py", FREE),
                ("legacy/plain.py".to_string(), None),
                only("legacy/web.py", FREE),
            ]
        );
        // `pydantic` allowed for `domain` and for the levels of `protocol`: where `requests` is not, `web.py` is not
        let found = candidates_declaring(
            "[dependencies]\nallowed = { domain = [\"pydantic\"], protocol = [\"pydantic\"] }\n",
            &files,
        );
        let names = |places: &[&str]| places.iter().map(|place| place.to_string()).collect();
        assert_eq!(
            found[0],
            (
                "legacy/model.py".to_string(),
                Some(names(&[
                    "domain",
                    "protocol.outbound",
                    "protocol.inbound",
                    "infrastructure.outbound",
                    "infrastructure.inbound",
                    "composition",
                ]))
            )
        );
        assert_eq!(found[2], only("legacy/web.py", FREE));
    }

    #[test]
    fn what_a_unit_allows_applies_to_the_files_that_are_moving_in_its_directory_only() {
        let (order, problems) = moving(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\nmoving = [\"billing/legacy\", \"shipping/legacy\"]\n\
             [[unit]]\nname = \"billing\"\npath = \"billing\"\nallowed = { domain = [\"pydantic\"] }\n\
             [[unit]]\nname = \"shipping\"\npath = \"shipping\"\n",
            &[
                ("billing/domain/__init__.py", ""),
                ("shipping/domain/__init__.py", ""),
                ("billing/legacy/model.py", "import pydantic\n"),
                ("shipping/legacy/model.py", "import pydantic\n"),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        let found: Vec<_> = order
            .unwrap()
            .next
            .into_iter()
            .flatten()
            .map(|file| (file.path, file.candidates))
            .collect();
        let has = |path: &str, place: &str| match &found.iter().find(|(p, _)| p == path).unwrap().1
        {
            domain::moving::Candidates::Only(places) => places.contains(&place.to_string()),
            domain::moving::Candidates::Any => true,
            domain::moving::Candidates::Barred(_) => false,
        };
        assert!(has("billing/legacy/model.py", "domain of unit billing"));
        assert!(!has("shipping/legacy/model.py", "domain of unit shipping"));
    }

    /// The layers a TypeScript project that lists `src/legacy` and has `rest` in its declaration, with the layers each
    /// an empty module, could put each file of `files` in, by path.
    fn typescript_candidates(
        rest: &str,
        files: &[(&str, &str)],
    ) -> Vec<(String, domain::moving::Candidates)> {
        let layers = [
            ("src/composition/index.ts", ""),
            ("src/infrastructure/index.ts", ""),
            ("src/infrastructure/inbound/index.ts", ""),
            ("src/infrastructure/outbound/index.ts", ""),
            ("src/application/index.ts", ""),
            ("src/protocol/index.ts", ""),
            ("src/protocol/inbound/index.ts", ""),
            ("src/protocol/outbound/index.ts", ""),
            ("src/domain/index.ts", ""),
        ];
        let (order, problems) = moving(
            &format!(
                "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nmoving = [\"src/legacy\"]\n{rest}"
            ),
            &[&layers[..], files].concat(),
        );
        assert!(problems.is_empty(), "{problems:?}");
        order
            .unwrap()
            .next
            .into_iter()
            .flatten()
            .map(|file| (file.path, file.candidates))
            .collect()
    }

    #[test]
    fn a_typescript_file_that_does_io_is_offered_no_layer_the_check_judges() {
        let free = || {
            domain::moving::Candidates::Only(FREE.iter().map(|place| place.to_string()).collect())
        };
        let found = typescript_candidates(
            "",
            &[
                (
                    "src/legacy/fs.ts",
                    "import { readFile } from \"node:fs\";\n",
                ),
                ("src/legacy/clock.ts", "export const now = Date.now();\n"),
                (
                    "src/legacy/global.ts",
                    "export const get = () => fetch(\"x\");\n",
                ),
                ("src/legacy/dyn.ts", "export const r = eval(\"1\");\n"),
                ("src/legacy/pure.ts", "export const n = Math.max(1, 2);\n"),
            ],
        );
        assert_eq!(
            found,
            [
                ("src/legacy/clock.ts".to_string(), free()),
                ("src/legacy/dyn.ts".to_string(), free()),
                ("src/legacy/fs.ts".to_string(), free()),
                ("src/legacy/global.ts".to_string(), free()),
                (
                    "src/legacy/pure.ts".to_string(),
                    domain::moving::Candidates::Any
                ),
            ]
        );
    }

    #[test]
    fn a_typescript_file_is_offered_the_layers_that_allow_every_package_it_imports() {
        let found = typescript_candidates(
            "[dependencies]\nallowed = { domain = [\"zod\"] }\n",
            &[
                ("src/legacy/schema.ts", "import { z } from \"zod\";\n"),
                ("src/legacy/other.ts", "import _ from \"lodash\";\n"),
            ],
        );
        let names = |places: &[&str]| {
            domain::moving::Candidates::Only(places.iter().map(|place| place.to_string()).collect())
        };
        assert_eq!(
            found,
            [
                (
                    "src/legacy/other.ts".to_string(),
                    names(&[
                        "infrastructure.outbound",
                        "infrastructure.inbound",
                        "composition"
                    ])
                ),
                (
                    "src/legacy/schema.ts".to_string(),
                    names(&[
                        "domain",
                        "infrastructure.outbound",
                        "infrastructure.inbound",
                        "composition"
                    ])
                ),
            ]
        );
    }

    #[test]
    fn typescript_files_are_given_the_layers_by_what_they_import_and_by_who_imports_them() {
        let (order, problems) = moving(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nmoving = [\"src/legacy\"]\n",
            &[
                ("src/composition/index.ts", ""),
                ("src/infrastructure/index.ts", ""),
                ("src/infrastructure/inbound/index.ts", ""),
                ("src/infrastructure/outbound/index.ts", ""),
                ("src/application/index.ts", ""),
                ("src/protocol/index.ts", ""),
                ("src/protocol/inbound/index.ts", ""),
                ("src/protocol/outbound/index.ts", ""),
                ("src/domain/index.ts", ""),
                (
                    "src/legacy/store.ts",
                    "import { db } from \"../infrastructure/outbound\";\n",
                ),
                (
                    "src/legacy/price.ts",
                    "import { money } from \"../domain\";\n",
                ),
                // `domain` reads `price`
                (
                    "src/domain/uses.ts",
                    "import { price } from \"../legacy/price\";\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        let found: Vec<_> = order
            .unwrap()
            .next
            .into_iter()
            .flatten()
            .map(|file| (file.path, file.candidates))
            .collect();
        let names = |places: &[&str]| {
            domain::moving::Candidates::Only(places.iter().map(|place| place.to_string()).collect())
        };
        assert_eq!(
            found,
            [
                ("src/legacy/price.ts".to_string(), names(&["domain"])),
                (
                    "src/legacy/store.ts".to_string(),
                    names(&["infrastructure.outbound", "composition"])
                ),
            ]
        );
    }
}
