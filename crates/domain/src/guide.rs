//! Rotproof's guide, `.rotproof/AGENTS.md`, which every `rotproof create` rewrites and `rotproof check` compares, as it
//! does the generated files in `docs/`. It says the rules Rotproof keeps in the project's stack: the layers (their
//! table is written from `layers/table.toml`, so the two cannot disagree) and the records, which every session needs,
//! and where the page is that says how to run Rotproof (`running.rs`). It names the version that wrote it, so an
//! upgrade fails `rotproof check` until `rotproof init` has run.
//!
//! The texts are in `project/rotproof/`, built into the binary. A rule that says something of its own in the section on
//! the layers keeps its text beside it, and gives it for a language (`environment::guide`, `suppressions::guide`): this
//! module puts the section together, and knows no rule but the layers'.

use crate::declaration::Declared;
use crate::layers::{
    Language, Layout, NO_UI, RECORDS_ONLY, chosen_ui, fullest_ui, importable, known_stacks, layout,
    listed, table,
};
use crate::version::VERSION;

/// Rotproof's guide, from the root
pub const GUIDE: &str = ".rotproof/AGENTS.md";

const GUIDE_TEXT: &str = include_str!("../../../project/rotproof/AGENTS.md.in");
const LAYERS_TEXT: &str = include_str!("../../../project/rotproof/layers.md.in");
const UNITS_TEXT: &str = include_str!("../../../project/rotproof/units.md.in");
/// What a project that declares parts is told once, before the section of each stack
const PARTS_TEXT: &str = include_str!("../../../project/rotproof/parts.md.in");
const UI_TEXT: &str = include_str!("../../../project/rotproof/ui.md.in");
/// The views that are templates, after [`UI_TEXT`] in a layout that reads templates
const UI_TEMPLATES_TEXT: &str = include_str!("../../../project/rotproof/ui-templates.md.in");
/// How the direction is read: the imports of a source file, or the dependencies of a crate
const DIRECTION_IMPORTS: &str = include_str!("../../../project/rotproof/direction-imports.md.in");
const DIRECTION_CARGO: &str = include_str!("../../../project/rotproof/direction-cargo.md.in");

/// The guide for the stack named `stack`, with the layers of the UI `ui` when it is named, and of the fullest one the
/// stack offers when it is not. `Err` when the stack is unknown, or the UI is one `rotproof init` would refuse for it.
pub fn guide_named(stack: &str, ui: Option<&str>) -> Result<String, String> {
    if !known_stacks().contains(&stack) {
        return Err(format!(
            "unknown stack {stack:?} (known: {})",
            known_stacks().join(", ")
        ));
    }
    let ui = match ui {
        Some(_) => chosen_ui(stack, ui)?,
        None => fullest_ui(stack),
    };
    if stack == RECORDS_ONLY {
        return Ok(guide(stack, None));
    }
    // The stack is known, and the UI is one it offers: chosen_ui or fullest_ui gave it
    let layout = layout(stack, &ui).expect("a known stack has a layout for a UI it offers");
    Ok(guide(stack, Some(&layout)))
}

/// The guide of the project `declared`, which is the text `rotproof create` writes and `rotproof check` compares: the
/// guide of its stack for a project that declares no part, and for one that declares parts, what is said of the parts
/// once and then one section of the layers for each stack the parts use, in the order of the parts: parts of one stack
/// are told what a part is as parts of several are, with one section. The layers of a stack are those of the first part
/// of it, with the UI that part declares.
pub fn guide_of(declared: &Declared) -> String {
    if !declared.is_parted() {
        return guide(&declared.declaration.stack, declared.layout.as_ref());
    }
    let mut stacks: Vec<(&str, Layout)> = Vec::new();
    for view in declared.views() {
        let stack = view.declaration.stack.as_str();
        let ui = view.declaration.ui.as_deref().unwrap_or(NO_UI);
        if let Some(layout) = layout(stack, ui)
            && !stacks.iter().any(|(seen, _)| *seen == stack)
        {
            stacks.push((stack, layout));
        }
    }
    parted_guide(&stacks)
}

/// The guide of a project that declares parts of the stacks `stacks` (one or more), each with the layout of its first
/// part.
fn parted_guide(stacks: &[(&str, Layout)]) -> String {
    let names: Vec<String> = stacks
        .iter()
        .map(|(stack, _)| format!("\"{stack}\""))
        .collect();
    let said = match names.split_last() {
        Some((last, first)) if !first.is_empty() => {
            format!("stacks {} and {last}", first.join(", "))
        }
        _ => format!("stack {}", names.join(", ")),
    };
    let sections: String = stacks
        .iter()
        .map(|(stack, layout)| layers_section(layout, &format!(" of the {stack} parts")))
        .collect();
    GUIDE_TEXT
        .replace("{version}", VERSION)
        .replace("{stacks}", &said)
        .replace("{kept}", KEPT)
        .replace("{layers}", &format!("{PARTS_TEXT}{sections}"))
}

/// What the guide of a project with layers says it keeps.
const KEPT: &str = "Rotproof keeps two things in this project: the layers (where code lives and what it may import) and the\n\
                    records in `docs/`.";

/// The guide for a project of `stack`, whose layout is `layout` (`None` for a repository of records only).
pub fn guide(stack: &str, layout: Option<&Layout>) -> String {
    let (kept, layers) = match layout {
        None => (
            format!(
                "Rotproof keeps the records in `docs/` in this project. It has no layers: its stack is \"{stack}\"."
            ),
            String::new(),
        ),
        Some(layout) => (KEPT.to_string(), layers_section(layout, "")),
    };
    GUIDE_TEXT
        .replace("{version}", VERSION)
        .replace("{stacks}", &format!("stack \"{stack}\""))
        .replace("{kept}", &kept)
        .replace("{layers}", &layers)
}

/// The section on the layers: the rules, the table of where each layer lives in this stack and what it may import, and
/// what each rule of the code says in this stack's language. `which` says whose it is in the heading, for the guide
/// that holds one section for each stack.
fn layers_section(layout: &Layout, which: &str) -> String {
    let direction = match layout.language {
        Language::Python | Language::TypeScript => DIRECTION_IMPORTS,
        Language::Rust => DIRECTION_CARGO,
    };
    let rules = [
        crate::inner_io::guide(layout.language),
        crate::environment::guide(layout.language),
        crate::suppressions::guide(layout.language).to_string(),
        crate::safety::guide(layout.language).to_string(),
        crate::raw_html::guide(layout.language).to_string(),
        crate::raw_types::guide(layout.language),
        crate::dependencies::guide(layout.language).to_string(),
    ]
    .concat();
    LAYERS_TEXT
        .replace("{which}", which)
        .replace("{direction}\n", direction)
        .replace("{units}", &units(layout))
        .replace("{rules}", &rules)
        .replace("{not_layers}", &not_layers(layout))
        .replace("{table}", &rows(layout))
        .replace("{ui}", &ui(layout))
        .replace("{vocabulary}\n", crate::vocabulary::guide(layout.language))
}

/// The rules of the units, which a project that declares `[[unit]]` is held to: the same in every stack but for where
/// a unit sits and how one unit names another's layer, which are said in the stack's language. The guide is the same
/// for every project of a stack, so no unit of the project is named.
fn units(layout: &Layout) -> String {
    let (at, names) = match layout.language {
        Language::Python => (
            "Put the layers in `packages/<unit>/src/<unit>` in a monorepo, or in `<unit>` at the root in a modular\n  \
             monolith. Python imports a unit as the name of its directory, so the directory is named as the unit is,\n  \
             and no two units have a directory of one name, nor one named as a module of Python's standard library\n  \
             (`queue`, `string`).",
            "Write `billing.protocol.inbound`, not `billing`. Python finds a bare `domain` from where the program\n  \
             starts, which is the layer of the root and not the unit's own: a unit imports its own layers as\n  \
             `billing.domain`, or relatively.",
        ),
        Language::TypeScript => (
            "Put the layers in `packages/<unit>/src` in a monorepo, with the unit's `package.json` in\n  \
             `packages/<unit>`, which is its `root`.",
            "Write `@acme/billing/protocol/inbound`, not `@acme/billing`, the name its `package.json` gives, and\n  \
             export the layers there.",
        ),
        Language::Rust => (
            "Put the layers in `packages/<unit>` or `crates/<unit>`, each layer a crate in it. A crate's name starts\n  \
             with its unit's (`billing_domain`, `billing_protocol`), so that cargo takes the crates of two units for\n  \
             what they are.",
            "A crate depends on the crate of the layer it imports, and that is a layer of the unit.",
        ),
    };
    // What the top of a unit may hold besides its entry files is the layout's `unit_files`
    let own = match layout.unit_files.as_slice() {
        [] => String::new(),
        files => format!(
            " and its own {}, which imports no layer",
            files
                .iter()
                .map(|file| format!("`{file}`"))
                .collect::<Vec<_>>()
                .join(" and ")
        ),
    };
    UNITS_TEXT
        .replace("{where}", at)
        .replace("{names}", names)
        .replace("{own}", &own)
        .replace("{manifest}", &layout.manifest)
}

/// The table of the layers: each place of the layout, where it lives and what it may import, and the entry file.
fn rows(layout: &Layout) -> String {
    let mut rows = vec![
        "| Layer | Where | May import |".to_string(),
        "|---|---|---|".to_string(),
    ];
    let places = layout.places(&table());
    for place in &places {
        let importable = importable(place);
        let has_levels = places.iter().any(|p| p.is_level_of(place));
        let imports = if has_levels {
            "Nothing: it holds only its levels".to_string()
        } else if importable.is_empty() {
            "No other layer".to_string()
        } else {
            capitalized(&importable)
        };
        rows.push(format!(
            "| `{}` | `{}/` | {imports} |",
            place.name, place.path
        ));
    }
    if let Some(entry) = layout.entry(&table()) {
        rows.push(format!(
            "| The entry file, no layer | `{}` | {} |",
            entry.path,
            listed(&entry.imports)
        ));
    }
    format!("{}\n", rows.join("\n"))
}

/// `text` with its first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(chars)
        .collect()
}

/// The paths of the layout that are no layer, and the names that make a file a test, each on a line of their own in the
/// list item; nothing when there are none.
fn not_layers(layout: &Layout) -> String {
    let mut text = String::new();
    if !layout.not_layers.is_empty() {
        // Paths from the root, as `unchecked` writes them
        text.push_str(&format!(
            "\n  {} {}, and may hold code: a test imports any layer, and no code that is not a test imports one.",
            listed(&layout.not_layers),
            if layout.not_layers.len() == 1 {
                "is not a layer"
            } else {
                "are not layers"
            }
        ));
    }
    if let Some(tests) = &layout.tests {
        let names: Vec<String> = tests.names.iter().map(|n| format!("`{n}`")).collect();
        let directories: Vec<String> = tests
            .directories
            .iter()
            .map(|d| format!("`{d}/`"))
            .collect();
        text.push_str(&format!(
            "\n  A source file named {}, and any file in {}, is a test: the names Vitest and Jest take by\n  default, \
             and the only way Rotproof tells a test, since a test sits beside the code it tests. A test is no\n  code \
             of a layer: it imports any layer, uses the packages of `devDependencies`, reads the environment and\n  \
             sits in any directory of `src/`, and `rotproof check` prints how many files it read as tests\n  \
             (`tests:`). No code that is not a test imports one: move what both need out of the test into a layer.",
            names.join(" or "),
            directories.join(" or ")
        ));
    }
    text
}

/// The rules of the screens, when the layout has `ui`: atomic design, and where a view may not go.
fn ui(layout: &Layout) -> String {
    let has = |name: &String| !layout.leaves_out(name);
    let mut ui = if layout.leaves_out("ui") {
        String::new()
    } else {
        UI_TEXT.to_string()
    };
    if let Some(templates) = layout
        .templates
        .as_ref()
        .filter(|_| !layout.leaves_out("ui"))
    {
        let extensions: Vec<String> = templates
            .extensions
            .iter()
            .map(|e| format!("`.{e}`"))
            .collect();
        ui.push_str(
            &UI_TEMPLATES_TEXT
                .replace("{extensions}", &extensions.join(", "))
                .replace("{read_as}", &crate::templates::read_as(templates)),
        );
    }
    let no_view = layout.no_view.as_ref().filter(|n| n.layers.iter().any(has));
    if let Some(no_view) = no_view {
        let names: Vec<String> = no_view.layers.iter().filter(|n| has(n)).cloned().collect();
        let files: Vec<String> = no_view
            .extensions
            .iter()
            .map(|e| format!("`.{e}`"))
            .collect();
        ui.push_str(&format!(
            "- **{} holds no view, and `rotproof check` fails on a {} file there.** Rotproof tells a view by the \
             extension alone, so a view written without JSX (`createElement` in a `.ts` file) passes: do not write \
             one. To fix a finding, {}.\n",
            listed(&names),
            files.join(" or "),
            no_view.goes
        ));
    }
    ui
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::{NO_UI, STACKS, uis};
    use crate::running;

    #[test]
    fn every_stack_has_a_guide_with_every_placeholder_filled() {
        let mut guides: Vec<String> = STACKS
            .iter()
            .flat_map(|(stack, _)| {
                uis(stack)
                    .unwrap()
                    .into_iter()
                    .map(move |ui| guide(stack, layout(stack, &ui).as_ref()))
            })
            .collect();
        guides.push(guide(RECORDS_ONLY, None));
        for text in &guides {
            for placeholder in [
                "{version}",
                "{stack}",
                "{stacks}",
                "{which}",
                "{kept}",
                "{layers}",
                "{not_layers}",
                "{table}",
                "{ui}",
                "{direction}",
                "{rules}",
                "{reads}",
                "{units}",
                "{where}",
                "{names}",
                "{own}",
                "{manifest}",
            ] {
                assert!(
                    !text.contains(placeholder),
                    "{placeholder} left in:\n{text}"
                );
            }
            assert!(text.contains(env!("CARGO_PKG_VERSION")));
        }
    }

    #[test]
    fn a_named_stack_gets_the_guide_of_the_ui_named_or_of_the_fullest_and_the_ui_is_judged_as_init_does()
     {
        let of = |ui: &str| guide("typescript", layout("typescript", ui).as_ref());
        assert_eq!(guide_named("typescript", Some("none")), Ok(of("none")));
        assert_eq!(guide_named("typescript", Some("atomic")), Ok(of("atomic")));
        assert_eq!(guide_named("typescript", None), Ok(of("atomic")));
        assert_ne!(of("none"), of("atomic"));
        assert_eq!(guide_named("rust", Some("none")), guide_named("rust", None));
        assert_eq!(guide_named("none", None), Ok(guide(RECORDS_ONLY, None)));
        // The checks of `rotproof init --ui-design`, in its words
        for (stack, ui) in [("typescript", "x"), ("python", ""), ("rust", "atomic")] {
            let said = guide_named(stack, Some(ui)).unwrap_err();
            assert!(said.starts_with("unknown UI"), "{stack} {ui}: {said}");
        }
        assert!(
            guide_named("none", Some("none"))
                .unwrap_err()
                .contains("has no layers")
        );
        assert!(
            guide_named("cobol", Some("none"))
                .unwrap_err()
                .starts_with("unknown stack")
        );
    }

    #[test]
    fn each_rule_of_the_code_is_said_in_the_language_of_the_stack() {
        let text = |stack: &str| guide(stack, layout(stack, NO_UI).as_ref());
        let (python, typescript, rust) = (text("python"), text("typescript"), text("rust"));
        assert!(python.contains("`os.environ`") && python.contains("# type: ignore"));
        assert!(typescript.contains("`process.env`") && typescript.contains("@ts-ignore"));
        // Rust's compiler has no comment that switches it off
        assert!(rust.contains("`std::env::var`") && !rust.contains("switch the type checker off"));
    }

    #[test]
    fn the_guide_says_where_a_view_is_not_allowed_only_in_the_stack_that_checks_it() {
        let said = "`presentation` holds no view, and `rotproof check` fails on a `.tsx` or `.jsx` file there";
        let ts = |ui: &str| guide("typescript", layout("typescript", ui).as_ref());
        assert!(ts("atomic").contains(said));
        assert!(ts("atomic").contains("move the component into src/ui"));
        assert!(!ts(NO_UI).contains("holds no view"));
        assert!(!guide("python", layout("python", "atomic").as_ref()).contains("holds no view"));
        assert!(!guide("rust", layout("rust", NO_UI).as_ref()).contains("holds no view"));
    }

    #[test]
    fn the_guide_of_a_stack_with_layers_says_the_protocol_layer_writes_no_raw_type_in_its_language()
    {
        let said = "The `protocol` layer and its levels write no raw type.";
        for (stack, counts) in [
            ("python", "`typing.Any` and `object`"),
            ("typescript", "the type `any`"),
            ("rust", "`std::any::Any`"),
        ] {
            let text = guide_named(stack, None).unwrap();
            assert!(text.contains(said) && text.contains(counts), "{stack}");
        }
        // A repository of records only has no layer to judge
        assert!(!guide_named("none", None).unwrap().contains("raw type"));
    }

    #[test]
    fn the_table_lists_every_place_of_the_layout() {
        let every = STACKS.iter().flat_map(|(stack, _)| {
            uis(stack)
                .unwrap()
                .into_iter()
                .map(move |ui| (*stack, layout(stack, &ui).unwrap()))
        });
        for (stack, layout) in every {
            let text = guide(stack, Some(&layout));
            let places = layout.places(&table());
            assert!(!places.is_empty());
            for place in places {
                let row = format!("| `{}` | `{}/` |", place.name, place.path);
                assert!(text.contains(&row), "{stack}: no row {row}");
            }
            assert_eq!(
                text.contains("atomic design"),
                !layout.leaves_out("ui"),
                "{stack}: the rule on ui goes with the layer"
            );
        }
    }

    /// The project of the parts `parts` (each `root stack ui_design`), as the declaration writes them.
    fn parted(parts: &[(&str, &str, &str)]) -> Declared {
        let tables: String = parts
            .iter()
            .map(|(root, stack, ui)| {
                format!("[[part]]\nroot = \"{root}\"\nstack = \"{stack}\"\nui_design = \"{ui}\"\n")
            })
            .collect();
        let declaration = crate::declaration::parse_declaration(&format!("areas = []\n{tables}"));
        Declared::new(declaration.unwrap()).unwrap()
    }

    #[test]
    fn the_guide_of_parts_of_one_stack_says_the_parts_once_and_has_one_section_of_the_stack() {
        for (stack, ui) in [
            ("python", "none"),
            ("typescript", "atomic"),
            ("rust", "none"),
        ] {
            let of_stack = guide(stack, layout(stack, ui).as_ref());
            let section = format!("## The layers of the {stack} parts");
            for parts in [
                vec![(".", stack, ui)],
                vec![("apps/a", stack, ui)],
                vec![("a", stack, ui), ("b", stack, ui)],
            ] {
                let text = guide_of(&parted(&parts));
                // The parts are said once, the layers of the stack once, and nothing differs with the roots
                for once in [
                    "## The parts",
                    section.as_str(),
                    "## The records",
                    "## Running Rotproof",
                ] {
                    assert_eq!(text.matches(once).count(), 1, "{stack} {parts:?}: {once}");
                }
                assert!(text.contains(&format!("(Rotproof {VERSION}, stack \"{stack}\")")));
                assert!(text.contains("every path in them is from the root of the part"));
                // What the section says is what the guide of the stack says of the layers
                let layers = &of_stack[of_stack.find("## The layers").unwrap()
                    ..of_stack.find("## The records").unwrap()];
                assert!(
                    text.contains(&layers.replacen("## The layers", &section, 1)),
                    "{stack} {parts:?}"
                );
            }
        }
        // A project of no part: the guide of its own stack
        let one = Declared::new(
            crate::declaration::parse_declaration(
                "stack = \"rust\"\nareas = []\nui_design = \"none\"\n",
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            guide_of(&one),
            guide("rust", layout("rust", NO_UI).as_ref())
        );
    }

    #[test]
    fn the_guide_of_parts_of_several_stacks_says_the_parts_once_and_the_layers_of_each_stack_in_order()
     {
        let text = guide_of(&parted(&[
            ("api", "python", "none"),
            ("ui", "typescript", "atomic"),
            ("tools", "python", "atomic"),
        ]));
        // Each stack once, with the layers of its first part, in the order of the parts
        let python = text.find("## The layers of the python parts").unwrap();
        let typescript = text.find("## The layers of the typescript parts").unwrap();
        assert!(text.find("## The parts").unwrap() < python && python < typescript);
        assert_eq!(text.matches("## The layers of the python parts").count(), 1);
        assert!(text.contains("stacks \"python\" and \"typescript\""));
        // The UI is the first part's: none for Python (so no atoms there), and the fullest for TypeScript
        assert!(!text[python..typescript].contains("| `ui.atoms` |"));
        assert!(text[typescript..].contains("| `ui.atoms` |"));
        assert_eq!(text.matches("## The records").count(), 1);
        assert!(!text.contains("{which}") && !text.contains("{stacks}"));
    }

    #[test]
    fn the_table_says_what_each_place_may_import_as_its_documentation_does() {
        let layout = layout("python", "atomic").unwrap();
        let text = guide("python", Some(&layout));
        for row in [
            "| `ui` | `ui/` | Nothing: it holds only its levels |",
            "| `ui.pages` | `ui/pages/` | The levels below it, and `presentation.models`, `presentation.display` and \
             `protocol.inbound` |",
            "| `ui.organisms` | `ui/organisms/` | The levels below it, and `presentation.display` |",
            "| `ui.molecules` | `ui/molecules/` | The levels below it |",
            "| `ui.atoms` | `ui/atoms/` | No other layer |",
            "| `presentation` | `presentation/` | Nothing: it holds only its levels |",
            "| `presentation.models` | `presentation/models/` | The levels below it, and `protocol.inbound` |",
            "| `presentation.display` | `presentation/display/` | No other layer |",
            "| `infrastructure` | `infrastructure/` | Nothing: it holds only its levels |",
            "| `infrastructure.inbound` | `infrastructure/inbound/` | `protocol.inbound` |",
            "| `protocol.outbound` | `protocol/outbound/` | `domain` |",
            "| `domain` | `domain/` | No other layer |",
            "| The entry file, no layer | `__main__.py` | `composition` |",
        ] {
            assert!(text.contains(row), "no row {row}:\n{text}");
        }
    }

    #[test]
    fn the_guide_of_a_stack_with_layers_says_what_a_unit_is_and_a_repository_of_records_only_does_not()
     {
        let section = "declares them as units: one `[[unit]]` in `.config/rotproof.toml` for each";
        // The guide is of the stack alone, the same for every project in it, so no unit of the project is named
        for (stack, ui, where_it_sits, names) in [
            (
                "python",
                "atomic",
                "`packages/<unit>/src/<unit>`",
                "`billing.protocol.inbound`",
            ),
            (
                "typescript",
                "none",
                "`packages/<unit>/src`",
                "`@acme/billing/protocol/inbound`",
            ),
            (
                "rust",
                "none",
                "`packages/<unit>` or `crates/<unit>`",
                "`billing_domain`",
            ),
        ] {
            let text = guide(stack, layout(stack, ui).as_ref());
            // The text is wrapped
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(text.contains(section), "{stack}");
            assert!(
                text.contains(where_it_sits) && text.contains(names),
                "{stack}"
            );
            for rule in [
                "no other unit unless it is shared",
                "never in a cycle",
                "`application` never imports another unit's",
                "never the unit as a whole",
            ] {
                assert!(
                    text.to_lowercase().contains(&rule.to_lowercase()),
                    "{stack}: {rule}"
                );
            }
            // The other stacks' words stay with theirs
            for other in [
                "billing.protocol.inbound",
                "@acme/billing",
                "billing_domain",
            ] {
                assert_eq!(
                    text.contains(other),
                    names.contains(other),
                    "{stack}: {other}"
                );
            }
        }
        assert!(!guide(RECORDS_ONLY, None).contains("[[unit]]"));
        // The ui makes no difference to the section
        let unit_section = |ui: &str| {
            let text = guide("python", layout("python", ui).as_ref());
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let start = text.find(section).unwrap();
            text[start..start + 400].to_string()
        };
        assert_eq!(unit_section("atomic"), unit_section("none"));
    }

    #[test]
    fn every_guide_sends_to_the_page_on_running_rotproof_that_is_written() {
        let mut guides: Vec<String> = known_stacks()
            .iter()
            .filter(|stack| **stack != RECORDS_ONLY)
            .map(|stack| guide(stack, layout(stack, &fullest_ui(stack)).as_ref()))
            .collect();
        guides.push(guide(RECORDS_ONLY, None));
        for text in guides {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let says = format!("Read `{}`", running::PATH);
            assert!(text.contains(&says), "{says}");
            assert!(!text.contains("skill"));
            // How to upgrade, and when to run which command, are the page's
            assert!(!text.contains("Upgrade Rotproof in a commit"));
            assert!(!text.contains("rotproof follows knowledge/<slug>.md"));
        }
    }

    #[test]
    fn a_vocabulary_is_written_once_in_domain_and_re_exported_with_what_one_is_in_the_stack() {
        let said = [
            ("python", "`from domain.song import Kind`"),
            (
                "typescript",
                "`export { KINDS, type Kind } from \"../../domain/song\";`",
            ),
            ("rust", "`domain::song::Kind`"),
        ];
        for stack in known_stacks().iter().filter(|s| **s != RECORDS_ONLY) {
            let text = guide(stack, layout(stack, &fullest_ui(stack)).as_ref());
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            for rule in [
                "is written once, in the unit's own `domain`, and `protocol.inbound` re-exports it",
                "never write a list of their own",
                "a function of `domain` that takes the kind",
                "A record is never imported so",
            ] {
                assert!(text.contains(rule), "{stack}: {rule}");
            }
            let (_, import) = said.iter().find(|(s, _)| s == stack).unwrap();
            assert!(text.contains(import), "{stack}: {import}");
            // Each stack says its own language alone, and no placeholder is left
            for (other, import) in said.iter().filter(|(s, _)| s != stack) {
                assert!(!text.contains(import), "{stack} says {other}");
            }
            assert!(!text.contains("{vocabulary}"), "{stack}");
        }
        assert!(!guide(RECORDS_ONLY, None).contains("vocabulary"));
    }

    #[test]
    fn a_repository_of_records_only_has_no_section_on_layers() {
        let text = guide(RECORDS_ONLY, None);
        assert!(!text.contains("## The layers"));
        assert!(text.contains("## The records"));
    }
}
