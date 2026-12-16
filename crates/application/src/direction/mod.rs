//! The direction check, read from the tree: each language's code read through the ports, every import resolved to a
//! place, and judged by the rules in `domain`; and, from the imports from a shared unit to another, the cycles among
//! the shared units.

pub(crate) mod lookup;
mod moving;
pub(crate) mod python;
pub(crate) mod rust;
mod templates;
pub(crate) mod typescript;
mod vocabulary;

use std::io;

use crate::tree::{code_files, exactly, is_dir};
use domain::declaration::Declared;
use domain::direction::{Edge, Landing, cycles, edge, place_of};
use domain::file_imports::{Crate, FileImport};
use domain::forbidden::Forbidden;
use domain::layers::{Language, Layout, Place, table};
use domain::moving::Order;
use domain::outside::{Outside, Unread, Unseen};
use domain::readers::Read;
use domain::templates::Premise;
use domain::units::Unit;
use domain::units_doc::{Link, link};
use moving::Moving;
use protocol::outbound::Parsers;
use protocol::outbound::Tree;

/// What the direction check found.
#[derive(Debug, Default)]
pub struct Direction {
    /// Every file that could not be read, or whose imports could not be resolved
    pub problems: Vec<String>,
    /// Every import the table does not allow, before the approvals are read
    pub forbidden: Vec<Forbidden>,
    /// Every import from a shared unit to another, forbidden or not, which the cycles among shared units are read
    /// from
    pub edges: Vec<Edge>,
    /// Every name a unit reads of a shared unit other than its own, which `.rotproof/readers.md` is written from
    pub reads: Vec<Read>,
    /// Every import from a unit to another, whether or not the rules allow it, which the draft of the knowledge
    /// document of the units is made from
    pub links: Vec<Link>,
    /// What to say of the code that is moving into the layers: `None` when the declaration lists no path of it
    pub moving: Option<Order>,
    /// How the references between templates were read, in a project whose `ui` holds a template: said on every run
    pub templates: Option<Premise>,
    /// Every import from the code of a layer or an entry file into a path of `unchecked` or `moving`, which no check
    /// judges, in the order of the file and the line: those from an inner layer are said on every run, failing nothing,
    /// and every one is counted in the share of its layer that reads such code
    pub outside: Vec<Outside>,
    /// Every import from the code of a layer or an entry file into code no check reads that neither `unchecked` nor
    /// `moving` lists, which fails, in the order of the file and the line
    pub unread: Vec<Unread>,
    /// Every import from the code of a layer or an entry file of a file inside a layer that no check reads (git ignores
    /// it, or a name below the layer starts with a dot), which fails, in the order of the file and the line
    pub unseen: Vec<Unseen>,
    /// Every file with each place it imports, once, in the order of the file: for Python and TypeScript, in the layers
    /// and the entry files, whatever the rules say of the import. Rust is left out: there a layer is a crate and the
    /// check reads the manifests, which no file's imports are read from
    pub file_imports: Vec<FileImport>,
    /// For Rust, each crate of a layer with what its manifest lets its code name, and where each lands: the files are
    /// not read for it here, as only `rotproof sizes` counts them, from the code it reads
    pub crates: Vec<Crate>,
}

impl Direction {
    /// The edge and the link of the import at `line` of `path` that lands in `to`, each only where the rules make one.
    fn linked(&mut self, path: &str, line: usize, import: &str, from: &Place, to: Landing) {
        self.edges.extend(edge(path, line, import, from, to));
        self.links.extend(link(from, to));
    }
}

/// Every import in the layers of `declared` that the table does not allow, and every file that could not be read. An
/// error is a directory that could not be walked.
pub fn read(tree: &dyn Tree, parsers: &dyn Parsers, declared: &Declared) -> io::Result<Direction> {
    let Some(layout) = &declared.layout else {
        // A repository of records only: the structure check already says that the layers were not checked
        return Ok(Direction::default());
    };
    let places = present_places(tree, declared);
    let entries = declared.entries(&table());
    let mut moving = Moving::list(tree, layout, declared)?;
    let mut direction = match layout.language {
        Language::Python => python::python(
            tree,
            parsers,
            declared,
            layout,
            &places,
            &entries,
            &mut moving,
        ),
        Language::TypeScript => typescript::typescript(
            tree,
            parsers,
            declared,
            layout,
            &places,
            &entries,
            &mut moving,
        ),
        Language::Rust => rust::rust(tree, parsers, declared, layout, &places, &entries),
    }?;
    // What each file that is moving does that the check of the I/O of the inner layers fails, which narrows the layers
    // it could go in. Rust files are counted and not read
    if layout.language.reads_moving_imports() {
        moving.does(crate::inner_io::of_files(
            tree,
            parsers,
            declared,
            &moving.files(),
        )?);
    }
    // The imports of the files of a Rust project are its crates' dependencies, which are no files'
    direction.moving = moving.order(
        layout.language.reads_moving_imports(),
        &places,
        &entries,
        &declared.units,
        &declared.allowed,
    );
    // A cycle of shared units is no import of a file but the shape of them all, so it is a problem, which no approval
    // covers, and not a forbidden import
    direction.problems.extend(cycles(&direction.edges));
    direction.outside.sort();
    direction.outside.dedup();
    direction.unseen.sort();
    direction.unseen.dedup();
    direction.file_imports.sort();
    direction.file_imports.dedup();
    Ok(direction)
}

/// The code files in the paths `declared` lists in `moving`, in the byte order of their paths: what the direction check
/// reads to put the code in the order to move it, and the dependencies check counts the imports of.
pub(crate) fn moving_files(tree: &dyn Tree, declared: &Declared) -> io::Result<Vec<String>> {
    let Some(layout) = &declared.layout else {
        return Ok(Vec::new());
    };
    Ok(Moving::list(tree, layout, declared)?.files())
}

/// The places of `declared` that are there. An import of a layer declared absent names a module the project does not
/// have, so it is not judged.
pub(crate) fn present_places<'a>(tree: &dyn Tree, declared: &'a Declared) -> Vec<&'a Place> {
    declared
        .places
        .iter()
        .filter(|p| !declared.is_absent(p) && exactly(tree, &p.path).is_ok())
        .collect()
}

/// The files of the program that sit in no layer, each as a place of its own: the entry files, and the package file
/// of a unit (a Python unit's `__init__.py`: [`python::package_files`]), which is counted and judged with them. An
/// entry file is named whether or not it is there; a package file is one that is.
pub(crate) fn outside_the_layers(
    tree: &dyn Tree,
    declared: &Declared,
    layout: &Layout,
) -> io::Result<Vec<Place>> {
    let table = table();
    let mut places = declared.entries(&table);
    places.extend(
        python::package_files(tree, layout, &table, &declared.units)?
            .into_iter()
            .map(|(_, place)| place),
    );
    Ok(places)
}

/// The code files in the layers, each with the place it sits in, and `others`, the files a reader judges that sit in
/// no layer (the entry files, a Python unit's `__init__.py`), all in the byte order of the whole path. `placed_by`
/// turns a file's path into the path its place is looked up by: the path itself, or for Python the one its module is
/// named by. A file that sits in no place is left out.
///
/// The tree gives the files of one directory in that order, but the layers are walked one by one, in the order of the
/// table, and the others come after them: this is the one place that puts them in the order every check lists its
/// findings in, so a reader that goes through what it gives does not sort again.
pub(crate) fn layer_files<'a>(
    tree: &dyn Tree,
    layout: &Layout,
    places: &[&'a Place],
    others: impl IntoIterator<Item = (String, &'a Place)>,
    placed_by: impl Fn(&str) -> String,
) -> io::Result<Vec<(String, &'a Place)>> {
    let mut files = Vec::new();
    for layer in places.iter().filter(|p| p.is_layer()) {
        for path in code_files(tree, &layer.path, |name| layout.is_code(name))? {
            if let Some(from) = place_of(&placed_by(&path), places) {
                files.push((path, from));
            }
        }
    }
    files.extend(others);
    // Stable, so two files of one path, which only a layer inside another could give, keep the order they came in
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// The directories of the project that hold tests and are no layer (`tests/` in Python, at the root of the project and
/// in the directory and the root of each unit), those that are there. An import that lands in one is an import of a
/// test.
pub(crate) fn test_dirs(tree: &dyn Tree, layout: &Layout, units: &[Unit]) -> Vec<String> {
    let mut dirs = layout.not_layers_in(&layout.scope);
    for unit in units {
        dirs.extend(layout.not_layers_in(&unit.path));
        dirs.extend(layout.not_layers_in(&unit.root));
    }
    dirs.sort();
    dirs.dedup();
    dirs.retain(|dir| is_dir(tree, dir));
    dirs
}

/// The finding for a file a reader gave up on at `line`: what it read before is judged, and the rest may be misread.
fn misread(path: &str, language: &str, line: usize, why: &str) -> String {
    format!(
        "{path}:{line}: cannot be read as {language} ({why}), so the imports after it may be misread"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::fake::Fake;
    use domain::declaration::parse_declaration;
    use domain::file_imports::{Site, Target};
    use domain::outside::said_in_check;
    use domain::units::Unit;
    use infrastructure::outbound::readers::Readers;
    use std::collections::BTreeSet;

    /// A Python project whose units, made in code, are `core` and `steps` (both shared) and `app`, at the directories
    /// of the same names.
    fn project(files: &[(&str, &str)], shared: &[&str]) -> (Fake, Declared) {
        let mut declared = Declared::new(
            parse_declaration("stack = \"python\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        let layout = declared.layout.clone().unwrap();
        declared.units = ["core", "steps", "app"]
            .iter()
            .map(|name| Unit {
                name: name.to_string(),
                path: name.to_string(),
                root: name.to_string(),
                home: String::new(),
                shared: shared.contains(name),
                entries: Vec::new(),
                absent: Vec::new(),
                declared: true,
            })
            .collect();
        declared.places = declared
            .units
            .iter()
            .flat_map(|unit| unit.places(&layout, &table()))
            .collect();
        (Fake::new(files), declared)
    }

    #[test]
    fn the_forbidden_imports_are_listed_in_the_byte_order_of_the_path_whatever_the_order_of_the_layers()
     {
        let import = "import infrastructure\nimport infrastructure.outbound\n";
        let tree = Fake::new(&[
            ("infrastructure/__init__.py", ""),
            ("infrastructure/outbound/__init__.py", ""),
            ("domain/__init__.py", ""),
            ("domain/a.py", import),
            ("protocol/__init__.py", ""),
            ("protocol/outbound/__init__.py", ""),
            ("protocol/outbound/a.py", import),
            ("__main__.py", import),
        ]);
        let declared = Declared::new(
            parse_declaration("stack = \"python\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        let found = read(&tree, &Readers, &declared).unwrap();
        let heads: Vec<&str> = found
            .forbidden
            .iter()
            .map(|f| f.detail.split(": ").next().unwrap())
            .collect();
        // The table names `protocol` before `domain`, and the entry file is read after the layers; the lines of a file
        // keep their order
        assert_eq!(
            heads,
            [
                "__main__.py:1",
                "__main__.py:2",
                "domain/a.py:1",
                "domain/a.py:2",
                "protocol/outbound/a.py:1",
                "protocol/outbound/a.py:2",
            ]
        );
    }

    #[test]
    fn shared_units_that_import_each_other_are_a_problem_no_approval_covers() {
        let (tree, declared) = project(
            &[
                (
                    "core/application/x.py",
                    "import os\n\nfrom steps.domain import a\n",
                ),
                ("core/domain/c.py", ""),
                ("steps/domain/a.py", ""),
                ("steps/domain/b.py", "from core.domain import c\n"),
            ],
            &["core", "steps"],
        );
        let found = read(&tree, &Readers, &declared).unwrap();
        // Both imports are allowed one by one: it is the two together that fail, once
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        assert_eq!(
            found.problems,
            [
                "the shared units import each other in a cycle: core \u{2192} steps \u{2192} core \
                 (core/application/x.py:3 imports steps.domain.a; steps/domain/b.py:1 imports core.domain.c)"
            ]
        );
        assert_eq!(found.edges.len(), 2);
    }

    #[test]
    fn one_way_between_shared_units_and_imports_of_other_units_make_no_cycle() {
        let (tree, declared) = project(
            &[
                ("core/application/x.py", "from steps.domain import a\n"),
                ("core/domain/c.py", ""),
                ("steps/domain/a.py", ""),
                ("app/domain/z.py", "from core.domain import c\n"),
                ("steps/application/y.py", "from app.domain import z\n"),
            ],
            // `app` is not shared: `steps` importing it is forbidden, and is no edge between shared units
            &["core", "steps"],
        );
        let found = read(&tree, &Readers, &declared).unwrap();
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert_eq!(found.edges.len(), 1);
        let forbidden: Vec<&str> = found.forbidden.iter().map(|f| f.detail.as_str()).collect();
        assert_eq!(
            forbidden,
            [
                "steps/application/y.py:1: imports app.domain.z, in domain of unit app; the shared unit steps \
                 imports only shared units, and app is not shared"
            ]
        );
    }

    /// The units an import goes from and to, once each, in order.
    fn links(direction: &Direction) -> Vec<(&str, &str)> {
        let mut links: Vec<(&str, &str)> = direction
            .links
            .iter()
            .map(|link| (link.from.as_str(), link.to.as_str()))
            .collect();
        links.sort();
        links.dedup();
        links
    }

    #[test]
    fn every_import_of_one_unit_by_another_is_a_link_whether_or_not_the_rules_allow_it() {
        let (tree, declared) = project(
            &[
                ("core/domain/c.py", ""),
                (
                    "core/domain/d.py",
                    "from core.domain import c
import os
",
                ),
                (
                    "app/domain/z.py",
                    "from core.domain import c
",
                ),
                (
                    "app/application/a.py",
                    "from app.domain import z
",
                ),
                // Forbidden: `steps` is shared and imports `app`, which is not
                (
                    "steps/application/y.py",
                    "from app.domain import z
",
                ),
                // The code of a unit outside its layers is forbidden as well, and an import of it is a link
                (
                    "steps/domain/w.py",
                    "import core
",
                ),
            ],
            &["core", "steps"],
        );
        let found = read(&tree, &Readers, &declared).unwrap();
        assert_eq!(found.forbidden.len(), 2, "{:?}", found.forbidden);
        assert_eq!(
            links(&found),
            [("app", "core"), ("steps", "app"), ("steps", "core")]
        );
    }

    #[test]
    fn a_project_of_one_unit_has_no_edge() {
        let declared = Declared::new(
            parse_declaration("stack = \"python\"\nareas = []\nui_design = \"none\"\n").unwrap(),
        )
        .unwrap();
        let tree = Fake::new(&[
            ("application/x.py", "from domain import a\n"),
            ("domain/a.py", ""),
        ]);
        let found = read(&tree, &Readers, &declared).unwrap();
        assert!(found.problems.is_empty() && found.forbidden.is_empty() && found.edges.is_empty());
        assert!(found.links.is_empty());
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

    /// The layers of a Python project with no screens, each an empty package: what a file that is moving can be put in.
    const LAYERS: &[(&str, &str)] = &[
        ("composition/__init__.py", ""),
        ("infrastructure/__init__.py", ""),
        ("infrastructure/inbound/__init__.py", ""),
        ("infrastructure/outbound/__init__.py", ""),
        ("application/__init__.py", ""),
        ("protocol/__init__.py", ""),
        ("protocol/inbound/__init__.py", ""),
        ("protocol/outbound/__init__.py", ""),
        ("domain/__init__.py", ""),
    ];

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
        let found = candidates(&[
            ("legacy/a.py", "import helper\nimport legacy.b\n"),
            ("legacy/b.py", ""),
            ("helper.py", ""),
        ]);
        assert_eq!(found, [("legacy/b.py".to_string(), None)]);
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

    /// What the inner layers read of the code outside the layers, as it is said, in the project `declaration` declares
    /// with `files`.
    fn outside_in(declaration: &str, files: &[(&str, &str)]) -> Vec<String> {
        let declared = Declared::new(parse_declaration(declaration).unwrap()).unwrap();
        let found = read(&Fake::new(files), &Readers, &declared).unwrap();
        assert!(found.forbidden.is_empty(), "{:?}", found.forbidden);
        said_in_check(&found.outside)
    }

    /// [`outside_in`] for a Python project with the layers, which lists `scripts` as unchecked and `legacy` as moving
    /// unless `declaration` is given.
    fn outside_of(declaration: Option<&str>, files: &[(&str, &str)]) -> Vec<String> {
        let all = [LAYERS, files].concat();
        outside_in(declaration.unwrap_or(PYTHON_OUTSIDE), &all)
    }

    const PYTHON_OUTSIDE: &str = "stack = \"python\"\nareas = []\nui_design = \"none\"\nunchecked = [\"scripts\"]\nmoving = [\"legacy\"]\n";

    #[test]
    fn what_an_inner_layer_imports_of_a_path_in_unchecked_or_moving_is_listed_and_fails_nothing() {
        let found = outside_of(
            None,
            &[
                (
                    "domain/a.py",
                    "import os\nfrom legacy import io_helper\nimport scripts.tool\nimport legacy.sub.x\n",
                ),
                ("legacy/io_helper.py", "import shutil\n"),
                ("legacy/sub/x.py", ""),
                ("scripts/tool.py", ""),
                // The layers that do I/O, and wire, may read it
                ("infrastructure/outbound/b.py", "import legacy.io_helper\n"),
                ("composition/c.py", "import scripts.tool\n"),
                // Another path is no path listed
                ("other/d.py", ""),
                ("application/e.py", "import other.d\nimport legacy\n"),
            ],
        );
        assert_eq!(
            found,
            [
                "application/e.py:2 imports legacy, in a path of moving",
                "domain/a.py:2 imports legacy.io_helper, in a path of moving",
                "domain/a.py:3 imports scripts.tool, in a path of unchecked",
                "domain/a.py:4 imports legacy.sub.x, in a path of moving",
            ]
        );
    }

    #[test]
    fn nothing_is_listed_when_no_inner_layer_reads_a_listed_path_or_no_path_is_listed() {
        assert_eq!(
            outside_of(
                None,
                &[
                    ("domain/a.py", "import os\nimport json\n"),
                    ("legacy/io_helper.py", "import shutil\n"),
                ]
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            outside_of(
                Some("stack = \"python\"\nareas = []\nui_design = \"none\"\n"),
                &[("domain/a.py", "from legacy import io_helper\n")]
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_typescript_inner_layer_importing_a_path_in_unchecked_or_moving_is_listed() {
        let found = outside_in(
            "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nunchecked = [\"src/scripts\"]\nmoving = [\"src/legacy\"]\n",
            &[
                ("src/domain/index.ts", ""),
                (
                    "src/domain/a.ts",
                    "import { f } from \"../legacy/helper\";\nimport g from \"../scripts/tool.js\";\nimport h from \"./index\";\n",
                ),
                ("src/legacy/helper.ts", ""),
                ("src/scripts/tool.ts", ""),
                ("src/infrastructure/outbound/index.ts", ""),
                (
                    "src/infrastructure/outbound/b.ts",
                    "import { f } from \"../../legacy/helper\";\n",
                ),
            ],
        );
        assert_eq!(
            found,
            [
                "src/domain/a.ts:1 imports ../legacy/helper, in a path of moving",
                "src/domain/a.ts:2 imports ../scripts/tool.js, in a path of unchecked",
            ]
        );
    }

    /// A site as a test says it: the level when it sits in one, else the layer, behind the unit when it has a name.
    fn site_said(site: &Site) -> String {
        let place = site.level.as_ref().unwrap_or(&site.layer);
        if site.unit.is_empty() {
            place.clone()
        } else {
            format!("{}:{place}", site.unit)
        }
    }

    /// What each file imports and what each imports of a listed path, as `file: from -> to` and `file: from -> listed`,
    /// in the project `declaration` declares with `files`. The facts do not depend on the verdict, so what the table
    /// forbids is not asserted on.
    fn facts_in(declaration: &str, files: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
        let declared = Declared::new(parse_declaration(declaration).unwrap()).unwrap();
        let found = read(&Fake::new(files), &Readers, &declared).unwrap();
        let imports = found
            .file_imports
            .iter()
            .map(|fact| {
                let to = match &fact.to {
                    Target::Place(site) => site_said(site),
                    Target::OutsideLayers { unit } => format!("{unit}:(outside the layers)"),
                };
                format!("{}: {} -> {to}", fact.file, site_said(&fact.from))
            })
            .collect();
        // A file is one fact for each field it imports code in, however many of its lines do
        let outside: BTreeSet<String> = found
            .outside
            .iter()
            .map(|fact| {
                format!(
                    "{}: {} -> {}",
                    fact.file,
                    site_said(&fact.from),
                    fact.listed
                )
            })
            .collect();
        (imports, outside.into_iter().collect())
    }

    #[test]
    fn a_python_file_importing_two_places_is_two_facts_and_one_importing_a_place_twice_is_one() {
        let (imports, outside) = facts_in(
            PYTHON_OUTSIDE,
            &[
                LAYERS,
                &[
                    ("domain/b.py", ""),
                    (
                        "application/a.py",
                        "import os\nimport requests\nimport domain.b\nfrom domain import b\nimport protocol.outbound\n",
                    ),
                    // The layer's own layer is a fact as well, and a level is told from its layer
                    ("protocol/inbound/c.py", "import protocol.inbound\n"),
                    ("__main__.py", "import composition\n"),
                ],
            ]
            .concat(),
        );
        assert_eq!(
            imports,
            [
                "__main__.py: __main__.py -> composition",
                "application/a.py: application -> domain",
                "application/a.py: application -> protocol.outbound",
                "protocol/inbound/c.py: protocol.inbound -> protocol.inbound",
            ]
        );
        assert_eq!(outside, Vec::<String>::new());
    }

    #[test]
    fn a_python_file_of_any_layer_importing_a_path_of_unchecked_or_moving_is_a_fact_of_each_field()
    {
        let (_, outside) = facts_in(
            PYTHON_OUTSIDE,
            &[
                LAYERS,
                &[
                    ("legacy/helper.py", ""),
                    ("scripts/tool.py", ""),
                    (
                        "infrastructure/outbound/b.py",
                        "import legacy.helper\nimport scripts.tool\nimport legacy.helper\nimport os\n",
                    ),
                    ("domain/c.py", "from legacy import helper\n"),
                    ("composition/d.py", "import other\n"),
                ],
            ]
            .concat(),
        );
        assert_eq!(
            outside,
            [
                "domain/c.py: domain -> moving",
                "infrastructure/outbound/b.py: infrastructure.outbound -> moving",
                "infrastructure/outbound/b.py: infrastructure.outbound -> unchecked",
            ]
        );
    }

    #[test]
    fn no_fact_of_a_listed_path_is_made_when_the_declaration_lists_none() {
        let (imports, outside) = facts_in(
            "stack = \"python\"\nareas = []\nui_design = \"none\"\n",
            &[
                LAYERS,
                &[
                    ("domain/b.py", ""),
                    ("application/a.py", "import domain.b\n"),
                ],
            ]
            .concat(),
        );
        assert_eq!(imports, ["application/a.py: application -> domain"]);
        assert_eq!(outside, Vec::<String>::new());
    }

    const TYPESCRIPT_OUTSIDE: &str = "stack = \"typescript\"\nareas = []\nui_design = \"none\"\nunchecked = [\"src/scripts\"]\nmoving = [\"src/legacy\"]\n";

    #[test]
    fn a_typescript_file_importing_two_places_is_two_facts_and_one_importing_a_place_twice_is_one()
    {
        let (imports, outside) = facts_in(
            TYPESCRIPT_OUTSIDE,
            &[
                ("src/domain/index.ts", ""),
                ("src/domain/b.ts", ""),
                ("src/protocol/outbound/index.ts", ""),
                ("src/application/index.ts", ""),
                (
                    "src/application/a.ts",
                    "import fs from \"node:fs\";\nimport z from \"zod\";\nimport { b } from \"../domain/b\";\n\
                     import { d } from \"../domain\";\nimport { p } from \"../protocol/outbound\";\n",
                ),
                // The layer's own layer is a fact as well
                ("src/application/c.ts", "import { a } from \"./a\";\n"),
            ],
        );
        assert_eq!(
            imports,
            [
                "src/application/a.ts: application -> domain",
                "src/application/a.ts: application -> protocol.outbound",
                "src/application/c.ts: application -> application",
            ]
        );
        assert_eq!(outside, Vec::<String>::new());
    }

    #[test]
    fn a_typescript_file_of_any_layer_importing_a_path_of_unchecked_or_moving_is_a_fact_of_each_field()
     {
        let (_, outside) = facts_in(
            TYPESCRIPT_OUTSIDE,
            &[
                ("src/legacy/helper.ts", ""),
                ("src/scripts/tool.ts", ""),
                ("src/infrastructure/outbound/index.ts", ""),
                (
                    "src/infrastructure/outbound/b.ts",
                    "import { f } from \"../../legacy/helper\";\nimport g from \"../../scripts/tool.js\";\n\
                     import { h } from \"../../legacy/helper\";\nimport fs from \"node:fs\";\n",
                ),
                ("src/domain/index.ts", ""),
                (
                    "src/domain/c.ts",
                    "import { f } from \"../legacy/helper\";\n",
                ),
                ("src/composition/index.ts", ""),
            ],
        );
        assert_eq!(
            outside,
            [
                "src/domain/c.ts: domain -> moving",
                "src/infrastructure/outbound/b.ts: infrastructure.outbound -> moving",
                "src/infrastructure/outbound/b.ts: infrastructure.outbound -> unchecked",
            ]
        );
    }

    #[test]
    fn what_a_file_imports_of_another_unit_is_told_by_the_unit_and_a_test_importing_is_no_fact() {
        let (tree, declared) = project(
            &[
                ("core/domain/c.py", ""),
                ("tests/t.py", ""),
                (
                    "app/domain/z.py",
                    "from core.domain import c\nimport core\nimport tests.t\n",
                ),
            ],
            &["core"],
        );
        let found = read(&tree, &Readers, &declared).unwrap();
        // The import of a test is a finding, and no fact
        assert_eq!(
            found
                .forbidden
                .iter()
                .filter(|f| f.detail.contains("tests"))
                .count(),
            1
        );
        let facts: Vec<(String, String, Target)> = found
            .file_imports
            .iter()
            .map(|fact| (fact.file.clone(), site_said(&fact.from), fact.to.clone()))
            .collect();
        assert_eq!(
            facts,
            [
                (
                    "app/domain/z.py".to_string(),
                    "app:domain".to_string(),
                    Target::Place(Site {
                        unit: "core".to_string(),
                        layer: "domain".to_string(),
                        level: None,
                        entry: false
                    })
                ),
                (
                    "app/domain/z.py".to_string(),
                    "app:domain".to_string(),
                    Target::OutsideLayers {
                        unit: "core".to_string()
                    }
                ),
            ]
        );
    }

    #[test]
    fn a_rust_project_gives_no_per_file_fact() {
        let declared = Declared::new(
            parse_declaration(
                "stack = \"rust\"\nareas = []\nui_design = \"none\"\nmoving = [\"legacy\"]\n",
            )
            .unwrap(),
        )
        .unwrap();
        let tree = Fake::new(&[
            (
                "crates/application/Cargo.toml",
                "[package]\nname = \"application\"\n[dependencies]\ndomain = { path = \"../domain\" }\n",
            ),
            ("crates/domain/Cargo.toml", "[package]\nname = \"domain\"\n"),
            ("crates/application/src/lib.rs", ""),
            ("crates/domain/src/lib.rs", ""),
        ]);
        let found = read(&tree, &Readers, &declared).unwrap();
        assert!(found.file_imports.is_empty());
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

    /// What the direction check finds in each part of a project that declares `parts` (written after the top fields
    /// `top`): the part and the detail of each forbidden import, in the order the parts are listed, and the problems.
    fn in_parts(
        top: &str,
        parts: &str,
        files: &[(&str, &str)],
    ) -> (Vec<(String, String)>, Vec<String>) {
        let declared = Declared::new(
            parse_declaration(&format!("areas = []\nfiles = \"2.0.0\"\n{top}\n{parts}")).unwrap(),
        )
        .unwrap_or_else(|e| panic!("{e:#?}"));
        let tree = Fake::new(files);
        let mut forbidden = Vec::new();
        let mut problems = Vec::new();
        for (view, found) in
            crate::tree::per_view(&tree, &declared, |tree, view| read(tree, &Readers, view))
                .unwrap()
        {
            problems.extend(found.problems);
            for f in found.forbidden {
                forbidden.push((view.part.clone().unwrap(), f.detail));
            }
        }
        (forbidden, problems)
    }

    /// The finding for an import of another part, as it ends.
    const NOT_OF_ANOTHER: &str = "a part imports nothing of another part: make the two one part, with units, and what they share a shared unit of it, or approve the import with a reason";

    #[test]
    fn a_typescript_import_that_lands_in_another_part_is_forbidden_by_path_alias_and_package() {
        let (forbidden, problems) = in_parts(
            "unchecked = [\"apps/admin/legacy\"]\n",
            "[[part]]\nroot = \"apps/web\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"apps/admin\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
             [[part.unit]]\nname = \"admin\"\npath = \"apps/admin/src\"\nroot = \"apps/admin\"\n",
            &[
                (
                    "apps/web/tsconfig.json",
                    "{\"compilerOptions\": {\"baseUrl\": \".\", \"paths\": {\"@admin/*\": [\"../admin/src/*\"]}}}",
                ),
                (
                    "apps/admin/package.json",
                    "{ \"name\": \"@acme/admin\", \"exports\": { \"./domain/*\": \"./src/domain/*.ts\" } }",
                ),
                ("apps/admin/src/domain/x.ts", ""),
                ("apps/admin/legacy/z.ts", ""),
                ("libs/l.ts", ""),
                ("apps/web/src/domain/y.ts", ""),
                // The relative path, what is in a path of `unchecked` of the other part, what no part holds, what is of
                // its own part, and the package of the other part's unit by its name
                (
                    "apps/web/src/domain/a.ts",
                    "import { x } from \"../../../admin/src/domain/x\";\n\
                     import { z } from \"../../../admin/legacy/z\";\n\
                     import { l } from \"../../../../libs/l\";\n\
                     import { y } from \"./y\";\n\
                     import { p } from \"@acme/admin/domain/x\";\n\
                     import { r } from \"react\";\n",
                ),
                (
                    "apps/web/src/application/b.ts",
                    "import { x } from \"@admin/domain/x\";\n",
                ),
                (
                    "apps/admin/src/application/c.ts",
                    "import { y } from \"../../../web/src/domain/y\";\nimport { x } from \"../domain/x\";\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        let said = |part: &str, text: &str| (part.to_string(), format!("{text}: {NOT_OF_ANOTHER}"));
        assert_eq!(
            forbidden,
            [
                said(
                    "apps/web",
                    "apps/web/src/application/b.ts:1: imports @admin/domain/x (apps/admin/src/domain/x), in part \
                     apps/admin"
                ),
                said(
                    "apps/web",
                    "apps/web/src/domain/a.ts:1: imports ../../../admin/src/domain/x (apps/admin/src/domain/x), in \
                     part apps/admin"
                ),
                said(
                    "apps/web",
                    "apps/web/src/domain/a.ts:2: imports ../../../admin/legacy/z (apps/admin/legacy/z), in part \
                     apps/admin"
                ),
                said(
                    "apps/web",
                    "apps/web/src/domain/a.ts:5: imports @acme/admin/domain/x (apps/admin/src/domain/x.ts), in part \
                     apps/admin"
                ),
                said(
                    "apps/admin",
                    "apps/admin/src/application/c.ts:1: imports ../../../web/src/domain/y (apps/web/src/domain/y), \
                     in part apps/web"
                ),
            ]
        );
    }

    #[test]
    fn a_part_inside_another_of_one_stack_imports_nothing_of_it_nor_it_of_the_part() {
        let (forbidden, problems) = in_parts(
            "",
            "[[part]]\nroot = \".\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"ui\"\nstack = \"typescript\"\nui_design = \"none\"\n",
            &[
                (
                    "src/domain/o.ts",
                    "import { u } from \"../../ui/src/domain/u\";\nimport { v } from \"./v\";\n",
                ),
                ("src/domain/v.ts", ""),
                ("ui/src/domain/u.ts", ""),
                (
                    "ui/src/application/i.ts",
                    "import { o } from \"../../../src/domain/o\";\nimport { u } from \"../domain/u\";\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        let said = |part: &str, text: &str| (part.to_string(), format!("{text}: {NOT_OF_ANOTHER}"));
        assert_eq!(
            forbidden,
            [
                said(
                    ".",
                    "src/domain/o.ts:1: imports ../../ui/src/domain/u (ui/src/domain/u), in part ui"
                ),
                said(
                    "ui",
                    "ui/src/application/i.ts:1: imports ../../../src/domain/o (src/domain/o), in part ."
                ),
            ]
        );
    }

    #[test]
    fn code_of_two_stacks_imports_nothing_of_each_other_so_a_part_of_another_stack_is_not_another_part()
     {
        let (forbidden, problems) = in_parts(
            "",
            "[[part]]\nroot = \".\"\nstack = \"typescript\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"server\"\nstack = \"python\"\nui_design = \"none\"\n",
            &[
                (
                    "src/domain/o.ts",
                    "import { u } from \"../../server/domain/u\";\n",
                ),
                ("server/domain/u.py", ""),
                ("server/application/i.py", "import src.domain.o\n"),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(forbidden, Vec::<(String, String)>::new());
    }

    #[test]
    fn a_python_module_that_lands_in_another_part_is_forbidden_wherever_python_looks_it_up() {
        let said = |part: &str, text: &str| (part.to_string(), format!("{text}: {NOT_OF_ANOTHER}"));
        // A part inside the root part, by its path from the root; a name the part has is its own whatever the root has
        let (forbidden, problems) = in_parts(
            "",
            "[[part]]\nroot = \".\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"tools\"\nstack = \"python\"\nui_design = \"none\"\n",
            &[
                (
                    "domain/o.py",
                    "import tools.domain.x\nfrom tools.domain import x\nimport os\nimport requests\n",
                ),
                ("tools/domain/x.py", ""),
                // Looked up from the part's root alone: its own `domain`, not the root part's
                ("tools/application/i.py", "import domain.x\nimport os\n"),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            forbidden,
            [
                said(
                    ".",
                    "domain/o.py:1: imports tools.domain.x (tools/domain/x), in part tools"
                ),
                said(
                    ".",
                    "domain/o.py:2: imports tools.domain.x (tools/domain/x), in part tools"
                ),
            ]
        );
        // Side by side: a module by the name of the other part's directory is not looked up from the root of the
        // repository, where a program started there would find it: it is read as a package, as in a project of one
        // stack
        let (forbidden, problems) = in_parts(
            "",
            "[[part]]\nroot = \"svc_a\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"svc_b\"\nstack = \"python\"\nui_design = \"none\"\n",
            &[
                (
                    "svc_a/domain/a.py",
                    "import svc_b.domain.x\nimport domain.y\nimport os\nimport numpy\n",
                ),
                ("svc_a/domain/y.py", ""),
                ("svc_b/domain/x.py", ""),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(forbidden, Vec::<(String, String)>::new());
        // By the name of a unit of the other part, looked up in the directory that holds it
        let (forbidden, problems) = in_parts(
            "",
            "[[part]]\nroot = \"apps/api\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"libs/core\"\nstack = \"python\"\nui_design = \"none\"\n\n\
             [[part.unit]]\nname = \"core\"\npath = \"libs/core/src/core\"\nroot = \"libs/core\"\nshared = true\n",
            &[
                (
                    "apps/api/domain/a.py",
                    "from core.domain import money\nfrom domain import b\n",
                ),
                ("apps/api/domain/b.py", ""),
                ("libs/core/src/core/domain/money.py", ""),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            forbidden,
            [said(
                "apps/api",
                "apps/api/domain/a.py:1: imports core.domain.money (libs/core/src/core/domain/money), in part \
                 libs/core"
            )]
        );
    }

    #[test]
    fn a_rust_crate_that_depends_on_a_crate_of_another_part_is_forbidden_and_one_in_a_path_no_part_holds_is_not()
     {
        let manifest = |name: &str, path: &str| {
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[dependencies]\nx = {{ path = \"{path}\" }}\n"
            )
        };
        let (forbidden, problems) = in_parts(
            "",
            "[[part]]\nroot = \".\"\nstack = \"rust\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"tools\"\nstack = \"rust\"\nui_design = \"none\"\n",
            &[
                (
                    "crates/application/Cargo.toml",
                    &manifest("application", "../../tools/crates/domain"),
                ),
                (
                    "crates/protocol/Cargo.toml",
                    &manifest("protocol", "../domain"),
                ),
                ("crates/domain/Cargo.toml", "[package]\nname = \"domain\"\n"),
                (
                    "tools/crates/application/Cargo.toml",
                    &manifest("tools_application", "../../../crates/domain"),
                ),
                (
                    "tools/crates/protocol/Cargo.toml",
                    &manifest("tools_protocol", "../domain"),
                ),
                (
                    "tools/crates/domain/Cargo.toml",
                    "[package]\nname = \"tools_domain\"\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        let said = |part: &str, text: &str| (part.to_string(), format!("{text}: {NOT_OF_ANOTHER}"));
        assert_eq!(
            forbidden,
            [
                said(
                    ".",
                    "crates/application/Cargo.toml:6: depends on x (tools/crates/domain), in part tools"
                ),
                said(
                    "tools",
                    "tools/crates/application/Cargo.toml:6: depends on x (crates/domain), in part ."
                ),
            ]
        );
        // Beside the parts, in no part's root: nothing is said
        let (forbidden, problems) = in_parts(
            "",
            "[[part]]\nroot = \"a\"\nstack = \"rust\"\nui_design = \"none\"\n\n\
             [[part]]\nroot = \"b\"\nstack = \"rust\"\nui_design = \"none\"\n",
            &[
                (
                    "a/crates/application/Cargo.toml",
                    &manifest("application", "../../../libs/shared"),
                ),
                ("libs/shared/Cargo.toml", "[package]\nname = \"shared\"\n"),
                (
                    "b/crates/domain/Cargo.toml",
                    "[package]\nname = \"domain\"\n",
                ),
            ],
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(forbidden, Vec::<(String, String)>::new());
    }
}
